//! GB/T 150.1~150.4-2024 压力容器强度校核与设计计算书引擎
//!
//! 整合：
//! - `TSG 21-2016 《固定式压力容器安全技术监察规程》` 法定合规划类
//! - `GB/T 150.2-2024 《压力容器 第2部分：材料》` 常用钢材许用应力表与温度线性插值
//! - `GB/T 150.3-2024 《压力容器 第3部分：设计》` 筒体、椭圆封头、半球/碟形/球冠封头、锥壳、球壳壁厚与 MAWP 校核
//! - `GB/T 150.1-2024 《压力容器 第1部分：通用要求》` 耐压试验压力与液柱静压叠加
//! - `DocumentValidator` 工程与湖阳特种防腐内衬制造门禁校验
//!
//! 并支持一键导出完整 Markdown 计算书与 CSV 校核明细表。

use crate::compliance::{
    MediumHazardGroup, MediumPhase, PressureTestEngine, PressureTestResult, StrengthEstimator,
    Tsg21ClassificationResult, Tsg21Classifier, VacuumStabilityResult,
};
use crate::liquid::document_max_level_mm;
use crate::validation::{DocumentValidator, ValidationIssue};
use pv_model::{AttachmentKind, MainComponentKind, PvDocument, SphericalHeadKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// GB/T 150.2-2024 常用压力容器钢材许用应力参考数据（MPa，20~350℃）
#[derive(Debug, Clone, Copy)]
struct MaterialStressCurve {
    grade: &'static str,
    standard_full: &'static str,
    /// 常温 20℃ 许用应力 [σ]（MPa）
    sigma_20: f64,
    /// 100℃ 许用应力（MPa）
    sigma_100: f64,
    /// 200℃ 许用应力（MPa）
    sigma_200: f64,
    /// 300℃ 许用应力（MPa）
    sigma_300: f64,
    /// 350℃ 许用应力（MPa）
    sigma_350: f64,
    /// 常温弹性模量 E（MPa）
    elastic_modulus_mpa: f64,
    /// 钢板负偏差 C1（mm，按 GB/T 713-2023 / GB/T 24511-2017 取典型值）
    mill_tolerance_mm: f64,
}

const MATERIAL_STRESS_TABLE: &[MaterialStressCurve] = &[
    MaterialStressCurve {
        grade: "Q345R",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        sigma_20: 189.0,
        sigma_100: 189.0,
        sigma_200: 183.0,
        sigma_300: 161.0,
        sigma_350: 147.0,
        elastic_modulus_mpa: 201_000.0,
        mill_tolerance_mm: 0.3,
    },
    MaterialStressCurve {
        grade: "Q245R",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        sigma_20: 148.0,
        sigma_100: 148.0,
        sigma_200: 140.0,
        sigma_300: 120.0,
        sigma_350: 111.0,
        elastic_modulus_mpa: 201_000.0,
        mill_tolerance_mm: 0.3,
    },
    MaterialStressCurve {
        grade: "16MnDR",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        sigma_20: 181.0,
        sigma_100: 181.0,
        sigma_200: 170.0,
        sigma_300: 148.0,
        sigma_350: 135.0,
        elastic_modulus_mpa: 201_000.0,
        mill_tolerance_mm: 0.3,
    },
    MaterialStressCurve {
        grade: "09MnNiDR",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        sigma_20: 163.0,
        sigma_100: 163.0,
        sigma_200: 152.0,
        sigma_300: 136.0,
        sigma_350: 125.0,
        elastic_modulus_mpa: 201_000.0,
        mill_tolerance_mm: 0.3,
    },
    MaterialStressCurve {
        grade: "Q370R",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        sigma_20: 196.0,
        sigma_100: 196.0,
        sigma_200: 190.0,
        sigma_300: 173.0,
        sigma_350: 159.0,
        elastic_modulus_mpa: 201_000.0,
        mill_tolerance_mm: 0.3,
    },
    MaterialStressCurve {
        grade: "S30408",
        standard_full: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        sigma_20: 137.0,
        sigma_100: 137.0,
        sigma_200: 121.0,
        sigma_300: 110.0,
        sigma_350: 105.0,
        elastic_modulus_mpa: 195_000.0,
        mill_tolerance_mm: 0.3,
    },
    MaterialStressCurve {
        grade: "S31603",
        standard_full: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        sigma_20: 120.0,
        sigma_100: 120.0,
        sigma_200: 105.0,
        sigma_300: 96.0,
        sigma_350: 92.0,
        elastic_modulus_mpa: 195_000.0,
        mill_tolerance_mm: 0.3,
    },
    MaterialStressCurve {
        grade: "S32168",
        standard_full: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        sigma_20: 137.0,
        sigma_100: 137.0,
        sigma_200: 127.0,
        sigma_300: 118.0,
        sigma_350: 114.0,
        elastic_modulus_mpa: 195_000.0,
        mill_tolerance_mm: 0.3,
    },
    MaterialStressCurve {
        grade: "16MnII",
        standard_full: "NB/T 47008-2017 《承压设备用碳素钢和合金钢锻件》",
        sigma_20: 170.0,
        sigma_100: 170.0,
        sigma_200: 162.0,
        sigma_300: 145.0,
        sigma_350: 134.0,
        elastic_modulus_mpa: 201_000.0,
        mill_tolerance_mm: 0.0,
    },
    MaterialStressCurve {
        grade: "16MnIII",
        standard_full: "NB/T 47008-2017 《承压设备用碳素钢和合金钢锻件》",
        sigma_20: 170.0,
        sigma_100: 170.0,
        sigma_200: 162.0,
        sigma_300: 145.0,
        sigma_350: 134.0,
        elastic_modulus_mpa: 201_000.0,
        mill_tolerance_mm: 0.0,
    },
    MaterialStressCurve {
        grade: "20#",
        standard_full: "GB/T 9948-2013 《石油裂化用无缝钢管》",
        sigma_20: 130.0,
        sigma_100: 130.0,
        sigma_200: 122.0,
        sigma_300: 109.0,
        sigma_350: 100.0,
        elastic_modulus_mpa: 201_000.0,
        mill_tolerance_mm: 0.5,
    },
    MaterialStressCurve {
        grade: "Q235B",
        standard_full: "GB/T 3274-2017 《碳素结构钢和低合金结构钢热轧钢板和钢带》",
        sigma_20: 113.0,
        sigma_100: 113.0,
        sigma_200: 106.0,
        sigma_300: 95.0,
        sigma_350: 85.0,
        elastic_modulus_mpa: 201_000.0,
        mill_tolerance_mm: 0.3,
    },
];

/// 按材料牌号与设计温度插值查询 GB/T 150.2-2024 许用应力（MPa）
fn lookup_material_stress(material: &str, temp_c: f64) -> (f64, f64, f64, f64, &'static str) {
    let up = material.trim().to_uppercase();
    let curve = MATERIAL_STRESS_TABLE
        .iter()
        .find(|c| up.contains(&c.grade.to_uppercase()))
        .copied()
        .unwrap_or(MATERIAL_STRESS_TABLE[0]);

    let lerp = |t: f64, t0: f64, t1: f64, v0: f64, v1: f64| -> f64 {
        let ratio = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
        v0 + (v1 - v0) * ratio
    };

    let sigma_t = if temp_c <= 100.0 {
        curve.sigma_100
    } else if temp_c <= 200.0 {
        lerp(temp_c, 100.0, 200.0, curve.sigma_100, curve.sigma_200)
    } else if temp_c <= 300.0 {
        lerp(temp_c, 200.0, 300.0, curve.sigma_200, curve.sigma_300)
    } else {
        lerp(temp_c, 300.0, 350.0, curve.sigma_300, curve.sigma_350)
    };

    (
        curve.sigma_20,
        (sigma_t * 10.0).round() / 10.0,
        curve.elastic_modulus_mpa,
        curve.mill_tolerance_mm,
        curve.standard_full,
    )
}

/// 单个受压元件强度校核结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentStrengthCheck {
    /// 构件名称
    pub name: String,
    /// 构件类型
    pub component_type: String,
    /// 材料牌号
    pub material: String,
    /// 材料标准完整引用（含年号与《完整标准名称》）
    pub material_standard: String,
    /// 校核依据标准（含年号与《完整标准名称》）
    pub standard_basis: String,
    /// 计算直径（mm）
    pub calc_diameter_mm: f64,
    /// 设计温度下许用应力 [σ]^t（MPa）
    pub allowable_stress_mpa: f64,
    /// 焊接接头系数 φ
    pub joint_efficiency: f64,
    /// 计算厚度 δ（mm）
    pub calculated_thickness_mm: f64,
    /// 设计厚度 δd = δ + C2（mm）
    pub design_thickness_mm: f64,
    /// 当前模型名义壁厚 δn（mm）
    pub nominal_thickness_mm: f64,
    /// 有效厚度 δe = δn - C1 - C2（mm）
    pub effective_thickness_mm: f64,
    /// 推荐最小圆整名义厚度（mm）
    pub recommended_nominal_mm: f64,
    /// 最大允许工作压力 MAWP（MPa）
    pub mawp_mpa: f64,
    /// 校核是否合格（δe >= δ）
    pub passed: bool,
    /// 备注与校核公式摘要
    pub formula_note: String,
}

/// GB/T 150.3-2024 第 6 章 管口开孔补强（等面积法）校核结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleReinforcementCheck {
    /// 管口位号
    pub nozzle_tag: String,
    /// 所在母壳体名称
    pub parent_name: String,
    /// 公称直径 DN（mm）
    pub dn_mm: f64,
    /// 接管名义壁厚（mm）
    pub nozzle_wall_mm: f64,
    /// 模型当前是否配置补强圈
    pub has_repad: bool,
    /// 开孔削弱所需补强面积 A（mm²）
    pub required_area_mm2: f64,
    /// 壳体有效多余面积 A1（mm²）
    pub shell_excess_a1_mm2: f64,
    /// 接管有效多余面积 A2（mm²）
    pub nozzle_excess_a2_mm2: f64,
    /// 焊缝金属面积 A3（mm²）
    pub weld_area_a3_mm2: f64,
    /// 补强圈有效补强面积 Ae（mm²）
    pub repad_area_ae_mm2: f64,
    /// 总有效补强面积 A_avail = A1+A2+A3+Ae（mm²）
    pub available_area_mm2: f64,
    /// 仅靠壳体+接管自身是否不足（需要另行补强）
    pub needs_repad: bool,
    /// 等面积法校核是否通过（A_avail >= A）
    pub passed: bool,
    /// 校核依据标准（含年号与《完整标准名称》）
    pub standard_basis: String,
    /// 结论与建议说明
    pub note: String,
}

/// 整台压力容器 GB/T 150.1~150.4-2024 强度校核与设计计算书
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StrengthCalcReport {
    /// 设备位号
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 设计规范（含年号与《完整标准名称》）
    pub design_code: String,
    /// 设计压力（MPa）
    pub design_pressure_mpa: f64,
    /// 设计温度（℃）
    pub design_temp_c: f64,
    /// 腐蚀裕量 C2（mm）
    pub corrosion_allowance_mm: f64,
    /// 焊接接头系数 φ
    pub weld_joint_efficiency: f64,
    /// TSG 21-2016 划类结果
    pub tsg21: Tsg21ClassificationResult,
    /// GB/T 150.1-2024 耐压试验压力（含液柱静压）
    pub pressure_test: PressureTestResult,
    /// 可选主壳体全负压（-0.1 MPa）外压失稳校核
    pub vacuum_check: Option<VacuumStabilityResult>,
    /// 全部受压主构件逐件强度校核列表
    pub components: Vec<ComponentStrengthCheck>,
    /// 全部工艺接管/人孔开孔补强等面积法校核列表
    pub nozzle_checks: Vec<NozzleReinforcementCheck>,
    /// 工程与湖阳特种防腐内衬门禁告警
    pub validation_issues: Vec<ValidationIssue>,
    /// 整机强度校核是否全部通过
    pub all_passed: bool,
}

/// GB/T 150-2024 强度校核与设计计算书生成引擎
pub struct StrengthReportEngine;

impl StrengthReportEngine {
    /// 对整台 `PvDocument` 执行 GB/T 150.3-2024 逐件壁厚校核、TSG 21-2016 划类、耐压试验与门禁检查
    #[must_use]
    pub fn evaluate(
        doc: &PvDocument,
        hazard_group: MediumHazardGroup,
        check_full_vacuum: bool,
    ) -> StrengthCalcReport {
        let p = doc.meta.design_pressure_a_mpa.max(0.0);
        let temp_c = doc.meta.design_temp_a_c;
        let c2 = doc.meta.corr_allow_a_mm.max(0.0);
        let phi = doc.meta.weld_joint_efficiency.clamp(0.6, 1.0);

        let tsg21 = Tsg21Classifier::classify_document(
            doc,
            doc.meta.design_pressure_a_mpa,
            hazard_group,
            MediumPhase::GasOrLiquefiedGas,
        );

        let mut components = Vec::new();
        let mut nozzle_checks = Vec::new();
        let mut primary_sigma_20 = 189.0;
        let mut primary_sigma_t = 189.0;
        let mut primary_shell_for_vacuum: Option<(f64, f64, f64, f64)> = None;

        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let (s20, st, e_mpa, c1, mat_std) = lookup_material_stress(&mc.material, temp_c);
                match &mc.kind {
                    MainComponentKind::Cylinder {
                        inner_diameter_mm,
                        thickness_mm,
                        length_mm,
                    } => {
                        primary_sigma_20 = s20;
                        primary_sigma_t = st;
                        let est = StrengthEstimator::estimate_cylinder_thickness(
                            p,
                            *inner_diameter_mm,
                            st,
                            phi,
                            c2,
                            c1,
                        );
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = if *inner_diameter_mm + eff > 0.0 {
                            (2.0 * st * phi * eff) / (*inner_diameter_mm + eff)
                        } else {
                            0.0
                        };
                        let passed = eff + 1e-6 >= est.calculated_thickness_mm;

                        let od = inner_diameter_mm + 2.0 * thickness_mm;
                        if primary_shell_for_vacuum
                            .map(|(cur_od, _, _, _)| od > cur_od)
                            .unwrap_or(true)
                        {
                            primary_shell_for_vacuum = Some((od, eff, *length_mm, e_mpa));
                        }

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: "圆筒体".to_string(),
                            material: mc.material.clone(),
                            material_standard: mat_std.to_string(),
                            standard_basis: "GB/T 150.3-2024 《压力容器 第3部分：设计》 第3章 内压圆筒".to_string(),
                            calc_diameter_mm: *inner_diameter_mm,
                            allowable_stress_mpa: st,
                            joint_efficiency: phi,
                            calculated_thickness_mm: est.calculated_thickness_mm,
                            design_thickness_mm: est.design_thickness_mm,
                            nominal_thickness_mm: *thickness_mm,
                            effective_thickness_mm: eff,
                            recommended_nominal_mm: est.recommended_nominal_mm,
                            mawp_mpa: (mawp * 1000.0).round() / 1000.0,
                            passed,
                            formula_note: "δ = p·Di / (2·[σ]^t·φ - p)".to_string(),
                        });
                    }
                    MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        thickness_mm,
                        min_formed_thickness_mm,
                        ..
                    } => {
                        let est = StrengthEstimator::estimate_elliptical_head_thickness(
                            p,
                            *inner_diameter_mm,
                            st,
                            phi,
                            c2,
                            c1,
                        );
                        let formed = if *min_formed_thickness_mm > 0.0 {
                            (*min_formed_thickness_mm).min(*thickness_mm)
                        } else {
                            *thickness_mm * 0.85
                        };
                        let eff = (formed - c2).max(0.0);
                        let mawp = if *inner_diameter_mm + 0.5 * eff > 0.0 {
                            (2.0 * st * phi * eff) / (*inner_diameter_mm + 0.5 * eff)
                        } else {
                            0.0
                        };
                        let passed = eff + 1e-6 >= est.calculated_thickness_mm;

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: "2:1 椭圆封头 (EHA)".to_string(),
                            material: mc.material.clone(),
                            material_standard: mat_std.to_string(),
                            standard_basis: "GB/T 150.3-2024 《压力容器 第3部分：设计》 / GB/T 25198-2023 《压力容器封头》".to_string(),
                            calc_diameter_mm: *inner_diameter_mm,
                            allowable_stress_mpa: st,
                            joint_efficiency: phi,
                            calculated_thickness_mm: est.calculated_thickness_mm,
                            design_thickness_mm: est.design_thickness_mm,
                            nominal_thickness_mm: *thickness_mm,
                            effective_thickness_mm: eff,
                            recommended_nominal_mm: est.recommended_nominal_mm,
                            mawp_mpa: (mawp * 1000.0).round() / 1000.0,
                            passed,
                            formula_note: format!("K=1.0, δ=p·Di/(2[σ]^tφ-0.5p); 最小成形厚 {formed:.1}mm"),
                        });
                    }
                    MainComponentKind::SphericalDishedHead {
                        head_kind,
                        inner_diameter_mm,
                        thickness_mm,
                        crown_radius_mm,
                        knuckle_radius_mm,
                        ..
                    } => {
                        let ri = crown_radius_mm.max(inner_diameter_mm * 0.5);
                        let (factor_m, formula_desc) = match head_kind {
                            SphericalHeadKind::Hemispherical => {
                                (0.5, "半球形封头(HHA): δ = p·Ri / (2[σ]^tφ - 0.5p)".to_string())
                            }
                            SphericalHeadKind::Torispherical => {
                                let r = knuckle_radius_mm.max(inner_diameter_mm * 0.06);
                                let m = 0.25 * (3.0 + (ri / r).sqrt());
                                (m, format!("碟形封头(THA): M={m:.3}, δ = p·Di·M / (2[σ]^tφ - 0.5p)"))
                            }
                            SphericalHeadKind::SphericalCap => {
                                (1.0, "球冠形封头(SDH): δ = p·Ri / (2[σ]^tφ - 0.5p)".to_string())
                            }
                        };
                        let denom = (2.0 * st * phi - 0.5 * p).max(1.0);
                        let calc = match head_kind {
                            SphericalHeadKind::Torispherical => (p * inner_diameter_mm * factor_m) / denom,
                            _ => (p * ri) / denom,
                        };
                        let design = calc + c2;
                        let rec = StrengthEstimator::round_up_plate_thickness((design + c1).max(6.0));
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = match head_kind {
                            SphericalHeadKind::Torispherical => {
                                (2.0 * st * phi * eff) / (inner_diameter_mm * factor_m + 0.5 * eff).max(1.0)
                            }
                            _ => (2.0 * st * phi * eff) / (ri + 0.5 * eff).max(1.0),
                        };
                        let passed = eff + 1e-6 >= calc;

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: format!("{} ({})", head_kind.label(), head_kind.code()),
                            material: mc.material.clone(),
                            material_standard: mat_std.to_string(),
                            standard_basis: "GB/T 150.3-2024 《压力容器 第3部分：设计》 / GB/T 25198-2023 《压力容器封头》".to_string(),
                            calc_diameter_mm: *inner_diameter_mm,
                            allowable_stress_mpa: st,
                            joint_efficiency: phi,
                            calculated_thickness_mm: calc,
                            design_thickness_mm: design,
                            nominal_thickness_mm: *thickness_mm,
                            effective_thickness_mm: eff,
                            recommended_nominal_mm: rec,
                            mawp_mpa: (mawp * 1000.0).round() / 1000.0,
                            passed,
                            formula_note: formula_desc,
                        });
                    }
                    MainComponentKind::Cone {
                        d1_mm,
                        d2_mm,
                        thickness_mm,
                        length_mm,
                    } => {
                        let d_max = d1_mm.max(*d2_mm);
                        let dr = (d1_mm - d2_mm).abs() * 0.5;
                        let alpha_rad = dr.atan2(length_mm.max(1.0));
                        let cos_a = alpha_rad.cos().max(0.25);
                        let denom = (2.0 * cos_a * (st * phi - 0.5 * p)).max(1.0);
                        let calc = (p * d_max) / denom;
                        let design = calc + c2;
                        let rec = StrengthEstimator::round_up_plate_thickness((design + c1).max(6.0));
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = (2.0 * st * phi * eff * cos_a) / (d_max + eff * cos_a).max(1.0);
                        let passed = eff + 1e-6 >= calc;

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: "锥形壳体".to_string(),
                            material: mc.material.clone(),
                            material_standard: mat_std.to_string(),
                            standard_basis: "GB/T 150.3-2024 《压力容器 第3部分：设计》 第5章 锥形封头与锥壳".to_string(),
                            calc_diameter_mm: d_max,
                            allowable_stress_mpa: st,
                            joint_efficiency: phi,
                            calculated_thickness_mm: calc,
                            design_thickness_mm: design,
                            nominal_thickness_mm: *thickness_mm,
                            effective_thickness_mm: eff,
                            recommended_nominal_mm: rec,
                            mawp_mpa: (mawp * 1000.0).round() / 1000.0,
                            passed,
                            formula_note: format!(
                                "半顶角 α={:.1}°, δ=p·Dmax/(2cosα([σ]^tφ-0.5p))",
                                alpha_rad.to_degrees()
                            ),
                        });
                    }
                    MainComponentKind::SphereShell {
                        inner_diameter_mm,
                        thickness_mm,
                        ..
                    } => {
                        primary_sigma_20 = s20;
                        primary_sigma_t = st;
                        let denom = (4.0 * st * phi - p).max(1.0);
                        let calc = (p * inner_diameter_mm) / denom;
                        let design = calc + c2;
                        let rec = StrengthEstimator::round_up_plate_thickness((design + c1).max(10.0));
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = (4.0 * st * phi * eff) / (inner_diameter_mm + eff).max(1.0);
                        let passed = eff + 1e-6 >= calc;

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: "球形壳体".to_string(),
                            material: mc.material.clone(),
                            material_standard: mat_std.to_string(),
                            standard_basis: "GB/T 12337-2014 《钢制球形储罐》 / GB/T 150.3-2024 《压力容器 第3部分：设计》".to_string(),
                            calc_diameter_mm: *inner_diameter_mm,
                            allowable_stress_mpa: st,
                            joint_efficiency: phi,
                            calculated_thickness_mm: calc,
                            design_thickness_mm: design,
                            nominal_thickness_mm: *thickness_mm,
                            effective_thickness_mm: eff,
                            recommended_nominal_mm: rec,
                            mawp_mpa: (mawp * 1000.0).round() / 1000.0,
                            passed,
                            formula_note: "δ = p·Di / (4·[σ]^t·φ - p)".to_string(),
                        });
                    }
                    _ => {}
                }

                // 若该主构件为受压壳体，则对其挂载的所有工艺接管/人孔执行 GB/T 150.3-2024 第 6 章等面积法开孔补强校核
                if let Some(shell_chk) = components.last().filter(|c| c.name == mc.name) {
                    let shell_calc_t = shell_chk.calculated_thickness_mm;
                    let shell_eff_t = shell_chk.effective_thickness_mm;
                    let shell_sigma = shell_chk.allowable_stress_mpa;
                    for att in &mc.attachments {
                        if let AttachmentKind::Nozzle {
                            dn_mm,
                            wall_thickness_mm,
                            has_repad,
                            ..
                        } = att.kind
                        {
                            let (_, noz_st, _, noz_c1, _) = lookup_material_stress(&att.material, temp_c);
                            let fr = (noz_st / shell_sigma.max(1.0)).min(1.0);
                            let d_op = dn_mm.max(15.0);
                            let noz_calc_t = (p * d_op) / (2.0 * noz_st - p).max(1.0);
                            let noz_eff_t = (wall_thickness_mm - noz_c1 - c2).max(0.0);

                            let req_a = d_op * shell_calc_t
                                + 2.0 * noz_calc_t * shell_calc_t * (1.0 - fr);
                            let b_width = (2.0 * d_op).max(d_op + 2.0 * shell_eff_t + 2.0 * noz_eff_t);
                            let a1 = ((b_width - d_op) * (shell_eff_t - shell_calc_t)
                                - 2.0 * noz_calc_t * (shell_eff_t - shell_calc_t) * (1.0 - fr))
                                .max(0.0);
                            let h1 = (d_op * noz_eff_t).max(0.0).sqrt().min(2.5 * shell_eff_t);
                            let a2 = (2.0 * h1 * (noz_eff_t - noz_calc_t) * fr).max(0.0);
                            let leg = shell_eff_t.min(noz_eff_t).max(4.0) * 0.7;
                            let a3 = leg * leg;
                            let ae = if has_repad {
                                let pad_w = (0.35 * d_op).max(40.0);
                                let pad_t = shell_eff_t.clamp(6.0, 16.0);
                                2.0 * pad_w * pad_t * fr
                            } else {
                                0.0
                            };
                            let self_avail = a1 + a2 + a3;
                            let total_avail = self_avail + ae;
                            let needs_repad = self_avail + 1e-6 < req_a;
                            let passed = total_avail + 1e-6 >= req_a;
                            let std_basis = if has_repad {
                                "GB/T 150.3-2024 《压力容器 第3部分：设计》 第6章 开孔补强 / JB/T 4736-2002 《补强圈》"
                            } else {
                                "GB/T 150.3-2024 《压力容器 第3部分：设计》 第6章 开孔和开孔补强（等面积法）"
                            };
                            let note = if !needs_repad {
                                "壳体与接管自身有效多余面积已满足等面积法，无需另加补强圈".to_string()
                            } else if passed {
                                "已配置补强圈，A1+A2+A3+Ae ≥ A，等面积补强合格".to_string()
                            } else {
                                format!(
                                    "补强面积缺口 {:.1} mm²，建议增设/加厚补强圈或选用厚壁接管",
                                    (req_a - total_avail).max(0.0)
                                )
                            };

                            nozzle_checks.push(NozzleReinforcementCheck {
                                nozzle_tag: att.name.clone(),
                                parent_name: mc.name.clone(),
                                dn_mm,
                                nozzle_wall_mm: wall_thickness_mm,
                                has_repad,
                                required_area_mm2: (req_a * 10.0).round() / 10.0,
                                shell_excess_a1_mm2: (a1 * 10.0).round() / 10.0,
                                nozzle_excess_a2_mm2: (a2 * 10.0).round() / 10.0,
                                weld_area_a3_mm2: (a3 * 10.0).round() / 10.0,
                                repad_area_ae_mm2: (ae * 10.0).round() / 10.0,
                                available_area_mm2: (total_avail * 10.0).round() / 10.0,
                                needs_repad,
                                passed,
                                standard_basis: std_basis.to_string(),
                                note,
                            });
                        }
                    }
                }
            }
        }

        let basis = PressureTestEngine::infer_basis(&doc.meta.equipment_name);
        let max_h_mm = document_max_level_mm(doc);
        let pressure_test = PressureTestEngine::calculate_with_static_head(
            doc.meta.design_pressure_a_mpa,
            primary_sigma_t,
            primary_sigma_20,
            basis,
            max_h_mm,
            1000.0,
        );

        let vacuum_check = if check_full_vacuum || doc.meta.design_pressure_a_mpa < 0.0 {
            primary_shell_for_vacuum.map(|(od, eff, len, e_mpa)| {
                StrengthEstimator::check_vacuum_external_pressure(od, eff, len, 0.1, e_mpa)
            })
        } else {
            None
        };

        let validation_issues = DocumentValidator::validate(doc);
        let all_passed = components.iter().all(|c| c.passed)
            && nozzle_checks.iter().all(|n| n.passed)
            && vacuum_check.as_ref().is_none_or(|v| v.is_stable);

        StrengthCalcReport {
            equipment_tag: doc.meta.equipment_tag.clone(),
            equipment_name: doc.meta.equipment_name.clone(),
            design_code: doc.meta.design_code.clone(),
            design_pressure_mpa: doc.meta.design_pressure_a_mpa,
            design_temp_c: doc.meta.design_temp_a_c,
            corrosion_allowance_mm: c2,
            weld_joint_efficiency: phi,
            tsg21,
            pressure_test,
            vacuum_check,
            components,
            nozzle_checks,
            validation_issues,
            all_passed,
        }
    }

    /// 导出完整标准化 Markdown 强度校核计算书
    #[must_use]
    pub fn to_markdown(rep: &StrengthCalcReport) -> String {
        let mut out = String::with_capacity(4096);
        let _ = writeln!(
            out,
            "# 压力容器强度校核与设计计算书 — {} ({})\n",
            rep.equipment_tag, rep.equipment_name
        );
        let _ = writeln!(out, "## 一、设计规范与基本工况参数\n");
        let _ = writeln!(out, "- **设计规范**：{}", rep.design_code);
        let _ = writeln!(
            out,
            "- **法定监察依据**：TSG 21-2016 《固定式压力容器安全技术监察规程》"
        );
        let _ = writeln!(
            out,
            "- **设计压力 / 设计温度**：{:.3} MPa / {:.1} ℃",
            rep.design_pressure_mpa, rep.design_temp_c
        );
        let _ = writeln!(
            out,
            "- **腐蚀裕量 C2 / 焊接接头系数 φ**：{:.1} mm / {:.2}",
            rep.corrosion_allowance_mm, rep.weld_joint_efficiency
        );
        let _ = writeln!(
            out,
            "- **整机校核结论**：{}\n",
            if rep.all_passed { "全部受压主件强度校核合格" } else { "存在壁厚不足或外压失稳项，请核查下表" }
        );

        let _ = writeln!(out, "## 二、TSG 21-2016 法定合规划类与耐压试验\n");
        let _ = writeln!(out, "- **容器类别**：{}", rep.tsg21.category_name);
        let _ = writeln!(
            out,
            "- **法定监检 / 制造许可**：{} | {}",
            if rep.tsg21.requires_gov_inspection { "需要监检" } else { "免监检" },
            rep.tsg21.min_license_level
        );
        let _ = writeln!(
            out,
            "- **推荐 A/B 类焊缝无损检测比例**（NB/T 47013.2~5-2015 《承压设备无损检测》）：{:.0}%",
            rep.tsg21.recommended_ndt_ratio_pct
        );
        let _ = writeln!(
            out,
            "- **耐压试验压力**（GB/T 150.1-2024 《压力容器 第1部分：通用要求》）：{}\n",
            rep.pressure_test.describe()
        );

        if let Some(vac) = &rep.vacuum_check {
            let _ = writeln!(out, "## 三、主壳体全负压 (-0.1 MPa) 外压稳定性校核\n");
            let _ = writeln!(
                out,
                "- 临界外压：{:.3} MPa | 许用外压：{:.3} MPa | 最大无支撑长度：{:.0} mm",
                vac.critical_pressure_mpa,
                vac.allowable_external_pressure_mpa,
                vac.max_unsupported_length_mm
            );
            let _ = writeln!(out, "- 校核结论：{}\n", vac.recommendation);
        }

        let _ = writeln!(out, "## 四、受压主构件壁厚与 MAWP 逐件校核明细\n");
        out.push_str("| 构件名称 | 类型 | 材料 | 材料标准 | 直径(mm) | [σ]^t(MPa) | 计算厚δ(mm) | 名义厚δn(mm) | 有效厚δe(mm) | 推荐δn(mm) | MAWP(MPa) | 结论 | 校核依据标准 |\n");
        out.push_str("|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|\n");
        for c in &rep.components {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {:.0} | {:.1} | {:.2} | {:.1} | {:.2} | {:.0} | {:.3} | {} | {} |",
                c.name,
                c.component_type,
                c.material,
                c.material_standard,
                c.calc_diameter_mm,
                c.allowable_stress_mpa,
                c.calculated_thickness_mm,
                c.nominal_thickness_mm,
                c.effective_thickness_mm,
                c.recommended_nominal_mm,
                c.mawp_mpa,
                if c.passed { "合格" } else { "不合格" },
                c.standard_basis,
            );
        }

        if !rep.nozzle_checks.is_empty() {
            let _ = writeln!(out, "\n## 五、管口开孔补强等面积法校核（GB/T 150.3-2024 第 6 章）\n");
            out.push_str("| 管口位号 | 母壳体 | DN(mm) | 接管壁厚(mm) | 补强圈 | 需补强A(mm²) | A1(mm²) | A2(mm²) | A3(mm²) | Ae(mm²) | 总有效(mm²) | 结论 | 校核依据标准 |\n");
            out.push_str("|---|---|---:|---:|---|---:|---:|---:|---:|---:|---:|---|---|\n");
            for n in &rep.nozzle_checks {
                let _ = writeln!(
                    out,
                    "| {} | {} | {:.0} | {:.1} | {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {} | {} |",
                    n.nozzle_tag,
                    n.parent_name,
                    n.dn_mm,
                    n.nozzle_wall_mm,
                    if n.has_repad { "有" } else { "无" },
                    n.required_area_mm2,
                    n.shell_excess_a1_mm2,
                    n.nozzle_excess_a2_mm2,
                    n.weld_area_a3_mm2,
                    n.repad_area_ae_mm2,
                    n.available_area_mm2,
                    if n.passed { "合格" } else { "需补强" },
                    n.standard_basis,
                );
            }
        }

        if !rep.validation_issues.is_empty() {
            let _ = writeln!(out, "\n## 六、工程与特种防腐内衬门禁自检\n");
            for issue in &rep.validation_issues {
                let _ = writeln!(
                    out,
                    "- [{:?}] **{} ({})**：{}",
                    issue.severity, issue.title, issue.component_tag, issue.message
                );
            }
        }
        out
    }

    /// 导出受压元件及开孔补强校核明细 CSV
    #[must_use]
    pub fn to_csv(rep: &StrengthCalcReport) -> String {
        let mut csv = String::from(
            "构件名称,类型,材料,材料标准,计算直径(mm),许用应力(MPa),焊缝系数,计算厚度(mm),设计厚度(mm),名义厚度(mm),有效厚度(mm),推荐名义厚度(mm),MAWP(MPa),结论,校核依据标准\n",
        );
        for c in &rep.components {
            let _ = writeln!(
                csv,
                "{},{},{},{},{:.0},{:.1},{:.2},{:.2},{:.2},{:.1},{:.2},{:.0},{:.3},{},{}",
                c.name,
                c.component_type,
                c.material,
                c.material_standard,
                c.calc_diameter_mm,
                c.allowable_stress_mpa,
                c.joint_efficiency,
                c.calculated_thickness_mm,
                c.design_thickness_mm,
                c.nominal_thickness_mm,
                c.effective_thickness_mm,
                c.recommended_nominal_mm,
                c.mawp_mpa,
                if c.passed { "合格" } else { "不合格" },
                c.standard_basis,
            );
        }
        if !rep.nozzle_checks.is_empty() {
            csv.push_str("\n管口位号,母壳体,DN(mm),接管壁厚(mm),补强圈,需补强A(mm2),A1(mm2),A2(mm2),A3(mm2),Ae(mm2),总有效面积(mm2),结论,校核依据标准\n");
            for n in &rep.nozzle_checks {
                let _ = writeln!(
                    csv,
                    "{},{},{:.0},{:.1},{},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{},{}",
                    n.nozzle_tag,
                    n.parent_name,
                    n.dn_mm,
                    n.nozzle_wall_mm,
                    if n.has_repad { "有" } else { "无" },
                    n.required_area_mm2,
                    n.shell_excess_a1_mm2,
                    n.nozzle_excess_a2_mm2,
                    n.weld_area_a3_mm2,
                    n.repad_area_ae_mm2,
                    n.available_area_mm2,
                    if n.passed { "合格" } else { "需补强" },
                    n.standard_basis,
                );
            }
        }
        csv
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    #[test]
    fn strength_report_evaluates_presets_with_full_standard_citations() {
        for doc in [
            presets::preset_3e_128_kettle_exchanger(),
            presets::preset_v1101_vertical_ptfe_tank(),
            presets::preset_spherical_tank(),
        ] {
            let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, true);
            assert!(!rep.components.is_empty());
            for c in &rep.components {
                assert!(
                    c.standard_basis.contains('《') && c.standard_basis.contains("-20"),
                    "校核依据标准缺少完整名称或年号: {}",
                    c.standard_basis
                );
                assert!(
                    c.material_standard.contains('《') && c.material_standard.contains("-20"),
                    "材料标准缺少完整名称或年号: {}",
                    c.material_standard
                );
            }
            let md = StrengthReportEngine::to_markdown(&rep);
            assert!(md.contains("压力容器强度校核与设计计算书"));
            assert!(md.contains("TSG 21-2016 《固定式压力容器安全技术监察规程》"));
        }
    }
}
