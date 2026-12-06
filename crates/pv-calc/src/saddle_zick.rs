//! NB/T 47042-2014《卧式容器》双鞍座 Zick 局部应力与鞍座本体强度校核（S02 重构版）
//!
//! 全部 K1~K9 / C4~C5 系数、表 1 许用应力与式(2)~(33) 一律消费
//! `pv_standards::saddle::zick_nbt47042` 官标真源，本文件不复制任何系数表。
//! 核心口径：
//! - Ra = (Di + δn) / 2，b2 = b + 1.56√(Ra·δn)；
//! - 式(4) 保留原文负号，A → 0 时使用展开极限防止 0·∞ = NaN；
//! - 剪应力区分鞍座平面有圈（K3=0.319）、近封头 A≤Ra/2（式(10)+封头式(11)~(15)）、远封头（式(9)）；
//! - 垫板须同时满足 δre ≥ 0.6δn、b4 ≥ b2、θp ≥ θ+12° 才计入复合厚度，
//!   且式(22)/(23) 垫板边缘 σ6′ 按圆筒自身有效厚度 δe 校核、K6 按垫板包角查表 5；
//! - 加强圈位于鞍座平面内校核 σ7/σ8（7.7.4.2.1）；靠近鞍座平面时校核 σ5/σ6/σ7/σ8，
//!   其中 σ6 按表 5 中 A/Ra ≤ 0.5 查取 K6（7.7.4.2.2 d）；
//! - 鞍座地震压应力限值为 K0·[σ]_sa = 1.2[σ]_sa，温变压应力限值为 [σ]_sa（式(33)）；
//! - 前置条件不满足或包角表外时分项标 `None`（未校核），存在 `None` 或未通过分项时整机绝不返回 `Some(true)`。

use pv_standards::saddle::zick_nbt47042 as zb;

const AXIAL_LABELS: [&str; 4] = [
    "σ1 跨中上点(式5)",
    "σ2 跨中下点(式6)",
    "σ3 鞍座上点(式7)",
    "σ4 鞍座下点(式8)",
];

#[path = "saddle_zick_types.rs"]
mod types;
pub use types::*;

/// 中间计算几何上下文（避免函数入参膨胀）
struct ZickCtx {
    ra: f64,
    b2: f64,
    k_weld: f64,
    head_stiffened: bool,
    ring_at_saddle: bool,
    ring_near_saddle: bool,
    dhe: f64,
    theta_p: f64,
    wear_plate_effective: bool,
    dre_eff: f64,
    circ_limit: f64,
}

/// 轴向压缩许用应力 B（MPa）：`min([σ]^t, 0.125·E^t·δe/Ra)`（安全侧保守近似）
fn axial_compressive_allow_mpa(input: &SaddleZickInput, ra_mm: f64) -> f64 {
    let b_elastic = 0.125 * input.elastic_modulus_mpa * input.effective_thickness_mm / ra_mm;
    input.allowable_stress_mpa.min(b_elastic)
}

fn push_check(
    checks: &mut Vec<SaddleZickCheckItem>,
    name: impl Into<String>,
    formula_ref: impl Into<String>,
    actual_mpa: f64,
    limit_mpa: f64,
    passed: Option<bool>,
    note: impl Into<String>,
) {
    checks.push(SaddleZickCheckItem {
        name: name.into(),
        formula_ref: formula_ref.into(),
        actual_mpa,
        limit_mpa,
        passed,
        note: note.into(),
    });
}

fn zeroed_result(note: String) -> SaddleZickResult {
    SaddleZickResult {
        standard: zb::NBT47042_2014.to_string(),
        passed: Some(false),
        note,
        ..SaddleZickResult::default()
    }
}

/// NB/T 47042 双鞍座 Zick 强度校核计算引擎
pub struct SaddleZickEngine;

impl SaddleZickEngine {
    /// 执行 NB/T 47042-2014 7.7/7.8 Zick 分项应力校核（官标系数真源）
    #[must_use]
    pub fn evaluate(input: &SaddleZickInput) -> SaddleZickResult {
        if let Some(reason) = validate_input(input) {
            return zeroed_result(format!("输入无效：{reason}，无法完成 Zick 校核"));
        }

        // 基础几何（Ra 用名义厚度口径，b2 不夹窄）
        let ra = (input.inner_diameter_mm + input.nominal_thickness_mm) * 0.5;
        let b2 = zb::effective_width_b2_mm(input.saddle_width_b_mm, ra, input.nominal_thickness_mm);
        let head_stiffened = input.saddle_offset_a_mm <= ra * 0.5;
        let ring_at_saddle = input
            .ring
            .as_ref()
            .is_some_and(|r| r.location == SaddleZickRingLocation::AtSaddlePlane);
        let ring_near_saddle = input
            .ring
            .as_ref()
            .is_some_and(|r| r.location == SaddleZickRingLocation::NearSaddlePlane);
        let dhe = if input.head_effective_thickness_mm > 0.0 {
            input.head_effective_thickness_mm
        } else {
            input.effective_thickness_mm
        };

        // 垫板官标三条件（7.7.4.1.1 注：δrn ≥ 0.6δn、b4 ≥ b2、θp ≥ θ+12°）
        let theta = input.wrap_angle_deg;
        let theta_p = if input.wear_plate_wrap_angle_deg > 0.0 {
            input.wear_plate_wrap_angle_deg
        } else {
            theta
        };
        let (wear_plate_effective, wear_plate_gates) =
            Self::eval_wear_plate_gates(input, b2, theta, theta_p);
        let ctx = ZickCtx {
            ra,
            b2,
            k_weld: zb::weld_factor_k(input.welded_to_saddle),
            head_stiffened,
            ring_at_saddle,
            ring_near_saddle,
            dhe,
            theta_p,
            wear_plate_effective,
            dre_eff: if wear_plate_effective {
                input.wear_plate_thickness_mm
            } else {
                0.0
            },
            circ_limit: zb::CIRCUMFERENTIAL_ALLOW_FACTOR * input.allowable_stress_mpa,
        };

        let mut checks = Vec::new();
        let (m1, m2, sigma_axial) = Self::eval_axial(input, &ctx, &mut checks);
        let (tau, tauh) = Self::eval_shear(input, &ctx, &mut checks);
        let (sigma5, sigma6, sigma6p) = Self::eval_circumferential(input, &ctx, &mut checks);
        Self::eval_ring(input, &ctx, &mut checks);
        Self::eval_web_and_compression(input, &ctx, &mut checks);

        // 汇总结论：任一 false → Some(false)；任一 None → None；全部 Some(true) → Some(true)
        let any_fail = checks.iter().any(|c| c.passed == Some(false));
        let any_unchecked = checks.iter().any(|c| c.passed.is_none());
        let passed = if any_fail {
            Some(false)
        } else if any_unchecked {
            None
        } else {
            Some(true)
        };
        let s1_worst = sigma_axial
            .iter()
            .take(2)
            .map(|s| s.abs())
            .fold(0.0, f64::max);
        let s2_worst = sigma_axial
            .iter()
            .skip(2)
            .map(|s| s.abs())
            .fold(0.0, f64::max);
        let note = Self::summary_note(input, &ctx, &wear_plate_gates, passed, &checks);

        SaddleZickResult {
            standard: zb::NBT47042_2014.to_string(),
            head_stiffened,
            ring_at_saddle_plane: ring_at_saddle,
            wear_plate_effective,
            wear_plate_gates,
            mean_radius_ra_mm: ra,
            effective_width_b2_mm: b2,
            midspan_moment_nmm: m1,
            saddle_moment_nmm: m2,
            sigma_1_mpa: s1_worst,
            sigma_2_mpa: s2_worst,
            tau_max_mpa: tau,
            head_shear_tauh_mpa: tauh,
            sigma_5_mpa: -sigma5,
            sigma_6_mpa: -sigma6,
            sigma_6_prime_mpa: -sigma6p,
            checks,
            passed,
            note,
        }
    }

    /// 评估垫板加强三门禁条件（δre ≥ 0.6δn、b4 ≥ b2、θp ≥ θ+12°）
    fn eval_wear_plate_gates(
        input: &SaddleZickInput,
        b2: f64,
        theta: f64,
        theta_p: f64,
    ) -> (bool, Vec<String>) {
        if !input.has_wear_plate {
            return (false, Vec::new());
        }
        let dn = input.nominal_thickness_mm;
        let dre = input.wear_plate_thickness_mm;
        let b4 = input.wear_plate_width_mm;
        let g_thk = dre >= zb::ZICK_WEAR_PLATE_MIN_THK_RATIO * dn;
        let g_width = b4 >= b2;
        let g_angle = theta_p >= theta + zb::ZICK_WEAR_PLATE_ANGLE_MARGIN_DEG;
        let gates = vec![
            format!(
                "δre={dre:.1}mm {} 0.6δn={:.1}mm",
                if g_thk { "≥" } else { "<" },
                0.6 * dn
            ),
            format!(
                "b4={b4:.0}mm {} b2={b2:.0}mm",
                if g_width { "≥" } else { "<" }
            ),
            format!(
                "垫板包角 θp={theta_p:.0}° {} θ+12°={:.0}°",
                if g_angle { "≥" } else { "<" },
                theta + 12.0
            ),
        ];
        (g_thk && g_width && g_angle, gates)
    }

    /// 7.7.2 轴向弯矩（式(3)~(4)）与轴向应力 σ1~σ4（式(5)~(8)、表 2/表 3）
    #[allow(clippy::approx_constant)]
    fn eval_axial(
        input: &SaddleZickInput,
        ctx: &ZickCtx,
        checks: &mut Vec<SaddleZickCheckItem>,
    ) -> (f64, f64, [f64; 4]) {
        let axial_input = zb::ZickAxialInput {
            support_reaction_f_n: input.saddle_load_n,
            tangent_length_l_mm: input.shell_length_mm,
            saddle_to_tangent_a_mm: input.saddle_offset_a_mm,
            mean_radius_ra_mm: ctx.ra,
            head_depth_hi_mm: input.head_depth_mm,
            effective_thk_de_mm: input.effective_thickness_mm,
            design_pressure_mpa: input.design_pressure_mpa,
        };
        // A > 0 时直接调用官标式(3)/(4)；A → 0 时使用式(4) 展开极限避免 0·∞ = NaN
        let (m1, m2) = if input.saddle_offset_a_mm > 1e-9 {
            zb::axial_moments(&axial_input)
        } else {
            let l = input.shell_length_mm;
            let hi = input.head_depth_mm;
            let denom = 1.0 + 4.0 * hi / (3.0 * l);
            let m1_lim = input.saddle_load_n * l / 4.0
                * ((1.0 + 2.0 * (ctx.ra * ctx.ra - hi * hi) / (l * l)) / denom);
            let m2_lim = input.saddle_load_n * (ctx.ra * ctx.ra - hi * hi) / (2.0 * l * denom);
            (m1_lim, m2_lim)
        };
        let axial_cond = if ctx.head_stiffened || ctx.ring_at_saddle {
            zb::ZickAxialCondition::ReinforcedOrCloseSaddle
        } else {
            zb::ZickAxialCondition::UnreinforcedFarSaddle
        };
        let t_limit = input.weld_phi * input.allowable_stress_mpa;
        let c_limit = axial_compressive_allow_mpa(input, ctx.ra);
        let sigma_axial = match zb::find_k1_k2(axial_cond, input.wrap_angle_deg) {
            Some((k1, k2)) => {
                let sig = if input.saddle_offset_a_mm > 1e-9 {
                    zb::axial_stresses(&axial_input, k1, k2)
                } else {
                    let mem =
                        input.design_pressure_mpa * ctx.ra / (2.0 * input.effective_thickness_mm);
                    let d0 = 3.14 * ctx.ra * ctx.ra * input.effective_thickness_mm;
                    [
                        mem - m1 / d0,
                        mem + m1 / d0,
                        mem - m2 / (k1 * d0),
                        mem + m2 / (k2 * d0),
                    ]
                };
                for (i, &lb) in AXIAL_LABELS.iter().enumerate() {
                    let (v, lim, side) = if sig[i] >= 0.0 {
                        (sig[i], t_limit, "拉")
                    } else {
                        (-sig[i], c_limit, "压")
                    };
                    let extra = if sig[i] < 0.0 {
                        "；受压限值按弹性保守近似 min([σ]ᵗ, 0.125Eᵗδe/Ra)"
                    } else {
                        ""
                    };
                    push_check(
                        checks,
                        format!("{lb} 轴向应力"),
                        "式(5)~(8)、表2/表3",
                        v,
                        lim,
                        Some(v <= lim),
                        format!("σ={:+.2} MPa（{side}侧{extra}）", sig[i]),
                    );
                }
                sig
            }
            None => {
                push_check(
                    checks,
                    "σ1~σ4 轴向应力",
                    "式(5)~(8)、表2/表3",
                    0.0,
                    0.0,
                    None,
                    format!(
                        "包角 {}° 在表2 无对应行（仅 120/135/150°），分项未校核",
                        input.wrap_angle_deg
                    ),
                );
                [0.0; 4]
            }
        };
        (m1, m2, sigma_axial)
    }

    /// 7.7.3 切向剪应力 τ（式(9)/(10)、表 4）与近封头剪应力 τh（式(11)~(15)）
    fn eval_shear(
        input: &SaddleZickInput,
        ctx: &ZickCtx,
        checks: &mut Vec<SaddleZickCheckItem>,
    ) -> (f64, f64) {
        let shear_cond = if ctx.ring_at_saddle {
            zb::ZickShearCondition::RingAtSaddle
        } else if ctx.head_stiffened {
            zb::ZickShearCondition::HeadStiffened
        } else {
            zb::ZickShearCondition::NoRingFarOrNearRing
        };
        let shear_limit = zb::SHEAR_ALLOW_FACTOR * input.allowable_stress_mpa;
        let Some(row) = zb::find_k3_k4_row(shear_cond, input.wrap_angle_deg) else {
            push_check(
                checks,
                "τ 筒体切向剪应力",
                "式(9)/(10)、表4",
                0.0,
                0.0,
                None,
                format!("包角 {}° 在表4 无对应行，分项未校核", input.wrap_angle_deg),
            );
            return (0.0, 0.0);
        };
        let f_n = input.saddle_load_n;
        let de = input.effective_thickness_mm;
        let (tau, tau_note) = match shear_cond {
            zb::ZickShearCondition::NoRingFarOrNearRing => (
                zb::tangential_shear_far_saddle(
                    f_n,
                    row.k3,
                    ctx.ra,
                    de,
                    input.shell_length_mm,
                    input.saddle_offset_a_mm,
                    input.head_depth_mm,
                ),
                "远封头无加强（式(9)）",
            ),
            zb::ZickShearCondition::RingAtSaddle => (
                zb::tangential_shear_head_strengthened(f_n, row.k3, ctx.ra, de),
                "鞍座平面有加强圈（式(10)形，K3=0.319）",
            ),
            zb::ZickShearCondition::HeadStiffened => (
                zb::tangential_shear_head_strengthened(f_n, row.k3, ctx.ra, de),
                "近封头被封头加强（式(10)）",
            ),
        };
        push_check(
            checks,
            "τ 筒体切向剪应力",
            "式(9)/(10)、表4",
            tau,
            shear_limit,
            Some(tau <= shear_limit),
            format!("{tau_note}，K3={:.3}", row.k3),
        );
        let mut tauh = 0.0;
        if ctx.head_stiffened
            && let Some(k4) = row.k4
        {
            tauh = zb::head_tangential_shear(f_n, k4, ctx.ra, ctx.dhe);
            let sigma_h = Self::head_stress(input, ctx.dhe);
            let head_limit = zb::HEAD_SHEAR_ALLOW_FACTOR * input.allowable_stress_mpa - sigma_h;
            push_check(
                checks,
                "τh 封头切向剪应力",
                "式(11)/(12)、表4",
                tauh,
                head_limit,
                Some(tauh <= head_limit),
                format!(
                    "σh={sigma_h:+.2} MPa（{}，式(13)/(14)/(15)），K4={k4:.3}",
                    input.head_kind.label()
                ),
            );
        }
        (tau, tauh)
    }

    /// 7.7.4.1 / 7.7.4.2.2 周向应力 σ5 / σ6 / σ6′（式(16)~(23)、表 5）
    fn eval_circumferential(
        input: &SaddleZickInput,
        ctx: &ZickCtx,
        checks: &mut Vec<SaddleZickCheckItem>,
    ) -> (f64, f64, f64) {
        // 7.7.4.2.1：加强圈位于鞍座平面内时，周向弯矩由组合截面承受，校核 σ7/σ8（见 eval_ring）
        if ctx.ring_at_saddle {
            return (0.0, 0.0, 0.0);
        }
        let theta = input.wrap_angle_deg;
        // 7.7.4.2.2 d)：加强圈靠近鞍座平面时，K6 按表 5 中 A/Ra ≤ 0.5 查取
        let k6_ratio = if ctx.ring_near_saddle {
            0.5
        } else {
            input.saddle_offset_a_mm / ctx.ra
        };
        let (Some(k5), Some(k6)) = (zb::find_k5(theta), zb::find_k6(theta, k6_ratio)) else {
            push_check(
                checks,
                "σ5/σ6 周向应力",
                "式(16)~(23)、表5",
                0.0,
                0.0,
                None,
                format!("包角 {theta}° 在表5 无对应行，分项未校核"),
            );
            return (0.0, 0.0, 0.0);
        };
        let f_n = input.saddle_load_n;
        let de = input.effective_thickness_mm;
        let len = input.shell_length_mm;
        let sigma5 = if ctx.wear_plate_effective {
            zb::sigma5_with_wear_plate(f_n, k5, ctx.k_weld, de, ctx.dre_eff, ctx.b2)
        } else {
            zb::sigma5_circumferential(f_n, k5, ctx.k_weld, de, ctx.b2)
        };
        let weld_label = if input.welded_to_saddle {
            "焊于鞍座"
        } else {
            "座放式"
        };
        let pad_label = if ctx.wear_plate_effective {
            "垫板复合厚度 δe+δre"
        } else {
            "无有效垫板"
        };
        push_check(
            checks,
            "σ5 横截面最低点周向应力",
            if ctx.wear_plate_effective {
                "式(19)"
            } else {
                "式(16)"
            },
            -sigma5,
            input.allowable_stress_mpa,
            Some(-sigma5 <= input.allowable_stress_mpa),
            format!("压缩应力；{weld_label}，K5={k5:.3}，{pad_label}"),
        );

        let l_over_ra = len / ctx.ra;
        let use_long = l_over_ra >= 8.0;
        let sigma6 = match (use_long, ctx.wear_plate_effective) {
            (true, true) => zb::sigma6_long_with_wear_plate(f_n, k6, de, ctx.dre_eff, ctx.b2),
            (false, true) => {
                zb::sigma6_short_with_wear_plate(f_n, k6, de, ctx.dre_eff, ctx.b2, len, ctx.ra)
            }
            (true, false) => zb::sigma6_long_body(f_n, k6, de, ctx.b2),
            (false, false) => zb::sigma6_short_body(f_n, k6, de, ctx.b2, len, ctx.ra),
        };
        let f6 = match (use_long, ctx.wear_plate_effective) {
            (true, true) => "式(20)",
            (false, true) => "式(21)",
            (true, false) => "式(17)",
            (false, false) => "式(18)",
        };
        let ratio_note = if ctx.ring_near_saddle {
            "靠近鞍座加强圈按 A/Ra≤0.5 查表5".to_string()
        } else {
            format!("K6 按 A/Ra={:.3} 档位", k6_ratio)
        };
        push_check(
            checks,
            "σ6 鞍座边角周向组合应力",
            format!("{f6}、表5（{ratio_note}）"),
            -sigma6,
            ctx.circ_limit,
            Some(-sigma6 <= ctx.circ_limit),
            format!(
                "压缩组合（膜+弯曲）；L/Ra={l_over_ra:.3}（{}），K6={k6:.3}，{pad_label}",
                if use_long {
                    "≥8 取式(17)/(20)"
                } else {
                    "<8 取式(18)/(21)"
                }
            ),
        );

        // 式(22)/(23)：有效垫板边缘处的圆筒周向应力 σ6′（分母用圆筒有效厚度 δe，K6′ 按垫板包角查表 5）
        let mut sigma6p = 0.0;
        if ctx.wear_plate_effective {
            let f6p = if use_long { "式(22)" } else { "式(23)" };
            let (k6p_opt, angle_used) = match zb::find_k6(ctx.theta_p, k6_ratio) {
                Some(v) => (Some(v), ctx.theta_p),
                None => (
                    zb::find_k6(theta + zb::ZICK_WEAR_PLATE_ANGLE_MARGIN_DEG, k6_ratio),
                    theta + 12.0,
                ),
            };
            if let Some(k6p) = k6p_opt {
                sigma6p = if use_long {
                    zb::sigma6_long_body(f_n, k6p, de, ctx.b2)
                } else {
                    zb::sigma6_short_body(f_n, k6p, de, ctx.b2, len, ctx.ra)
                };
                push_check(
                    checks,
                    "σ6′ 垫板边缘周向应力",
                    format!("{f6p}（K6′ 按垫板包角 {angle_used:.0}° 查表5）"),
                    -sigma6p,
                    ctx.circ_limit,
                    Some(-sigma6p <= ctx.circ_limit),
                    format!("垫板边缘处圆筒本体按有效厚度 δe={de:.1}mm 校核，K6′={k6p:.3}"),
                );
            } else {
                push_check(
                    checks,
                    "σ6′ 垫板边缘周向应力",
                    format!("{f6p}、表5"),
                    0.0,
                    0.0,
                    None,
                    format!("垫板包角 {:.0}° 在表5 无对应行，分项未校核", ctx.theta_p),
                );
            }
        }
        (sigma5, sigma6, sigma6p)
    }

    /// 7.7.4.2 加强圈组合截面 σ7 / σ8（式(24)/(25)、表 6）
    fn eval_ring(input: &SaddleZickInput, ctx: &ZickCtx, checks: &mut Vec<SaddleZickCheckItem>) {
        let Some(ring) = &input.ring else { return };
        if ring.combined_area_a0_mm2 <= 0.0
            || ring.combined_inertia_i0_mm4 <= 0.0
            || ring.ring_allowable_mpa <= 0.0
        {
            push_check(
                checks,
                "σ7/σ8 加强圈周向应力",
                "式(24)/(25)、表6",
                0.0,
                0.0,
                None,
                "加强圈组合截面参数（A0/I0/[σ]ᵗ_r）不完整，分项未校核",
            );
            return;
        }
        let loc = match ring.location {
            SaddleZickRingLocation::AtSaddlePlane => zb::ZickRingLocation::AtSaddlePlane,
            SaddleZickRingLocation::NearSaddlePlane => zb::ZickRingLocation::NearSaddlePlane,
        };
        let side = match ring.side {
            SaddleZickRingSide::Inner => zb::ZickRingSide::Inner,
            SaddleZickRingSide::Outer => zb::ZickRingSide::Outer,
        };
        let sec = zb::ZickRingSectionInput {
            combined_area_a0_mm2: ring.combined_area_a0_mm2,
            combined_inertia_i0_mm4: ring.combined_inertia_i0_mm4,
            dist_e_mm: ring.dist_e_mm,
            dist_d_mm: ring.dist_d_mm,
        };
        let theta = input.wrap_angle_deg;
        if let (Some((k7, k8)), Some((c4, c5))) =
            (zb::find_k7_k8(loc, theta), zb::find_c4_c5(loc, side, theta))
        {
            let s7 = zb::sigma7_ring_shell(input.saddle_load_n, k7, k8, c4, ctx.ra, &sec);
            let s8 = zb::sigma8_ring_edge(input.saddle_load_n, k7, k8, c5, ctx.ra, &sec);
            push_check(
                checks,
                "σ7 加强圈处筒体周向应力",
                "式(24)、表6",
                s7.abs(),
                ctx.circ_limit,
                Some(s7.abs() <= ctx.circ_limit),
                format!("σ7={s7:+.2} MPa；K7={k7:.3}、K8={k8:.3}、C4={c4:+.0}"),
            );
            let ring_limit = zb::CIRCUMFERENTIAL_ALLOW_FACTOR * ring.ring_allowable_mpa;
            push_check(
                checks,
                "σ8 加强圈边缘周向应力",
                "式(25)、表6",
                s8.abs(),
                ring_limit,
                Some(s8.abs() <= ring_limit),
                format!(
                    "σ8={s8:+.2} MPa；C5={c5:+.0}，限值 1.25[σ]ᵗ_r（{:.0} MPa）",
                    ring.ring_allowable_mpa
                ),
            );
        } else {
            push_check(
                checks,
                "σ7/σ8 加强圈周向应力",
                "式(24)/(25)、表6",
                0.0,
                0.0,
                None,
                format!("包角 {theta}° 或加强圈位置在表6 无对应行，分项未校核"),
            );
        }
    }

    /// 7.8 腹板水平拉应力 σ9（式(26)~(29)）与鞍座压应力 σsa / σsa^t（式(30)~(33)）
    fn eval_web_and_compression(
        input: &SaddleZickInput,
        ctx: &ZickCtx,
        checks: &mut Vec<SaddleZickCheckItem>,
    ) {
        let theta = input.wrap_angle_deg;
        let k9 = zb::find_k9(theta);
        let h_s = (input.saddle_height_h_mm > 0.0)
            .then(|| zb::web_effective_height_mm(input.saddle_height_h_mm, ctx.ra));
        if let (Some(hs), Some(sa_allow), Some(k9v)) =
            (h_s, input.saddle_material_allowable_mpa, k9)
            && input.web_thickness_b0_mm > 0.0
            && sa_allow > 0.0
        {
            let fs = zb::web_horizontal_force(input.saddle_load_n, k9v);
            let sigma9 = if ctx.wear_plate_effective {
                zb::web_stress_with_wear_plate(
                    fs,
                    hs,
                    input.web_thickness_b0_mm,
                    ctx.b2,
                    ctx.dre_eff,
                )
            } else {
                zb::web_stress_plain(fs, hs, input.web_thickness_b0_mm)
            };
            let web_limit = zb::WEB_STRESS_ALLOW_FACTOR * sa_allow;
            push_check(
                checks,
                "σ9 鞍座腹板水平拉应力",
                if ctx.wear_plate_effective {
                    "式(26)/(28)、表8"
                } else {
                    "式(26)/(27)、表8"
                },
                sigma9,
                web_limit,
                Some(sigma9 <= web_limit),
                format!("Hs=min(H,Ra/3)={hs:.0}mm，K9={k9v:.3}，限值 (2/3)[σ]_sa（表1）"),
            );
        } else if input.saddle_material_allowable_mpa.is_some()
            || input.web_thickness_b0_mm > 0.0
            || input.saddle_height_h_mm > 0.0
        {
            let note = if k9.is_none() {
                format!("包角 {theta}° 在表8 无对应行，分项未校核")
            } else {
                "[σ]_sa、腹板高度 H 或腹板厚 b0 未完整给出，分项未校核".to_string()
            };
            push_check(
                checks,
                "σ9 鞍座腹板水平拉应力",
                "式(26)~(28)、表8",
                0.0,
                0.0,
                None,
                note,
            );
        }

        let Some(comp) = &input.saddle_compression else {
            return;
        };
        if comp.compression_area_asa_mm2 <= 0.0
            || comp.section_modulus_zr_mm3 <= 0.0
            || comp.saddle_allowable_mpa <= 0.0
        {
            push_check(
                checks,
                "σsa 鞍座压应力",
                "式(30)~(33)",
                0.0,
                0.0,
                None,
                "腹板与筋板组合截面（Asa/Zr/[σ]_sa）参数不完整，分项未校核",
            );
            return;
        }
        if comp.seismic_force_fev_n > 0.0 {
            let zc = zb::ZickSaddleCompressionInput {
                support_reaction_f_n: input.saddle_load_n,
                seismic_force_fev_n: comp.seismic_force_fev_n,
                friction_force_ffs_n: comp.friction_force_ffs_n,
                saddle_height_h_mm: comp.saddle_height_h_mm,
                shell_center_height_hv_mm: comp.shell_center_height_hv_mm,
                compression_area_asa_mm2: comp.compression_area_asa_mm2,
                section_modulus_zr_mm3: comp.section_modulus_zr_mm3,
                tangent_length_l_mm: input.shell_length_mm,
                saddle_to_tangent_a_mm: input.saddle_offset_a_mm,
            };
            let sliding = comp.seismic_force_fev_n > comp.friction_force_ffs_n;
            let sigma_sa = if sliding {
                zb::saddle_compression_seismic_sliding(&zc)
            } else {
                zb::saddle_compression_seismic_within_friction(&zc)
            };
            // 式(33)：地震工况许用压应力为 K0·[σ]_sa（K0 = 1.2）
            let sa_limit = zb::ZICK_LOAD_COMBINATION_FACTOR_K0 * comp.saddle_allowable_mpa;
            push_check(
                checks,
                "σsa 鞍座压应力（地震工况）",
                if sliding {
                    "式(31)/(33)"
                } else {
                    "式(30)/(33)"
                },
                -sigma_sa,
                sa_limit,
                Some(-sigma_sa <= sa_limit),
                format!(
                    "FEv={:.0}N {} Ffs={:.0}N（{}），限值 K0[σ]_sa=1.2×{:.0} MPa",
                    comp.seismic_force_fev_n,
                    if sliding { ">" } else { "≤" },
                    comp.friction_force_ffs_n,
                    if sliding { "滑动工况" } else { "未滑动" },
                    comp.saddle_allowable_mpa
                ),
            );
        }
        if comp.thermal_friction_coeff > 0.0 {
            let sigma_th = zb::saddle_compression_thermal(
                input.saddle_load_n,
                comp.thermal_friction_coeff,
                comp.saddle_height_h_mm,
                comp.compression_area_asa_mm2,
                comp.section_modulus_zr_mm3,
            );
            push_check(
                checks,
                "σsaᵗ 鞍座压应力（温度变化）",
                "式(32)/(33)",
                -sigma_th,
                comp.saddle_allowable_mpa,
                Some(-sigma_th <= comp.saddle_allowable_mpa),
                format!(
                    "静摩擦系数 f={:.2}，限值 [σ]_sa",
                    comp.thermal_friction_coeff
                ),
            );
        }
    }

    fn head_stress(input: &SaddleZickInput, dhe: f64) -> f64 {
        let di = input.inner_diameter_mm;
        match input.head_kind {
            SaddleZickHeadKind::Elliptical => {
                zb::elliptical_head_stress(input.design_pressure_mpa, di, input.head_depth_mm, dhe)
            }
            SaddleZickHeadKind::Torispherical => {
                zb::torispherical_head_stress(input.design_pressure_mpa, di, di, di * 0.1, dhe)
            }
            SaddleZickHeadKind::Hemispherical => {
                zb::hemispherical_head_stress(input.design_pressure_mpa, di, dhe)
            }
        }
    }

    fn summary_note(
        input: &SaddleZickInput,
        ctx: &ZickCtx,
        wear_plate_gates: &[String],
        passed: Option<bool>,
        checks: &[SaddleZickCheckItem],
    ) -> String {
        let mut parts = vec![if ctx.head_stiffened {
            "A ≤ Ra/2 近封头（封头加强有效）".to_string()
        } else {
            "A > Ra/2 远封头".to_string()
        }];
        if ctx.ring_at_saddle {
            parts.push("鞍座平面设加强圈（轴向 K=1、剪切 K3=0.319、周向按 σ7/σ8）".to_string());
        } else if ctx.ring_near_saddle {
            parts.push("加强圈靠近鞍座（σ6 按 A/Ra≤0.5 查表5 并补核 σ7/σ8）".to_string());
        }
        parts.push(if input.has_wear_plate {
            if ctx.wear_plate_effective {
                format!("垫板有效（{}）", wear_plate_gates.join("，"))
            } else {
                format!(
                    "垫板不满足官标有效条件（{}），σ5/σ6/σ9 按无垫板校核",
                    wear_plate_gates.join("，")
                )
            }
        } else {
            "未设垫板".to_string()
        });
        let failed: Vec<&str> = checks
            .iter()
            .filter(|c| c.passed == Some(false))
            .map(|c| c.name.as_str())
            .collect();
        let unchecked: Vec<&str> = checks
            .iter()
            .filter(|c| c.passed.is_none())
            .map(|c| c.name.as_str())
            .collect();
        match passed {
            Some(true) => parts.push("全部适用分项校核通过".to_string()),
            Some(false) => parts.push(format!("超限分项：{}", failed.join("、"))),
            None => parts.push(format!(
                "未校核分项（须人工复核）：{}",
                unchecked.join("、")
            )),
        }
        parts.join("；")
    }
}

#[cfg(test)]
#[path = "saddle_zick_tests.rs"]
mod saddle_zick_tests;
