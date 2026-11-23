//! HG/T 21574-2018 化工设备吊耳强度校核引擎（耳板拉伸/剪切/孔壁挤压、轴耳弯曲/剪切与焊缝校核）
//!
//! 采用显式经典材料力学与 HG/T 21574-2018 动载/不均衡载荷系数计算，
//! 可直接输出结构化 `FormulaReport` 供桌面端 `CalculateView` 展示与导出 Word/PDF。

use crate::silo::{FormulaReport, FormulaSection, FormulaStep};
use pv_model::LiftingLugKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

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
        }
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
}

/// HG/T 21574 吊耳校核引擎
pub struct LiftingLugEngine;

impl LiftingLugEngine {
    /// 执行 HG/T 21574-2018 吊耳本体与连接焊缝强度校核
    #[must_use]
    pub fn calculate(inp: &LiftingLugCalcInput) -> LiftingLugCalcResult {
        let sigma = inp.allowable_stress_mpa.max(80.0);
        let theta_rad = inp.sling_angle_deg.clamp(0.0, 45.0).to_radians();
        let cos_t = theta_rad.cos().max(0.5);
        // 单只吊耳计算载荷 F_d (kN)
        let f_d_kn =
            inp.dynamic_factor_k1 * inp.unbalance_factor_k2 * inp.rated_load_ton * 9.80665 / cos_t;
        let f_d_n = f_d_kn * 1000.0;

        let primary_allow = sigma;
        let bearing_allow = 1.5 * sigma;
        let shear_allow = 0.6 * sigma;
        let weld_allow = 0.6 * sigma;

        let (primary_stress, bearing_stress, shear_stress, weld_shear) =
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
                (sigma_bend, 0.0, tau_shaft, tau_w)
            } else {
                // 板式侧吊耳 / 顶板吊耳 / 尾耳（SP / TP / TL）
                let t = inp.thickness_or_dia_mm.max(10.0);
                let d_pin = if inp.pin_hole_dia_mm > 1.0 {
                    inp.pin_hole_dia_mm
                } else {
                    (t * 2.2).clamp(24.0, 120.0)
                };
                // 典型 HG/T 21574 耳板最小净边距与净宽近似
                let edge_a = (d_pin * 0.95).max(30.0);
                let net_width = (2.0 * edge_a).max(60.0);
                let sigma_t = f_d_n / (net_width * t).max(1.0);
                let sigma_b = f_d_n / (d_pin * t).max(1.0);
                let tau_s = f_d_n / (2.0 * edge_a * t).max(1.0);
                let weld_len = (inp.projection_mm * 2.2).max(200.0);
                let weld_leg = (t * 0.7).clamp(6.0, 18.0);
                let tau_w = f_d_n / (0.7 * weld_leg * weld_len).max(1.0);
                (sigma_t, sigma_b, tau_s, tau_w)
            };

        let r_pri = primary_stress / primary_allow;
        let r_brg = bearing_stress / bearing_allow;
        let r_shr = shear_stress / shear_allow;
        let r_wld = weld_shear / weld_allow;
        let max_ratio = r_pri.max(r_brg).max(r_shr).max(r_wld);
        let passed = max_ratio <= 1.0;

        let summary = if passed {
            format!(
                "合格 (最大应力比 {:.2} ≤ 1.0，F_d={:.1} kN)",
                max_ratio, f_d_kn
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
                substituted_rhs: format!(
                    "{:.2} × {:.2} × {:.1} × 9.80665 / cos({:.1}°)",
                    inp.dynamic_factor_k1,
                    inp.unbalance_factor_k2,
                    inp.rated_load_ton,
                    inp.sling_angle_deg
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
        } else {
            stress_steps.push(FormulaStep {
                title: "耳板净截面拉伸应力校核".to_string(),
                symbol_lhs: "σ_t".to_string(),
                symbol_rhs: "F_d / (B_net · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (B_net × {:.0}) ≤ {:.1}",
                    res.design_load_kn, inp.thickness_or_dia_mm, res.primary_allowable_mpa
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
                    inp.pin_hole_dia_mm,
                    inp.thickness_or_dia_mm,
                    res.bearing_allowable_mpa
                ),
                result_value: res.bearing_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.bearing_stress_mpa <= res.bearing_allowable_mpa),
            });
            stress_steps.push(FormulaStep {
                title: "耳板端部双面剪切应力校核".to_string(),
                symbol_lhs: "τ_s".to_string(),
                symbol_rhs: "F_d / (2 · a · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (2 × a × {:.0}) ≤ {:.1}",
                    res.design_load_kn, inp.thickness_or_dia_mm, res.shear_allowable_mpa
                ),
                result_value: res.shear_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.shear_stress_mpa <= res.shear_allowable_mpa),
            });
        }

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

        FormulaReport {
            title: format!("吊耳强度计算书 — {}", inp.name),
            standard_ref: "HG/T 21574-2018《化工设备吊耳设计选用规范》 / GB/T 150.2-2024".to_string(),
            summary_line: format!(
                "{} | 材料 {} ([σ]={:.1} MPa) | {}",
                inp.name, inp.material, inp.allowable_stress_mpa, res.summary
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

    #[test]
    fn plate_side_lug_10t_passes_standard_check() {
        let inp = LiftingLugCalcInput::new(
            "侧吊耳 SP-10t",
            LiftingLugKind::PlateSide,
            "Q345R",
            189.0,
            2,
            10.0,
            220.0,
            28.0,
            52.0,
        );
        let res = LiftingLugEngine::calculate(&inp);
        assert!(res.passed, "10t SP lug should pass: {:?}", res);
        assert!(res.design_load_kn > 120.0 && res.design_load_kn < 140.0);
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
}
