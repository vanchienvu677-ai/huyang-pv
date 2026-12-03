//! 技术特性表弹窗的型式联动、派生字段回显与跨字段校验（v2.4.0 票2 T3）
//!
//! 本模块只依赖桌面层已有的 `pv-engine` / `pv-model` 接口：
//! - 设备型式按 `ProjectMeta.equipment_type` 关键字识别，驱动弹窗相关行显隐；
//! - 派生字段（全容积 / 容器类别 / 试验压力 / 净重）从当前文档的几何求值快照与
//!   引擎核算一次性取值，弹窗内只读并标注来源，不回写 `ProjectMeta`；
//! - 跨字段校验使用 M 泳道 [`pv_model::TechSpecKey`] accessor 读取的真实工作压力/温度，
//!   错误以横幅置顶并禁用「保存」。

use pv_engine::DocumentTab;
use pv_model::ProjectMeta;

/// 设备型式：按 `equipment_type` 关键字识别，决定弹窗显示哪些腔室/提示行
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TechSpecForm {
    /// 管壳式换热器（壳程 A + 管程 B）
    HeatExchanger,
    /// 夹套容器（主腔 A + 夹套 B）
    Jacketed,
    /// 储罐 / 贮罐
    StorageTank,
    /// 塔器
    Tower,
    /// 常压设备
    Atmospheric,
    /// 其他通用压力容器
    General,
}

impl TechSpecForm {
    /// 下拉框中的全部选项（同时是写入 `equipment_type` 的规范值）
    pub(crate) const ALL: [Self; 6] = [
        Self::General,
        Self::HeatExchanger,
        Self::Jacketed,
        Self::StorageTank,
        Self::Tower,
        Self::Atmospheric,
    ];

    /// 写入 `equipment_type` 的规范文本
    #[must_use]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::General => "GB立式容器",
            Self::HeatExchanger => "GB固定管板换热器",
            Self::Jacketed => "GB夹套容器",
            Self::StorageTank => "GB卧式储罐",
            Self::Tower => "GB塔器",
            Self::Atmospheric => "常压设备",
        }
    }

    /// 由自由文本识别型式；识别不出时回落到通用容器（不篡改原字符串）
    #[must_use]
    pub(crate) fn parse(raw: &str) -> Self {
        let t = raw.trim();
        let lower = t.to_ascii_lowercase();
        if t.contains("常压") || lower == "atm" || lower.contains("atmospheric") {
            return Self::Atmospheric;
        }
        if t.contains("换热")
            || t.contains("管板")
            || t.contains("管壳")
            || t.contains("U形管")
            || t.contains("U型管")
        {
            return Self::HeatExchanger;
        }
        if t.contains("夹套") {
            return Self::Jacketed;
        }
        if t.contains("塔") {
            return Self::Tower;
        }
        if t.contains("储罐") || t.contains("贮罐") || lower.contains("tank") {
            return Self::StorageTank;
        }
        Self::General
    }

    /// 是否显示管程 / 夹套（B 腔）设计参数行
    #[must_use]
    pub(crate) const fn show_b_chamber(self) -> bool {
        matches!(self, Self::HeatExchanger | Self::Jacketed)
    }

    /// 是否显示填料信息（塔器与储罐常用）
    #[must_use]
    pub(crate) const fn show_filler(self) -> bool {
        matches!(self, Self::Tower | Self::StorageTank)
    }

    /// 是否显示监检说明（常压设备典型备注）
    #[must_use]
    pub(crate) const fn show_supervision_note(self) -> bool {
        matches!(self, Self::Atmospheric)
    }
}

/// 派生字段只读回显值（随草稿 `ProjectMeta` 设计压温实时重算，不改动原文档）
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TechSpecDerived {
    /// 整机总内容积（m³）
    pub full_volume_m3: Option<f64>,
    /// TSG 21 容器类别
    pub vessel_category: Option<String>,
    /// 耐压/试漏要求说明
    pub test_pressure: Option<String>,
    /// 金属净重（kg）
    pub net_weight_kg: Option<f64>,
}

/// 各派生字段的来源标注（弹窗内展示，避免用户误以为可编辑）
pub(crate) const SOURCE_VOLUME: &str = "来源：几何求值快照（整机总内容积）";
pub(crate) const SOURCE_CATEGORY: &str = "来源：TSG 21 划类（按真实工作压力）";
pub(crate) const SOURCE_TEST: &str = "来源：GB/T 150.1 耐压试验核算";
pub(crate) const SOURCE_WEIGHT: &str = "来源：几何求值快照（金属净重）";

/// `ProjectMeta::extra_params` 中持久化「技术要求禁用条款 ID 列表」的键名
pub(crate) const TECH_REQ_DISABLED_KEY: &str = "技术要求_禁用条目";
/// `ProjectMeta::extra_params` 中持久化「技术要求项目自定义条款」的键名
pub(crate) const TECH_REQ_CUSTOM_KEY: &str = "技术要求_自定义条目";

/// 从 `ProjectMeta` 读取被用户取消勾选的技术要求条款编码列表
#[must_use]
pub(crate) fn load_tech_req_disabled_ids(meta: &ProjectMeta) -> Vec<String> {
    meta.extra_params
        .get(TECH_REQ_DISABLED_KEY)
        .map(|raw| {
            raw.split([',', ';', '\n'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 将禁用的技术要求条款编码列表写回 `ProjectMeta`
pub(crate) fn save_tech_req_disabled_ids(meta: &mut ProjectMeta, ids: &[String]) {
    let cleaned: Vec<&str> = ids
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if cleaned.is_empty() {
        meta.extra_params.remove(TECH_REQ_DISABLED_KEY);
    } else {
        meta.extra_params
            .insert(TECH_REQ_DISABLED_KEY.to_string(), cleaned.join(","));
    }
}

/// 从 `ProjectMeta` 读取项目自定义技术要求条款列表
#[must_use]
pub(crate) fn load_tech_req_custom_clauses(meta: &ProjectMeta) -> Vec<String> {
    meta.extra_params
        .get(TECH_REQ_CUSTOM_KEY)
        .map(|raw| {
            raw.lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 将项目自定义技术要求条款列表写回 `ProjectMeta`
pub(crate) fn save_tech_req_custom_clauses(meta: &mut ProjectMeta, clauses: &[String]) {
    let cleaned: Vec<&str> = clauses
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if cleaned.is_empty() {
        meta.extra_params.remove(TECH_REQ_CUSTOM_KEY);
    } else {
        meta.extra_params
            .insert(TECH_REQ_CUSTOM_KEY.to_string(), cleaned.join("\n"));
    }
}

/// 构造传给 `pv_engine::assemble_document_tech_reqs` 的拼装选项
#[must_use]
pub(crate) fn build_tech_req_options(meta: &ProjectMeta) -> pv_engine::TechReqOptions {
    pv_engine::TechReqOptions {
        disabled_clause_ids: load_tech_req_disabled_ids(meta),
        custom_clauses: load_tech_req_custom_clauses(meta),
        enforce_mandatory: true,
    }
}

fn finite_positive(value: f64) -> Option<f64> {
    (value.is_finite() && value > 0.0).then_some(value)
}

impl TechSpecDerived {
    /// 从当前文档一次性计算派生字段（初始化弹窗用）
    #[must_use]
    pub(crate) fn from_tab(tab: &DocumentTab) -> Self {
        Self::compute_live(tab, &tab.doc.meta)
    }

    /// 依据正在编辑的草稿 `ProjectMeta` 实时联动重算 TSG 21 划类与耐压试验压力（不修改原文档）
    #[must_use]
    pub(crate) fn compute_live(tab: &DocumentTab, draft_meta: &ProjectMeta) -> Self {
        let summary = &tab.scene.summary;
        let full_volume_m3 = finite_positive(summary.total_internal_vol_m3);
        let net_weight_kg = finite_positive(summary.dry_weight_kg);

        let mut temp_doc = tab.doc.clone();
        temp_doc.meta = draft_meta.clone();
        let mut hazard = tab.infer_hazard_group();
        if let Some(g) = draft_meta.tsg21_medium_group() {
            hazard = match g {
                pv_model::TechSpecMediumGroup::Group1ToxicOrExplosive => {
                    pv_engine::MediumHazardGroup::Group1ToxicOrExplosive
                }
                pv_model::TechSpecMediumGroup::Group2General => {
                    pv_engine::MediumHazardGroup::Group2General
                }
            };
        }
        let report = pv_engine::StrengthReportEngine::evaluate(&temp_doc, hazard, false);
        let test_pressure = Some(report.pressure_test.describe());
        let vessel_category = Some(report.tsg21.category_name);

        Self {
            full_volume_m3,
            vessel_category,
            test_pressure,
            net_weight_kg,
        }
    }
}

/// 跨字段一致性校验；返回空 Vec 表示可保存
#[must_use]
pub(crate) fn validate_tech_spec_cross_fields(meta: &ProjectMeta) -> Vec<String> {
    let mut errors = Vec::new();

    // M 泳道 accessor 已覆盖的键：数值无法解析 / 相态分组非法时显式报错
    for err in meta.validate_tech_spec_values() {
        errors.push(err.to_string());
    }

    let design_p = meta.design_pressure_a_mpa;
    let design_t = meta.design_temp_a_c;
    if !design_p.is_finite() {
        errors.push("壳程设计压力必须为有效数值".to_string());
    }
    if !design_t.is_finite() {
        errors.push("壳程设计温度必须为有效数值".to_string());
    }

    if let Some(working_p) = meta.working_pressure_mpa()
        && design_p.is_finite()
        && design_p + 1e-9 < working_p
    {
        errors.push(format!(
            "设计压力 {design_p:.3} MPa 低于最高工作压力 {working_p:.3} MPa"
        ));
    }
    if let Some(working_t) = meta.working_temp_c()
        && design_t.is_finite()
        && design_t + 1e-9 < working_t
    {
        errors.push(format!(
            "设计温度 {design_t:.1} ℃ 低于最高工作温度 {working_t:.1} ℃"
        ));
    }

    let form = TechSpecForm::parse(&meta.equipment_type);
    if form.show_b_chamber() {
        let b_p = meta.design_pressure_b_mpa;
        let b_t = meta.design_temp_b_c;
        if !b_p.is_finite() || b_p < 0.0 {
            errors.push("管/夹套设计压力须为不小于 0 的有效数值".to_string());
        }
        if !b_t.is_finite() {
            errors.push("管/夹套设计温度必须为有效数值".to_string());
        }
    }

    if meta.fluid_density_kg_m3.is_finite() && meta.fluid_density_kg_m3 <= 0.0 {
        errors.push("介质密度必须大于 0 kg/m³".to_string());
    }
    if meta.corr_allow_a_mm.is_finite() && meta.corr_allow_a_mm < 0.0 {
        errors.push("腐蚀裕量不得为负值".to_string());
    }
    if meta.weld_joint_efficiency.is_finite()
        && !(meta.weld_joint_efficiency > 0.0 && meta.weld_joint_efficiency <= 1.0)
    {
        errors.push("焊接接头系数 φ 必须在 (0, 1] 范围内".to_string());
    }
    if let Some(thickness) = meta.insulation_thickness_mm()
        && thickness < 0.0
    {
        errors.push("保温层厚度不得为负值".to_string());
    }
    if meta.design_life_years == 0 {
        errors.push("设计寿命至少为 1 年".to_string());
    }

    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::{TechSpecKey, TechSpecMediumGroup};

    #[test]
    fn form_parse_recognizes_all_equipment_types() {
        assert_eq!(
            TechSpecForm::parse("GB固定管板换热器"),
            TechSpecForm::HeatExchanger
        );
        assert_eq!(TechSpecForm::parse("夹套反应釜"), TechSpecForm::Jacketed);
        assert_eq!(TechSpecForm::parse("常压储罐"), TechSpecForm::Atmospheric);
        assert_eq!(TechSpecForm::parse("GB卧式储罐"), TechSpecForm::StorageTank);
        assert_eq!(TechSpecForm::parse("精馏塔 T-101"), TechSpecForm::Tower);
        assert_eq!(TechSpecForm::parse("未知型式"), TechSpecForm::General);
        assert!(TechSpecForm::HeatExchanger.show_b_chamber());
        assert!(TechSpecForm::Jacketed.show_b_chamber());
        assert!(!TechSpecForm::StorageTank.show_b_chamber());
        assert!(TechSpecForm::Tower.show_filler());
        assert!(TechSpecForm::Atmospheric.show_supervision_note());
    }

    #[test]
    fn cross_field_validation_blocks_design_below_working() {
        let mut meta = ProjectMeta::default();
        meta.set_working_pressure_mpa(Some(1.0));
        assert!(
            validate_tech_spec_cross_fields(&meta)
                .iter()
                .any(|e| e.contains("设计压力"))
        );

        meta.design_pressure_a_mpa = 1.6;
        meta.set_working_temp_c(Some(400.0));
        assert!(
            validate_tech_spec_cross_fields(&meta)
                .iter()
                .any(|e| e.contains("设计温度"))
        );

        meta.design_temp_a_c = 450.0;
        assert!(validate_tech_spec_cross_fields(&meta).is_empty());
    }

    /// 弹窗写入 → 图纸/导出读取一致性（accessor 层断言，不依赖 X/D 域实现）
    #[test]
    fn dialog_write_reads_back_through_shared_accessors() {
        let mut meta = ProjectMeta::default();
        // 与弹窗 `cols_extra_ui` 同一组写入口（typed setter → TechSpecKey accessor）
        meta.set_working_pressure_mpa(Some(0.4));
        meta.set_working_temp_c(Some(80.0));
        meta.set_ndt_requirement(Some("RT 100% | NB/T 47013.2-2015 AB级 II级合格"));
        meta.set_pwht(Some("不需要"));
        meta.set_leak_test(Some("气密性试验 0.2 MPa"));
        meta.set_insulation_material(Some("岩棉"));
        meta.set_insulation_thickness_mm(Some(90.0));
        meta.set_medium_phase(Some(pv_model::TechSpecMediumPhase::GasOrLiquefiedGas));
        meta.set_tsg21_medium_group(Some(TechSpecMediumGroup::Group2General));
        meta.set_design_life_note(Some("15年（不含衬里）"));
        meta.set_supervision_note(Some("按压力容器设计制造，但不属于压力容器"));
        meta.set_filler_info(Some("不锈钢规整填料 250Y，装填 6 m"));

        assert_eq!(meta.working_pressure_mpa(), Some(0.4));
        assert_eq!(meta.working_temp_c(), Some(80.0));
        assert_eq!(
            meta.tech_spec_value_text(TechSpecKey::WorkingPressureMpa)
                .as_deref(),
            Some("0.4")
        );
        assert_eq!(
            meta.extra_params
                .get("WorkingPressureA")
                .map(String::as_str),
            Some("0.4")
        );
        assert_eq!(
            meta.extra_params
                .get("WorkingTemperatureA")
                .map(String::as_str),
            Some("80")
        );
        // 图纸原「无损检测」键与弹窗「无损检测要求」键同值
        assert_eq!(
            meta.extra_params.get("无损检测").map(String::as_str),
            meta.extra_params.get("无损检测要求").map(String::as_str),
        );
        assert_eq!(
            meta.extra_params.get("pwhtA").map(String::as_str),
            Some("不需要")
        );
        assert_eq!(
            meta.extra_params.get("LEAKAGETESTINGA").map(String::as_str),
            Some("气密性试验 0.2 MPa")
        );
        assert!(meta.validate_tech_spec_values().is_empty());
        assert!(validate_tech_spec_cross_fields(&meta).is_empty());
    }

    #[test]
    fn test_tech_spec_live_updates_tsg21_and_hydro_pressure() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.2;
        doc.meta.set_working_pressure_mpa(Some(0.15));
        doc.meta.design_temp_a_c = 80.0;
        doc.meta
            .set_medium_phase(Some(pv_model::TechSpecMediumPhase::GasOrLiquefiedGas));
        doc.meta
            .set_tsg21_medium_group(Some(TechSpecMediumGroup::Group2General));
        let tab = DocumentTab::from_document(doc);

        let low = TechSpecDerived::compute_live(&tab, &tab.doc.meta);

        let mut high_meta = tab.doc.meta.clone();
        high_meta.design_pressure_a_mpa = 2.5;
        high_meta.set_working_pressure_mpa(Some(2.2));
        high_meta.design_temp_a_c = 250.0;
        let high = TechSpecDerived::compute_live(&tab, &high_meta);

        assert_ne!(
            low.test_pressure, high.test_pressure,
            "草稿设计压力由 0.2MPa 改为 2.5MPa 后，试验压力必须实时联动刷新：{low:?} vs {high:?}"
        );
        assert_ne!(
            low.vessel_category, high.vessel_category,
            "草稿压力与温度大幅升高后，TSG 21 划类必须实时联动刷新：{low:?} vs {high:?}"
        );
    }

    #[test]
    fn tech_req_options_roundtrip_and_assembly_smoke() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        save_tech_req_disabled_ids(&mut doc.meta, &["GEN-01".to_string(), "GEN-03".to_string()]);
        save_tech_req_custom_clauses(
            &mut doc.meta,
            &[
                "所有管口配带镀锌铁保护盲盖。".to_string(),
                "发货前附带衬里电火花检测报告。".to_string(),
            ],
        );

        let opts = build_tech_req_options(&doc.meta);
        assert_eq!(opts.disabled_clause_ids, vec!["GEN-01", "GEN-03"]);
        assert_eq!(opts.custom_clauses.len(), 2);
        assert!(opts.enforce_mandatory);

        let clauses = pv_engine::assemble_document_tech_reqs(&doc, &opts);
        // GEN-01 为 mandatory，不可被屏蔽；GEN-03 为非强制条款，应被剔除
        assert!(clauses.iter().any(|c| c.id == "GEN-01"));
        assert!(!clauses.iter().any(|c| c.id == "GEN-03"));
        assert!(clauses.iter().any(|c| c.id == "PRJ-01"));
        assert!(clauses.iter().any(|c| c.id == "PRJ-02"));

        let numbered = pv_engine::format_tech_reqs_numbered(&clauses, false);
        assert!(
            numbered
                .last()
                .is_some_and(|s| s.contains("电火花检测报告"))
        );
    }
}
