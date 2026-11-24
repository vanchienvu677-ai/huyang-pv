//! HG/T 21574-2018 化工设备吊耳强度校核引擎（耳板拉伸/剪切/孔壁挤压、轴耳弯曲/剪切与焊缝校核）
//!
//! 采用显式经典材料力学与 HG/T 21574-2018 动载/不均衡载荷系数计算，
//! 可直接输出结构化 `FormulaReport` 供桌面端 `CalculateView` 展示与导出 Word/PDF。

use crate::silo::{FormulaReport, FormulaSection, FormulaStep};
use pv_model::LiftingLugKind;
use pv_standards::{SpLugDetailRecord, StandardsCatalog};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 吊索与铅垂线夹角的物理合理上限（度）
///
/// 起吊角超过 60° 时单只吊耳承载系数 cos(θ) < 0.5，起吊能力急剧下降，
/// 超出该角度的工况超出 HG/T 21574-2018 常规适用范围，须人工复核。
pub const MAX_SLING_ANGLE_DEG: f64 = 60.0;

/// HG/T 21574-2018 吊耳强度校核输入参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiftingLugCalcInput {
    /// 吊耳位号/名称
    pub name: String,
    /// 吊耳型式（侧板吊耳 / 轴耳 / 顶板吊耳 / 尾耳）
    pub lug_kind: LiftingLugKind,
    /// 吊耳材料牌号
    pub material: String,
    /// 吊耳材料常温许用应力 [σ]（MPa）
    pub allowable_stress_mpa: f64,
    /// 吊耳数量（个）
    pub count: u32,
    /// 单只额定起重量 Q（t）
    pub rated_load_ton: f64,
    /// 吊耳外伸长度 L（mm）
    pub projection_mm: f64,
    /// 耳板厚度或轴耳直径（mm）
    pub thickness_or_dia_mm: f64,
    /// 销孔直径 d_pin（mm，轴耳为 0）
    pub pin_hole_dia_mm: f64,
    /// 吊索与铅垂线夹角 θ（度，默认 0° 垂直起吊）
    pub sling_angle_deg: f64,
    /// 动载系数 K1（HG/T 21574 常规 1.2）
    pub dynamic_factor_k1: f64,
    /// 不均衡载荷系数 K2（双吊耳常规 1.1，单吊耳 1.0）
    pub unbalance_factor_k2: f64,
    /// 校核几何来源：HG/T 21574-2018 附录 A 侧壁板式吊耳细部几何真源
    ///
    /// 为 `Some` 时，所有校核几何（销孔径、力臂 L1/L3、净宽、焊脚高）一律取该记录，
    /// 不再按系数估算。为 `None` 时无法出具带标准依据的校核结论。
    pub sp_detail: Option<LiftingLugGeometry>,
}

/// HG/T 21574-2018 附录 A 侧壁板式吊耳细部几何（校核用）
///
/// 真源为 `pv-standards` 的 `SP_LUG_DETAIL_STANDARDS`（源自 VCAD `lug/splug.dat`），
/// 此处为本 crate 的可序列化投影，仅携带校核所需的几何量。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiftingLugGeometry {
    /// 标准细部系列代号（如 "SP-10"）
    pub code: String,
    /// 吊耳板厚 S（mm）
    pub plate_s_mm: f64,
    /// 销孔直径 D（mm）
    pub pin_hole_dia_mm: f64,
    /// 加强环外径 D1（mm）
    pub boss_dia_mm: f64,
    /// 加强环厚度 S2（mm）——环板连接角焊缝焊脚基准（0.8·S2）
    pub boss_thk_mm: f64,
    /// 耳板边缘至销孔中心水平距离 F（mm）——净宽 B = 2F
    pub edge_f_mm: f64,
    /// 吊耳板总高 H（mm）
    pub plate_h_mm: f64,
    /// 销孔中心至耳板根部距离 L1（mm）
    pub arm_l1_mm: f64,
    /// 销孔中心至垫板上边缘距离 L3（mm，标准 B-B 截面弯曲力臂）
    pub arm_l3_mm: f64,
    /// 垫板长 Hsp（mm）
    pub pad_len_mm: f64,
    /// 连接角焊缝焊脚高 r（mm）
    pub weld_leg_mm: f64,
}

impl LiftingLugGeometry {
    /// 由 `pv-standards` 标准细部记录转换为校核用几何
    #[must_use]
    pub fn from_standard(rec: &SpLugDetailRecord) -> Self {
        Self {
            code: rec.code.to_string(),
            plate_s_mm: rec.plate_s_mm,
            pin_hole_dia_mm: rec.pin_hole_dia_mm,
            boss_dia_mm: rec.boss_dia_mm,
            boss_thk_mm: rec.boss_thk_mm,
            edge_f_mm: rec.edge_f_mm,
            plate_h_mm: rec.plate_h_mm,
            arm_l1_mm: rec.arm_l1_mm,
            arm_l3_mm: rec.arm_l3_mm,
            pad_len_mm: rec.pad_len_mm,
            weld_leg_mm: rec.weld_leg_mm,
        }
    }
}

impl LiftingLugCalcInput {
    /// 按标准参数构造默认校核输入（自动补齐典型动载与不均衡系数）
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: impl Into<String>,
        lug_kind: LiftingLugKind,
        material: impl Into<String>,
        allowable_stress_mpa: f64,
        count: u32,
        rated_load_ton: f64,
        projection_mm: f64,
        thickness_or_dia_mm: f64,
        pin_hole_dia_mm: f64,
    ) -> Self {
        Self {
            name: name.into(),
            lug_kind,
            material: material.into(),
            allowable_stress_mpa: allowable_stress_mpa.max(80.0),
            count: count.max(1),
            rated_load_ton: rated_load_ton.max(0.5),
            projection_mm: projection_mm.max(60.0),
            thickness_or_dia_mm: thickness_or_dia_mm.max(10.0),
            pin_hole_dia_mm: pin_hole_dia_mm.max(0.0),
            sling_angle_deg: 0.0,
            dynamic_factor_k1: 1.2,
            unbalance_factor_k2: if count >= 2 { 1.1 } else { 1.0 },
            sp_detail: None,
        }
    }

    /// 按额定起重量挂接 HG/T 21574-2018 侧壁板式吊耳细部几何真源
    ///
    /// 挂接后校核几何一律取标准表值；超表上限时保持 `None`（不出具校核结论）。
    #[must_use]
    pub fn with_sp_detail(mut self, rated_load_ton: f64) -> Self {
        self.sp_detail = StandardsCatalog::find_sp_lug_detail(rated_load_ton)
            .map(LiftingLugGeometry::from_standard);
        self
    }
}

/// HG/T 21574-2018 吊耳强度校核结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiftingLugCalcResult {
    /// 单只吊耳计算起吊载荷 F_d（kN）
    pub design_load_kn: f64,
    /// 主控应力（耳板拉应力或轴耳弯曲应力，MPa）
    pub primary_stress_mpa: f64,
    /// 主控许用应力（MPa）
    pub primary_allowable_mpa: f64,
    /// 销孔挤压应力（轴耳为 0，MPa）
    pub bearing_stress_mpa: f64,
    /// 销孔挤压许用应力（1.5[σ]，MPa）
    pub bearing_allowable_mpa: f64,
    /// 剪切应力（耳板冲剪或轴耳剪切，MPa）
    pub shear_stress_mpa: f64,
    /// 剪切许用应力（0.6[σ]，MPa）
    pub shear_allowable_mpa: f64,
    /// 连接角焊缝计算剪应力（MPa）
    pub weld_shear_mpa: f64,
    /// 连接角焊缝许用剪应力（0.6[σ]，MPa）
    pub weld_allowable_mpa: f64,
    /// 最大应力比（< 1.0 为合格）
    pub max_utilization_ratio: f64,
    /// 综合评定是否合格
    pub passed: bool,
    /// 简要评定结论
    pub summary: String,
    /// 实际采用的吊索角（度）——计算书须打印本值，不得打印用户输入值
    pub sling_angle_used_deg: f64,
    /// 校核几何来源说明（标准细部真源 / 估算声明）
    pub geometry_source: String,
}

/// HG/T 21574 吊耳校核引擎
pub struct LiftingLugEngine;

impl LiftingLugEngine {
    /// 执行 HG/T 21574-2018 吊耳本体与连接焊缝强度校核
    #[must_use]
    pub fn calculate(inp: &LiftingLugCalcInput) -> LiftingLugCalcResult {
        let sigma = inp.allowable_stress_mpa.max(80.0);

        // —— 吊索角：按真实值计算，不再截断至 45°（原截断导致 60° 工况载荷被低估约 29%）——
        // 物理上 cos(θ) 在 90° 趋零，故下限取 0°…90° 区间的有效部分；超出上限的角度须人工复核。
        let theta_used_deg = inp.sling_angle_deg.clamp(0.0, 90.0);
        let theta_rad = theta_used_deg.to_radians();
        let cos_t = theta_rad.cos().max(0.05);
        // 单只吊耳计算载荷 F_d (kN)
        let f_d_kn =
            inp.dynamic_factor_k1 * inp.unbalance_factor_k2 * inp.rated_load_ton * 9.80665 / cos_t;
        let f_d_n = f_d_kn * 1000.0;

        let primary_allow = sigma;
        let bearing_allow = 1.5 * sigma;
        let shear_allow = 0.6 * sigma;
        let weld_allow = 0.6 * sigma;

        let (primary_stress, bearing_stress, shear_stress, weld_shear, geometry_source) =
            if matches!(inp.lug_kind, LiftingLugKind::TrunnionShaft) {
                // 轴耳（AX）：按实心/厚壁圆轴悬臂弯曲 + 剪切校核
                let d = inp.thickness_or_dia_mm.max(40.0);
                let l_arm = (inp.projection_mm * 0.55).max(30.0);
                let w_z = PI * d.powi(3) / 32.0;
                let a_shaft = PI * d * d * 0.25;
                let sigma_bend = (f_d_n * l_arm) / w_z.max(1.0);
                let tau_shaft = f_d_n / a_shaft.max(1.0);
                let weld_len = PI * d;
                let weld_leg = (d * 0.14).clamp(8.0, 22.0);
                let tau_w = f_d_n / (0.7 * weld_leg * weld_len).max(1.0);
                (
                    sigma_bend,
                    0.0,
                    tau_shaft,
                    tau_w,
                    "轴耳悬臂弯曲/剪切（轴径按输入值）".to_string(),
                )
            } else if let Some(sp) = inp.sp_detail.as_ref() {
                // —— 侧壁板式吊耳（SP）：几何取 HG/T 21574-2018 附录 A 细部真源 ——
                // 真源（VCAD lug/splug.dat + 压容辅助系统 wzkt_208spsj 双源核对）确证语义：
                // S=板厚、D=销孔径、H=板宽（B-B 截面高）、S2/D1=环板厚/外径、r=焊脚。
                // 标准 A.2 的 B-B 弯曲力臂 (100+L2+S+L3) 与端部双剪面长度依赖 L2，
                // 该尺寸两份真源表均未提供——按 AGENTS.md 第 11 条不编造，
                // 此两项标「待工艺确认」不参与合格判定（与受压元件未校核披露同一约定）。
                let t = sp.plate_s_mm;
                let d_pin = sp.pin_hole_dia_mm;
                // 耳板净截面：销孔贯穿板宽，净宽 B = H − D
                let net_width = (sp.plate_h_mm - d_pin).max(1.0);
                let sigma_t = f_d_n / (net_width * t).max(1.0);
                let sigma_b = f_d_n / (d_pin * t).max(1.0);
                // 连接环板角焊缝：焊脚高 0.8·S2（HG/T 21574-2018 规范值），焊缝长度 π·D1（环板外圆周）
                let tau_w = f_d_n / (0.8 * sp.boss_thk_mm * PI * sp.boss_dia_mm).max(1.0);
                (
                    sigma_t,
                    sigma_b,
                    0.0,
                    tau_w,
                    format!(
                        "HG/T 21574-2018 附录 A 侧壁板式吊耳细部 {}（板厚{:.0}/销孔Φ{:.0}/板宽{:.0}/环板Φ{:.0}×{:.0}；B-B弯曲与端部剪切待工艺确认）",
                        sp.code, t, d_pin, sp.plate_h_mm, sp.boss_dia_mm, sp.boss_thk_mm
                    ),
                )
            } else {
                // —— 无标准细部真源：不出具带标准依据的校核结论（如实披露，不编造几何）——
                // 按最不利假设给出上限应力，仅用于提示"必须人工核定"，不作为合格/超限判定依据。
                let t = inp.thickness_or_dia_mm.max(10.0);
                let d_pin = if inp.pin_hole_dia_mm > 1.0 {
                    inp.pin_hole_dia_mm
                } else {
                    (t * 2.2).clamp(24.0, 120.0)
                };
                let net_width = (2.0 * d_pin * 0.95).max(60.0);
                let sigma_t = f_d_n / (net_width * t).max(1.0);
                let sigma_b = f_d_n / (d_pin * t).max(1.0);
                let tau_s = f_d_n / (2.0 * d_pin * 0.95 * t).max(1.0);
                let weld_len = (inp.projection_mm * 2.2).max(200.0);
                let weld_leg = (t * 0.7).clamp(6.0, 18.0);
                let tau_w = f_d_n / (0.7 * weld_leg * weld_len).max(1.0);
                (
                    sigma_t,
                    sigma_b,
                    tau_s,
                    tau_w,
                    "缺 HG/T 21574-2018 附录 A 细部真源，几何按最不利假设估算——不可作为校核依据".to_string(),
                )
            };

        let r_pri = primary_stress / primary_allow;
        let r_brg = bearing_stress / bearing_allow;
        let r_shr = shear_stress / shear_allow;
        let r_wld = weld_shear / weld_allow;
        let max_ratio = r_pri.max(r_brg).max(r_shr).max(r_wld);

        // 校核几何缺真源时不得给出"合格/超限"结论（与受压元件未校核披露同一约定）
        let geometry_verified = inp.sp_detail.is_some()
            || matches!(inp.lug_kind, LiftingLugKind::TrunnionShaft);
        let angle_out_of_range = inp.sling_angle_deg > MAX_SLING_ANGLE_DEG;
        let passed = geometry_verified && !angle_out_of_range && max_ratio <= 1.0;

        let summary = if !geometry_verified {
            format!(
                "未校核（缺标准细部真源，按最不利假设估算得最大应力比 {:.2}，须人工核定，不得据此判合格）",
                max_ratio
            )
        } else if angle_out_of_range {
            format!(
                "超限（吊索角 {:.1}° 超出 HG/T 21574 常规适用范围 {:.0}°，最大应力比 {:.2}，须人工复核起吊方案）",
                inp.sling_angle_deg, MAX_SLING_ANGLE_DEG, max_ratio
            )
        } else if passed {
            let pending_disclosure = if inp.sp_detail.is_some() {
                "；B-B弯曲/端部剪切待工艺确认（标准细部L2缺真源）"
            } else {
                ""
            };
            format!(
                "合格 (已校核项最大应力比 {:.2} ≤ 1.0，F_d={:.1} kN{})",
                max_ratio, f_d_kn, pending_disclosure
            )
        } else {
            format!(
                "超限 (最大应力比 {:.2} > 1.0，F_d={:.1} kN，建议升档型号或加厚耳板/垫板)",
                max_ratio, f_d_kn
            )
        };

        LiftingLugCalcResult {
            design_load_kn: f_d_kn,
            primary_stress_mpa: primary_stress,
            primary_allowable_mpa: primary_allow,
            bearing_stress_mpa: bearing_stress,
            bearing_allowable_mpa: bearing_allow,
            shear_stress_mpa: shear_stress,
            shear_allowable_mpa: shear_allow,
            weld_shear_mpa: weld_shear,
            weld_allowable_mpa: weld_allow,
            max_utilization_ratio: max_ratio,
            passed,
            summary,
            sling_angle_used_deg: theta_used_deg,
            geometry_source,
        }
    }

    /// 转换为可视化公式计算书（供 CalculateView 展示及导出 Word/HTML/PDF）
    #[must_use]
    pub fn to_formula_report(
        inp: &LiftingLugCalcInput,
        res: &LiftingLugCalcResult,
    ) -> FormulaReport {
        let is_ax = matches!(inp.lug_kind, LiftingLugKind::TrunnionShaft);
        let load_sec = FormulaSection {
            heading: "一、起吊计算载荷 (HG/T 21574-2018)".to_string(),
            steps: vec![FormulaStep {
                title: format!(
                    "单只吊耳计算载荷 ({} ×{}，材料 {}，[σ]={:.1} MPa)",
                    inp.lug_kind.label(),
                    inp.count,
                    inp.material,
                    inp.allowable_stress_mpa
                ),
                symbol_lhs: "F_d".to_string(),
                symbol_rhs: "K_1 · K_2 · Q · g / cos(θ)".to_string(),
                // 打印实际采用的角度（与 F_d 的计算一致），不打印用户输入值
                substituted_rhs: format!(
                    "{:.2} × {:.2} × {:.1} × 9.80665 / cos({:.1}°)",
                    inp.dynamic_factor_k1,
                    inp.unbalance_factor_k2,
                    inp.rated_load_ton,
                    res.sling_angle_used_deg
                ),
                result_value: res.design_load_kn,
                unit: "kN".to_string(),
                status_ok: None,
            }],
        };

        let mut stress_steps = Vec::new();
        if is_ax {
            stress_steps.push(FormulaStep {
                title: "轴耳悬臂弯曲应力校核".to_string(),
                symbol_lhs: "σ_b".to_string(),
                symbol_rhs: "F_d · L_arm / (π·d³/32)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ × {:.1} / (π×{:.0}³/32) ≤ {:.1}",
                    res.design_load_kn,
                    inp.projection_mm * 0.55,
                    inp.thickness_or_dia_mm,
                    res.primary_allowable_mpa
                ),
                result_value: res.primary_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.primary_stress_mpa <= res.primary_allowable_mpa),
            });
            stress_steps.push(FormulaStep {
                title: "轴耳截面剪切应力校核".to_string(),
                symbol_lhs: "τ".to_string(),
                symbol_rhs: "F_d / (π·d²/4)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (π×{:.0}²/4) ≤ {:.1}",
                    res.design_load_kn, inp.thickness_or_dia_mm, res.shear_allowable_mpa
                ),
                result_value: res.shear_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.shear_stress_mpa <= res.shear_allowable_mpa),
            });
        } else if let Some(sp) = inp.sp_detail.as_ref() {
            // —— 侧壁板式吊耳（SP）：代入 HG/T 21574-2018 附录 A 细部真源数值 ——
            // 真源确证：S=板厚、D=销孔、H=板宽、S2/D1=环板厚/外径。
            // B-B 弯曲力臂含 L2、端部双剪面长度——真源表未提供，如实标「待工艺确认」。
            let t = sp.plate_s_mm;
            let d_pin = sp.pin_hole_dia_mm;
            let net_width = (sp.plate_h_mm - d_pin).max(1.0);

            stress_steps.push(FormulaStep {
                title: "B-B 截面弯曲应力校核（待工艺确认：力臂含 L2，标准细部真源缺该尺寸）".to_string(),
                symbol_lhs: "σ_bv".to_string(),
                symbol_rhs: "6·F_v·(100 + L2 + S + L3) / (H²·S)".to_string(),
                substituted_rhs: format!(
                    "力臂 100+L2+{:.0}+L3 中的 L2 需按标准图取值；H={:.0}、S={:.0}、[σ]={:.1}",
                    t, sp.plate_h_mm, t, res.primary_allowable_mpa
                ),
                result_value: 0.0,
                unit: "MPa".to_string(),
                status_ok: None,
            });
            stress_steps.push(FormulaStep {
                title: "耳板净截面拉伸应力校核（净宽 B = H − D，销孔贯穿板宽）".to_string(),
                symbol_lhs: "σ_t".to_string(),
                symbol_rhs: "F_d / (B · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / ({:.0} × {:.0}) ≤ {:.1}",
                    res.design_load_kn,
                    net_width,
                    t,
                    res.primary_allowable_mpa
                ),
                result_value: res.primary_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.primary_stress_mpa <= res.primary_allowable_mpa),
            });
            stress_steps.push(FormulaStep {
                title: "销孔局部挤压应力校核".to_string(),
                symbol_lhs: "σ_c".to_string(),
                symbol_rhs: "F_d / (d_pin · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / ({:.0} × {:.0}) ≤ {:.1}",
                    res.design_load_kn,
                    d_pin,
                    t,
                    res.bearing_allowable_mpa
                ),
                result_value: res.bearing_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.bearing_stress_mpa <= res.bearing_allowable_mpa),
            });
            stress_steps.push(FormulaStep {
                title: "耳板端部双面剪切应力校核（待工艺确认：剪切面长度依赖 L2，真源缺该尺寸）".to_string(),
                symbol_lhs: "τ_s".to_string(),
                symbol_rhs: "F_d / (2 · a · δ)".to_string(),
                substituted_rhs: format!(
                    "剪切面长度 a 需按标准图取值；δ={:.0}、[τ]=0.6[σ]={:.1}",
                    t, res.shear_allowable_mpa
                ),
                result_value: 0.0,
                unit: "MPa".to_string(),
                status_ok: None,
            });
        } else {
            stress_steps.push(FormulaStep {
                title: "耳板净截面拉伸应力校核（几何为估算，不可作为校核依据）".to_string(),
                symbol_lhs: "σ_t".to_string(),
                symbol_rhs: "F_d / (B_net · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (B_net × {:.0}) ≤ {:.1}",
                    res.design_load_kn, inp.thickness_or_dia_mm, res.primary_allowable_mpa
                ),
                result_value: res.primary_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: None,
            });
            stress_steps.push(FormulaStep {
                title: "销孔局部挤压应力校核（几何为估算，不可作为校核依据）".to_string(),
                symbol_lhs: "σ_c".to_string(),
                symbol_rhs: "F_d / (d_pin · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / ({:.0} × {:.0}) ≤ {:.1}",
                    res.design_load_kn,
                    inp.pin_hole_dia_mm,
                    inp.thickness_or_dia_mm,
                    res.bearing_allowable_mpa
                ),
                result_value: res.bearing_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: None,
            });
            stress_steps.push(FormulaStep {
                title: "耳板端部双面剪切应力校核（几何为估算，不可作为校核依据）".to_string(),
                symbol_lhs: "τ_s".to_string(),
                symbol_rhs: "F_d / (2 · a · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (2 × a × {:.0}) ≤ {:.1}",
                    res.design_load_kn, inp.thickness_or_dia_mm, res.shear_allowable_mpa
                ),
                result_value: res.shear_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: None,
            });
        }

        if inp.sp_detail.is_some() {
            // SP 侧壁吊耳：环板连接角焊缝（焊脚 0.8·S2，焊缝长 π·D1，真源值）
            stress_steps.push(FormulaStep {
                title: "连接环板角焊缝剪应力校核（焊脚 0.8·S2，焊缝长 π·D1）".to_string(),
                symbol_lhs: "τ_w".to_string(),
                symbol_rhs: "F_d / (0.8 · S2 · π · D1)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (0.8 × {:.0} × π × {:.0}) ≤ {:.1}",
                    res.design_load_kn,
                    inp.sp_detail.as_ref().map_or(0.0, |g| g.boss_thk_mm),
                    inp.sp_detail.as_ref().map_or(0.0, |g| g.boss_dia_mm),
                    res.weld_allowable_mpa
                ),
                result_value: res.weld_shear_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.weld_shear_mpa <= res.weld_allowable_mpa),
            });
        } else {
            stress_steps.push(FormulaStep {
                title: "吊耳与壳体/垫板连接角焊缝剪应力校核".to_string(),
                symbol_lhs: "τ_w".to_string(),
                symbol_rhs: "F_d / (0.7 · K · L_w)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (0.7·K·L_w) ≤ {:.1}",
                    res.design_load_kn, res.weld_allowable_mpa
                ),
                result_value: res.weld_shear_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.weld_shear_mpa <= res.weld_allowable_mpa),
            });
        }

        FormulaReport {
            title: format!("吊耳强度计算书 — {}", inp.name),
            standard_ref: "HG/T 21574-2018《化工设备吊耳设计选用规范》 / GB/T 150.2-2024".to_string(),
            summary_line: format!(
                "{} | 材料 {} ([σ]={:.1} MPa) | 几何来源：{} | {}",
                inp.name, inp.material, inp.allowable_stress_mpa, res.geometry_source, res.summary
            ),
            sections: vec![
                load_sec,
                FormulaSection {
                    heading: "二、吊耳本体与连接焊缝强度评定".to_string(),
                    steps: stress_steps,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 构造一个挂接了标准细部真源的侧吊耳输入
    fn sp_input(rated_ton: f64) -> LiftingLugCalcInput {
        assert!(
            StandardsCatalog::find_sp_lug_detail(rated_ton).is_some(),
            "SP-{rated_ton}t 细部真源应存在"
        );
        let sp = StandardsCatalog::find_sp_lug_detail(rated_ton)
            .unwrap_or(&pv_standards::SP_LUG_DETAIL_STANDARDS[0]);
        LiftingLugCalcInput::new(
            format!("侧吊耳 SP-{rated_ton:.0}t"),
            LiftingLugKind::PlateSide,
            "Q345R",
            189.0,
            2,
            rated_ton,
            sp.arm_l1_mm + sp.arm_l3_mm,
            sp.plate_s_mm,
            sp.pin_hole_dia_mm,
        )
        .with_sp_detail(rated_ton)
    }

    #[test]
    fn plate_side_lug_10t_passes_standard_check() {
        let inp = sp_input(10.0);
        let res = LiftingLugEngine::calculate(&inp);
        assert!(res.passed, "10t SP lug should pass: {:?}", res);
        assert!(res.design_load_kn > 120.0 && res.design_load_kn < 140.0);
        // 几何来源必须指明标准细部，不得为估算
        assert!(
            res.geometry_source.contains("HG/T 21574-2018"),
            "几何来源应指明标准真源: {}",
            res.geometry_source
        );
        let rep = LiftingLugEngine::to_formula_report(&inp, &res);
        assert_eq!(rep.sections.len(), 2);
        assert!(rep.to_word_doc(2).contains("WordSection1"));
    }

    #[test]
    fn trunnion_shaft_undersized_fails_check() {
        let inp = LiftingLugCalcInput::new(
            "轴耳 AX-40t",
            LiftingLugKind::TrunnionShaft,
            "Q345R",
            189.0,
            2,
            40.0,
            300.0,
            60.0,
            0.0,
        );
        let res = LiftingLugEngine::calculate(&inp);
        assert!(!res.passed, "undersized 60mm shaft for 40t should fail");
        assert!(res.max_utilization_ratio > 1.0);
    }

    /// 回归（P0-1）：吊索角 60° 必须按真实值计算，不得截断到 45°。
    /// 原实现把角度 clamp 到 45°，60° 工况载荷被低估约 29%，且计算书印 cos(60°)。
    #[test]
    fn sling_angle_60deg_is_not_truncated_to_45deg() {
        let base = sp_input(10.0);
        let mut inp60 = base.clone();
        inp60.sling_angle_deg = 60.0;
        let res60 = LiftingLugEngine::calculate(&inp60);

        // cos(60°)=0.5 → F_d 应为垂直工况的 2 倍；截断到 45° 时只会是 1.414 倍
        let mut inp0 = base.clone();
        inp0.sling_angle_deg = 0.0;
        let res0 = LiftingLugEngine::calculate(&inp0);

        assert!(
            (res60.design_load_kn / res0.design_load_kn - 2.0).abs() < 0.01,
            "60° 载荷应为垂直工况 2 倍，实际比值 {:.3}",
            res60.design_load_kn / res0.design_load_kn
        );
        assert!(
            (res60.sling_angle_used_deg - 60.0).abs() < 1e-9,
            "实际采用角度应为 60°，实际 {:.1}",
            res60.sling_angle_used_deg
        );

        // 计算书必须打印实际采用的角度，不得打印别的数
        let rep = LiftingLugEngine::to_formula_report(&inp60, &res60);
        let substituted = &rep.sections[0].steps[0].substituted_rhs;
        assert!(
            substituted.contains("cos(60.0°)"),
            "计算书应印 cos(60.0°)，实际: {substituted}"
        );
    }

    /// 回归（P0-2）：校核几何必须取标准细部真源；缺真源时不得出具合格结论。
    #[test]
    fn missing_standard_geometry_must_not_report_pass() {
        // 不挂接标准细部（超表上限 200t 以上即无真源）
        let mut inp = sp_input(10.0);
        inp.sp_detail = None;
        let res = LiftingLugEngine::calculate(&inp);
        assert!(
            !res.passed,
            "缺标准真源时不得给出合格结论: {:?}",
            res
        );
        assert!(
            res.summary.contains("未校核"),
            "结论应披露未校核，实际: {}",
            res.summary
        );
        assert!(
            res.geometry_source.contains("估算"),
            "几何来源应声明为估算，实际: {}",
            res.geometry_source
        );
    }

    /// 超表上限的标准细部不得静默降级到更小规格
    #[test]
    fn sp_detail_lookup_rejects_over_capacity() {
        assert!(StandardsCatalog::find_sp_lug_detail(200.0).is_some());
        assert!(
            StandardsCatalog::find_sp_lug_detail(500.0).is_none(),
            "超表上限必须返回 None，不得静默降级"
        );
    }

    /// 吊索角超出 HG/T 21574 常规适用范围时不得判合格
    #[test]
    fn excessive_sling_angle_blocks_pass() {
        let mut inp = sp_input(10.0);
        inp.sling_angle_deg = 75.0;
        let res = LiftingLugEngine::calculate(&inp);
        assert!(!res.passed, "超范围吊索角不得判合格");
        assert!(res.summary.contains("超出"), "结论: {}", res.summary);
    }
}
