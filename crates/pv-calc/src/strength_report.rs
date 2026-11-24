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
use crate::tower_wind::{TowerWindSeismicEngine, TowerWindSeismicInput, TowerWindSeismicResult};
use crate::validation::{DocumentValidator, ValidationIssue};
use pv_model::policy::csv_escape;
use pv_model::{AttachmentKind, MainComponentKind, Orientation, PvDocument, SphericalHeadKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;



/// 从附件名提取圈数（如“加强圈×3”“加强圈x2圈”“第2圈”）；未标注时按 1 圈计
fn ring_count_of(name: &str) -> u32 {
    let digits = |s: &str| -> Option<u32> {
        let n: String = s.chars().filter(char::is_ascii_digit).collect();
        n.parse::<u32>().ok().filter(|v| *v > 0)
    };
    if let Some(idx) = name.find(['×', 'x', 'X'])
        && let Some(v) = digits(&name[idx + 1..])
    {
        return v.clamp(1, 200);
    }
    if let Some(idx) = name.find("圈")
        && let Some(v) = digits(&name[..idx])
    {
        return v.clamp(1, 200);
    }
    1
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
    /// 校核依据标准（含年号与《完整标准名程》）
    pub standard_basis: String,
    /// 结论与建议说明
    pub note: String,
}

/// GB/T 150.3-2024 外/内压加强圈截面惯性矩实有值记录
///
/// 说明：截面惯性矩按 `pv_model::StiffeningRingSection::moment_of_inertia_mm4` 计算
/// （与管口弹窗“截面力学实时输出”完全同源）。GB/T 150.3-2024 对加强圈“所需惯性矩 I_req”
/// 的规定（按外压失稳临界长度与筒体有效截面折算）**尚无原文依据**，故本结构只输出
/// 实有值 `I_actual`，不下合格判定；`I_req` 判据接入前 `status_ok` 一律为 `None`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StiffeningRingInertiaItem {
    /// 所属装配节名称
    pub assembly_name: String,
    /// 加强圈名称
    pub name: String,
    /// 型钢类型（"扁钢" / "等边角钢" / "槽钢" / "工字钢" / "T型钢"）
    pub profile_kind: String,
    /// 型钢标准规格型号（如 "∠100×10" / "[12.6" / "-120×14"）
    pub section_model: String,
    /// 安装位置（"筒体外侧" / "筒体内侧"）
    pub position: String,
    /// 计算用高度 h（mm）
    pub height_mm: f64,
    /// 计算用厚度 t（mm）
    pub thickness_mm: f64,
    /// 截面实有惯性矩 I（mm⁴）
    pub inertia_mm4: f64,
    /// 截面形心距 C（mm）
    pub centroid_mm: f64,
    /// 单圈理论净重（kg）
    pub unit_weight_kg: f64,
    /// 圈数
    pub count: u32,
    /// 所属母体内径 Di（mm）
    pub parent_di_mm: f64,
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
    /// 耐压试验应力比 [σ]/[σ]^t 的取值与覆盖情况（GB 150.1 4.7.2.2 注 2）
    pub test_ratio: TestPressureRatio,
    /// 可选主壳体全负压（-0.1 MPa）外压失稳校核
    pub vacuum_check: Option<VacuumStabilityResult>,
    /// 可选塔式容器风载荷、抗震及裙座/地脚螺栓校核（NB/T 47041-2014）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tower_wind: Option<TowerWindSeismicResult>,
    /// 全部受压主构件逐件强度校核列表
    pub components: Vec<ComponentStrengthCheck>,
    /// 全部工艺接管/人孔开孔补强等面积法校核列表
    pub nozzle_checks: Vec<NozzleReinforcementCheck>,
    /// 外/内压加强圈截面惯性矩实有值（无 I_req 原文依据，只输出实有值、不下判定）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stiffening_rings: Vec<StiffeningRingInertiaItem>,
    /// 工程与湖阳特种防腐内衬门禁告警
    pub validation_issues: Vec<ValidationIssue>,
    /// 整机强度校核是否全部通过
    pub all_passed: bool,
    /// 审核 P0-4：本计算书未覆盖强度校核的受压元件（管板/平盖/设备法兰/膨胀节等），
    /// `all_passed` 仅代表已校核项合格，这些元件须另行校核（如 SW6），结论中必须如实披露
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unchecked_components: Vec<String>,
}

/// 耐压试验应力比 [σ]/[σ]^t 的取值与覆盖情况。
///
/// 依据 GB 150.1—2011 4.7.2.2 注 2（原文核对，2024 版对应条款待核）："容器各元件（圆筒、封头、接管、
/// 法兰及紧固件等）所用材料不同时，应取各元件材料的 [σ]/[σ]t 比值中最小者。"
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TestPressureRatio {
    /// 采用的比值（已计入元件中的最小值，恒 ≥ 1.0）
    pub ratio: f64,
    /// 已计入比值的元件名称（圆筒/封头/接管/设备法兰等受压件）
    pub covered: Vec<String>,
    /// 未能计入比值的元件及原因。若其中某元件比值更小，则按已算比值得到的试验压力偏高，须人工复核
    pub uncovered: Vec<String>,
}

#[derive(Default)]
struct TestRatioTracker {
    min: Option<(f64, f64)>,
    covered: Vec<String>,
    uncovered: Vec<String>,
}

impl TestRatioTracker {
    /// 记入一个受压元件：材料精确命中且应力有效才参与取小，否则如实记为未计入（不以回退值充数）
    fn consider(&mut self, name: &str, material: &str, s20: f64, st: f64, exact: bool) {
        if !exact || !s20.is_finite() || !st.is_finite() || st <= 1.0 {
            self.uncovered
                .push(format!("{name}（材料 {material} 未命中许用应力表或超出表覆盖温度/厚度范围）"));
            return;
        }
        if self.min.is_none_or(|(b, a)| s20 / st < b / a) {
            self.min = Some((s20, st));
        }
        self.covered.push(name.to_string());
    }
}

/// 是否参与注 2 比值的受压元件（裙座、垫片、常压储罐的罐底/罐顶不计）
fn counts_in_test_ratio(kind: &MainComponentKind) -> bool {
    matches!(
        kind,
        MainComponentKind::Cylinder { .. }
            | MainComponentKind::EllipticalHead { .. }
            | MainComponentKind::SphericalDishedHead { .. }
            | MainComponentKind::Cone { .. }
            | MainComponentKind::SphereShell { .. }
            | MainComponentKind::FlatCover { .. }
            | MainComponentKind::Tubesheet { .. }
            | MainComponentKind::EquipmentFlange { .. }
            | MainComponentKind::ExpansionJoint { .. }
    )
}

/// 本计算书尚无强度公式覆盖的受压元件类型名称（用于未校核清单）
fn unchecked_kind_label(kind: &MainComponentKind) -> &'static str {
    match kind {
        MainComponentKind::FlatCover { .. } => "平盖",
        MainComponentKind::Tubesheet { .. } => "管板",
        MainComponentKind::EquipmentFlange { .. } => "设备法兰",
        MainComponentKind::ExpansionJoint { .. } => "膨胀节",
        _ => "受压元件",
    }
}

/// GB/T 150-2024 / NB/T 47003.1-2022 强度校核与设计计算书生成引擎
pub struct StrengthReportEngine;

impl StrengthReportEngine {
    /// 对整台 `PvDocument` 执行 GB/T 150.3-2024 / NB/T 47003.1-2022 逐件壁厚校核、TSG 21-2016 划类、耐压/盛水试验、塔器风震与门禁检查
    #[must_use]
    pub fn evaluate(
        doc: &PvDocument,
        hazard_group: MediumHazardGroup,
        check_full_vacuum: bool,
    ) -> StrengthCalcReport {
        let is_atmospheric = doc.meta.design_pressure_a_mpa <= 0.0;
        let p_gas = doc.meta.design_pressure_a_mpa.max(0.0);
        let temp_c = doc.meta.design_temp_a_c;
        let c2 = doc.meta.corr_allow_a_mm.max(0.0);
        let phi = doc.meta.weld_joint_efficiency.clamp(0.6, 1.0);
        let fluid_rho = doc.meta.fluid_density_kg_m3.max(1000.0);
        let max_level_mm = document_max_level_mm(doc);

        let tsg21 = Tsg21Classifier::classify_document(
            doc,
            doc.meta.design_pressure_a_mpa,
            hazard_group,
            MediumPhase::GasOrLiquefiedGas,
        );

        let mut components = Vec::new();
        let mut nozzle_checks = Vec::new();
        let mut stiffening_rings: Vec<StiffeningRingInertiaItem> = Vec::new();
        let mut unchecked_components: Vec<String> = Vec::new();
        let mut primary_sigma_20 = 189.0;
        let mut primary_sigma_t = 189.0;
        // GB 150.1 4.7.2.2 注 2：试验压力应力比 [σ]/[σ]^t 取各受压元件材料比值的最小者（覆盖情况如实记录）
        let mut ratio_tracker = TestRatioTracker::default();
        // 外压稳定性候选：收集全部圆筒壳体（GB/T 150.3 外压初算须逐壳校核 t/D、L/D，取最不利，不得只挑最大外径）
        let mut vacuum_shell_candidates: Vec<(f64, f64, f64, f64, &str)> = Vec::new();

        for ap in &doc.assemblies {
            // 与 `liquid.rs::vertical_assembly_volume_and_height` 保持同一有效盛液基准坐标系（跳过裙座高度）
            let mut liquid_cursor_mm = 0.0_f64;
            for mc in &ap.main_chain {
                let advance_mm = mc.kind.axial_advance_mm();
                let is_skirt = matches!(mc.kind, MainComponentKind::Skirt { .. });
                let seg_bottom_mm = liquid_cursor_mm;
                // 依据 GB/T 150.1-2024 4.4.2 b) 与 NB/T 47003.1-2022：立式与卧式受压元件均须叠加介质静液柱压强
                let p_hydro_mpa = if !is_skirt && max_level_mm > 0.0 {
                    let h_head_m = if ap.orientation == Orientation::Vertical {
                        ((max_level_mm - seg_bottom_mm).max(0.0)) / 1000.0
                    } else {
                        // 卧式/倾斜容器按最大有效盛液高度（通常为筒体内径）计入底部液柱静压
                        max_level_mm.max(0.0) / 1000.0
                    };
                    (fluid_rho * 9.80665 * h_head_m) / 1.0e6
                } else {
                    0.0
                };
                let p = if is_atmospheric {
                    p_hydro_mpa
                } else {
                    p_gas + p_hydro_mpa
                };
                if !is_skirt {
                    liquid_cursor_mm += advance_mm;
                }

                let mc_nom_thk = match mc.kind {
                    MainComponentKind::Cylinder { thickness_mm, .. }
                    | MainComponentKind::EllipticalHead { thickness_mm, .. }
                    | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                    | MainComponentKind::Cone { thickness_mm, .. }
                    | MainComponentKind::SphereShell { thickness_mm, .. }
                    | MainComponentKind::Skirt { thickness_mm, .. }
                    | MainComponentKind::FlatCover { thickness_mm, .. }
                    | MainComponentKind::Tubesheet { thickness_mm, .. }
                    | MainComponentKind::ExpansionJoint { thickness_mm, .. } => thickness_mm,
                    _ => 12.0,
                };
                let mat_q =
                    crate::handbook::lookup_gb150_material(&mc.material, mc_nom_thk, temp_c);
                let (s20, st, e_mpa, c1, mat_std, mat_exact, mat_range) = (
                    mat_q.sigma_20_mpa,
                    mat_q.sigma_t_mpa,
                    mat_q.elastic_modulus_mpa,
                    mat_q.mill_tolerance_mm,
                    mat_q.standard_full,
                    mat_q.exact_match,
                    mat_q.range_violation,
                );
                if counts_in_test_ratio(&mc.kind) {
                    ratio_tracker.consider(
                        &mc.name,
                        &mc.material,
                        s20,
                        st,
                        mat_exact && mat_range.is_none(),
                    );
                }
                let prev_components_len = components.len();
                let mut shell_formula_invalid = false;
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
                        shell_formula_invalid = est.applicability_note.is_some();
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = if *inner_diameter_mm + eff > 0.0 {
                            (2.0 * st * phi * eff) / (*inner_diameter_mm + eff)
                        } else {
                            0.0
                        };
                        let passed = est.applicability_note.is_none()
                            && eff + 1e-6 >= est.calculated_thickness_mm;

                        let od = inner_diameter_mm + 2.0 * thickness_mm;
                        vacuum_shell_candidates.push((od, eff, *length_mm, e_mpa, mc.name.as_str()));

                        let std_basis = if is_atmospheric {
                            "NB/T 47003.1-2022 《钢制焊接常压容器》 第5章 圆筒体（含静液柱）"
                        } else {
                            "GB/T 150.3-2024 《压力容器 第3部分：设计》 第3章 内压圆筒"
                        };
                        let base_note = if p_hydro_mpa > 1e-4 {
                            format!("δ = pc·Di/(2[σ]^tφ-pc), pc={p:.3}MPa(含静液柱{p_hydro_mpa:.3})")
                        } else {
                            "δ = p·Di / (2·[σ]^t·φ - p)".to_string()
                        };
                        let fnote = match &est.applicability_note {
                            Some(n) => format!("⚠ {n}；{base_note}"),
                            None => base_note,
                        };
                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: "圆筒体".to_string(),
                            material: mc.material.clone(),
                            material_standard: mat_std.clone(),
                            standard_basis: std_basis.to_string(),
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
                            formula_note: fnote,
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
                        shell_formula_invalid = est.applicability_note.is_some();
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
                        let passed = est.applicability_note.is_none()
                            && eff + 1e-6 >= est.calculated_thickness_mm;
                        let std_basis = if is_atmospheric {
                            "NB/T 47003.1-2022 《钢制焊接常压容器》 / GB/T 25198-2023 《压力容器封头》"
                        } else {
                            "GB/T 150.3-2024 《压力容器 第3部分：设计》 / GB/T 25198-2023 《压力容器封头》"
                        };

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: "2:1 椭圆封头 (EHA)".to_string(),
                            material: mc.material.clone(),
                            material_standard: mat_std.clone(),
                            standard_basis: std_basis.to_string(),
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
                            formula_note: match &est.applicability_note {
                                Some(n) => format!(
                                    "⚠ {n}；K=1.0, pc={p:.3}MPa, 最小成形厚 {formed:.1}mm"
                                ),
                                None => format!("K=1.0, pc={p:.3}MPa, 最小成形厚 {formed:.1}mm"),
                            },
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
                        let q_factor = (0.5 + ri / inner_diameter_mm.max(1.0)).clamp(1.15, 2.0);
                        let (factor_m, formula_desc) = match head_kind {
                            SphericalHeadKind::Hemispherical => {
                                (0.5, "半球形封头(HHA): δ = p·Ri / (2[σ]^tφ - 0.5p)".to_string())
                            }
                            SphericalHeadKind::Torispherical => {
                                let r = knuckle_radius_mm.max(inner_diameter_mm * 0.06);
                                let m = 0.25 * (3.0 + (ri / r).sqrt());
                                (m, format!("碟形封头(THA): M={m:.3}, δ = p·Di·M / (2[σ]^tφ - 0.5p)"))
                            }
                            SphericalHeadKind::SphericalCap => (
                                q_factor,
                                format!("球冠形封头(SDH): Q={q_factor:.2}, δ = p·Ri·Q / (2[σ]^tφ - 0.5p)"),
                            ),
                        };
                        let raw_denom = 2.0 * st * phi - 0.5 * p;
                        let formula_invalid_note =
                            (!raw_denom.is_finite() || raw_denom <= 0.0).then(|| {
                                format!(
                                    "pc={p:.3} MPa 使 2[σ]^tφ-0.5pc ≤ 0，{}公式无解，须另行设计",
                                    head_kind.label()
                                )
                            });
                        shell_formula_invalid = formula_invalid_note.is_some();
                        let denom = if raw_denom.is_finite() {
                            raw_denom.max(1.0)
                        } else {
                            1.0
                        };
                        let calc = match head_kind {
                            SphericalHeadKind::Torispherical => (p * inner_diameter_mm * factor_m) / denom,
                            SphericalHeadKind::SphericalCap => (p * ri * q_factor) / denom,
                            SphericalHeadKind::Hemispherical => (p * ri) / denom,
                        };
                        let design = calc + c2;
                        let rec = StrengthEstimator::round_up_plate_thickness((design + c1).max(6.0));
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = match head_kind {
                            SphericalHeadKind::Torispherical => {
                                (2.0 * st * phi * eff) / (inner_diameter_mm * factor_m + 0.5 * eff).max(1.0)
                            }
                            SphericalHeadKind::SphericalCap => {
                                (2.0 * st * phi * eff) / (ri * q_factor + 0.5 * eff).max(1.0)
                            }
                            SphericalHeadKind::Hemispherical => {
                                (2.0 * st * phi * eff) / (ri + 0.5 * eff).max(1.0)
                            }
                        };
                        let passed = formula_invalid_note.is_none() && eff + 1e-6 >= calc;
                        let formula_note = match &formula_invalid_note {
                            Some(n) => format!("⚠ {n}；{formula_desc}"),
                            None => formula_desc,
                        };

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: format!("{} ({})", head_kind.label(), head_kind.code()),
                            material: mc.material.clone(),
                            material_standard: mat_std.clone(),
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
                            formula_note,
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
                        let alpha_deg = alpha_rad.to_degrees();
                        let cos_a = alpha_rad.cos().max(0.25);
                        let raw_denom = 2.0 * cos_a * (st * phi - 0.5 * p);
                        let formula_invalid_note = if alpha_deg > 60.0 + 1e-6 {
                            Some(format!(
                                "半顶角 α={alpha_deg:.1}° > 60°，超出 GB/T 150.3 锥壳内压公式适用范围，须另行设计"
                            ))
                        } else if !raw_denom.is_finite() || raw_denom <= 0.0 {
                            Some(format!(
                                "pc={p:.3} MPa 使 2cosα([σ]^tφ-0.5pc) ≤ 0，锥壳公式无解，须另行设计"
                            ))
                        } else {
                            None
                        };
                        shell_formula_invalid = formula_invalid_note.is_some();
                        let denom = if raw_denom.is_finite() {
                            raw_denom.max(1.0)
                        } else {
                            1.0
                        };
                        let calc = (p * d_max) / denom;
                        let design = calc + c2;
                        let rec = StrengthEstimator::round_up_plate_thickness((design + c1).max(6.0));
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = (2.0 * st * phi * eff * cos_a) / (d_max + eff * cos_a).max(1.0);
                        let passed = formula_invalid_note.is_none() && eff + 1e-6 >= calc;
                        let base_note = format!(
                            "半顶角 α={alpha_deg:.1}°, δ=p·Dmax/(2cosα([σ]^tφ-0.5p))"
                        );
                        let formula_note = match &formula_invalid_note {
                            Some(n) => format!("⚠ {n}；{base_note}"),
                            None => base_note,
                        };

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: "锥形壳体".to_string(),
                            material: mc.material.clone(),
                            material_standard: mat_std.clone(),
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
                            formula_note,
                        });
                    }
                    MainComponentKind::SphereShell {
                        inner_diameter_mm,
                        thickness_mm,
                        ..
                    } => {
                        primary_sigma_20 = s20;
                        primary_sigma_t = st;
                        let raw_denom = 4.0 * st * phi - p;
                        let formula_invalid_note =
                            (!raw_denom.is_finite() || raw_denom <= 0.0).then(|| {
                                format!(
                                    "pc={p:.3} MPa 使 4[σ]^tφ-pc ≤ 0，球壳公式无解，须另行设计"
                                )
                            });
                        shell_formula_invalid = formula_invalid_note.is_some();
                        let denom = if raw_denom.is_finite() {
                            raw_denom.max(1.0)
                        } else {
                            1.0
                        };
                        let calc = (p * inner_diameter_mm) / denom;
                        let design = calc + c2;
                        let rec = StrengthEstimator::round_up_plate_thickness((design + c1).max(10.0));
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = (4.0 * st * phi * eff) / (inner_diameter_mm + eff).max(1.0);
                        let passed = formula_invalid_note.is_none() && eff + 1e-6 >= calc;
                        let base_note = "δ = p·Di / (4·[σ]^t·φ - p)";
                        let formula_note = match &formula_invalid_note {
                            Some(n) => format!("⚠ {n}；{base_note}"),
                            None => base_note.to_string(),
                        };

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: "球形壳体".to_string(),
                            material: mc.material.clone(),
                            material_standard: mat_std.clone(),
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
                            formula_note,
                        });
                    }
                    _ => {}
                }

                // 审核 P0-4：受压元件未被任何强度公式覆盖时如实记入未校核清单，不得让结论读作"全部合格"
                if components.len() == prev_components_len && counts_in_test_ratio(&mc.kind) {
                    unchecked_components.push(format!(
                        "{}（{}，材料 {}）",
                        mc.name,
                        unchecked_kind_label(&mc.kind),
                        mc.material
                    ));
                }

                // 若主构件材料牌号未命中 GB/T 150.2 标准表，禁止静默按默认 Q345R 放行
                let pushed_shell_idx = (components.len() > prev_components_len)
                    .then(|| components.len().saturating_sub(1));
                if !mat_exact
                    && let Some(chk) = pushed_shell_idx.and_then(|i| components.get_mut(i))
                {
                    chk.passed = false;
                    chk.formula_note = format!(
                        "⚠ 材料牌号未命中 GB/T 150.2 标准表，禁止静默按默认钢种放行（待核实许用应力 TBD）；{}",
                        chk.formula_note
                    );
                } else if let Some(reason) = &mat_range
                    && let Some(chk) = pushed_shell_idx.and_then(|i| components.get_mut(i))
                {
                    chk.passed = false;
                    chk.formula_note = format!(
                        "⚠ {reason}，本元件未校核（不按边界值放行）；{}",
                        chk.formula_note
                    );
                }

                // 若该主构件为受压壳体，则对其挂载的所有工艺接管/人孔执行 GB/T 150.3-2024 第 6 章等面积法开孔补强校核
                if let Some(shell_chk) = pushed_shell_idx.and_then(|i| components.get(i)) {
                    let shell_calc_t = shell_chk.calculated_thickness_mm;
                    let shell_eff_t = shell_chk.effective_thickness_mm;
                    let shell_sigma = shell_chk.allowable_stress_mpa;
                    for att in &mc.attachments {
                        // 外/内压加强圈：记录截面实有惯性矩（与管口弹窗同一函数）。
                        // GB/T 150.3-2024 所需惯性矩 I_req 尚无原文依据，故只记实有值、不下合格判定。
                        if let AttachmentKind::StiffeningRing {
                            height_mm,
                            thickness_mm,
                            section,
                            ..
                        } = &att.kind
                        {
                            let a_rho = if att.density_kg_m3 > 100.0 { att.density_kg_m3 } else { 7850.0 };
                            // 母体内径取该受压壳体的计算直径（GB/T 150.3-2024 计算基准）
                            let parent_di_mm = shell_chk.calc_diameter_mm.max(mc.kind.end_diameter_mm());
                            stiffening_rings.push(StiffeningRingInertiaItem {
                                assembly_name: ap.name.clone(),
                                name: att.name.clone(),
                                profile_kind: section.profile_kind.trim().to_string(),
                                section_model: section.section_model.trim().to_string(),
                                position: if section.on_inside {
                                    "筒体内侧".to_string()
                                } else {
                                    "筒体外侧".to_string()
                                },
                                height_mm: *height_mm,
                                thickness_mm: *thickness_mm,
                                inertia_mm4: section.moment_of_inertia_mm4(*height_mm, *thickness_mm),
                                centroid_mm: section.centroid_mm(*height_mm, *thickness_mm),
                                unit_weight_kg: section.ring_weight_kg(
                                    parent_di_mm, *height_mm, *thickness_mm, a_rho,
                                ),
                                count: ring_count_of(att.name.as_str()),
                                parent_di_mm,
                            });
                        }
                        if let AttachmentKind::Nozzle {
                            dn_mm,
                            wall_thickness_mm,
                            has_repad,
                            ..
                        } = att.kind
                        {
                            let noz_q = crate::handbook::lookup_gb150_material(
                                &att.material,
                                wall_thickness_mm,
                                temp_c,
                            );
                            let (noz_s20, noz_st, noz_c1, noz_exact, noz_range) = (
                                noz_q.sigma_20_mpa,
                                noz_q.sigma_t_mpa,
                                noz_q.mill_tolerance_mm,
                                noz_q.exact_match,
                                noz_q.range_violation,
                            );
                            ratio_tracker.consider(
                                &att.name,
                                &att.material,
                                noz_s20,
                                noz_st,
                                noz_exact && noz_range.is_none(),
                            );
                            let fr = (noz_st / shell_sigma.max(1.0)).min(1.0);
                            // GB/T 150.3-2024 第 6 章：开孔有效直径 d = 接管内径 + 2*C2
                            let d_op = dn_mm.max(15.0) + 2.0 * c2;
                            let noz_raw_denom = 2.0 * noz_st - p;
                            let noz_formula_invalid =
                                !noz_raw_denom.is_finite() || noz_raw_denom <= 0.0;
                            let noz_denom = if noz_raw_denom.is_finite() {
                                noz_raw_denom.max(1.0)
                            } else {
                                1.0
                            };
                            let noz_calc_t = (p * d_op) / noz_denom;
                            let noz_eff_t = (wall_thickness_mm - noz_c1 - c2).max(0.0);

                            // GB/T 150.3-2024 式(6-2)/(6-7)：接管项采用有效厚度 δet (noz_eff_t)
                            let req_a = d_op * shell_calc_t
                                + 2.0 * noz_eff_t * shell_calc_t * (1.0 - fr);
                            // GB/T 150.3-2024 式(6-6)：有效补强宽度 B 采用壳体与接管名义厚度
                            let b_width = (2.0 * d_op)
                                .max(d_op + 2.0 * mc_nom_thk + 2.0 * wall_thickness_mm);
                            let a1 = ((b_width - d_op) * (shell_eff_t - shell_calc_t)
                                - 2.0 * noz_eff_t * (shell_eff_t - shell_calc_t) * (1.0 - fr))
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
                            let opening_ratio = d_op / shell_chk.calc_diameter_mm.max(1.0);
                            let is_oversized_opening = opening_ratio > 0.5;
                            let needs_repad = is_oversized_opening || self_avail + 1e-6 < req_a;
                            let passed = mat_exact
                                && noz_exact
                                && mat_range.is_none()
                                && noz_range.is_none()
                                && !shell_formula_invalid
                                && !noz_formula_invalid
                                && !is_oversized_opening
                                && (total_avail + 1e-6 >= req_a);
                            let std_basis = if is_oversized_opening {
                                "GB/T 150.3-2024 《压力容器 第3部分：设计》 第6章（超出 d/Di≤0.5 适用上限） / JB 4732-1995 《钢制压力容器—分析设计标准》"
                            } else if has_repad {
                                "GB/T 150.3-2024 《压力容器 第3部分：设计》 第6章 开孔补强 / NB/T 11025-2022 《补强圈》"
                            } else {
                                "GB/T 150.3-2024 《压力容器 第3部分：设计》 第6章 开孔和开孔补强（等面积法）"
                            };
                            let note = if !noz_exact {
                                "⚠ 接管材料牌号未命中 GB/T 150.2 标准表，禁止静默按默认钢种放行（待核实许用应力 TBD）".to_string()
                            } else if !mat_exact {
                                "⚠ 所属壳体材料牌号未命中 GB/T 150.2 标准表，禁止静默按默认钢种放行（待核实许用应力 TBD）".to_string()
                            } else if let Some(reason) = &noz_range {
                                format!("⚠ 接管材料：{reason}，开孔补强未校核")
                            } else if let Some(reason) = &mat_range {
                                format!("⚠ 所属壳体材料：{reason}，开孔补强未校核")
                            } else if noz_formula_invalid {
                                format!(
                                    "⚠ pc={p:.3} MPa 使接管壁厚分母 2[σ]^t-pc ≤ 0，接管公式无解，须另行设计"
                                )
                            } else if shell_formula_invalid {
                                "⚠ 所属壳体设计条件超出强度公式适用范围，开孔补强结论不成立".to_string()
                            } else if is_oversized_opening {
                                format!(
                                    "大开孔预警：开孔比 d/Di = {opening_ratio:.2} > 0.50，超出 GB/T 150.3-2024 第6章等面积法适用范围，须按 JB 4732-1995 或有限元应力分析（FEA）进行大开孔专项加强校核。"
                                )
                            } else if !needs_repad {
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
        let max_h_mm = max_level_mm;
        // 注 2 点名"法兰及紧固件"，但许用应力表未收录紧固件体系（35CrMoA 等）——有法兰连接件时如实记为未计入
        let has_flanged_part = doc.assemblies.iter().any(|ap| {
            ap.main_chain.iter().any(|mc| {
                matches!(mc.kind, MainComponentKind::EquipmentFlange { .. })
                    || mc
                        .attachments
                        .iter()
                        .any(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
            })
        });
        if has_flanged_part {
            ratio_tracker.uncovered.push(format!(
                "紧固件材料 {}（许用应力表未收录紧固件体系）",
                doc.meta.material_preset.fastener_bolt
            ));
        }
        // 无任何受压元件可计入时退回主壳体值（allowed=[σ]^t=st，base=[σ]=s20）
        let (ratio_base, ratio_allowed) = ratio_tracker
            .min
            .unwrap_or((primary_sigma_20, primary_sigma_t));
        let pressure_test = PressureTestEngine::calculate_with_static_head(
            doc.meta.design_pressure_a_mpa, // 传原值（含负）：p<0 按 4.7.2.3 外压试验分支
            ratio_allowed,
            ratio_base,
            basis,
            max_h_mm,
            1000.0,
        );

        let vacuum_check = if !is_atmospheric && (check_full_vacuum || doc.meta.design_pressure_a_mpa < 0.0) {
            // 逐壳计算许用外压，取许用值最小（最不利）的壳体作为整机结论；同一设计外压下其稳定性等价于全部壳体均须通过
            vacuum_shell_candidates
                .iter()
                .map(|&(od, eff, len, e_mpa, name)| {
                    let mut r =
                        StrengthEstimator::check_vacuum_external_pressure(od, eff, len, 0.1, e_mpa);
                    r.recommendation = format!("最不利壳体「{name}」(Φ{od:.0}×δe{eff:.1}×L{len:.0})：{}", r.recommendation);
                    r
                })
                .min_by(|a, b| {
                    a.allowable_external_pressure_mpa
                        .partial_cmp(&b.allowable_external_pressure_mpa)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        } else {
            None
        };

        // 若存在带裙座的立式塔式容器，自动联动 NB/T 47041-2014 风载与抗震校核
        let tower_wind = evaluate_tower_wind_if_applicable(doc, temp_c);

        let validation_issues = DocumentValidator::validate(doc);
        let all_passed = components.iter().all(|c| c.passed)
            && (is_atmospheric || nozzle_checks.iter().all(|n| n.passed))
            && vacuum_check.as_ref().is_none_or(|v| v.is_stable)
            && tower_wind.as_ref().is_none_or(|tw| tw.passed);

        StrengthCalcReport {
            equipment_tag: doc.meta.equipment_tag.clone(),
            equipment_name: doc.meta.equipment_name.clone(),
            design_code: doc.meta.design_code.clone(),
            design_pressure_mpa: doc.meta.design_pressure_a_mpa,
            design_temp_c: doc.meta.design_temp_a_c,
            corrosion_allowance_mm: c2,
            weld_joint_efficiency: phi,
            tsg21,
            // 结构体字面量按书写顺序求值：先读 stress_ratio 再移交 pressure_test
            test_ratio: TestPressureRatio {
                ratio: pressure_test.stress_ratio,
                covered: ratio_tracker.covered,
                uncovered: ratio_tracker.uncovered,
            },
            pressure_test,
            vacuum_check,
            tower_wind,
            components,
            nozzle_checks,
            stiffening_rings,
            validation_issues,
            all_passed,
            unchecked_components,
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
        let is_atm = rep.design_pressure_mpa == 0.0;
        let _ = writeln!(out, "- **设计规范**：{}", rep.design_code);
        let _ = writeln!(
            out,
            "- **法定监察依据**：{}",
            if is_atm {
                "常压非监检容器（NB/T 47003.1-2022 《钢制焊接常压容器》）"
            } else {
                "TSG 21-2016 《固定式压力容器安全技术监察规程》"
            }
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
        let has_oversized_nozzle = rep.nozzle_checks.iter().any(|n| !n.passed);
        let unchecked_n = rep.unchecked_components.len();
        let unchecked_suffix = if unchecked_n > 0 {
            format!("；另有 {unchecked_n} 个受压元件未纳入本计算书强度校核，须另行校核（见下方清单）")
        } else {
            String::new()
        };
        let conclusion = if !rep.all_passed {
            format!("存在壁厚不足、外压失稳、风震超限或未能校核项，请核查下表{unchecked_suffix}")
        } else if rep.components.is_empty() && unchecked_n > 0 {
            format!("无已校核受压/承重主件{unchecked_suffix}")
        } else if is_atm && has_oversized_nozzle {
            format!("已校核受压/承重主件合格（另存在 d/Di > 0.50 大开孔专项加强待复核项，详见管口开孔补强表）{unchecked_suffix}")
        } else if unchecked_n > 0 {
            format!("已校核受压/承重主件合格{unchecked_suffix}")
        } else {
            "全部受压/承重主件校核合格".to_string()
        };
        let _ = writeln!(out, "- **整机校核结论**：{conclusion}\n");
        if unchecked_n > 0 {
            let _ = writeln!(out, "- **未纳入本计算书强度校核的受压元件**（须另行校核，如 SW6）：");
            for item in &rep.unchecked_components {
                let _ = writeln!(out, "  - {item}");
            }
            let _ = writeln!(out);
        }

        let _ = writeln!(out, "## 二、法定合规划类与试验要求\n");

        // 如实说明取值口径：模型未单独录入工作压力与介质相态（全部调用点以设计压力充当工作压力位、相态固定）
        let _ = writeln!(
            out,
            "- 说明：模型未单独录入工作压力与介质相态——划类按设计压力作工作压力、相态按气体/液化气体保守取值\n"
        );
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
        if is_atm {
            let _ = writeln!(
                out,
                "- **试验要求**（NB/T 47003.1-2022 《钢制焊接常压容器》）：盛水试漏（充水至最高液位保压检查无渗漏）\n"
            );
        } else {
            let _ = writeln!(
                out,
                "- **耐压试验压力**（GB/T 150.1-2024 《压力容器 第1部分：通用要求》）：{}\n",
                rep.pressure_test.describe()
            );
            let tr = &rep.test_ratio;
            let _ = writeln!(
                out,
                "- **试验压力比值 [σ]/[σ]^t**（GB 150.1 4.7.2.2 注 2，2011 版原文核对）：{:.3}，取自已计入的 {} 个元件（圆筒/封头/接管/设备法兰）材料比值的最小者",
                tr.ratio,
                tr.covered.len()
            );
            if !tr.uncovered.is_empty() {
                let _ = writeln!(
                    out,
                    "- ⚠ **未计入比值的元件**：{}。若其中某元件比值更小，则上述试验压力偏高，试压前须人工复核",
                    tr.uncovered.join("；")
                );
            }
            let _ = writeln!(
                out,
                "- **试验应力校核（GB 150.1 4.7.3）**：仅当采用高于式(4-3)/(4-4) 规定最低值的试验压力时，须校核 σT≤0.9ReLφ（液压）/ 0.8ReLφ（气压）。ReL 按材料类别取值不同：碳钢和低合金钢为试验温度下屈服强度（Rp0.2），奥氏体不锈钢为试验温度下 1.0% 非比例延伸强度（Rp1.0），其它金属为屈服强度（Rp0.2）；本机未收录上述数值表，如需提高试验压力须人工按标准表补核\n"
            );
        }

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

        if let Some(tw) = &rep.tower_wind {
            let _ = writeln!(out, "## 塔式容器风载荷、抗震及裙座/地脚螺栓校核（{}）\n", tw.standard);
            let _ = writeln!(
                out,
                "- 有效迎风直径 De：{:.2} m | 风振系数 βz：{:.2} | 底部风剪力 Fw：{:.1} kN | 风弯矩 Mw：{:.1} kN·m",
                tw.effective_wind_diameter_m,
                tw.wind_vibration_factor,
                tw.wind_base_shear_kn,
                tw.wind_base_moment_knm
            );
            let _ = writeln!(
                out,
                "- 地震剪力 Fek：{:.1} kN | 地震弯矩 Me：{:.1} kN·m | 控制组合弯矩 Mmax：{:.1} kN·m（{}）",
                tw.seismic_base_shear_kn,
                tw.seismic_base_moment_knm,
                tw.governing_moment_knm,
                tw.governing_case
            );
            let _ = writeln!(
                out,
                "- 裙座底截面压应力：{:.1} / {:.1} MPa（{}） | 裙座-封头焊缝截面（Mtop={:.1} kN·m）压应力：{:.1} / {:.1} MPa（{}）",
                tw.skirt_compressive_stress_mpa,
                tw.skirt_allowable_stress_mpa,
                if tw.skirt_passed { "合格" } else { "超限" },
                tw.skirt_top_moment_knm,
                tw.skirt_top_stress_mpa,
                tw.skirt_top_allowable_mpa,
                if tw.skirt_top_passed { "合格" } else { "超限" }
            );
            let _ = writeln!(
                out,
                "- 地脚螺栓最大拉力：{:.1} kN，拉应力：{:.1} / {:.1} MPa（{}） | 混凝土基础局部承压：{:.2} / {:.1} MPa（{}） | 基础环厚：{:.0} mm（最小需 {:.1} mm，{}）",
                tw.anchor_bolt_tension_kn,
                tw.anchor_bolt_stress_mpa,
                tw.bolt_allowable_stress_mpa,
                if tw.bolts_passed { "合格" } else { "超限" },
                tw.foundation_bearing_stress_mpa,
                tw.concrete_allowable_bearing_mpa,
                if tw.foundation_passed { "合格" } else { "超限" },
                tw.base_ring_thickness_mm,
                tw.base_ring_min_thickness_mm,
                if tw.base_ring_passed { "合格" } else { "偏薄" }
            );
            let _ = writeln!(out, "- 校核结论：{}\n", tw.note);
            if let Some(chk) = &tw.chair_check {
                let _ = writeln!(
                    out,
                    "- 地脚螺栓座筋板压应力（NB/T 47041-2014 式 (93)~(95)）：σ_G = {:.1} / [σ]_c = {:.1} MPa（λ = {:.1}，λ_c = {:.1}），{}",
                    chk.rib_stress_mpa,
                    chk.rib_allowable_mpa,
                    chk.rib_slenderness,
                    chk.rib_critical_slenderness,
                    if chk.rib_passed { "合格" } else { "超限" }
                );
                let _ = writeln!(
                    out,
                    "- 地脚螺栓座盖板最大应力（式 (96)~(99)，{}盖板）：σ_z = {:.1} / {:.1} MPa，{}",
                    if chk.is_ring_cap { "环形" } else { "分块" },
                    chk.cap_stress_mpa,
                    chk.cap_allowable_mpa,
                    if chk.cap_passed { "合格" } else { "超限" }
                );
            }
        }

        let _ = writeln!(out, "## 四、受压主构件壁厚与 MAWP 逐件校核明细\n");
        if rep.design_pressure_mpa < 0.0 {
            // 如实声明：GB/T 150.3 外压圆筒设计为图算法（A→B 曲线查图），本机未实现；
            // 逐件校核对外压容器输出的内压口径壁厚仅为初算参考，不作为外压容器设计依据
            let _ = writeln!(
                out,
                "- ⚠ 外压/真空容器提示：规范级外压设计须按 GB/T 150.3 图算法（许用外压 [p] 曲线查图）执行，本机未实现该算法；本表逐件壁厚为内压口径初算与外压失稳预警，**不作为外压容器设计依据**\n"
            );
        }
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

        if !rep.stiffening_rings.is_empty() {
            let _ = writeln!(
                out,
                "\n## 七、外/内压加强圈截面惯性矩实有值（I_req 判据待 GB/T 150.3-2024 原文接入）\n"
            );
            out.push_str(
                "> 本节只输出截面实有惯性矩 I（与管口弹窗“截面力学实时输出”同一函数、完全同源）。\
                 GB/T 150.3-2024 对加强圈所需惯性矩 I_req 的规定尚无原文依据，故本节**不下合格判定**，接入原文后再补判据。\n\n",
            );
            out.push_str("| 装配节 | 加强圈 | 型钢类型 | 规格型号 | 安装位置 | h(mm) | t(mm) | 实有 I(mm⁴) | 形心C(mm) | 单圈重(kg) | 圈数 | 母体内径Di(mm) |\n");
            out.push_str("|---|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|\n");
            for r in &rep.stiffening_rings {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} | {:.0} | {:.0} | {:.0} | {:.1} | {:.1} | {} | {:.0} |",
                    r.assembly_name,
                    r.name,
                    r.profile_kind,
                    r.section_model,
                    r.position,
                    r.height_mm,
                    r.thickness_mm,
                    r.inertia_mm4,
                    r.centroid_mm,
                    r.unit_weight_kg,
                    r.count,
                    r.parent_di_mm,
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
            "\u{feff}构件名称,类型,材料,材料标准,计算直径(mm),许用应力(MPa),焊缝系数,计算厚度(mm),设计厚度(mm),名义厚度(mm),有效厚度(mm),推荐名义厚度(mm),MAWP(MPa),结论,校核依据标准\n",
        );
        for c in &rep.components {
            let _ = writeln!(
                csv,
                "{},{},{},{},{:.0},{:.1},{:.2},{:.2},{:.2},{:.1},{:.2},{:.0},{:.3},{},{}",
                csv_escape(&c.name),
                csv_escape(&c.component_type),
                csv_escape(&c.material),
                csv_escape(&c.material_standard),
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
                csv_escape(&c.standard_basis),
            );
        }
        if !rep.nozzle_checks.is_empty() {
            csv.push_str("\n管口位号,母壳体,DN(mm),接管壁厚(mm),补强圈,需补强A(mm2),A1(mm2),A2(mm2),A3(mm2),Ae(mm2),总有效面积(mm2),结论,校核依据标准\n");
            for n in &rep.nozzle_checks {
                let _ = writeln!(
                    csv,
                    "{},{},{:.0},{:.1},{},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{},{}",
                    csv_escape(&n.nozzle_tag),
                    csv_escape(&n.parent_name),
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
                    csv_escape(&n.standard_basis),
                );
            }
        }
        if !rep.stiffening_rings.is_empty() {
            csv.push_str("\n装配节,加强圈名称,型钢类型,规格型号,安装位置,h(mm),t(mm),实有惯性矩I(mm4),形心C(mm),单圈重(kg),圈数,母体内径Di(mm),结论\n");
            for r in &rep.stiffening_rings {
                let _ = writeln!(
                    csv,
                    "{},{},{},{},{},{:.0},{:.0},{:.0},{:.1},{:.1},{},{:.0},仅实有值(I_req待标准原文)",
                    csv_escape(&r.assembly_name),
                    csv_escape(&r.name),
                    csv_escape(&r.profile_kind),
                    csv_escape(&r.section_model),
                    csv_escape(&r.position),
                    r.height_mm,
                    r.thickness_mm,
                    r.inertia_mm4,
                    r.centroid_mm,
                    r.unit_weight_kg,
                    r.count,
                    r.parent_di_mm,
                );
            }
        }
        if let Some(tw) = &rep.tower_wind {
            csv.push_str("\n塔器风震校核依据,控制工况,风弯矩Mw(kN·m),地震弯矩Me(kN·m),控制弯矩Mmax(kN·m),裙座底压应力(MPa),裙座顶焊缝压应力(MPa),螺栓拉应力(MPa),基础承压(MPa),基础环实厚/最小厚(mm),结论\n");
            let _ = writeln!(
                csv,
                "{},{},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.2},{:.0}/{:.1},{}",
                csv_escape(&tw.standard),
                csv_escape(&tw.governing_case),
                tw.wind_base_moment_knm,
                tw.seismic_base_moment_knm,
                tw.governing_moment_knm,
                tw.skirt_compressive_stress_mpa,
                tw.skirt_top_stress_mpa,
                tw.anchor_bolt_stress_mpa,
                tw.foundation_bearing_stress_mpa,
                tw.base_ring_thickness_mm,
                tw.base_ring_min_thickness_mm,
                if tw.passed { "合格" } else { "不合格" },
            );
            if let Some(chk) = &tw.chair_check {
                let _ = writeln!(
                    csv,
                    "\n螺栓座校核（NB/T 47041-2014 7.13.3/7.13.4）,F1(N),筋板σ_G(MPa),筋板[σ]_c(MPa),筋板λ,筋板λ_c,筋板结论,盖板型式,盖板σ_z(MPa),盖板许用(MPa),盖板结论"
                );
                let _ = writeln!(
                    csv,
                    "{},{:.0},{:.1},{:.1},{:.1},{:.1},{},{},{:.1},{:.1},{}",
                    csv_escape(&tw.standard),
                    chk.bolt_tension_n,
                    chk.rib_stress_mpa,
                    chk.rib_allowable_mpa,
                    chk.rib_slenderness,
                    chk.rib_critical_slenderness,
                    if chk.rib_passed { "合格" } else { "超限" },
                    if chk.is_ring_cap { "环形" } else { "分块" },
                    chk.cap_stress_mpa,
                    chk.cap_allowable_mpa,
                    if chk.cap_passed { "合格" } else { "超限" },
                );
            }
        }
        if !rep.unchecked_components.is_empty() {
            csv.push_str("\n未纳入强度校核受压元件,结论,说明\n");
            for item in &rep.unchecked_components {
                let _ = writeln!(
                    csv,
                    "{},未校核,本计算书未覆盖该受压元件强度公式须另行校核（如SW6）",
                    csv_escape(item),
                );
            }
        }
        csv
    }

    /// 导出可浏览器直接打印 / 另存为 PDF 的 A4 正式排版强度计算书 HTML
    #[must_use]
    pub fn to_printable_html(rep: &StrengthCalcReport, company_name: &str) -> String {
        let mut h = String::with_capacity(12_288);
        let company = if company_name.trim().is_empty() {
            "-"
        } else {
            company_name.trim()
        };
        let has_atm_oversized = rep.design_pressure_mpa <= 0.0 && rep.nozzle_checks.iter().any(|n| !n.passed);
        let unchecked_n = rep.unchecked_components.len();
        let status_cls = if !rep.all_passed {
            "fail"
        } else if unchecked_n > 0 || has_atm_oversized {
            "warn"
        } else {
            "ok"
        };
        let status_txt = if !rep.all_passed {
            if unchecked_n > 0 {
                format!("存在不合格项（另有 {unchecked_n} 个受压元件未校核）")
            } else {
                "存在不合格项（请复核）".to_string()
            }
        } else if rep.components.is_empty() && unchecked_n > 0 {
            format!("无已校核受压主件（{unchecked_n} 个受压元件未校核）")
        } else if has_atm_oversized && unchecked_n > 0 {
            format!("主件合格（含大开孔待复核，{unchecked_n} 个受压元件未校核）")
        } else if has_atm_oversized {
            "主件合格（含大开孔待专项复核）".to_string()
        } else if unchecked_n > 0 {
            format!("已校核项合格（{unchecked_n} 个受压元件未校核）")
        } else {
            "整机强度校核合格".to_string()
        };

        let _ = write!(
            h,
            r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>压力容器强度校核与设计计算书 — {tag} ({name})</title>
<style>
  @page {{ size: A4 portrait; margin: 15mm 13mm; }}
  * {{ box-sizing: border-box; }}
  body {{
    font-family: "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans CJK SC", sans-serif;
    color: #1f2937;
    background: #eef2f7;
    margin: 0;
    padding: 20px;
    font-size: 12px;
    line-height: 1.55;
  }}
  .toolbar {{
    max-width: 210mm;
    margin: 0 auto 12px auto;
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: #ffffff;
    border: 1px solid #d2dbe6;
    border-radius: 6px;
    padding: 8px 14px;
  }}
  .toolbar button {{
    background: #1092a8;
    color: #fff;
    border: none;
    border-radius: 4px;
    padding: 6px 14px;
    font-size: 12px;
    cursor: pointer;
  }}
  .toolbar button:hover {{ background: #0c788b; }}
  .sheet {{
    max-width: 210mm;
    margin: 0 auto;
    background: #ffffff;
    border: 1px solid #cfd8e3;
    box-shadow: 0 4px 18px rgba(15, 23, 42, 0.08);
    padding: 18mm 15mm;
  }}
  .header {{
    border-bottom: 2px solid #1092a8;
    padding-bottom: 10px;
    margin-bottom: 14px;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
  }}
  .header h1 {{
    margin: 0 0 4px 0;
    font-size: 20px;
    color: #0d4a5e;
    letter-spacing: 0.5px;
  }}
  .header .sub {{ font-size: 12px; color: #4b5563; }}
  .badge {{
    display: inline-block;
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 600;
  }}
  .badge.ok {{ background: #e6f6ec; color: #137333; border: 1px solid #a8dab5; }}
  .badge.fail {{ background: #fdecea; color: #b3261e; border: 1px solid #f2b8b5; }}
  .badge.warn {{ background: #fef7e0; color: #8a5300; border: 1px solid #f5d48a; }}
  h2 {{
    font-size: 14px;
    color: #0d4a5e;
    border-left: 3.5px solid #1092a8;
    padding-left: 8px;
    margin: 16px 0 8px 0;
  }}
  table {{
    width: 100%;
    border-collapse: collapse;
    margin-bottom: 10px;
    font-size: 11px;
  }}
  th, td {{
    border: 1px solid #cbd5e1;
    padding: 5px 6px;
    text-align: left;
    vertical-align: middle;
  }}
  th {{
    background: #f1f6fa;
    color: #1e3a52;
    font-weight: 600;
  }}
  td.num, th.num {{ text-align: right; font-variant-numeric: tabular-nums; }}
  td.ctr, th.ctr {{ text-align: center; }}
  .kv-table td.k {{ width: 22%; background: #f8fafc; font-weight: 600; color: #334155; }}
  .kv-table td.v {{ width: 28%; }}
  .note-box {{
    background: #f8fafc;
    border: 1px solid #d5e0ea;
    border-radius: 4px;
    padding: 8px 10px;
    margin-bottom: 10px;
    font-size: 11.5px;
  }}
  .sign-table {{ margin-top: 18px; }}
  .sign-table th {{ text-align: center; width: 25%; }}
  .sign-table td {{ height: 34px; text-align: center; color: #64748b; }}
  .footer-note {{
    margin-top: 12px;
    font-size: 10.5px;
    color: #64748b;
    display: flex;
    justify-content: space-between;
  }}
  @media print {{
    body {{ background: #fff; padding: 0; }}
    .toolbar {{ display: none; }}
    .sheet {{ border: none; box-shadow: none; padding: 0; max-width: none; }}
    tr, .note-box {{ break-inside: avoid; }}
  }}
</style>
</head>
<body>
<div class="toolbar">
  <span>PVStudio — GB/T 150.1~150.4-2024 强度校核与设计计算书（A4 打印版）</span>
  <button onclick="window.print()">打印 / 另存为 PDF</button>
</div>
<div class="sheet">
  <div class="header">
    <div>
      <h1>压力容器强度校核与设计计算书</h1>
      <div class="sub">设计单位：{company} &nbsp;|&nbsp; 设备位号：<strong>{tag}</strong> &nbsp;|&nbsp; 设备名称：<strong>{name}</strong></div>
    </div>
    <div><span class="badge {status_cls}">{status_txt}</span></div>
  </div>

  <h2>{sec1_title}</h2>
  <table class="kv-table">
    <tr>
      <td class="k">设计规范</td><td class="v">{code}</td>
      <td class="k">法定监察依据</td><td class="v">{reg_basis}</td>
    </tr>
    <tr>
      <td class="k">设计压力 p</td><td class="v">{p:.3} MPa</td>
      <td class="k">设计温度 t</td><td class="v">{t:.1} ℃</td>
    </tr>
    <tr>
      <td class="k">腐蚀裕量 C2</td><td class="v">{c2:.1} mm</td>
      <td class="k">焊接接头系数 φ</td><td class="v">{phi:.2}</td>
    </tr>
    <tr>
      <td class="k">容器类别</td><td class="v"><strong>{cat}</strong></td>
      <td class="k">监检与制造许可</td><td class="v">{gov} / {lic}</td>
    </tr>
    <tr>
      <td class="k">推荐 A/B 类焊缝 NDT</td><td class="v">{ndt:.0}%（NB/T 47013.2~5-2015 《承压设备无损检测》）</td>
      <td class="k">{test_label}</td><td class="v">{ptest}</td>
    </tr>
  </table>
"#,
            tag = html_escape(&rep.equipment_tag),
            name = html_escape(&rep.equipment_name),
            company = html_escape(company),
            status_cls = status_cls,
            status_txt = status_txt,
            sec1_title = if rep.design_pressure_mpa <= 0.0 {
                "一、设计规范、基本工况与常压容器划类"
            } else {
                "一、设计规范、基本工况与 TSG 21-2016 法定划类"
            },
            code = html_escape(&rep.design_code),
            reg_basis = if rep.design_pressure_mpa <= 0.0 {
                "常压非监检容器（NB/T 47003.1-2022 《钢制焊接常压容器》）"
            } else {
                "TSG 21-2016 《固定式压力容器安全技术监察规程》"
            },
            p = rep.design_pressure_mpa,
            t = rep.design_temp_c,
            c2 = rep.corrosion_allowance_mm,
            phi = rep.weld_joint_efficiency,
            cat = html_escape(&rep.tsg21.category_name),
            gov = if rep.tsg21.requires_gov_inspection { "需要法定监检" } else { "免监检" },
            lic = html_escape(&rep.tsg21.min_license_level),
            ndt = rep.tsg21.recommended_ndt_ratio_pct,
            test_label = if rep.design_pressure_mpa <= 0.0 {
                "试验要求（NB/T 47003.1-2022）"
            } else {
                "耐压试验（GB/T 150.1-2024）"
            },
            ptest = if rep.design_pressure_mpa <= 0.0 {
                "盛水试漏（充水至最高液位保压检查无渗漏）".to_string()
            } else {
                html_escape(&rep.pressure_test.describe())
            },
        );

        if !rep.unchecked_components.is_empty() {
            h.push_str(
                "  <div class=\"note-box\" style=\"background:#fef7e0;border-color:#f5d48a;color:#734200;\">\n\
                 <strong>⚠ 未纳入本计算书强度校核的受压元件（须另行按 SW6 等专项校核）：</strong>\n    <ul style=\"margin:4px 0 0 18px;padding:0;\">\n",
            );
            for item in &rep.unchecked_components {
                let _ = writeln!(h, "      <li>{}</li>", html_escape(item));
            }
            h.push_str("    </ul>\n  </div>\n");
        }

        if let Some(vac) = &rep.vacuum_check {
            let vcls = if vac.is_stable { "ok" } else { "fail" };
            let vtxt = if vac.is_stable { "稳定合格" } else { "失稳风险" };
            let _ = write!(
                h,
                r#"  <h2>二、主壳体全负压 (-0.1 MPa) 外压稳定性校核</h2>
  <div class="note-box">
    <span class="badge {vcls}">{vtxt}</span>&nbsp;
    临界外压：<strong>{pc:.3} MPa</strong> &nbsp;|&nbsp;
    许用外压：<strong>{pa:.3} MPa</strong> &nbsp;|&nbsp;
    最大无支撑长度：<strong>{lmax:.0} mm</strong><br />
    校核结论：{rec}
  </div>
"#,
                pc = vac.critical_pressure_mpa,
                pa = vac.allowable_external_pressure_mpa,
                lmax = vac.max_unsupported_length_mm,
                rec = html_escape(&vac.recommendation),
            );
        }

        if let Some(tw) = &rep.tower_wind {
            let tcls = if tw.passed { "ok" } else { "fail" };
            let ttxt = if tw.passed { "风震校核合格" } else { "风震超限" };
            let _ = write!(
                h,
                r#"  <h2>塔式容器风载荷、抗震及裙座/地脚螺栓校核（{std}）</h2>
  <div class="note-box">
    <span class="badge {tcls}">{ttxt}</span>&nbsp;
    控制工况：<strong>{gcase}</strong> &nbsp;|&nbsp;
    底部风弯矩 Mw：<strong>{mw:.1} kN·m</strong> &nbsp;|&nbsp;
    地震弯矩 Me：<strong>{me:.1} kN·m</strong> &nbsp;|&nbsp;
    控制弯矩 Mmax：<strong>{mmax:.1} kN·m</strong><br />
    裙座底压应力：<strong>{sc:.1} / {sa:.1} MPa</strong> &nbsp;|&nbsp;
    裙座-封头焊缝压应力：<strong>{st_top:.1} / {sa_top:.1} MPa</strong>（Mtop={mtop:.1} kN·m）<br />
    地脚螺栓拉应力：<strong>{sb:.1} / {sba:.1} MPa</strong> &nbsp;|&nbsp;
    混凝土基础承压：<strong>{fc:.2} / {fca:.1} MPa</strong> &nbsp;|&nbsp;
    基础环厚：<strong>{br_t:.0} mm</strong>（最小需 {br_min:.1} mm）<br />
    {note}
  </div>
"#,
                std = html_escape(&tw.standard),
                gcase = html_escape(&tw.governing_case),
                mw = tw.wind_base_moment_knm,
                me = tw.seismic_base_moment_knm,
                mmax = tw.governing_moment_knm,
                sc = tw.skirt_compressive_stress_mpa,
                sa = tw.skirt_allowable_stress_mpa,
                st_top = tw.skirt_top_stress_mpa,
                sa_top = tw.skirt_top_allowable_mpa,
                mtop = tw.skirt_top_moment_knm,
                sb = tw.anchor_bolt_stress_mpa,
                sba = tw.bolt_allowable_stress_mpa,
                fc = tw.foundation_bearing_stress_mpa,
                fca = tw.concrete_allowable_bearing_mpa,
                br_t = tw.base_ring_thickness_mm,
                br_min = tw.base_ring_min_thickness_mm,
                note = html_escape(&tw.note),
            );
            if let Some(chk) = &tw.chair_check {
                let _ = writeln!(
                    h,
                    r#"  <div class="note-box">地脚螺栓座校核（NB/T 47041-2014 7.13.3 / 7.13.4）：筋板压应力 σ_G = <strong>{sg:.1} / [σ]_c {sga:.1} MPa</strong>（λ = {lam:.1}，λ_c = {lamc:.1}），{rl}；{cap}盖板最大应力 σ_z = <strong>{sz:.1} / {sza:.1} MPa</strong>，{cl}。</div>
"#,
                    sg = chk.rib_stress_mpa,
                    sga = chk.rib_allowable_mpa,
                    lam = chk.rib_slenderness,
                    lamc = chk.rib_critical_slenderness,
                    rl = if chk.rib_passed { "合格" } else { "超限" },
                    cap = if chk.is_ring_cap { "环形" } else { "分块" },
                    sz = chk.cap_stress_mpa,
                    sza = chk.cap_allowable_mpa,
                    cl = if chk.cap_passed { "合格" } else { "超限" },
                );
            }
        }

        h.push_str(
            r#"  <h2>三、受压主构件壁厚与 MAWP 逐件强度校核（GB/T 150.3-2024）</h2>
  <table>
    <thead>
      <tr>
        <th>构件名称</th><th>类型</th><th>材料牌号</th><th class="num">直径(mm)</th>
        <th class="num">[σ]^t(MPa)</th><th class="num">计算δ(mm)</th><th class="num">名义δn(mm)</th>
        <th class="num">有效δe(mm)</th><th class="num">推荐δn(mm)</th><th class="num">MAWP(MPa)</th>
        <th class="ctr">结论</th><th>公式与依据标准</th>
      </tr>
    </thead>
    <tbody>
"#,
        );
        for c in &rep.components {
            let (cls, lbl) = if c.passed { ("ok", "合格") } else { ("fail", "不合格") };
            let _ = write!(
                h,
                r#"      <tr>
        <td><strong>{n}</strong></td><td>{ty}</td><td>{mat}<br /><span style="color:#64748b;font-size:10px">{mstd}</span></td>
        <td class="num">{d:.0}</td><td class="num">{st:.1}</td><td class="num">{calc:.2}</td>
        <td class="num">{nom:.1}</td><td class="num">{eff:.2}</td><td class="num">{rec:.0}</td>
        <td class="num">{mawp:.3}</td><td class="ctr"><span class="badge {cls}">{lbl}</span></td>
        <td>{fnote}<br /><span style="color:#64748b;font-size:10px">{basis}</span></td>
      </tr>
"#,
                n = html_escape(&c.name),
                ty = html_escape(&c.component_type),
                mat = html_escape(&c.material),
                mstd = html_escape(&c.material_standard),
                d = c.calc_diameter_mm,
                st = c.allowable_stress_mpa,
                calc = c.calculated_thickness_mm,
                nom = c.nominal_thickness_mm,
                eff = c.effective_thickness_mm,
                rec = c.recommended_nominal_mm,
                mawp = c.mawp_mpa,
                cls = cls,
                lbl = lbl,
                fnote = html_escape(&c.formula_note),
                basis = html_escape(&c.standard_basis),
            );
        }
        h.push_str("    </tbody>\n  </table>\n");

        if !rep.nozzle_checks.is_empty() {
            h.push_str(
                r#"  <h2>四、管口开孔补强等面积法校核（GB/T 150.3-2024 第 6 章）</h2>
  <table>
    <thead>
      <tr>
        <th>管口位号</th><th>母壳体</th><th class="num">DN(mm)</th><th class="ctr">补强圈</th>
        <th class="num">需补强A(mm²)</th><th class="num">A1(mm²)</th><th class="num">A2(mm²)</th>
        <th class="num">A3(mm²)</th><th class="num">Ae(mm²)</th><th class="num">总有效(mm²)</th>
        <th class="ctr">结论</th><th>说明与依据标准</th>
      </tr>
    </thead>
    <tbody>
"#,
            );
            for n in &rep.nozzle_checks {
                let (cls, lbl) = if n.passed { ("ok", "合格") } else { ("fail", "需补强") };
                let _ = write!(
                    h,
                    r#"      <tr>
        <td><strong>{tag}</strong></td><td>{par}</td><td class="num">{dn:.0}</td>
        <td class="ctr">{rp}</td><td class="num">{req:.1}</td><td class="num">{a1:.1}</td>
        <td class="num">{a2:.1}</td><td class="num">{a3:.1}</td><td class="num">{ae:.1}</td>
        <td class="num"><strong>{av:.1}</strong></td><td class="ctr"><span class="badge {cls}">{lbl}</span></td>
        <td>{note}<br /><span style="color:#64748b;font-size:10px">{basis}</span></td>
      </tr>
"#,
                    tag = html_escape(&n.nozzle_tag),
                    par = html_escape(&n.parent_name),
                    dn = n.dn_mm,
                    rp = if n.has_repad { "有" } else { "无" },
                    req = n.required_area_mm2,
                    a1 = n.shell_excess_a1_mm2,
                    a2 = n.nozzle_excess_a2_mm2,
                    a3 = n.weld_area_a3_mm2,
                    ae = n.repad_area_ae_mm2,
                    av = n.available_area_mm2,
                    cls = cls,
                    lbl = lbl,
                    note = html_escape(&n.note),
                    basis = html_escape(&n.standard_basis),
                );
            }
            h.push_str("    </tbody>\n  </table>\n");
        }

        if !rep.validation_issues.is_empty() {
            h.push_str("  <h2>五、工程与特种防腐内衬制造门禁自检</h2>\n  <div class=\"note-box\">\n");
            for issue in &rep.validation_issues {
                let _ = writeln!(
                    h,
                    "    <div>• [<strong>{sev:?}</strong>] {tag} — {title}：{msg}</div>",
                    sev = issue.severity,
                    tag = html_escape(&issue.component_tag),
                    title = html_escape(&issue.title),
                    msg = html_escape(&issue.message),
                );
            }
            h.push_str("  </div>\n");
        }

        if !rep.stiffening_rings.is_empty() {
            h.push_str(
                r#"  <h2>六、外/内压加强圈截面惯性矩实有值（I_req 判据待 GB/T 150.3-2024 原文接入）</h2>
  <div class="note-box">本节只输出截面实有惯性矩 I（与管口弹窗“截面力学实时输出”同一函数、完全同源）。GB/T 150.3-2024 对加强圈所需惯性矩 I_req 的规定尚无原文依据，故本节<b>不下合格判定</b>，接入原文后再补判据。</div>
  <table>
    <thead>
      <tr>
        <th>装配节</th><th>加强圈</th><th>型钢类型</th><th>规格型号</th><th>安装位置</th>
        <th class="num">h(mm)</th><th class="num">t(mm)</th><th class="num">实有 I(mm⁴)</th>
        <th class="num">形心C(mm)</th><th class="num">单圈重(kg)</th><th class="ctr">圈数</th>
        <th class="num">母体内径Di(mm)</th>
      </tr>
    </thead>
    <tbody>
"#,
            );
            for r in &rep.stiffening_rings {
                let _ = writeln!(
                    h,
                    "      <tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"num\">{:.0}</td><td class=\"num\">{:.0}</td><td class=\"num\">{:.0}</td><td class=\"num\">{:.1}</td><td class=\"num\">{:.1}</td><td class=\"ctr\">{}</td><td class=\"num\">{:.0}</td></tr>",
                    html_escape(&r.assembly_name),
                    html_escape(&r.name),
                    html_escape(&r.profile_kind),
                    html_escape(&r.section_model),
                    html_escape(&r.position),
                    r.height_mm,
                    r.thickness_mm,
                    r.inertia_mm4,
                    r.centroid_mm,
                    r.unit_weight_kg,
                    r.count,
                    r.parent_di_mm,
                );
            }
            h.push_str("    </tbody>\n  </table>\n");
        }

        let footer_basis = if rep.design_pressure_mpa <= 0.0 {
            "依据 NB/T 47003.1-2022 《钢制焊接常压容器》 及 NB/T 47041-2014 《塔式容器》 生成"
        } else {
            "依据 GB/T 150.1~150.4-2024 《压力容器》 及 TSG 21-2016 《固定式压力容器安全技术监察规程》 生成"
        };
        let _ = write!(
            h,
            r#"  <table class="sign-table">
    <thead>
      <tr><th>编制 / 设计</th><th>校核</th><th>审核</th><th>审定</th></tr>
    </thead>
    <tbody>
      <tr><td>签字 / 日期：</td><td>签字 / 日期：</td><td>签字 / 日期：</td><td>签字 / 日期：</td></tr>
    </tbody>
  </table>
  <div class="footer-note">
    <span>{footer_basis}</span>
    <span>PVStudio 数字化交付平台</span>
  </div>
  <div style="margin-top:6px;font-size:8pt;color:#64748b;line-height:1.45;">
    工程免责声明：本计算书基于参数化模型与工程算法自动生成，供前期方案设计与成本估算参考；正式压力容器设计与制造须由具备相应特种设备设计资质的单位依据现行国家标准及法定审图程序复核签章。
  </div>
</div>
</body>
</html>
"#,
        );
        h
    }

    /// 将 `StrengthCalcReport` 转换为高惠风格可视化公式计算书 `FormulaReport`（供 `CalculateView` 展示与导出）
    #[must_use]
    pub fn to_formula_report(rep: &StrengthCalcReport) -> crate::silo::FormulaReport {
        use crate::silo::{FormulaReport, FormulaSection, FormulaStep};

        let mut sections = Vec::new();

        // 1. TSG 21-2016 法定划类与耐压试验
        let mut reg_steps = Vec::new();
        for ch in &rep.tsg21.chambers {
            reg_steps.push(FormulaStep {
                title: format!("{} p·V 乘积（{}）", ch.chamber_name, ch.chart_id),
                symbol_lhs: "p·V".to_string(),
                symbol_rhs: "p_design · V_internal".to_string(),
                substituted_rhs: format!(
                    "{:.3} MPa × {:.3} m³ → {}",
                    ch.design_pressure_mpa, ch.volume_m3, ch.category.display_name()
                ),
                result_value: ch.pv_mpa_m3,
                unit: "MPa·m³".to_string(),
                status_ok: Some(!ch.near_boundary_warning),
            });
        }
        if !rep.pressure_test.is_atmospheric {
            let tr = &rep.test_ratio;
            reg_steps.push(FormulaStep {
                title: "试验压力比值 [σ]/[σ]^t（GB 150.1 4.7.2.2 注 2 取各元件最小值）".to_string(),
                symbol_lhs: "[σ]/[σ]^t".to_string(),
                symbol_rhs: "min(各受压元件材料比值)".to_string(),
                substituted_rhs: if tr.uncovered.is_empty() {
                    format!("已计入 {} 个元件", tr.covered.len())
                } else {
                    format!(
                        "已计入 {} 个元件；未计入：{}",
                        tr.covered.len(),
                        tr.uncovered.join("；")
                    )
                },
                result_value: tr.ratio,
                unit: String::new(),
                status_ok: Some(tr.uncovered.is_empty()),
            });
            reg_steps.push(FormulaStep {
                title: "顶部液压试验压力（GB/T 150.1-2024）".to_string(),
                symbol_lhs: "p_T".to_string(),
                symbol_rhs: format!(
                    "{:.2} · p · ([σ] / [σ]^t)",
                    rep.pressure_test.basis.hydraulic_factor()
                ),
                substituted_rhs: format!(
                    "{:.2} × {:.3} MPa × {:.3}",
                    rep.pressure_test.basis.hydraulic_factor(),
                    rep.design_pressure_mpa,
                    rep.pressure_test.stress_ratio
                ),
                result_value: rep.pressure_test.hydraulic_mpa,
                unit: "MPa".to_string(),
                status_ok: None,
            });
            if rep.pressure_test.liquid_static_head_mpa > 0.001 {
                reg_steps.push(FormulaStep {
                    title: "底部实测液压试验压力（叠加液柱静压）".to_string(),
                    symbol_lhs: "p_T,bot".to_string(),
                    symbol_rhs: "p_T + ρ·g·H / 10⁶".to_string(),
                    substituted_rhs: format!(
                        "{:.2} MPa + {:.3} MPa",
                        rep.pressure_test.hydraulic_mpa,
                        rep.pressure_test.liquid_static_head_mpa
                    ),
                    result_value: rep.pressure_test.hydraulic_bottom_mpa,
                    unit: "MPa".to_string(),
                    status_ok: None,
                });
            }
        }
        sections.push(FormulaSection {
            heading: "1 法定划类与耐压试验参数（TSG 21-2016 / GB/T 150.1-2024）".to_string(),
            steps: reg_steps,
        });

        // 2. 受压主构件壁厚与 MAWP 逐件校核
        let mut comp_steps = Vec::new();
        for c in &rep.components {
            comp_steps.push(FormulaStep {
                title: format!("{}（{}，{}）计算厚度", c.name, c.component_type, c.material),
                symbol_lhs: "δ".to_string(),
                symbol_rhs: c.formula_note.clone(),
                substituted_rhs: format!(
                    "D={:.0}mm, [σ]^t={:.1}MPa, φ={:.2} | 有效厚 δ_e={:.2}mm (名义 δ_n={:.1}mm)",
                    c.calc_diameter_mm,
                    c.allowable_stress_mpa,
                    c.joint_efficiency,
                    c.effective_thickness_mm,
                    c.nominal_thickness_mm
                ),
                result_value: c.calculated_thickness_mm,
                unit: "mm".to_string(),
                status_ok: Some(c.passed),
            });
            comp_steps.push(FormulaStep {
                title: format!("{} 最大允许工作压力", c.name),
                symbol_lhs: "MAWP".to_string(),
                symbol_rhs: "f(δ_e, [σ]^t, φ, D)".to_string(),
                substituted_rhs: format!(
                    "δ_e={:.2}mm, 推荐名义厚 δ_n≥{:.0}mm",
                    c.effective_thickness_mm, c.recommended_nominal_mm
                ),
                result_value: c.mawp_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(c.passed && c.mawp_mpa + 1e-4 >= rep.design_pressure_mpa),
            });
        }
        if !comp_steps.is_empty() {
            sections.push(FormulaSection {
                heading: "2 受压主构件壁厚与 MAWP 校核（GB/T 150.3-2024）".to_string(),
                steps: comp_steps,
            });
        }

        // 3. 管口开孔补强等面积法
        if !rep.nozzle_checks.is_empty() {
            let noz_steps = rep
                .nozzle_checks
                .iter()
                .map(|n| FormulaStep {
                    title: format!("{}（母壳体 {}，DN{:.0}）有效补强面积", n.nozzle_tag, n.parent_name, n.dn_mm),
                    symbol_lhs: "A_avail".to_string(),
                    symbol_rhs: "A_1 + A_2 + A_3 + A_e".to_string(),
                    substituted_rhs: format!(
                        "{:.1} + {:.1} + {:.1} + {:.1}  [需补强 A={:.1} mm²]",
                        n.shell_excess_a1_mm2,
                        n.nozzle_excess_a2_mm2,
                        n.weld_area_a3_mm2,
                        n.repad_area_ae_mm2,
                        n.required_area_mm2
                    ),
                    result_value: n.available_area_mm2,
                    unit: "mm²".to_string(),
                    status_ok: Some(n.passed),
                })
                .collect();
            sections.push(FormulaSection {
                heading: "3 管口开孔补强等面积法校核（GB/T 150.3-2024 第 6 章）".to_string(),
                steps: noz_steps,
            });
        }

        // 4. 外压全负压稳定性
        if let Some(vac) = &rep.vacuum_check {
            sections.push(FormulaSection {
                heading: "4 主壳体全负压 (-0.1 MPa) 外压稳定性校核".to_string(),
                steps: vec![FormulaStep {
                    title: "许用外压校核".to_string(),
                    symbol_lhs: "[p]".to_string(),
                    symbol_rhs: "p_cr / 3.0".to_string(),
                    substituted_rhs: format!(
                        "{:.3} MPa / 3.0  [最大无支撑长 {:.0} mm]",
                        vac.critical_pressure_mpa, vac.max_unsupported_length_mm
                    ),
                    result_value: vac.allowable_external_pressure_mpa,
                    unit: "MPa".to_string(),
                    status_ok: Some(vac.is_stable),
                }],
            });
        }

        // 6. 外/内压加强圈截面惯性矩（只输出实有值，不下合格判定）
        if !rep.stiffening_rings.is_empty() {
            let ring_steps = rep
                .stiffening_rings
                .iter()
                .map(|r| FormulaStep {
                    title: format!(
                        "{}（{}{}，{}圈）实有惯性矩",
                        r.name,
                        if r.section_model.is_empty() { r.profile_kind.clone() } else { r.section_model.clone() },
                        if r.section_model.is_empty() { String::new() } else { format!(" {}", r.position) },
                        r.count
                    ),
                    symbol_lhs: "I".to_string(),
                    symbol_rhs: "f(型钢截面, h, t)（pv-model 单一真源，与管口弹窗同源）".to_string(),
                    substituted_rhs: format!(
                        "h={:.0}mm, t={:.0}mm, C={:.1}mm, 单圈 {:.1}kg, Di={:.0}mm",
                        r.height_mm, r.thickness_mm, r.centroid_mm, r.unit_weight_kg, r.parent_di_mm
                    ),
                    result_value: r.inertia_mm4,
                    unit: "mm4".to_string(),
                    // GB/T 150.3-2024 所需惯性矩 I_req 判据尚无原文依据，禁止臆造合格结论
                    status_ok: None,
                })
                .collect();
            sections.push(FormulaSection {
                heading: "6 外/内压加强圈截面惯性矩实有值（I_req 判据待 GB/T 150.3-2024 原文接入）".to_string(),
                steps: ring_steps,
            });
        }

        // 5. 塔器风载荷与抗震校核
        if let Some(tw) = &rep.tower_wind {
            let mut tower_steps = vec![
                    FormulaStep {
                        title: format!("底部控制组合弯矩（{}）", tw.governing_case),
                        symbol_lhs: "M_max".to_string(),
                        symbol_rhs: "max(M_w, M_e)".to_string(),
                        substituted_rhs: format!(
                            "Mw={:.1} kN·m, Me={:.1} kN·m",
                            tw.wind_base_moment_knm, tw.seismic_base_moment_knm
                        ),
                        result_value: tw.governing_moment_knm,
                        unit: "kN·m".to_string(),
                        status_ok: None,
                    },
                    FormulaStep {
                        title: "裙座底截面轴向压应力".to_string(),
                        symbol_lhs: "σ_skirt".to_string(),
                        symbol_rhs: "M_max / W_skirt + W_op / A_skirt".to_string(),
                        substituted_rhs: format!(
                            "许用压应力 [σ]_c = {:.1} MPa",
                            tw.skirt_allowable_stress_mpa
                        ),
                        result_value: tw.skirt_compressive_stress_mpa,
                        unit: "MPa".to_string(),
                        status_ok: Some(tw.skirt_passed),
                    },
                    FormulaStep {
                        title: "地脚螺栓最大拉应力".to_string(),
                        symbol_lhs: "σ_bolt".to_string(),
                        symbol_rhs: "F_b,max / A_root".to_string(),
                        substituted_rhs: format!(
                            "最大拉力 {:.1} kN，许用拉应力 {:.1} MPa",
                            tw.anchor_bolt_tension_kn, tw.bolt_allowable_stress_mpa
                        ),
                        result_value: tw.anchor_bolt_stress_mpa,
                        unit: "MPa".to_string(),
                        status_ok: Some(tw.bolts_passed),
                    },
                    FormulaStep {
                        title: "基础环最小所需厚度".to_string(),
                        symbol_lhs: "δ_base,min".to_string(),
                        symbol_rhs: "f(σ_concrete, a_cantilever)".to_string(),
                        substituted_rhs: format!(
                            "实取 δ_base={:.0}mm，基础承压 {:.2}/{:.1} MPa",
                            tw.base_ring_thickness_mm,
                            tw.foundation_bearing_stress_mpa,
                            tw.concrete_allowable_bearing_mpa
                        ),
                        result_value: tw.base_ring_min_thickness_mm,
                        unit: "mm".to_string(),
                        status_ok: Some(tw.base_ring_passed && tw.foundation_passed),
                    },
            ];
            // 地脚螺栓座筋板 / 盖板校核（NB/T 47041-2014 7.13.3 / 7.13.4）
            if let Some(chk) = &tw.chair_check {
                tower_steps.push(FormulaStep {
                    title: "地脚螺栓座筋板压应力（NB/T 47041-2014 式 (93)~(95)）".to_string(),
                    symbol_lhs: "σ_G".to_string(),
                    symbol_rhs: "F1 / (n1·δ_G·l2')".to_string(),
                    substituted_rhs: format!(
                        "λ = {:.1}，λ_c = {:.1}，[σ]_c = {:.1} MPa",
                        chk.rib_slenderness, chk.rib_critical_slenderness, chk.rib_allowable_mpa
                    ),
                    result_value: chk.rib_stress_mpa,
                    unit: "MPa".to_string(),
                    status_ok: Some(chk.rib_passed),
                });
                tower_steps.push(FormulaStep {
                    title: "地脚螺栓座盖板最大应力（式 (96)~(99)）".to_string(),
                    symbol_lhs: "σ_z".to_string(),
                    symbol_rhs: "k·F1·l3' / [(l2' − d3)·δ_c² (+ (l4' − d2)·δ_z²)]".to_string(),
                    substituted_rhs: format!(
                        "{}盖板，[σ]_cap = {:.1} MPa",
                        if chk.is_ring_cap { "环形（k=3/4）" } else { "分块（k=1）" },
                        chk.cap_allowable_mpa
                    ),
                    result_value: chk.cap_stress_mpa,
                    unit: "MPa".to_string(),
                    status_ok: Some(chk.cap_passed),
                });
            }
            sections.push(FormulaSection {
                heading: format!("5 塔式容器风载与抗震校核（{}）", tw.standard),
                steps: tower_steps,
            });
        }

        if !rep.unchecked_components.is_empty() {
            let unchecked_steps = rep
                .unchecked_components
                .iter()
                .map(|item| FormulaStep {
                    title: "未纳入强度校核的受压元件".to_string(),
                    symbol_lhs: "未校核".to_string(),
                    symbol_rhs: "须按 SW6 等另行校核".to_string(),
                    substituted_rhs: item.clone(),
                    result_value: 0.0,
                    unit: String::new(),
                    status_ok: None,
                })
                .collect();
            sections.push(FormulaSection {
                heading: "未纳入强度校核的受压元件（须另行校核）".to_string(),
                steps: unchecked_steps,
            });
        }

        FormulaReport {
            title: format!("压力容器强度校核公式计算书 — {} ({})", rep.equipment_tag, rep.equipment_name),
            standard_ref: format!("{} / TSG 21-2016", rep.design_code),
            summary_line: format!(
                "{} | 设计条件 {:.3} MPa / {:.1} ℃ | C2={:.1} mm | φ={:.2} | 结论: {}",
                rep.tsg21.category_name,
                rep.design_pressure_mpa,
                rep.design_temp_c,
                rep.corrosion_allowance_mm,
                rep.weld_joint_efficiency,
                if !rep.all_passed {
                    if rep.unchecked_components.is_empty() {
                        "存在不合格项".to_string()
                    } else {
                        format!(
                            "存在不合格项，另有 {} 个受压元件未校核",
                            rep.unchecked_components.len()
                        )
                    }
                } else if rep.unchecked_components.is_empty() {
                    "全部合格".to_string()
                } else if rep.components.is_empty() {
                    format!(
                        "无已校核受压主件，{} 个受压元件未校核",
                        rep.unchecked_components.len()
                    )
                } else {
                    format!("已校核项合格，{} 个受压元件未校核", rep.unchecked_components.len())
                }
            ),
            sections,
        }
    }
}

/// 构造螺栓座校输入所需的裙座几何（避免入参超过 clippy 上限）
struct SkirtDimsForChair {
    bottom_diameter_mm: f64,
    thickness_mm: f64,
    base_ring_od_mm: f64,
    base_ring_thickness_mm: f64,
    anchor_bolt_count: u32,
    anchor_bolt_circle_mm: f64,
    bolt_d_mm: f64,
}

/// 螺栓座材料属性（设计温度下）
struct ChairMaterialProps {
    allowable_stress_mpa: f64,
    elastic_modulus_mpa: f64,
}

/// 由裙座螺栓座配置构造 NB/T 47041-2014 图 21 的几何与材料输入。
///
/// 派生尺寸（筋板径向宽度、筋板切向间距）取自 `pv_model::skirt_chair_steel`——与 3D 内核
/// 同一真源；筋板长度 lk 取筋板高度（与 3D 建模一致）；单螺栓筋板数 n1 取 2（与内核每螺栓
/// 两块筋板一致）。材料许用应力与弹性模量取自裙座材料（螺栓座通常同材质）。
fn build_chair_geometry_input(
    skirt: &SkirtDimsForChair,
    chair_spec: &pv_model::SkirtChairSpec,
    material: &ChairMaterialProps,
) -> Option<crate::tower_wind::ChairGeometryInput> {
    use crate::tower_wind::ChairGeometryInput;
    let kind = chair_spec.chair_type.trim();
    if kind.is_empty() || kind == "单环板" || material.allowable_stress_mpa <= 0.0 {
        return None;
    }
    let skirt_od_mm = skirt.bottom_diameter_mm + 2.0 * skirt.thickness_mm;
    let steel = pv_model::skirt_chair_steel(
        skirt.bottom_diameter_mm,
        skirt_od_mm,
        skirt.base_ring_od_mm,
        skirt.base_ring_thickness_mm,
        skirt.anchor_bolt_count,
        skirt.anchor_bolt_circle_mm,
        chair_spec,
    )?;
    Some(ChairGeometryInput {
        rib_length_mm: steel.rib_height_mm,
        rib_width_mm: steel.rib_width_mm,
        rib_thickness_mm: steel.rib_thickness_mm,
        rib_inner_spacing_mm: (2.0 * steel.rib_half_span_mm - steel.rib_thickness_mm).max(10.0),
        // 垫板宽度与 BOM 行同一估算口径（螺栓直径 ×2.4，最小 75），3D 未建垫板
        pad_width_mm: (skirt.bolt_d_mm * 2.4).max(75.0),
        pad_thickness_mm: chair_spec.pad_thickness_mm.clamp(8.0, 50.0),
        cap_thickness_mm: steel.cap_thickness_mm,
        ribs_per_bolt: 2,
        is_ring_cap: steel.is_ring_cap,
        has_pad: true,
        rib_allowable_stress_mpa: material.allowable_stress_mpa,
        cap_allowable_stress_mpa: material.allowable_stress_mpa,
        elastic_modulus_mpa: material.elastic_modulus_mpa,
        bolt_nominal_d_mm: skirt.bolt_d_mm,
    })
}

/// 对带裙座的立式塔式容器自动组装 NB/T 47041-2014 风载与抗震输入并执行校核
fn evaluate_tower_wind_if_applicable(
    doc: &PvDocument,
    temp_c: f64,
) -> Option<TowerWindSeismicResult> {
    use std::f64::consts::PI;

    let ap = doc
        .assemblies
        .iter()
        .find(|a| a.orientation == Orientation::Vertical)?;

    let skirt_mc = ap
        .main_chain
        .iter()
        .find(|mc| matches!(mc.kind, MainComponentKind::Skirt { .. }))?;

    let MainComponentKind::Skirt {
        bottom_diameter_mm,
        thickness_mm: skirt_thk,
        height_mm: skirt_h,
        base_ring_od_mm,
        base_ring_thickness_mm,
        anchor_bolt_count,
        anchor_bolt_size,
        anchor_bolt_circle_mm,
        chair_spec,
        ..
    } = &skirt_mc.kind
    else {
        return None;
    };

    let (shell_id_mm, shell_thickness_mm) = ap
        .main_chain
        .iter()
        .find_map(|mc| match mc.kind {
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                ..
            } => Some((inner_diameter_mm, thickness_mm)),
            _ => None,
        })
        .unwrap_or((*bottom_diameter_mm, *skirt_thk));

    // 累计塔体总高（排除套入裙座的下封头重复高度）并按主构件 + 全部附属件明细计算空塔质量
    let mut total_height_mm = 0.0_f64;
    let mut main_mass_kg = 0.0_f64;
    let mut attachment_mass_kg = 0.0_f64;
    let mut has_tower_internals = false;
    for (idx, mc) in ap.main_chain.iter().enumerate() {
        let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
        let nested = pv_model::is_skirt_nested_bottom_head(prev, mc);
        if !nested {
            total_height_mm += mc.kind.axial_advance_mm();
        }
        let rho = if mc.density_kg_m3 > 100.0 { mc.density_kg_m3 } else { 7850.0 };
        main_mass_kg += match &mc.kind {
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            } => {
                let d_m = (inner_diameter_mm + thickness_mm) / 1000.0;
                PI * d_m * (length_mm / 1000.0) * (thickness_mm / 1000.0) * rho
            }
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                straight_flange_mm,
                ..
            } => {
                let di_m = inner_diameter_mm / 1000.0;
                let t_m = thickness_mm / 1000.0;
                let area_m2 =
                    1.084 * PI * 0.25 * di_m * di_m + PI * di_m * (straight_flange_mm / 1000.0);
                area_m2 * t_m * rho
            }
            MainComponentKind::SphericalDishedHead {
                inner_diameter_mm,
                thickness_mm,
                straight_flange_mm,
                ..
            } => {
                let di_m = inner_diameter_mm / 1000.0;
                let t_m = thickness_mm / 1000.0;
                let area_m2 =
                    1.25 * PI * 0.25 * di_m * di_m + PI * di_m * (straight_flange_mm / 1000.0);
                area_m2 * t_m * rho
            }
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            } => {
                let r1 = d1_mm * 0.5 / 1000.0;
                let r2 = d2_mm * 0.5 / 1000.0;
                let slant = (r1 - r2).hypot(length_mm / 1000.0);
                PI * (r1 + r2) * slant * (thickness_mm / 1000.0) * rho
            }
            MainComponentKind::Skirt {
                top_diameter_mm,
                bottom_diameter_mm,
                thickness_mm,
                height_mm,
                base_ring_od_mm: br_od,
                base_ring_thickness_mm: br_thk,
                ..
            } => {
                let d_avg_m = (top_diameter_mm + bottom_diameter_mm) * 0.5 / 1000.0;
                let shell_kg = PI * d_avg_m * (height_mm / 1000.0) * (thickness_mm / 1000.0) * rho;
                let br_kg = if *br_od > *bottom_diameter_mm && *br_thk > 0.0 {
                    let br_id = (bottom_diameter_mm - 240.0).max(100.0);
                    let area_m2 = PI * 0.25 * (br_od * br_od - br_id * br_id) / 1.0e6;
                    area_m2 * (br_thk / 1000.0) * rho
                } else {
                    0.0
                };
                shell_kg + br_kg
            }
            MainComponentKind::EquipmentFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                height_mm,
                ..
            } => {
                let area_m2 = PI
                    * 0.25
                    * (outer_diameter_mm * outer_diameter_mm - inner_diameter_mm * inner_diameter_mm)
                    / 1.0e6;
                area_m2 * (height_mm / 1000.0) * 0.55 * rho
            }
            MainComponentKind::FlatCover {
                outer_diameter_mm,
                thickness_mm,
            } => {
                PI * 0.25 * (outer_diameter_mm / 1000.0).powi(2) * (thickness_mm / 1000.0) * rho
            }
            _ => {
                let d_m = mc.kind.end_diameter_mm() / 1000.0;
                let h_m = mc.kind.axial_advance_mm() / 1000.0;
                PI * d_m * h_m * 0.010 * rho
            }
        };

        let parent_d_mm = mc.kind.end_diameter_mm().max(shell_id_mm);
        for att in &mc.attachments {
            let a_rho = if att.density_kg_m3 > 100.0 { att.density_kg_m3 } else { 7850.0 };
            attachment_mass_kg += match &att.kind {
                AttachmentKind::Nozzle {
                    dn_mm,
                    projection_mm,
                    wall_thickness_mm,
                    has_repad,
                    ..
                } => {
                    let len_m = (projection_mm - parent_d_mm * 0.5).max(150.0) / 1000.0;
                    let pipe_kg =
                        PI * (dn_mm / 1000.0) * (wall_thickness_mm / 1000.0) * len_m * a_rho;
                    pipe_kg * if *has_repad { 1.8 } else { 1.45 }
                }
                AttachmentKind::Platform {
                    sweep_angle_deg,
                    width_mm,
                    ..
                } => {
                    let sweep_rad = sweep_angle_deg.clamp(15.0, 360.0).to_radians();
                    let r_mid_m = (parent_d_mm * 0.5 + width_mm * 0.5) / 1000.0;
                    sweep_rad * r_mid_m * (width_mm / 1000.0) * 65.0
                }
                AttachmentKind::Ladder {
                    start_elevation_mm,
                    end_elevation_mm,
                    is_spiral,
                    has_safety_cage,
                    ..
                } => {
                    let h_m = (end_elevation_mm - start_elevation_mm).abs() / 1000.0;
                    let kg_per_m = if *is_spiral {
                        55.0
                    } else if *has_safety_cage {
                        35.0
                    } else {
                        22.0
                    };
                    h_m * kg_per_m
                }
                AttachmentKind::StiffeningRing {
                    height_mm,
                    thickness_mm,
                    section,
                    ..
                } => section.ring_weight_kg(parent_d_mm, *height_mm, *thickness_mm, a_rho),
                AttachmentKind::InsulationSupportRing {
                    ring_count,
                    ring_width_mm,
                    ring_thickness_mm,
                    ..
                } => {
                    let d_m = (parent_d_mm + ring_width_mm) / 1000.0;
                    f64::from(*ring_count)
                        * PI
                        * d_m
                        * (ring_width_mm / 1000.0)
                        * (ring_thickness_mm / 1000.0)
                        * a_rho
                }
                AttachmentKind::HelicalStrake {
                    height_mm,
                    pitch_mm,
                    starts,
                    width_mm,
                    thickness_mm,
                    ..
                } => {
                    let turns = (height_mm / pitch_mm.max(500.0)).max(0.25);
                    let turn_len_m = (PI * parent_d_mm).hypot(*pitch_mm) / 1000.0;
                    f64::from(*starts)
                        * turns
                        * turn_len_m
                        * (width_mm / 1000.0)
                        * (thickness_mm / 1000.0)
                        * a_rho
                }
                AttachmentKind::TowerInternal {
                    internal_kind,
                    layer_count,
                    layer_thickness_mm,
                    diameter_mm,
                    ..
                } => {
                    has_tower_internals = true;
                    let area_m2 = PI * 0.25 * (diameter_mm / 1000.0).powi(2);
                    let unit_kg_m2 = match internal_kind {
                        pv_model::TowerInternalKind::MeshDemister => 80.0,
                        pv_model::TowerInternalKind::StructuredPacking => {
                            (layer_thickness_mm / 1000.0).max(0.3) * 180.0
                        }
                        pv_model::TowerInternalKind::SieveTray => 55.0,
                    };
                    f64::from(*layer_count) * area_m2 * unit_kg_m2
                }
                AttachmentKind::LiftingLug {
                    count,
                    rated_load_ton,
                    ..
                } => f64::from(*count) * (rated_load_ton * 12.0).max(25.0),
                AttachmentKind::Handhole { dn_mm, .. }
                | AttachmentKind::SightGlass { dn_mm, .. }
                | AttachmentKind::SafetyReliefDevice { dn_mm, .. }
                | AttachmentKind::BreatherAndArrestor { dn_mm, .. }
                | AttachmentKind::DrainAndVentSet { dn_mm, .. } => (dn_mm * 0.18).max(12.0),
                AttachmentKind::LevelGauge {
                    center_distance_mm, ..
                } => 18.0 + (center_distance_mm / 1000.0) * 12.0,
                AttachmentKind::InternalBaffleOrPipe {
                    size_mm,
                    thickness_mm,
                    ..
                } => (size_mm / 1000.0).powi(2) * (thickness_mm / 1000.0) * a_rho * 1.4,
                AttachmentKind::CathodicAnode {
                    count,
                    unit_weight_kg,
                    ..
                } => f64::from(*count) * unit_weight_kg,
                AttachmentKind::AgitatorAssembly {
                    motor_power_kw,
                    shaft_length_mm,
                    ..
                } => 120.0 + motor_power_kw * 18.0 + (shaft_length_mm / 1000.0) * 35.0,
                AttachmentKind::NameplateAndGround { .. } => 8.0,
                _ => 30.0,
            };
        }
    }

    // 叠加特种防腐内衬质量
    let lining_mass_kg =
        if doc.lining.kind != pv_model::LiningKind::None && doc.lining.thickness_mm > 0.0 {
            let lining_area = crate::evaluate_document_lining_area(doc);
            lining_area.total_net_area_m2
                * (doc.lining.thickness_mm / 1000.0)
                * doc.lining.kind.density_kg_m3()
        } else {
            0.0
        };

    let parse_first_f64 = |s: &str| -> Option<f64> {
        let mut buf = String::new();
        for ch in s.chars() {
            if ch.is_ascii_digit() || ch == '.' {
                buf.push(ch);
            } else if !buf.is_empty() {
                break;
            }
        }
        buf.parse::<f64>().ok()
    };

    let normalize_wind_pressure_pa = |raw: f64| -> f64 {
        // 兼容以 kN/m² 输入的风压（如 0.55 kN/m² -> 550 Pa）
        if raw > 0.0 && raw < 10.0 {
            raw * 1000.0
        } else {
            raw
        }
    };

    let basic_wind_pressure_pa = doc
        .meta
        .extra_params
        .get("基本风压Po(Pa)")
        .and_then(|s| parse_first_f64(s))
        .or_else(|| {
            doc.meta
                .extra_params
                .get("BASEWINDPRESSURE")
                .and_then(|s| parse_first_f64(s))
        })
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(normalize_wind_pressure_pa)
        .unwrap_or(550.0);
    let insulation_thickness_mm = doc
        .meta
        .extra_params
        .get("保温层厚度(mm)")
        .and_then(|s| parse_first_f64(s))
        .or_else(|| {
            doc.meta
                .extra_params
                .get("insuthicknessA")
                .and_then(|s| parse_first_f64(s))
        })
        .or_else(|| {
            doc.meta
                .extra_params
                .get("InsulationLayerA")
                .and_then(|s| parse_first_f64(s))
                // 高惠原生 InsulationLayerA 常为 "0"/"1" 布尔开关，仅 ≥10 时视作毫米厚度
                .filter(|&v| v >= 10.0)
        })
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.0);
    let (seismic_intensity_deg, seismic_accel_g) = doc
        .meta
        .extra_params
        .get("抗震设防烈度")
        .or_else(|| doc.meta.extra_params.get("SEISMICINTENSITY"))
        .map(|s| {
            let trimmed = s.trim();
            if trimmed.contains("不设防")
                || trimmed.contains("不考虑")
                || trimmed == "无"
                || parse_first_f64(trimmed).is_some_and(|v| v <= 0.0)
            {
                return (0_u8, 0.0_f64);
            }
            let deg = parse_first_f64(trimmed).map_or(7, |v| (v.round() as u8).clamp(6, 9));
            let accel = if trimmed.contains("0.30") || trimmed.contains("0.3g") {
                0.30
            } else if trimmed.contains("0.20") || trimmed.contains("0.2g") {
                0.20
            } else if trimmed.contains("0.15") {
                0.15
            } else if trimmed.contains("0.10") || trimmed.contains("0.1g") {
                0.10
            } else if trimmed.contains("0.05") {
                0.05
            } else {
                match deg {
                    9 => 0.40,
                    8 => 0.20,
                    7 => 0.10,
                    _ => 0.05,
                }
            };
            (deg, accel)
        })
        .unwrap_or((7, 0.10));
    let site_class: u8 = doc
        .meta
        .extra_params
        .get("场地类别")
        .or_else(|| doc.meta.extra_params.get("siteclass"))
        .map(|s| {
            let t = s.trim();
            if t.contains('Ⅳ') || t.contains('4') || t.contains("IV") {
                4
            } else if t.contains('Ⅲ') || t.contains('3') || t.contains("III") {
                3
            } else if t.contains('Ⅱ') || t.contains('2') || t.contains("II") {
                2
            } else if t.contains('Ⅰ') || t.contains('1') || t.starts_with('I') {
                1
            } else {
                2
            }
        })
        .unwrap_or(2);

    // 空塔质量（主壳体 + 全部附属件 + 内衬 + 5% 焊缝/紧固件裕量）
    let empty_weight_kg = ((main_mass_kg + attachment_mass_kg + lining_mass_kg) * 1.05).max(2000.0);
    // 保温层质量（按岩棉/硅酸铝 + 铝皮外护 120 kg/m³ 估算）
    let insulation_mass_kg = if insulation_thickness_mm > 0.0 {
        let d_ins_m = (shell_id_mm + 2.0 * shell_thickness_mm + insulation_thickness_mm) / 1000.0;
        let h_body_m = (total_height_mm - *skirt_h).max(1000.0) / 1000.0;
        PI * d_ins_m * h_body_m * (insulation_thickness_mm / 1000.0) * 120.0
    } else {
        0.0
    };
    // 操作介质质量：基于真实几何内腔容积，区分气液/喷淋/塔盘塔（12% 塔底液封+持液）与满液立式储罐（充装系数，默认 0.85）
    let (internal_vol_m3, _) = crate::document_internal_volume_and_max_di(doc);
    let medium_and_name = format!("{} {}", doc.meta.medium, doc.meta.equipment_name);
    let is_gas_or_spray_tower = has_tower_internals
        || [
            "烟气", "废气", "气体", "空气", "蒸汽", "喷淋", "洗涤", "吸收", "脱硫", "精馏",
            "解析",
        ]
        .iter()
        .any(|kw| medium_and_name.contains(kw));
    let fill_factor = doc
        .meta
        .extra_params
        .get("充装系数")
        .or_else(|| doc.meta.extra_params.get("fillfactorA"))
        .and_then(|s| parse_first_f64(s))
        .map_or(0.85, |v| v.clamp(0.1, 1.0));
    let holdup_ratio = if is_gas_or_spray_tower { 0.12 } else { fill_factor };
    let fluid_rho = doc.meta.fluid_density_kg_m3.max(1000.0);
    let operating_fluid_kg = internal_vol_m3 * holdup_ratio * fluid_rho;
    let operating_weight_kg = empty_weight_kg + insulation_mass_kg + operating_fluid_kg;

    let bolt_d = parse_first_f64(anchor_bolt_size).unwrap_or(36.0).clamp(16.0, 64.0);
    let skirt_q = crate::handbook::lookup_gb150_material(&skirt_mc.material, *skirt_thk, temp_c);
    let (skirt_st, skirt_e_mpa, skirt_exact, skirt_range) = (
        skirt_q.sigma_t_mpa,
        skirt_q.elastic_modulus_mpa,
        skirt_q.exact_match,
        skirt_q.range_violation,
    );

    let input = TowerWindSeismicInput {
        shell_id_mm,
        shell_thickness_mm,
        insulation_thickness_mm,
        total_height_mm: total_height_mm.max(3000.0),
        skirt_height_mm: *skirt_h,
        skirt_od_mm: bottom_diameter_mm + 2.0 * skirt_thk,
        skirt_thickness_mm: *skirt_thk,
        basic_wind_pressure_pa,
        seismic_intensity_deg,
        seismic_accel_g,
        site_class,
        operating_weight_kg,
        empty_weight_kg,
        anchor_bolt_count: (*anchor_bolt_count).max(8),
        anchor_bolt_diameter_mm: bolt_d,
        anchor_bolt_circle_mm: if *anchor_bolt_circle_mm > *bottom_diameter_mm {
            *anchor_bolt_circle_mm
        } else {
            bottom_diameter_mm + 180.0
        },
        skirt_allowable_stress_mpa: skirt_st,
        bolt_allowable_stress_mpa: 130.0,
        base_ring_od_mm: *base_ring_od_mm,
        base_ring_thickness_mm: *base_ring_thickness_mm,
        concrete_allowable_bearing_mpa: 10.0,
        chair: build_chair_geometry_input(
            &SkirtDimsForChair {
                bottom_diameter_mm: *bottom_diameter_mm,
                thickness_mm: *skirt_thk,
                base_ring_od_mm: *base_ring_od_mm,
                base_ring_thickness_mm: *base_ring_thickness_mm,
                anchor_bolt_count: *anchor_bolt_count,
                anchor_bolt_circle_mm: *anchor_bolt_circle_mm,
                bolt_d_mm: bolt_d,
            },
            chair_spec,
            &ChairMaterialProps {
                allowable_stress_mpa: skirt_st,
                elastic_modulus_mpa: skirt_e_mpa,
            },
        ),
    };
    let mut res = TowerWindSeismicEngine::evaluate(&input);
    if !skirt_exact {
        res.skirt_passed = false;
        res.skirt_top_passed = false;
        res.passed = false;
        res.note = format!(
            "⚠ 裙座材料牌号「{}」未命中 GB/T 150.2 标准表，禁止静默按默认钢种放行（待核实许用应力 TBD）；{}",
            skirt_mc.material, res.note
        );
    } else if let Some(reason) = &skirt_range {
        res.skirt_passed = false;
        res.skirt_top_passed = false;
        res.passed = false;
        res.note = format!(
            "⚠ 裙座材料「{}」：{reason}，风震校核结论不成立；{}",
            skirt_mc.material, res.note
        );
    }
    Some(res)
}


fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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

            let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
            assert!(html.contains("@page"));
            assert!(html.contains("编制 / 设计"));
            assert!(html.contains("TSG 21-2016 《固定式压力容器安全技术监察规程》"));
        }
    }

    #[test]
    fn stiffening_ring_inertia_reports_actual_value_only() {
        // V-1101（外加强圈1：h=95, t=14, 扁钢）与 S-401（仓壁加强圈：h=120, t=12, 扁钢）
        // 应各自产出一行实有惯性矩；扁钢 I = t·h³/12，可手算复核
        let mut found = 0;
        for doc in [presets::preset_v1101_vertical_ptfe_tank(), presets::preset_s401_industrial_silo()] {
            let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
            assert!(
                !rep.stiffening_rings.is_empty(),
                "{} 应记录加强圈实有惯性矩",
                doc.meta.equipment_tag
            );
            for r in &rep.stiffening_rings {
                found += 1;
                assert!(r.inertia_mm4 > 0.0, "实有惯性矩必须为正");
                assert_eq!(r.profile_kind, "扁钢");
                assert!(!r.position.is_empty());
                // 扁钢：I = t·h³/12
                let expected = r.thickness_mm * r.height_mm.powi(3) / 12.0;
                assert!(
                    (r.inertia_mm4 - expected).abs() < 1e-6 * expected.max(1.0),
                    "{} 实有 I={:.0} 与手算 {:.0} 不符",
                    r.name,
                    r.inertia_mm4,
                    expected
                );
                // 与管口弹窗同一函数：形心距取 h/2
                assert!((r.centroid_mm - r.height_mm * 0.5).abs() < 1e-6);
                assert!(r.count >= 1);
            }
            // 报告书三处输出都要带这一节，且不得出现“合格/不合格”字样（无 I_req 判据）
            let md = StrengthReportEngine::to_markdown(&rep);
            assert!(md.contains("七、外/内压加强圈截面惯性矩实有值"));
            assert!(md.contains("I_req 判据待 GB/T 150.3-2024 原文接入"));
            assert!(md.contains(&r_name_of(&rep)));
            let csv = StrengthReportEngine::to_csv(&rep);
            assert!(csv.contains("实有惯性矩I(mm4)"));
            assert!(csv.contains("仅实有值(I_req待标准原文)"));
            let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
            assert!(html.contains("六、外/内压加强圈截面惯性矩实有值"));
            // 可视化公式视图（CalculateView）也应带上这一节
            let fr = StrengthReportEngine::to_formula_report(&rep);
            assert!(fr.sections.iter().any(|sec| sec.heading.contains("加强圈截面惯性矩")));
        }
        assert!(found >= 2, "至少两个预设应产出加强圈行，实际 {found}");
    }

    /// 取报告里第一个加强圈名称（供断言用）
    fn r_name_of(rep: &StrengthCalcReport) -> String {
        rep.stiffening_rings
            .first()
            .map(|r| r.name.clone())
            .unwrap_or_default()
    }

    #[test]
    fn chair_rib_cap_check_reaches_all_four_exports() {
        // Y-101 塔器（圈座螺栓座）应产出筋板/盖板校核，且四种输出都能看到
        let doc = presets::preset_y101_spray_tower();
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        let Some(tw) = &rep.tower_wind else {
            return;
        };
        assert!(tw.chair_check.is_some(), "Y-101 带圈座螺栓座，应有筋板/盖板校核");
        let Some(chk) = &tw.chair_check else {
            return;
        };
        assert!(chk.bolt_tension_n > 0.0);
        assert!(chk.rib_stress_mpa > 0.0 && chk.cap_stress_mpa > 0.0);
        assert!(chk.is_ring_cap, "Y-101 默认圈座");
        // 与内核派生尺寸一致：筋板截面积 = n1·δ_G·l2' = 2×16×150
        assert!((chk.rib_stress_mpa - chk.bolt_tension_n / 4800.0).abs() < 1e-6);

        let md = StrengthReportEngine::to_markdown(&rep);
        assert!(md.contains("地脚螺栓座筋板压应力"));
        assert!(md.contains("地脚螺栓座盖板最大应力"));
        let csv = StrengthReportEngine::to_csv(&rep);
        assert!(csv.contains("螺栓座校核（NB/T 47041-2014 7.13.3/7.13.4）"));
        assert!(csv.contains("筋板σ_G(MPa)"));
        let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
        assert!(html.contains("地脚螺栓座校核"));
        let fr = StrengthReportEngine::to_formula_report(&rep);
        assert!(fr.sections.iter().any(|sec| sec.heading.contains("塔式容器风载")));
        let Some(tower) = fr.sections.iter().find(|sec| sec.heading.contains("塔式容器风载")) else {
            return;
        };
        assert!(tower.steps.iter().any(|st| st.symbol_lhs == "σ_G"), "公式视图应有筋板步");
        assert!(tower.steps.iter().any(|st| st.symbol_lhs == "σ_z"), "公式视图应有盖板步");
    }

    #[test]
    fn strength_report_evaluates_y101_atmospheric_spray_tower_with_wind_seismic() {
        let doc = presets::preset_y101_spray_tower();
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        let Some(tw) = &rep.tower_wind else {
            return;
        };
        assert!(tw.skirt_top_moment_knm > 0.0 && tw.skirt_top_moment_knm < tw.governing_moment_knm);
        assert!(tw.foundation_bearing_stress_mpa > 0.0 && tw.foundation_passed);
        assert!(tw.base_ring_min_thickness_mm > 0.0 && tw.base_ring_passed);
        assert!(rep.components.iter().all(|c| c.standard_basis.contains("NB/T 47003.1-2022")));
        let md = StrengthReportEngine::to_markdown(&rep);
        assert!(md.contains("盛水试漏"));
        assert!(md.contains("NB/T 47041-2014"));
        assert!(md.contains("基础环厚"));
        let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
        assert!(html.contains("NB/T 47041-2014"));
        assert!(html.contains("混凝土基础承压"));
    }

    #[test]
    fn h1_opening_reinforcement_uses_corroded_d_op_and_nominal_b_width() -> Result<(), String> {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        doc.meta.corr_allow_a_mm = 2.0;
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        let noz = rep
            .nozzle_checks
            .first()
            .ok_or_else(|| "3E-128 应包含接管开孔补强校核项".to_string())?;
        let shell = rep
            .components
            .iter()
            .find(|c| c.name == noz.parent_name)
            .ok_or_else(|| "未找到接管所属壳体".to_string())?;
        let d_op_expected = noz.dn_mm.max(15.0) + 2.0 * doc.meta.corr_allow_a_mm;
        let min_req = d_op_expected * shell.calculated_thickness_mm;
        if noz.required_area_mm2 + 0.1 < min_req {
            return Err(format!(
                "开孔补强所需面积未计入 2*C2: got={}, expected>={min_req:.2}",
                noz.required_area_mm2
            ));
        }
        Ok(())
    }

    #[test]
    fn h2_unknown_material_and_s30403_are_strictly_handled() {
        let q304l = crate::handbook::lookup_gb150_material("304L", 16.0, 100.0);
        let q304 = crate::handbook::lookup_gb150_material("304", 16.0, 100.0);
        assert!(q304l.exact_match);
        assert_eq!(q304l.grade, "S30403");
        assert!(q304l.sigma_t_mpa < q304.sigma_t_mpa);

        let mut doc = presets::preset_3e_128_kettle_exchanger();
        if let Some(mc) = doc
            .assemblies
            .first_mut()
            .and_then(|a| a.main_chain.iter_mut().find(|c| matches!(c.kind, MainComponentKind::Cylinder { .. })))
        {
            mc.material = "UNLISTED_EXOTIC_ALLOY_999".to_string();
        }
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(!rep.all_passed, "未命中标准表的材料禁止静默放行");
        assert!(rep.components.iter().any(|c| !c.passed && c.formula_note.contains("TBD")));
    }

    #[test]
    fn h3_horizontal_atmospheric_vessel_includes_hydrostatic_head() {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        doc.meta.design_pressure_a_mpa = 0.0;
        doc.meta.design_code = "NB/T 47003.1-2022".to_string();
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(
            rep.components.iter().any(|c| c.calculated_thickness_mm > 0.0),
            "卧式常压容器必须计入液柱静压，不得得出零计算壁厚"
        );
    }

    /// 审核 P0-2 回归：设计温度超出许用应力表覆盖上限时，壳体必须判不合格并说明原因，不得按 400℃ 值放行
    #[test]
    fn over_temperature_design_is_not_passed() {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        doc.meta.design_temp_a_c = 450.0;
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(!rep.all_passed, "450℃ 超出本库温度表，整机不得判合格");
        assert!(
            rep.components
                .iter()
                .any(|c| !c.passed && c.formula_note.contains("不得外推")),
            "应在元件备注中说明超温原因"
        );
    }

    /// 审核 P0-4 回归：内压圆筒超出 pc ≤ 0.4[σ]^tφ 适用范围时判不合格
    #[test]
    fn cylinder_beyond_formula_applicability_is_not_passed() {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        doc.meta.design_pressure_a_mpa = 80.0;
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(!rep.all_passed);
        assert!(
            rep.components
                .iter()
                .any(|c| c.component_type == "圆筒体" && !c.passed && c.formula_note.contains("适用范围")),
            "超出适用范围的圆筒必须标注并判不合格"
        );
    }

    /// 审核 P0-4 回归：管板等无强度公式覆盖的受压元件必须列入未校核清单，并在计算书结论中披露
    #[test]
    fn unchecked_pressure_parts_are_disclosed() {
        let doc = presets::preset_3e_128_kettle_exchanger();
        let has_tubesheet = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .any(|m| matches!(m.kind, MainComponentKind::Tubesheet { .. }));
        assert!(has_tubesheet, "夹具前提：3E-128 应含管板");

        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(
            rep.unchecked_components.iter().any(|s| s.contains("管板")),
            "管板未被强度公式覆盖，必须列入未校核清单: {:?}",
            rep.unchecked_components
        );
        let md = StrengthReportEngine::to_markdown(&rep);
        assert!(md.contains("未纳入本计算书强度校核"), "Markdown 结论必须披露未校核元件");
        assert!(
            !md.contains("全部受压/承重主件校核合格"),
            "存在未校核受压元件时不得声称全部合格"
        );

        let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
        assert!(html.contains("未纳入本计算书强度校核"), "HTML 正文必须披露未校核清单");
        assert!(html.contains("管板"), "HTML 清单必须点名管板");

        let csv = StrengthReportEngine::to_csv(&rep);
        assert!(csv.contains("未纳入强度校核受压元件"), "CSV 必须输出未校核元件区段");
        assert!(csv.contains("管板"), "CSV 必须点名管板");

        let fr = StrengthReportEngine::to_formula_report(&rep);
        assert!(
            fr.sections.iter().any(|s| s.heading.contains("未纳入强度校核")
                && s.steps.iter().any(|st| st.substituted_rhs.contains("管板"))),
            "公式视图必须包含未校核受压元件章节并列出管板"
        );
    }

    /// 审核回归：常压 + 大开孔 + 未校核元件时 HTML 徽章不得吞掉未校核元件提示
    #[test]
    fn atmospheric_oversized_nozzle_still_discloses_unchecked_parts_in_html() {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        doc.meta.design_pressure_a_mpa = 0.0;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    ..
                } = &mut mc.kind
                {
                    *thickness_mm = 30.0;
                    for att in &mut mc.attachments {
                        if let AttachmentKind::Nozzle { dn_mm, .. } = &mut att.kind {
                            *dn_mm = (*inner_diameter_mm * 0.7).max(900.0);
                        }
                    }
                }
            }
        }
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(rep.all_passed, "常压加厚壳体主件应合格");
        assert!(!rep.unchecked_components.is_empty(), "应存在管板等未校核件");
        assert!(
            rep.nozzle_checks.iter().any(|n| !n.passed),
            "应包含常压大开孔未通过项"
        );
        let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
        assert!(
            html.contains("含大开孔待复核") && html.contains("个受压元件未校核"),
            "HTML 徽章必须同时披露大开孔与未校核元件数量"
        );
    }

    /// 审核回归：锥壳半顶角 > 60° 及球壳/碟形封头分母无解时必须判不合格，且公式视图 MAWP 同步红叉
    #[test]
    fn cone_angle_and_sphere_or_dished_head_denominator_limits_are_enforced() {
        // 1. 锥壳半顶角 > 60°
        let mut cone_doc = presets::preset_3e_128_kettle_exchanger();
        for ap in &mut cone_doc.assemblies {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    length_mm,
                    thickness_mm,
                } = &mut mc.kind
                {
                    *d1_mm = 2000.0;
                    *d2_mm = 500.0;
                    *length_mm = 100.0;
                    *thickness_mm = 80.0; // 在厚度表覆盖内且较厚，专门验证角度超限门禁
                }
            }
        }
        let cone_rep =
            StrengthReportEngine::evaluate(&cone_doc, MediumHazardGroup::Group2General, false);
        assert!(!cone_rep.all_passed);
        assert!(
            cone_rep
                .components
                .iter()
                .any(|c| c.component_type == "锥形壳体"
                    && !c.passed
                    && c.formula_note.contains("60°")),
            "半顶角超 60° 的锥壳必须判不合格并标注"
        );

        // 2. 球壳分母无解
        let mut sphere_doc = presets::preset_spherical_tank();
        sphere_doc.meta.design_pressure_a_mpa = 800.0;
        let sphere_rep =
            StrengthReportEngine::evaluate(&sphere_doc, MediumHazardGroup::Group2General, false);
        assert!(!sphere_rep.all_passed);
        assert!(
            sphere_rep
                .components
                .iter()
                .any(|c| c.component_type == "球形壳体" && !c.passed && c.formula_note.contains("无解")),
            "球壳分母无解必须判不合格"
        );

        // 3. 碟形封头分母无解
        let mut head_doc = presets::preset_spherical_tank();
        head_doc.meta.design_pressure_a_mpa = 800.0;
        if let Some(mc) = head_doc
            .assemblies
            .first_mut()
            .and_then(|a| a.main_chain.first_mut())
        {
            mc.kind = MainComponentKind::SphericalDishedHead {
                head_kind: SphericalHeadKind::Torispherical,
                inner_diameter_mm: 1200.0,
                thickness_mm: 50.0,
                crown_radius_mm: 1080.0,
                knuckle_radius_mm: 120.0,
                straight_flange_mm: 40.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            };
        }
        let head_rep =
            StrengthReportEngine::evaluate(&head_doc, MediumHazardGroup::Group2General, false);
        assert!(!head_rep.all_passed);
        assert!(
            head_rep
                .components
                .iter()
                .any(|c| c.component_type.contains("碟形封头") && !c.passed && c.formula_note.contains("无解")),
            "碟形封头分母无解必须判不合格"
        );

        // 4. 公式视图 MAWP 步在元件超温时不判绿勾
        let mut hot_doc = presets::preset_3e_128_kettle_exchanger();
        hot_doc.meta.design_temp_a_c = 450.0;
        let hot_rep =
            StrengthReportEngine::evaluate(&hot_doc, MediumHazardGroup::Group2General, false);
        let fr = StrengthReportEngine::to_formula_report(&hot_rep);
        assert!(
            fr.sections.iter().any(|s| s
                .steps
                .iter()
                .any(|st| st.symbol_lhs == "MAWP" && st.status_ok == Some(false))),
            "超温未校核元件的 MAWP 公式步骤不得显示绿勾"
        );
    }

    #[test]
    fn tower_wind_seismic_supports_ghpv_native_and_bridged_extra_params() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        // 加一个裙座，触发塔器风震评估
        if let Some(ap) = doc.assemblies.first_mut() {
            ap.main_chain.insert(
                0,
                pv_model::MainComponent {
                    id: 9001,
                    name: "裙座1".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Skirt {
                        top_diameter_mm: 1600.0,
                        bottom_diameter_mm: 1600.0,
                        thickness_mm: 14.0,
                        height_mm: 3500.0,
                        overlap_bottom_head: true,
                        base_ring_od_mm: 1860.0,
                        base_ring_thickness_mm: 24.0,
                        anchor_bolt_count: 16,
                        anchor_bolt_size: "M36".to_string(),
                        anchor_bolt_circle_mm: 1760.0,
                        chair_spec: Default::default(),
                    },
                    visual: pv_model::PartVisual::default(),
                    mfg: Default::default(),
                    attachments: Vec::new(),
                },
            );
        }
        // 使用默认参数基线
        let rep_base = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        // 切换为高惠原生英文键 + kN/m² 风压写法（0.85 kN/m² -> 850 Pa，保温 80mm，抗震 8 度）
        doc.meta.extra_params.clear();
        doc.meta
            .extra_params
            .insert("BASEWINDPRESSURE".to_string(), "0.85".to_string());
        doc.meta
            .extra_params
            .insert("InsulationLayerA".to_string(), "80".to_string());
        doc.meta
            .extra_params
            .insert("SEISMICINTENSITY".to_string(), "8度(0.20g)".to_string());
        let rep_ghpv = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);

        // 再使用规范中文标准键验证二者等效
        doc.meta.extra_params.clear();
        doc.meta
            .extra_params
            .insert("基本风压Po(Pa)".to_string(), "850".to_string());
        doc.meta
            .extra_params
            .insert("保温层厚度(mm)".to_string(), "80".to_string());
        doc.meta
            .extra_params
            .insert("抗震设防烈度".to_string(), "8度(0.20g)".to_string());
        let rep_cn = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);

        assert!(rep_ghpv.tower_wind.is_some(), "带裙座塔器应产出风震评估");
        if let (Some(base), Some(gh), Some(cn)) = (
            rep_base.tower_wind.as_ref(),
            rep_ghpv.tower_wind.as_ref(),
            rep_cn.tower_wind.as_ref(),
        ) {
            assert!(
                gh.wind_base_moment_knm > base.wind_base_moment_knm,
                "850Pa+80mm保温风弯矩应大于 550Pa+0mm 基线"
            );
            assert!(
                gh.effective_wind_diameter_m > base.effective_wind_diameter_m,
                "InsulationLayerA=80 应计入迎风直径"
            );
            assert!(
                gh.seismic_alpha_max > base.seismic_alpha_max,
                "SEISMICINTENSITY=8度(0.20g) 应提升地震影响系数"
            );
            assert!(
                (gh.wind_base_moment_knm - cn.wind_base_moment_knm).abs() < 1e-6
                    && (gh.seismic_base_moment_knm - cn.seismic_base_moment_knm).abs() < 1e-6,
                "高惠原生英文键与中文标准键计算结果必须严格一致"
            );
        }

        // 高惠常见的 SEISMICINTENSITY="不设防" + InsulationLayerA="1"(开关) + insuthicknessA="0" 不得误按 7 度设防
        doc.meta.extra_params.clear();
        doc.meta
            .extra_params
            .insert("SEISMICINTENSITY".to_string(), "不设防".to_string());
        doc.meta
            .extra_params
            .insert("InsulationLayerA".to_string(), "1".to_string());
        doc.meta
            .extra_params
            .insert("insuthicknessA".to_string(), "0".to_string());
        let rep_nonseismic =
            StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        if let Some(tw) = rep_nonseismic.tower_wind.as_ref() {
            assert_eq!(tw.seismic_alpha_max, 0.0, "SEISMICINTENSITY=不设防 时地震影响系数必须为 0");
            assert_eq!(tw.seismic_base_moment_knm, 0.0, "不设防时地震弯矩必须为 0");
            assert!(
                (tw.effective_wind_diameter_m - rep_base.tower_wind.as_ref().map_or(0.0, |b| b.effective_wind_diameter_m)).abs() < 1e-6,
                "InsulationLayerA=1 开关不得被当成 1mm 保温层"
            );
        }
    }
}
