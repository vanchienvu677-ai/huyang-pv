//! GB/T 150.1~150.4-2024 压力容器强度校核与设计计算书引擎
//!
//! 整合：
//! - `TSG 21-2016 《固定式压力容器安全技术监察规程》` 法定合规划类
//! - `GB/T 150.2-2024 《压力容器 第2部分：材料》` 常用钢材许用应力表与温度线性插值
//! - `GB/T 150.3-2024 《压力容器 第3部分：设计》` 筒体、椭圆封头、半球/碟形/球冠封头、锥壳、球壳壁厚与 MAWP 校核
//! - `GB/T 150.1-2024 《压力容器 第1部分：通用要求》` 耐压试验压力与液柱静压叠加
//! - `DocumentValidator` 工程与湖阳特种防腐内衬制造门禁校验
//!
//! 并支持一键导出完整 Markdown 计算书、CSV 明细表、A4 打印 HTML 与可视化公式计算书。

mod render;
#[cfg(test)]
mod tests;
mod tower_wind;

use crate::compliance::{
    MediumHazardGroup, PressureTestEngine, PressureTestResult, StrengthEstimator,
    Tsg21ClassificationResult, Tsg21Classifier, VacuumStabilityResult,
};
use crate::liquid::document_max_level_mm;
use crate::tower_wind::TowerWindSeismicResult;
use crate::validation::{DocumentValidator, ValidationIssue};
use pv_model::{AttachmentKind, MainComponentKind, Orientation, PvDocument, SphericalHeadKind};
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tower_wind::evaluate_tower_wind_if_applicable;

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
            self.uncovered.push(format!(
                "{name}（材料 {material} 未命中许用应力表或超出表覆盖温度/厚度范围）"
            ));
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
        _hazard_group: MediumHazardGroup,
        check_full_vacuum: bool,
    ) -> StrengthCalcReport {
        let is_external = doc.meta.design_pressure_a_mpa < 0.0;
        let is_atmospheric = !is_external && doc.meta.design_pressure_a_mpa <= 0.0;
        let p_gas = doc.meta.design_pressure_a_mpa.max(0.0);
        let temp_c = doc.meta.design_temp_a_c;
        let c2 = doc.meta.corr_allow_a_mm.max(0.0);
        let phi = doc.meta.weld_joint_efficiency.clamp(0.6, 1.0);
        let fluid_rho = doc.meta.fluid_density_kg_m3.max(1000.0);
        let max_level_mm = document_max_level_mm(doc);

        let tsg21 = Tsg21Classifier::classify_document_from_meta(doc);

        let mut components = Vec::new();
        let mut nozzle_checks = Vec::new();
        let mut stiffening_rings: Vec<StiffeningRingInertiaItem> = Vec::new();
        let mut unchecked_components: Vec<String> = Vec::new();
        let mut extra_validation_issues: Vec<ValidationIssue> = Vec::new();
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
                let dcond = doc.get_design_cond(mc.id);
                let mc_has_override = dcond.override_enabled;
                let (mc_is_ext, is_atmospheric, p_gas, temp_c, c2, phi) = if mc_has_override {
                    let ext = dcond.design_internal_p_mpa < 0.0;
                    let atm = !ext && dcond.design_internal_p_mpa <= 0.0;
                    (
                        ext,
                        atm,
                        dcond.design_internal_p_mpa.max(0.0),
                        dcond.design_internal_t_c,
                        dcond.inner_corr_mm.max(0.0),
                        dcond.long_weld_phi.clamp(0.6, 1.0),
                    )
                } else {
                    (is_external, is_atmospheric, p_gas, temp_c, c2, phi)
                };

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
                let (s20, st, e_mpa, mat_c1, mat_std, mat_exact, mat_range) = (
                    mat_q.sigma_20_mpa,
                    mat_q.sigma_t_mpa,
                    mat_q.elastic_modulus_mpa,
                    mat_q.mill_tolerance_mm,
                    mat_q.standard_full,
                    mat_q.exact_match,
                    mat_q.range_violation,
                );
                let c1 = if mc_has_override && dcond.mill_tolerance_mm > 0.0 {
                    dcond.mill_tolerance_mm
                } else {
                    mat_c1
                };
                if mc_has_override && mc_is_ext && !is_external && !check_full_vacuum {
                    extra_validation_issues.push(ValidationIssue {
                        node_id: Some(mc.id),
                        severity: crate::validation::IssueSeverity::Warning,
                        component_tag: mc.name.clone(),
                        title: "单件外压工况覆写未纳入整机真空校核".to_string(),
                        message: format!(
                            "元件「{}」单独设置了负压/外压 {:.3} MPa，建议勾选全真空或外压稳定校核（GB/T 150.3）。",
                            mc.name, dcond.design_internal_p_mpa
                        ),
                    });
                }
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
                        vacuum_shell_candidates.push((
                            od,
                            eff,
                            *length_mm,
                            e_mpa,
                            mc.name.as_str(),
                        ));

                        let std_basis = if is_atmospheric {
                            "NB/T 47003.1-2022 《钢制焊接常压容器》 第5章 圆筒体（含静液柱）"
                        } else {
                            "GB/T 150.3-2024 《压力容器 第3部分：设计》 第3章 内压圆筒"
                        };
                        let base_note = if p_hydro_mpa > 1e-4 {
                            format!(
                                "δ = pc·Di/(2[σ]^tφ-pc), pc={p:.3}MPa(含静液柱{p_hydro_mpa:.3})"
                            )
                        } else {
                            "δ = p·Di / (2·[σ]^t·φ - p)".to_string()
                        };
                        let extra_meta = doc.get_main_extra_meta(mc.id);
                        let mut trim_notes = Vec::new();
                        for (end_tag, len_opt, thk_opt) in [
                            (
                                "始端",
                                extra_meta.cyl_trim_start_len_mm,
                                extra_meta.cyl_trim_start_thk_mm,
                            ),
                            (
                                "末端",
                                extra_meta.cyl_trim_end_len_mm,
                                extra_meta.cyl_trim_end_thk_mm,
                            ),
                        ] {
                            if let (Some(t_len), Some(t_thk)) = (len_opt, thk_opt)
                                && t_len > 0.0
                                && t_thk > 0.0
                            {
                                let d_delta = (*thickness_mm - t_thk).max(0.0);
                                let slope_str = if d_delta > 0.05 {
                                    format!("1:{:.1}", t_len / d_delta)
                                } else {
                                    "等厚".to_string()
                                };
                                trim_notes.push(format!(
                                    "{end_tag}削边 {t_len:.0}mm→{t_thk:.1}mm ({slope_str})"
                                ));
                                if d_delta > 0.05 && t_len + 1e-6 < 3.0 * d_delta {
                                    extra_validation_issues.push(ValidationIssue {
                                        node_id: Some(mc.id),
                                        severity: crate::validation::IssueSeverity::Warning,
                                        component_tag: mc.name.clone(),
                                        title: format!("筒体{end_tag}削边斜度过陡"),
                                        message: format!(
                                            "{} {end_tag}削边长度 {t_len:.1}mm 小于 GB/T 150.4 推荐 1:3 过渡长度 {:.1}mm（厚差 {d_delta:.1}mm）。",
                                            mc.name,
                                            3.0 * d_delta
                                        ),
                                    });
                                }
                                if t_thk - c2 < est.calculated_thickness_mm {
                                    extra_validation_issues.push(ValidationIssue {
                                        node_id: Some(mc.id),
                                        severity: crate::validation::IssueSeverity::Warning,
                                        component_tag: mc.name.clone(),
                                        title: format!("筒体{end_tag}削边对接处有效厚不足"),
                                        message: format!(
                                            "{} {end_tag}削边后厚度 {t_thk:.1}mm 扣除 C2={c2:.1}mm 小于计算厚 {:.2}mm，需核对与相邻件对接强度。",
                                            mc.name, est.calculated_thickness_mm
                                        ),
                                    });
                                }
                            }
                        }
                        let note_with_trim = if trim_notes.is_empty() {
                            base_note
                        } else {
                            format!("{base_note}；{}", trim_notes.join("，"))
                        };
                        let fnote = match &est.applicability_note {
                            Some(n) => format!("⚠ {n}；{note_with_trim}"),
                            None => note_with_trim,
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
                        let extra_meta = doc.get_main_extra_meta(mc.id);
                        let thin_ratio = if extra_meta.thinning_pct > 0.0 {
                            (extra_meta.thinning_pct / 100.0).clamp(0.0, 0.45)
                        } else {
                            0.15
                        };
                        let formed = if *min_formed_thickness_mm > 0.0 {
                            (*min_formed_thickness_mm).min(*thickness_mm)
                        } else {
                            *thickness_mm * (1.0 - thin_ratio)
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
                        let forming_desc = if !extra_meta.forming_method.trim().is_empty()
                            || extra_meta.thinning_pct > 0.0
                        {
                            let fm = if extra_meta.forming_method.trim().is_empty() {
                                "常规成形"
                            } else {
                                extra_meta.forming_method.trim()
                            };
                            format!(", 工艺={fm}(减薄{:.0}%)", thin_ratio * 100.0)
                        } else {
                            String::new()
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
                                Some(n) => {
                                    format!("⚠ {n}；K=1.0, pc={p:.3}MPa, 最小成形厚 {formed:.1}mm{forming_desc}")
                                }
                                None => format!("K=1.0, pc={p:.3}MPa, 最小成形厚 {formed:.1}mm{forming_desc}"),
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
                            SphericalHeadKind::Hemispherical => (
                                0.5,
                                "半球形封头(HHA): δ = p·Ri / (2[σ]^tφ - 0.5p)".to_string(),
                            ),
                            SphericalHeadKind::Torispherical => {
                                let r = knuckle_radius_mm.max(inner_diameter_mm * 0.06);
                                let m = 0.25 * (3.0 + (ri / r).sqrt());
                                (
                                    m,
                                    format!(
                                        "碟形封头(THA): M={m:.3}, δ = p·Ri·M / (2[σ]^tφ - 0.5p)"
                                    ),
                                )
                            }
                            SphericalHeadKind::SphericalCap => (
                                // TODO(溯源): 球冠形封头无 GB/T 150.3 原表 Q 系数，禁止静默通过
                                q_factor,
                                format!(
                                    "⚠ 球冠形封头(SDH)缺少 GB/T 150.3 原表 Q 系数，待人工复核: Q={q_factor:.2}, δ = p·Ri·Q / (2[σ]^tφ - 0.5p)"
                                ),
                            ),
                        };
                        let raw_denom = 2.0 * st * phi - 0.5 * p;
                        let formula_invalid_note = (!raw_denom.is_finite() || raw_denom <= 0.0)
                            .then(|| {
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
                            SphericalHeadKind::Torispherical => (p * ri * factor_m) / denom,
                            SphericalHeadKind::SphericalCap => (p * ri * q_factor) / denom,
                            SphericalHeadKind::Hemispherical => (p * ri) / denom,
                        };
                        let design = calc + c2;
                        let rec =
                            StrengthEstimator::round_up_plate_thickness((design + c1).max(6.0));
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = match head_kind {
                            SphericalHeadKind::Torispherical => {
                                (2.0 * st * phi * eff) / (ri * factor_m + 0.5 * eff).max(1.0)
                            }
                            SphericalHeadKind::SphericalCap => {
                                (2.0 * st * phi * eff) / (ri * q_factor + 0.5 * eff).max(1.0)
                            }
                            SphericalHeadKind::Hemispherical => {
                                (2.0 * st * phi * eff) / (ri + 0.5 * eff).max(1.0)
                            }
                        };
                        let passed = !matches!(head_kind, SphericalHeadKind::SphericalCap)
                            && formula_invalid_note.is_none()
                            && eff + 1e-6 >= calc;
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
                        let rec =
                            StrengthEstimator::round_up_plate_thickness((design + c1).max(6.0));
                        let eff = (*thickness_mm - c1 - c2).max(0.0);
                        let mawp = (2.0 * st * phi * eff * cos_a) / (d_max + eff * cos_a).max(1.0);
                        let passed = formula_invalid_note.is_none() && eff + 1e-6 >= calc;
                        let base_note =
                            format!("半顶角 α={alpha_deg:.1}°, δ=p·Dmax/(2cosα([σ]^tφ-0.5p))");
                        let formula_note = match &formula_invalid_note {
                            Some(n) => format!("⚠ {n}；{base_note}"),
                            None => base_note,
                        };

                        components.push(ComponentStrengthCheck {
                            name: mc.name.clone(),
                            component_type: "锥形壳体".to_string(),
                            material: mc.material.clone(),
                            material_standard: mat_std.clone(),
                            standard_basis:
                                "GB/T 150.3-2024 《压力容器 第3部分：设计》 第5章 锥形封头与锥壳"
                                    .to_string(),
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
                        let formula_invalid_note = (!raw_denom.is_finite() || raw_denom <= 0.0)
                            .then(|| {
                                format!("pc={p:.3} MPa 使 4[σ]^tφ-pc ≤ 0，球壳公式无解，须另行设计")
                            });
                        shell_formula_invalid = formula_invalid_note.is_some();
                        let denom = if raw_denom.is_finite() {
                            raw_denom.max(1.0)
                        } else {
                            1.0
                        };
                        let calc = (p * inner_diameter_mm) / denom;
                        let design = calc + c2;
                        let rec =
                            StrengthEstimator::round_up_plate_thickness((design + c1).max(10.0));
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
                if mc_has_override
                    && let Some(chk) = pushed_shell_idx.and_then(|i| components.get_mut(i))
                {
                    chk.formula_note = format!(
                        "[单件工况覆写: p={:.3}MPa, T={temp_c:.0}℃, C2={c2:.2}mm, φ={phi:.2}]；{}",
                        dcond.design_internal_p_mpa, chk.formula_note
                    );
                }

                // 消费平台载荷/绝热配置 (G6) 与梯子护笼/跨距规范 (G7) 并生成必要的工程提醒
                for att in &mc.attachments {
                    match &att.kind {
                        AttachmentKind::Platform {
                            sweep_angle_deg,
                            width_mm,
                            guardrail_height_mm,
                            ..
                        } => {
                            let pspec = doc.get_platform_spec(att.id);
                            let parent_ro_m = mc.kind.end_diameter_mm() * 0.5e-3
                                + (pspec.insulation_thickness_mm + pspec.thermal_block_mm) * 1e-3;
                            let width_m = (*width_mm * 1e-3).max(0.4);
                            let arc_rad = sweep_angle_deg.to_radians().abs().max(0.1);
                            let area_m2 = arc_rad * (parent_ro_m + width_m * 0.5) * width_m;
                            let total_live_kn = area_m2 * pspec.load_kn_m2.max(0.0);
                            if pspec.load_kn_m2 <= 0.0 {
                                extra_validation_issues.push(ValidationIssue {
                                    node_id: Some(att.id),
                                    severity: crate::validation::IssueSeverity::Warning,
                                    component_tag: att.name.clone(),
                                    title: "平台活载荷数值异常".to_string(),
                                    message: format!(
                                        "平台「{}」活载荷为 {:.2} kN/m²，按 HG/T 21543 常规巡检/检修平台应 ≥ 2.0 kN/m²。",
                                        att.name, pspec.load_kn_m2
                                    ),
                                });
                            } else if pspec.load_kn_m2 > 4.0 {
                                extra_validation_issues.push(ValidationIssue {
                                    node_id: Some(att.id),
                                    severity: crate::validation::IssueSeverity::Warning,
                                    component_tag: att.name.clone(),
                                    title: "重型平台载荷提示托架加强".to_string(),
                                    message: format!(
                                        "平台「{}」活载荷 {:.2} kN/m²（面积 {area_m2:.2} m²，总活载 {total_live_kn:.1} kN），超出常规 4.0 kN/m²，请校核垫板({})与支撑梁({})。",
                                        att.name,
                                        pspec.load_kn_m2,
                                        pspec.pad_material,
                                        pspec.beam_material
                                    ),
                                });
                            }
                            if *guardrail_height_mm > 0.0 && *guardrail_height_mm < 1050.0 {
                                extra_validation_issues.push(ValidationIssue {
                                    node_id: Some(att.id),
                                    severity: crate::validation::IssueSeverity::Warning,
                                    component_tag: att.name.clone(),
                                    title: "平台护栏高度偏低".to_string(),
                                    message: format!(
                                        "平台「{}」护栏高 {:.0} mm 低于 GB 4053.3 建议最小值 1050 mm（临空 >20 m 宜 ≥1200 mm）。",
                                        att.name, guardrail_height_mm
                                    ),
                                });
                            }
                        }
                        AttachmentKind::Ladder {
                            start_elevation_mm,
                            end_elevation_mm,
                            is_spiral,
                            has_safety_cage,
                            has_fall_arrester,
                            intermediate_platform_elevations_mm,
                            ..
                        } => {
                            let span_mm = (end_elevation_mm - start_elevation_mm).abs();
                            if !*is_spiral
                                && span_mm > 3000.0
                                && !*has_safety_cage
                                && !*has_fall_arrester
                            {
                                extra_validation_issues.push(ValidationIssue {
                                    node_id: Some(att.id),
                                    severity: crate::validation::IssueSeverity::Warning,
                                    component_tag: att.name.clone(),
                                    title: "直梯超 3m 未配护笼或防坠器".to_string(),
                                    message: format!(
                                        "直梯「{}」爬升高度 {:.0} mm > 3000 mm，按 GB 4053.1 应设置安全护笼或防坠器。",
                                        att.name, span_mm
                                    ),
                                });
                            }
                            if !*is_spiral
                                && span_mm > 10000.0
                                && intermediate_platform_elevations_mm.is_empty()
                            {
                                extra_validation_issues.push(ValidationIssue {
                                    node_id: Some(att.id),
                                    severity: crate::validation::IssueSeverity::Warning,
                                    component_tag: att.name.clone(),
                                    title: "单梯段超 10m 缺中间休息平台".to_string(),
                                    message: format!(
                                        "直梯「{}」单段爬高 {:.0} mm > 10000 mm 且未设休息平台，按 GB 4053.1 应分段设置休息平台。",
                                        att.name, span_mm
                                    ),
                                });
                            }
                        }
                        _ => {}
                    }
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
                            let a_rho = if att.density_kg_m3 > 100.0 {
                                att.density_kg_m3
                            } else {
                                CARBON_STEEL_DENSITY_KG_M3
                            };
                            // 母体内径取该受压壳体的计算直径（GB/T 150.3-2024 计算基准）
                            let parent_di_mm =
                                shell_chk.calc_diameter_mm.max(mc.kind.end_diameter_mm());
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
                                inertia_mm4: section
                                    .moment_of_inertia_mm4(*height_mm, *thickness_mm),
                                centroid_mm: section.centroid_mm(*height_mm, *thickness_mm),
                                unit_weight_kg: section.ring_weight_kg(
                                    parent_di_mm,
                                    *height_mm,
                                    *thickness_mm,
                                    a_rho,
                                ),
                                count: ring_count_of(att.name.as_str()),
                                parent_di_mm,
                            });
                        }
                        if let AttachmentKind::Nozzle {
                            dn_mm,
                            projection_mm,
                            wall_thickness_mm,
                            has_repad,
                            is_manhole,
                            ref flange_spec,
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
                            // GB/T 150.3-2024 第 6 章：真实接管内径 + 2*C2，斜插管按 1/sin(α) 修正长轴
                            let (r_in_mm, r_out_mm) = flange_spec.effective_pipe_radii_mm(
                                dn_mm,
                                wall_thickness_mm,
                                is_manhole,
                            );
                            let pipe_od = r_out_mm * 2.0;
                            let pipe_id = (pipe_od - 2.0 * wall_thickness_mm)
                                .max(r_in_mm * 2.0)
                                .max(2.0);
                            let sin_tilt = flange_spec
                                .tilt_angle_deg
                                .to_radians()
                                .sin()
                                .abs()
                                .max(0.25);
                            let d_op = (pipe_id + 2.0 * c2) / sin_tilt;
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
                            let req_a =
                                d_op * shell_calc_t + 2.0 * noz_eff_t * shell_calc_t * (1.0 - fr);
                            // GB/T 150.3-2024 式(6-6)：有效补强宽度 B 采用壳体与接管名义厚度
                            let b_width =
                                (2.0 * d_op).max(d_op + 2.0 * mc_nom_thk + 2.0 * wall_thickness_mm);
                            let a1 = ((b_width - d_op) * (shell_eff_t - shell_calc_t)
                                - 2.0 * noz_eff_t * (shell_eff_t - shell_calc_t) * (1.0 - fr))
                                .max(0.0);
                            let h1 = (d_op * noz_eff_t)
                                .max(0.0)
                                .sqrt()
                                .min(2.5 * shell_eff_t)
                                .min(2.5 * noz_eff_t)
                                .min(projection_mm.max(0.0));
                            let a2 = (2.0 * h1 * (noz_eff_t - noz_calc_t) * fr).max(0.0);
                            let leg = shell_eff_t.min(noz_eff_t).max(4.0) * 0.7;
                            let a3 = leg * leg;
                            let (_pad_id, pad_od, pad_thk) =
                                flange_spec.effective_repad_dims_mm(dn_mm, pipe_od, mc_nom_thk);
                            let repad_mat = if flange_spec.repad_material.trim().is_empty() {
                                att.material.as_str()
                            } else {
                                flange_spec.repad_material.as_str()
                            };
                            let repad_q =
                                crate::handbook::lookup_gb150_material(repad_mat, pad_thk, temp_c);
                            let fr_pad = (repad_q.sigma_t_mpa / shell_sigma.max(1.0)).min(1.0);
                            let repad_mat_ok = !has_repad
                                || (repad_q.exact_match && repad_q.range_violation.is_none());
                            let ae = if has_repad {
                                let pad_w = ((pad_od - pipe_od) * 0.5).max(0.0);
                                2.0 * pad_w * pad_thk * fr_pad
                            } else {
                                0.0
                            };
                            let self_avail = a1 + a2 + a3;
                            let total_avail = self_avail + ae;
                            let opening_ratio = d_op / shell_chk.calc_diameter_mm.max(1.0);
                            let is_oversized_opening = opening_ratio > 0.5;
                            let needs_repad = is_oversized_opening || self_avail + 1e-6 < req_a;
                            let passed = !is_external
                                && mat_exact
                                && noz_exact
                                && repad_mat_ok
                                && mat_range.is_none()
                                && noz_range.is_none()
                                && !shell_formula_invalid
                                && !noz_formula_invalid
                                && !is_oversized_opening
                                && (total_avail + 1e-6 >= req_a);
                            let std_basis = if is_external {
                                "GB/T 150.3-2024 第6章 外压开孔补强（待图算法专项复核）"
                            } else if is_oversized_opening {
                                "GB/T 150.3-2024 《压力容器 第3部分：设计》 第6章（超出 d/Di≤0.5 适用上限） / JB 4732-1995 《钢制压力容器—分析设计标准》"
                            } else if has_repad {
                                "GB/T 150.3-2024 《压力容器 第3部分：设计》 第6章 开孔补强 / NB/T 11025-2022 《补强圈》"
                            } else {
                                "GB/T 150.3-2024 《压力容器 第3部分：设计》 第6章 开孔和开孔补强（等面积法）"
                            };
                            let note = if is_external {
                                "⚠ 外压工况：GB/T 150.3-2024 外压开孔补强须按外压图算法专项复核，当前版本不予静默放行".to_string()
                            } else if !noz_exact {
                                "⚠ 接管材料牌号未命中 GB/T 150.2 标准表，禁止静默按默认钢种放行（待核实许用应力 TBD）".to_string()
                            } else if !mat_exact {
                                "⚠ 所属壳体材料牌号未命中 GB/T 150.2 标准表，禁止静默按默认钢种放行（待核实许用应力 TBD）".to_string()
                            } else if !repad_mat_ok {
                                format!(
                                    "⚠ 补强圈材料「{repad_mat}」未命中 GB/T 150.2 标准表或超温超厚，开孔补强未校核"
                                )
                            } else if let Some(reason) = &noz_range {
                                format!("⚠ 接管材料：{reason}，开孔补强未校核")
                            } else if let Some(reason) = &mat_range {
                                format!("⚠ 所属壳体材料：{reason}，开孔补强未校核")
                            } else if noz_formula_invalid {
                                format!(
                                    "⚠ pc={p:.3} MPa 使接管壁厚分母 2[σ]^t-pc ≤ 0，接管公式无解，须另行设计"
                                )
                            } else if shell_formula_invalid {
                                "⚠ 所属壳体设计条件超出强度公式适用范围，开孔补强结论不成立"
                                    .to_string()
                            } else if is_oversized_opening {
                                format!(
                                    "大开孔预警：开孔比 d/Di = {opening_ratio:.2} > 0.50，超出 GB/T 150.3-2024 第6章等面积法适用范围，须按 JB 4732-1995 或有限元应力分析（FEA）进行大开孔专项加强校核。"
                                )
                            } else if !needs_repad {
                                "壳体与接管自身有效多余面积已满足等面积法，无需另加补强圈"
                                    .to_string()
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

        let vacuum_check = if check_full_vacuum || is_external {
            let p_ext = if is_external {
                doc.meta.design_pressure_a_mpa.abs().max(0.1)
            } else {
                0.1
            };
            // 逐壳计算许用外压，取许用值最小（最不利）的壳体作为整机结论；同一设计外压下其稳定性等价于全部壳体均须通过
            vacuum_shell_candidates
                .iter()
                .map(|&(od, eff, len, e_mpa, name)| {
                    let mut r = StrengthEstimator::check_vacuum_external_pressure(
                        od, eff, len, p_ext, e_mpa,
                    );
                    r.recommendation = format!(
                        "最不利壳体「{name}」(Φ{od:.0}×δe{eff:.1}×L{len:.0})：{}",
                        r.recommendation
                    );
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

        let mut validation_issues = DocumentValidator::validate(doc);
        validation_issues.extend(extra_validation_issues);
        // 审核 A4：塔器风震为近似公式未校核（tw.passed=None），不视作「已校核合格」；
        // 审核 P0-3：外压弹性初算未按 GB/T 150.3 图算法校核（normative_check=None），
        // 同样不视作「已校核合格」——all_passed 如实反映「尚有未校核项须人工复核」。
        let all_passed = unchecked_components.is_empty()
            && components.iter().all(|c| c.passed)
            && (is_atmospheric || nozzle_checks.iter().all(|n| n.passed))
            && vacuum_check
                .as_ref()
                .is_none_or(|v| v.normative_check == Some(true))
            && tower_wind.as_ref().is_none_or(|tw| tw.passed == Some(true));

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
}

#[cfg(test)]
mod t1a_tests {
    use super::*;
    use pv_model::{NozzleFlangeSpec, presets};

    #[test]
    fn test_opening_reinf_real_id_h1_repad_and_external_pressure() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.6;
        doc.meta.design_temp_a_c = 100.0;
        doc.meta.corr_allow_a_mm = 1.0;

        if let Some(ap) = doc.assemblies.first_mut()
            && let Some(cyl) = ap
                .main_chain
                .iter_mut()
                .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
            && let Some(template) = cyl
                .attachments
                .iter()
                .find(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
                .cloned()
        {
            // 1) 正交、足够外伸、标准补强圈对照组
            let mut n90 = template.clone();
            n90.id = 990_000;
            n90.name = "N-T1A-90".to_string();
            n90.material = "S30408".to_string();
            n90.density_kg_m3 = 7930.0;
            n90.kind = AttachmentKind::Nozzle {
                dn_mm: 100.0,
                projection_mm: 200.0,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 400.0,
                angle_deg: 0.0,
                has_repad: true,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec {
                    pipe_series: "A".to_string(),
                    tilt_angle_deg: 90.0,
                    repad_od_mm: 260.0,
                    repad_thickness_mm: 10.0,
                    repad_material: "Q245R".to_string(),
                    ..Default::default()
                },
            };
            cyl.attachments.push(n90);

            // 2) 斜插 60° + 短外伸 8mm + 独立厚补强圈 16mm
            let mut n60 = template.clone();
            n60.id = 990_001;
            n60.name = "N-T1A-60".to_string();
            n60.material = "S30408".to_string();
            n60.density_kg_m3 = 7930.0;
            n60.kind = AttachmentKind::Nozzle {
                dn_mm: 100.0,
                projection_mm: 8.0,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 600.0,
                angle_deg: 90.0,
                has_repad: true,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec {
                    pipe_series: "A".to_string(),
                    tilt_angle_deg: 60.0,
                    repad_od_mm: 260.0,
                    repad_thickness_mm: 16.0,
                    repad_material: "Q245R".to_string(),
                    ..Default::default()
                },
            };
            cyl.attachments.push(n60);

            // 3) 未知补强圈材料不得放行
            let mut n_bad = template;
            n_bad.id = 990_002;
            n_bad.name = "N-T1A-BADPAD".to_string();
            n_bad.material = "S30408".to_string();
            n_bad.density_kg_m3 = 7930.0;
            n_bad.kind = AttachmentKind::Nozzle {
                dn_mm: 100.0,
                projection_mm: 200.0,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 800.0,
                angle_deg: 180.0,
                has_repad: true,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec {
                    pipe_series: "A".to_string(),
                    tilt_angle_deg: 90.0,
                    repad_od_mm: 260.0,
                    repad_thickness_mm: 10.0,
                    repad_material: "UNKNOWN-PAD-MAT".to_string(),
                    ..Default::default()
                },
            };
            cyl.attachments.push(n_bad);
        }

        let rpt = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        let n90 = rpt
            .nozzle_checks
            .iter()
            .find(|n| n.nozzle_tag == "N-T1A-90");
        let n60 = rpt
            .nozzle_checks
            .iter()
            .find(|n| n.nozzle_tag == "N-T1A-60");
        let nbad = rpt
            .nozzle_checks
            .iter()
            .find(|n| n.nozzle_tag == "N-T1A-BADPAD");
        assert!(n90.is_some() && n60.is_some() && nbad.is_some());
        if let (Some(c90), Some(c60), Some(cbad)) = (n90, n60, nbad) {
            // (1) 斜插 60° 放大 d_op ≈ 1/sin(60°) = 1.1547 倍，所需补强面积显著高于正交 90°
            assert!(
                c60.required_area_mm2 > c90.required_area_mm2 * 1.12,
                "斜插 60° 应放大所需面积：c60={}, c90={}",
                c60.required_area_mm2,
                c90.required_area_mm2
            );
            // (2) 短外伸 8mm 限制 h1，A2 必须小于长外伸对照组
            assert!(
                c60.nozzle_excess_a2_mm2 < c90.nozzle_excess_a2_mm2,
                "外伸 8mm 应截断 h1：c60_a2={}, c90_a2={}",
                c60.nozzle_excess_a2_mm2,
                c90.nozzle_excess_a2_mm2
            );
            // (3) 补强圈面积严格随模型 pad_thickness (16mm vs 10mm) 与真实外径变化，而非硬编码估算
            assert!(
                (c60.repad_area_ae_mm2 / c90.repad_area_ae_mm2 - 1.6).abs() < 0.05,
                "补强圈 Ae 应随真实厚度 16/10 比例变化：c60_ae={}, c90_ae={}",
                c60.repad_area_ae_mm2,
                c90.repad_area_ae_mm2
            );
            // (4) 未知补强圈材料不得通过
            assert!(!cbad.passed);
            assert!(cbad.note.contains("补强圈材料"));
        }

        // 外压工况不得静默通过
        doc.meta.design_pressure_a_mpa = -0.1;
        let ext_rpt = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        let ext_noz = ext_rpt
            .nozzle_checks
            .iter()
            .find(|n| n.nozzle_tag == "N-T1A-60");
        assert!(ext_noz.is_some());
        if let Some(n) = ext_noz {
            assert!(!n.passed);
            assert!(n.note.contains("外压"));
        }
        assert!(!ext_rpt.all_passed);
    }

    #[test]
    fn test_torispherical_uses_ri_and_all_passed_rejects_unchecked() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.6;
        if let Some(base_mc) = doc
            .assemblies
            .first()
            .and_then(|ap| ap.main_chain.first())
            .cloned()
        {
            // 对照 1：Ri = 1000 == Di
            let mut tha_eq = base_mc.clone();
            tha_eq.id = 990_010;
            tha_eq.name = "碟形封头-Ri1000".to_string();
            tha_eq.material = "Q345R".to_string();
            tha_eq.density_kg_m3 = 7850.0;
            tha_eq.kind = MainComponentKind::SphericalDishedHead {
                head_kind: SphericalHeadKind::Torispherical,
                inner_diameter_mm: 1000.0,
                thickness_mm: 12.0,
                crown_radius_mm: 1000.0,
                knuckle_radius_mm: 100.0,
                straight_flange_mm: 25.0,
                flipped: false,
                standard: String::new(),
            };
            tha_eq.attachments.clear();

            // 对照 2：Ri = 1200 != Di (1000)，按 GB/T 150.3 分子用 Ri 而非 Di，且 M 随 √(Ri/r) 更大
            let mut tha_ri = tha_eq.clone();
            tha_ri.id = 990_011;
            tha_ri.name = "碟形封头-Ri1200".to_string();
            tha_ri.kind = MainComponentKind::SphericalDishedHead {
                head_kind: SphericalHeadKind::Torispherical,
                inner_diameter_mm: 1000.0,
                thickness_mm: 12.0,
                crown_radius_mm: 1200.0,
                knuckle_radius_mm: 100.0,
                straight_flange_mm: 25.0,
                flipped: false,
                standard: String::new(),
            };

            if let Some(ap) = doc.assemblies.first_mut() {
                ap.main_chain.push(tha_eq);
                ap.main_chain.push(tha_ri);
            }
        }
        let rpt = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        let c_eq = rpt.components.iter().find(|c| c.name == "碟形封头-Ri1000");
        let c_ri = rpt.components.iter().find(|c| c.name == "碟形封头-Ri1200");
        assert!(c_eq.is_some() && c_ri.is_some());
        if let (Some(eq), Some(ri)) = (c_eq, c_ri) {
            assert!(ri.formula_note.contains("p·Ri·M"));
            assert!(
                ri.calculated_thickness_mm > eq.calculated_thickness_mm * 1.20,
                "碟形封头必须使用 Ri 而非 Di：ri_calc={}, di_calc={}",
                ri.calculated_thickness_mm,
                eq.calculated_thickness_mm
            );
        }

        // 含未校核元件（如平盖）时 all_passed 必须为 false
        if let Some(base_mc) = doc
            .assemblies
            .first()
            .and_then(|ap| ap.main_chain.first())
            .cloned()
        {
            let mut fc_mc = base_mc;
            fc_mc.id = 990_003;
            fc_mc.name = "未校核平盖".to_string();
            fc_mc.material = "Q345R".to_string();
            fc_mc.density_kg_m3 = 7850.0;
            fc_mc.kind = MainComponentKind::FlatCover {
                outer_diameter_mm: 1050.0,
                thickness_mm: 30.0,
            };
            fc_mc.attachments.clear();
            if let Some(ap) = doc.assemblies.first_mut() {
                ap.main_chain.push(fc_mc);
            }
        }
        let rpt2 = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(!rpt2.unchecked_components.is_empty());
        assert!(!rpt2.all_passed);
    }

    #[test]
    fn test_g10_component_design_cond_overrides_project_pressure_in_calc() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.4;
        doc.meta.design_temp_a_c = 100.0;
        doc.meta.corr_allow_a_mm = 1.0;

        let target_cyl = doc
            .assemblies
            .first()
            .and_then(|ap| {
                ap.main_chain
                    .iter()
                    .find(|mc| matches!(mc.kind, MainComponentKind::Cylinder { .. }))
            })
            .map(|mc| (mc.id, mc.name.clone()));
        assert!(target_cyl.is_some());
        let (cyl_id, cyl_name) = target_cyl.unwrap_or_default();

        let base_rpt =
            StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        let base_cyl = base_rpt
            .components
            .iter()
            .find(|c| c.name == cyl_name)
            .cloned();
        assert!(base_cyl.is_some());

        // 为该圆筒配置显著更高的单件计算压力、腐蚀裕量及更低焊缝系数
        doc.set_design_cond(
            cyl_id,
            &pv_model::ComponentDesignCondition {
                override_enabled: true,
                design_internal_p_mpa: 2.2,
                design_internal_t_c: 200.0,
                inner_corr_mm: 3.0,
                long_weld_phi: 0.85,
                mill_tolerance_mm: 0.8,
                ..Default::default()
            },
        );
        // 追加削边与封头减薄参数测试 (G3)
        doc.set_main_extra_meta(
            cyl_id,
            &pv_model::MainPartExtraMeta {
                cyl_trim_start_len_mm: Some(24.0),
                cyl_trim_start_thk_mm: Some(12.0),
                ..Default::default()
            },
        );

        let ovr_rpt = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        let ovr_cyl = ovr_rpt.components.iter().find(|c| c.name == cyl_name);
        assert!(ovr_cyl.is_some());
        if let (Some(base), Some(ovr)) = (base_cyl, ovr_cyl) {
            assert!(
                ovr.calculated_thickness_mm > base.calculated_thickness_mm * 3.5,
                "单件工况覆写压力从0.4MPa升至2.2MPa后，计算壁厚必须成倍增加：base={}, ovr={}",
                base.calculated_thickness_mm,
                ovr.calculated_thickness_mm
            );
            assert!(
                ovr.design_thickness_mm - ovr.calculated_thickness_mm >= 2.99,
                "单件腐蚀裕量C2=3.0mm必须参与设计壁厚叠加"
            );
            assert!((ovr.joint_efficiency - 0.85).abs() < 1e-6);
            assert!(ovr.formula_note.contains("单件工况覆写"));
            assert!(ovr.formula_note.contains("始端削边"));
        }
    }
}
