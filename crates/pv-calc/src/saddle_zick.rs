//! NB/T 47042-2014 《卧式容器》双鞍座 L.P. Zick 局部应力与稳定校核引擎
//!
//! 实现双鞍座支撑卧式圆柱筒体五项典型局部应力计算：
//! 1. 跨中截面轴向弯曲及组合应力（σ1）
//! 2. 鞍座截面轴向弯曲及组合应力（σ2 / σ3）
//! 3. 鞍座截面切应力（τ，区分 `A <= 0.5 R` 封头加强与无加强截面）
//! 4. 鞍座最低点处筒体周向压缩应力（σ4，支持合格加强垫板分担压缩载荷）
//! 5. 鞍座角点处筒体周向弯曲组合应力（σ4 + σ5，按包角 θ 插值并带 TODO(溯源) 合规拦截）

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// NB/T 47042 双鞍座 Zick 应力校核输入参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleZickInput {
    /// 筒体内径 Di（mm）
    pub inner_diameter_mm: f64,
    /// 筒体有效厚度 δe（mm，已扣除 C1 与 C2）
    pub effective_thickness_mm: f64,
    /// 筒体两封头切线间长度 L（mm）
    pub shell_length_mm: f64,
    /// 封头曲面深度 H（mm，2:1 椭圆封头约为 Di / 4）
    pub head_depth_mm: f64,
    /// 鞍座中心线至封头切线距离 A（mm）
    pub saddle_offset_a_mm: f64,
    /// 鞍座包角 θ（度，常用 120.0 ~ 150.0）
    pub wrap_angle_deg: f64,
    /// 鞍座底板有效宽度 b（mm）
    pub saddle_width_b_mm: f64,
    /// 充水/操作工况单台鞍座承受支反力 Q（N，双鞍座对称承载时为总重力的一半）
    pub saddle_load_n: f64,
    /// 设计计算压力 pc（MPa，校核内压叠加组合应力，含 0 真空工况校验项）
    pub design_pressure_mpa: f64,
    /// 筒体材料设计温度下许用应力 `[σ]^t`（MPa）
    pub allowable_stress_mpa: f64,
    /// 筒体材料设计温度下屈服强度 σs / Rp0.2（MPa）
    pub yield_strength_mpa: f64,
    /// 筒体材料设计温度下弹性模量 `E^t`（MPa）
    pub elastic_modulus_mpa: f64,
    /// 纵/环焊缝焊接接头系数 φ
    pub weld_phi: f64,
    /// 是否设有与筒体同材的鞍座加强垫板
    pub has_wear_plate: bool,
    /// 垫板有效厚度 δr（mm，仅 `has_wear_plate && wear_plate_width_mm >= b` 生效）
    pub wear_plate_thickness_mm: f64,
    /// 垫板轴向宽度 br（mm，须不小于鞍座宽度 b 方可有效分担应力）
    pub wear_plate_width_mm: f64,
}

impl Default for SaddleZickInput {
    fn default() -> Self {
        Self {
            inner_diameter_mm: 2400.0,
            effective_thickness_mm: 14.0,
            shell_length_mm: 8000.0,
            head_depth_mm: 600.0,
            saddle_offset_a_mm: 1000.0,
            wrap_angle_deg: 120.0,
            saddle_width_b_mm: 250.0,
            saddle_load_n: 220_000.0,
            design_pressure_mpa: 1.0,
            allowable_stress_mpa: 170.0,
            yield_strength_mpa: 295.0,
            elastic_modulus_mpa: 190_000.0,
            weld_phi: 0.85,
            has_wear_plate: false,
            wear_plate_thickness_mm: 0.0,
            wear_plate_width_mm: 0.0,
        }
    }
}

/// 各项应力结果（实际值与许用限值对比）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleStressCheckItem {
    pub name: String,
    pub actual_mpa: f64,
    pub limit_mpa: f64,
    /// 公式初算参考是否满足限值（待标准原表签核完成前不构成法定放行）
    pub tentative_within_limit: bool,
    /// 规范签核结论：当前因完整 K(A/R, θ) 曲线带 `TODO(溯源)` 一律返回 `None`
    pub passed: Option<bool>,
}

/// NB/T 47042 双鞍座 Zick 校核完整结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleZickResult {
    /// 采用标准
    pub standard: String,
    /// 鞍座位置判定：`A <= 0.5 R`（封头近端加强有效）
    pub head_stiffened: bool,
    /// 加强垫板是否满足几何前提（`has_wear_plate && δr > 0 && br >= b`）
    pub wear_plate_effective: bool,
    /// 跨中截面弯矩 M1（N·mm）
    pub midspan_moment_nmm: f64,
    /// 鞍座截面弯矩 M2（N·mm）
    pub saddle_moment_nmm: f64,
    /// 跨中轴向应力 σ1（拉/压较大绝对值，MPa）
    pub sigma_1_mpa: f64,
    /// 鞍座处轴向弯曲拉/压组合应力 σ2/σ3（MPa）
    pub sigma_2_mpa: f64,
    /// 筒体最大切应力 τ（MPa）
    pub tau_max_mpa: f64,
    /// 鞍座最低点周向压缩应力 σ4（MPa）
    pub sigma_4_mpa: f64,
    /// 鞍座边角处周向压缩+弯曲组合应力 σ4+σ5（MPa）
    pub sigma_5_combined_mpa: f64,
    /// 分项核验清单（5 项）
    pub checks: Vec<SaddleStressCheckItem>,
    /// 五项数值公式初算参考是否全部低于对应限值（仅供方案估算参考）
    pub tentative_all_within_limit: bool,
    /// 法定合规总结论：`None` 表示存在 `TODO(溯源)` 标准原表系数待人工签核（禁止静默放行）；输入无效时返回 `Some(false)`
    pub passed: Option<bool>,
    /// 工程处置与加强建议
    pub note: String,
}

/// 严格在 `120° ~ 150°` 已核定包角锚点间进行连续线性插值，严禁向 `90°` 或 `180°` 危险外推
/// TODO(溯源): NB/T 47042-2014 表 8 完整包角 `90°~180°` 与 `A/R` 参数曲线待对照官方原刊印本签核
fn interp_angle_k(wrap_deg: f64, k_120: f64, k_150: f64) -> f64 {
    let theta = wrap_deg.clamp(120.0, 150.0);
    let t = (theta - 120.0) / 30.0;
    (k_120 + (k_150 - k_120) * t).max(1e-4)
}

/// NB/T 47042 双鞍座 Zick 应力校核计算引擎
pub struct SaddleZickEngine;

impl SaddleZickEngine {
    /// 执行 NB/T 47042 L.P. Zick 五项典型截面局部应力与垫板加强校核
    #[must_use]
    pub fn evaluate(input: &SaddleZickInput) -> SaddleZickResult {
        let di = input.inner_diameter_mm;
        let t = input.effective_thickness_mm;
        let len = input.shell_length_mm;
        let h_head = input.head_depth_mm.max(0.0);
        let a = input.saddle_offset_a_mm.max(0.0);
        let q = input.saddle_load_n.max(0.0);
        let b = input.saddle_width_b_mm.max(10.0);
        let p = input.design_pressure_mpa.max(0.0);
        let sigma_allow = input.allowable_stress_mpa;
        let sigma_y = input.yield_strength_mpa;
        let e_mod = input.elastic_modulus_mpa;
        let phi = input.weld_phi.clamp(0.6, 1.0);

        let inputs_valid = di.is_finite()
            && t.is_finite()
            && len.is_finite()
            && h_head.is_finite()
            && a.is_finite()
            && b.is_finite()
            && q.is_finite()
            && p.is_finite()
            && sigma_allow.is_finite()
            && sigma_y.is_finite()
            && e_mod.is_finite()
            && di > 0.0
            && t > 0.0
            && len > 2.0 * a
            && sigma_allow > 0.0
            && sigma_y > 0.0
            && e_mod > 0.0;

        if !inputs_valid {
            return SaddleZickResult {
                standard: "NB/T 47042-2014 《卧式容器》".to_string(),
                head_stiffened: false,
                wear_plate_effective: false,
                midspan_moment_nmm: 0.0,
                saddle_moment_nmm: 0.0,
                sigma_1_mpa: 0.0,
                sigma_2_mpa: 0.0,
                tau_max_mpa: 0.0,
                sigma_4_mpa: 0.0,
                sigma_5_combined_mpa: 0.0,
                checks: Vec::new(),
                tentative_all_within_limit: false,
                passed: Some(false),
                note: "输入几何或材料力学参数无效（非有限值或 L ≤ 2A），无法完成 Zick 校核"
                    .to_string(),
            };
        }

        let r = (di + t) * 0.5;
        let l_eff = len + (4.0 / 3.0) * h_head;
        let head_stiffened = a <= 0.5 * r;
        let wear_plate_effective = input.has_wear_plate
            && input.wear_plate_thickness_mm.is_finite()
            && input.wear_plate_thickness_mm > 0.0
            && input.wear_plate_width_mm.is_finite()
            && input.wear_plate_width_mm >= b;

        // 1. Zick 等效弯矩 M1（跨中）与 M2（鞍座处）
        let m1 = (q * len * 0.25)
            * ((1.0 + 2.0 * ((r * r - h_head * h_head) / (len * len)))
                / (1.0 + (4.0 * h_head) / (3.0 * len))
                - (4.0 * a / len));
        let m2 = q
            * a
            * (1.0
                - (1.0 - (a / len) + (r * r - h_head * h_head) / (2.0 * a.max(1.0) * len))
                    / (1.0 + (4.0 * h_head) / (3.0 * len)));

        // Zick 随包角 K 系数（120° / 150° 锚点连续插值，包角越宽则抗弯有效模量 K1 越大、局部系数 K2/K3/K5/K6 越小）
        // TODO(溯源): NB/T 47042-2014 表 8 全包角 K1~K8 与 K7(A/R, θ) 待对照标准官方原刊印件签核
        let k1 = interp_angle_k(input.wrap_angle_deg, 0.335, 0.480);
        let k2 = interp_angle_k(input.wrap_angle_deg, 1.171, 0.799);
        let k3 = interp_angle_k(input.wrap_angle_deg, 0.880, 0.485);
        let k5 = interp_angle_k(input.wrap_angle_deg, 0.760, 0.673);
        let k6 = interp_angle_k(input.wrap_angle_deg, 0.0528, 0.0316);

        let w_section = PI * r * r * t;
        let sigma_p = (p * r) / (2.0 * t);

        // 项 1：跨中轴向弯曲与内压组合（取拉/压最不利绝对值）
        let sigma_1_tens = sigma_p + m1.abs() / w_section;
        let sigma_1_comp = (m1.abs() / w_section - sigma_p).max(0.0);
        let sigma_1_mpa = sigma_1_tens.max(sigma_1_comp);
        let sigma_1_tens_limit = sigma_allow * phi;
        // 轴向受压临界许用：min([σ]^t, 0.125 * E * t / R)
        let sigma_c_allow = sigma_allow.min(0.125 * e_mod * (t / r));
        let tent_1 = sigma_1_tens <= sigma_1_tens_limit && sigma_1_comp <= sigma_c_allow;

        // 项 2：鞍座截面轴向局部弯矩（有效弧抗弯模量 k1 * R^2 * t）
        let t_ax = if wear_plate_effective {
            t + input.wear_plate_thickness_mm
        } else {
            t
        };
        let sigma_2_tens = (m2.abs() / (k1 * r * r * t)) + sigma_p;
        let sigma_2_comp = ((m2.abs() / (k1 * r * r * t_ax)) - sigma_p).max(0.0);
        let sigma_2_mpa = sigma_2_tens.max(sigma_2_comp);
        let tent_2 = sigma_2_tens <= sigma_1_tens_limit && sigma_2_comp <= sigma_c_allow;

        // 项 3：筒体切应力 τ（区分 A <= 0.5R 封头加强 k3 与无加强 k2，无截断连续因子）
        let shear_span_factor = ((len - 2.0 * a) / l_eff).max(0.0);
        let tau_max_mpa = if head_stiffened {
            (k3 * q / (r * t)) * shear_span_factor
        } else {
            (k2 * q / (r * t)) * shear_span_factor
        };
        let tau_limit = 0.8 * sigma_allow;
        let tent_3 = tau_max_mpa <= tau_limit;

        // 项 4：鞍座最低点处周向压缩应力 σ4（有效轴向宽度 + 合格垫板折减）
        let eff_b = if wear_plate_effective {
            input.wear_plate_width_mm.min(b + 1.56 * (r * t).sqrt())
        } else {
            (b + 10.0 * t).min(b + 1.56 * (r * t).sqrt())
        };
        let t_comp = if wear_plate_effective {
            t + input.wear_plate_thickness_mm
        } else {
            t
        };
        let sigma_4_mpa = (k5 * q) / (t_comp * eff_b);
        let sigma_4_limit = 0.5 * sigma_y;
        let tent_4 = sigma_4_mpa <= sigma_4_limit;

        // 项 5：鞍座边角处周向弯曲+压缩组合应力 σ4 + σ5（连续形式，TODO(溯源): K7(A/R, θ) 与短筒体耦合待对照标准原件核定）
        let t_bend_sq = if wear_plate_effective {
            t * t + input.wear_plate_thickness_mm.powi(2)
        } else {
            t * t
        };
        let sigma_5_bend = (3.0 * k6 * q) / t_bend_sq;
        let sigma_5_combined_mpa = sigma_4_mpa + sigma_5_bend;
        let sigma_5_limit = 1.25 * sigma_allow;
        let tent_5 = sigma_5_combined_mpa <= sigma_5_limit;

        let checks = vec![
            SaddleStressCheckItem {
                name: "1. 跨中截面轴向组合应力 σ1".to_string(),
                actual_mpa: sigma_1_mpa,
                limit_mpa: sigma_1_tens_limit.min(sigma_c_allow),
                tentative_within_limit: tent_1,
                passed: None,
            },
            SaddleStressCheckItem {
                name: "2. 鞍座截面轴向局部应力 σ2/σ3".to_string(),
                actual_mpa: sigma_2_mpa,
                limit_mpa: sigma_1_tens_limit.min(sigma_c_allow),
                tentative_within_limit: tent_2,
                passed: None,
            },
            SaddleStressCheckItem {
                name: "3. 鞍座截面筒体切应力 τ".to_string(),
                actual_mpa: tau_max_mpa,
                limit_mpa: tau_limit,
                tentative_within_limit: tent_3,
                passed: None,
            },
            SaddleStressCheckItem {
                name: "4. 鞍座最低点周向压缩应力 σ4".to_string(),
                actual_mpa: sigma_4_mpa,
                limit_mpa: sigma_4_limit,
                tentative_within_limit: tent_4,
                passed: None,
            },
            SaddleStressCheckItem {
                name: "5. 鞍座边角周向弯压组合 σ4+σ5".to_string(),
                actual_mpa: sigma_5_combined_mpa,
                limit_mpa: sigma_5_limit,
                tentative_within_limit: tent_5,
                passed: None,
            },
        ];

        let tentative_all_within_limit = checks.iter().all(|c| c.tentative_within_limit);
        let note = if tentative_all_within_limit {
            format!(
                "NB/T 47042 双鞍座 Zick 五项初算参考值未超限（A={a:.0}mm, 0.5R={:.0}mm，{}，{}）；因完整 K(A/R,θ) 表待对照标准原件签核 TODO(溯源)，法定结论置 None 需人工复核",
                0.5 * r,
                if head_stiffened {
                    "封头加强有效"
                } else {
                    "无封头加强"
                },
                if wear_plate_effective {
                    "加强垫板有效"
                } else {
                    "未设有效垫板"
                }
            )
        } else {
            let failed_names: Vec<&str> = checks
                .iter()
                .filter(|c| !c.tentative_within_limit)
                .map(|c| c.name.as_str())
                .collect();
            format!(
                "初算参考超限项：{}；建议增加鞍座包角至 150°、增设有效宽厚加强垫板（br≥b）、调整 A≤0.5R 或加厚筒体（TODO(溯源)）",
                failed_names.join("、")
            )
        };

        SaddleZickResult {
            standard: "NB/T 47042-2014 《卧式容器》".to_string(),
            head_stiffened,
            wear_plate_effective,
            midspan_moment_nmm: m1,
            saddle_moment_nmm: m2,
            sigma_1_mpa,
            sigma_2_mpa,
            tau_max_mpa,
            sigma_4_mpa,
            sigma_5_combined_mpa,
            checks,
            tentative_all_within_limit,
            passed: None,
            note,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_saddle_zick_golden_cases() {
        // 算例 1：常规碳钢储罐（手算基准对比，并核验 TODO(溯源) 下法定 passed 恒为 None 禁盲签）
        let base_in = SaddleZickInput::default();
        let res1 = SaddleZickEngine::evaluate(&base_in);
        assert!(
            res1.passed.is_none(),
            "存在 TODO(溯源) 系数前法定 passed 必须为 None"
        );
        assert!(
            res1.tentative_all_within_limit,
            "常规储罐初算应不超限: {}",
            res1.note
        );
        assert!(!res1.head_stiffened);
        assert!(!res1.wear_plate_effective);
        assert_eq!(res1.checks.len(), 5);
        // 与独立手算比对 M1 / M2 / σ1 / σ2 / τ / σ4 / σ4+σ5 数值精度
        assert!((res1.midspan_moment_nmm - 1.9371e8).abs() < 2.0e5);
        assert!((res1.saddle_moment_nmm - 3.1289e7).abs() < 2.0e5);
        assert!((res1.sigma_1_mpa - 46.13).abs() < 0.2);
        assert!((res1.sigma_2_mpa - 47.69).abs() < 0.2);
        assert!((res1.tau_max_mpa - 10.40).abs() < 0.2);
        assert!((res1.sigma_4_mpa - 30.62).abs() < 0.2);
        assert!((res1.sigma_5_combined_mpa - 208.42).abs() < 0.5);

        // 算例 2：靠近封头（A=500 <= 0.5*R=603.5），启用封头加强系数 k3 后切应力较同位置无加强明显降低
        let mut stiff_in = base_in.clone();
        stiff_in.saddle_offset_a_mm = 500.0;
        let res2 = SaddleZickEngine::evaluate(&stiff_in);
        assert!(res2.head_stiffened);
        assert!((res2.tau_max_mpa - 9.15).abs() < 0.25);

        // 算例 3：增大包角由 120° 增至 150°，局部应力 σ2 / τ / σ4 / σ5 全部严格下降；180° 钳位不外推
        let mut ang150 = base_in.clone();
        ang150.wrap_angle_deg = 150.0;
        let res3 = SaddleZickEngine::evaluate(&ang150);
        assert!(res3.sigma_2_mpa < res1.sigma_2_mpa);
        assert!(res3.tau_max_mpa < res1.tau_max_mpa);
        assert!(res3.sigma_4_mpa < res1.sigma_4_mpa);
        assert!(res3.sigma_5_combined_mpa < res1.sigma_5_combined_mpa);

        let mut ang180 = base_in.clone();
        ang180.wrap_angle_deg = 180.0;
        let res180 = SaddleZickEngine::evaluate(&ang180);
        assert!((res180.sigma_5_combined_mpa - res3.sigma_5_combined_mpa).abs() < 1e-6);

        // 算例 4：重载薄壁大跨度超限 → 零宽无效垫板仍超限 → 满足宽度 br>=b 垫板后恢复不超限
        let heavy_no_pad = SaddleZickInput {
            inner_diameter_mm: 3200.0,
            effective_thickness_mm: 10.0,
            shell_length_mm: 12_000.0,
            saddle_offset_a_mm: 950.0,
            saddle_load_n: 520_000.0,
            wrap_angle_deg: 120.0,
            saddle_width_b_mm: 240.0,
            has_wear_plate: false,
            ..SaddleZickInput::default()
        };
        let r4_fail = SaddleZickEngine::evaluate(&heavy_no_pad);
        assert!(
            !r4_fail.tentative_all_within_limit,
            "重载薄壁未设垫板应超限"
        );

        let mut invalid_zero_width_pad = heavy_no_pad.clone();
        invalid_zero_width_pad.has_wear_plate = true;
        invalid_zero_width_pad.wear_plate_thickness_mm = 16.0;
        invalid_zero_width_pad.wear_plate_width_mm = 0.0;
        let r4_bad_pad = SaddleZickEngine::evaluate(&invalid_zero_width_pad);
        assert!(!r4_bad_pad.wear_plate_effective);
        assert!((r4_bad_pad.sigma_5_combined_mpa - r4_fail.sigma_5_combined_mpa).abs() < 1e-6);

        let mut heavy_with_pad = heavy_no_pad;
        heavy_with_pad.has_wear_plate = true;
        heavy_with_pad.wear_plate_thickness_mm = 16.0;
        heavy_with_pad.wear_plate_width_mm = 420.0;
        let r4_pass = SaddleZickEngine::evaluate(&heavy_with_pad);
        assert!(r4_pass.wear_plate_effective);
        assert!(r4_pass.sigma_4_mpa < r4_fail.sigma_4_mpa);
        assert!(r4_pass.sigma_5_combined_mpa < r4_fail.sigma_5_combined_mpa);

        // 算例 5：无效几何输入返回明确失败 Some(false)
        let mut bad_in = base_in;
        bad_in.shell_length_mm = 1500.0;
        let bad_res = SaddleZickEngine::evaluate(&bad_in);
        assert_eq!(bad_res.passed, Some(false));
    }
}
