//! 向导式设备快速建模与批量管口 CSV 解析

use pv_calc::{StrengthReportEngine, lookup_gb150_material};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
    MaterialPreset, MfgStatus, Orientation, PartVisual, ProjectMeta, PvDocument,
    TechSpecMediumGroup, TechSpecMediumPhase, TubeBundleKind, TubeLayoutPattern, WorkMode,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 向导式创建文档的初始化模式（T2-A）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum WizardInitMode {
    /// 生成带主壳体/封头/支座的三维设备骨架
    #[default]
    BuildSkeleton,
    /// 仅初始化含工况与标准预设的空白项目，由用户后续手动组装元件
    EmptyWithDefaults,
}

/// 向导式建模设备类型（1:1 对齐高惠说明书 4.6 节）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum WizardEquipmentType {
    /// 立式压力容器（下封头 + 筒体 + 上封头 + 耳座）
    #[default]
    VerticalVessel,
    /// 卧式压力容器（左封头 + 筒体 + 右封头 + 双鞍座）
    HorizontalVessel,
    /// 塔式容器（裙座 + 下封头 + 多段筒体 + 上封头）
    Tower,
    /// 固定管板换热器 (BEM)
    FixedHeatExchanger,
    /// U 形管换热器 (BEU)
    UTubeHeatExchanger,
}

impl WizardEquipmentType {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::VerticalVessel => "立式容器",
            Self::HorizontalVessel => "卧式容器",
            Self::Tower => "塔式容器",
            Self::FixedHeatExchanger => "固定管板换热器 (BEM)",
            Self::UTubeHeatExchanger => "U形管换热器 (BEU)",
        }
    }

    /// 全部类型
    pub const ALL: [Self; 5] = [
        Self::VerticalVessel,
        Self::HorizontalVessel,
        Self::Tower,
        Self::FixedHeatExchanger,
        Self::UTubeHeatExchanger,
    ];
}

/// 向导式快速建模参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EquipmentWizardSpec {
    /// 设备类型
    pub equipment_type: WizardEquipmentType,
    /// 设备位号（如 `V-201`、`E-102`、`T-301`）
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 主体材料牌号
    pub material: String,
    /// 主壳体内径 Di（mm）
    pub inner_diameter_mm: f64,
    /// 直筒总长 L（mm）
    pub shell_length_mm: f64,
    /// 主壳体壁厚 δn（mm）
    pub shell_thickness_mm: f64,
    /// 设计压力（MPa）
    pub design_pressure_mpa: f64,
    /// 设计温度（℃）
    pub design_temp_c: f64,
    /// 是否自动附带支座（鞍座/耳座/裙座）
    pub include_supports: bool,
    /// 壳程/主腔腐蚀裕量 C2（mm，票1 P4）
    #[serde(default = "default_wizard_corr_allow")]
    pub corr_allow_mm: f64,
    /// 焊接接头系数 φ（票1 P4）
    #[serde(default = "default_wizard_weld_phi")]
    pub weld_joint_efficiency: f64,
    /// 介质名称（票1 P4）
    #[serde(default = "default_wizard_medium")]
    pub medium: String,
    /// 介质密度（kg/m³，票1 P4）
    #[serde(default = "default_wizard_fluid_density")]
    pub fluid_density_kg_m3: f64,
    /// 设计寿命（年，票1 P4）
    #[serde(default = "default_wizard_design_life")]
    pub design_life_years: u32,
    /// 保温层厚度（mm，0 = 无保温，票1 P4）
    #[serde(default)]
    pub insulation_thickness_mm: f64,
    /// 特种防腐内衬型式（票1 P4：LiningSpec 简化为型式+厚度，其余细部按默认）
    #[serde(default)]
    pub lining_kind: pv_model::LiningKind,
    /// 特种防腐内衬厚度（mm，型式为「无内衬」时忽略）
    #[serde(default)]
    pub lining_thickness_mm: f64,
    /// 管程/B 腔独立设计压力（MPa，仅换热器型式生效，票1 P4 修复 B 腔误抄 A 腔）
    #[serde(default)]
    pub design_pressure_b_mpa: f64,
    /// 管程/B 腔独立设计温度（℃，仅换热器型式生效，票1 P4 修复 B 腔误抄 A 腔）
    #[serde(default)]
    pub design_temp_b_c: f64,
    /// 管程/B 腔独立腐蚀裕量（mm，仅换热器型式生效）
    #[serde(default)]
    pub corr_allow_b_mm: f64,
    /// 技术特性表扩展字段（票2 T6；缺省不覆盖已有项目参数）
    #[serde(default)]
    pub tech_spec: WizardTechSpec,
    /// 初始化模式（生成设备骨架 / 仅建空白项目）
    #[serde(default)]
    pub init_mode: WizardInitMode,
    /// 7 部位主材预设（下发至新建元件构造器与主骨架，Box 化控制向导枚举尺寸）
    #[serde(default)]
    pub material_preset: Box<MaterialPreset>,
    /// 默认管法兰标准代号
    #[serde(default = "default_wizard_flange_standard")]
    pub default_flange_standard: String,
    /// 默认公称压力（MPa）
    #[serde(default = "default_wizard_pn_mpa")]
    pub default_pn_mpa: f64,
    /// 默认接管无缝钢管标准
    #[serde(default = "default_wizard_pipe_standard")]
    pub default_pipe_standard: String,
    /// 标高零点基准（下封头切线 T.L. / 裙座底面 / 卧式中心线）
    #[serde(default = "default_wizard_elevation_datum")]
    pub elevation_datum: String,
    /// 场地基本风压 w0（kPa）
    #[serde(default)]
    pub site_wind_pressure_kpa: Option<f64>,
    /// 抗震设防烈度（6..=9度）
    #[serde(default)]
    pub seismic_intensity: Option<u8>,
    /// 建筑场地类别（I/II/III/IV）
    #[serde(default)]
    pub site_soil_class: Option<String>,
    /// 最低设计金属温度 MDMT（℃）
    #[serde(default)]
    pub mdmt_c: Option<f64>,
    /// 无损检测要求预设
    #[serde(default)]
    pub ndt_requirement: Option<String>,
    /// 焊后热处理要求预设
    #[serde(default)]
    pub pwht: Option<String>,
    /// 显式指定的设备姿态（为空时按设备类型默认决定）
    #[serde(default)]
    pub orientation_override: Option<Orientation>,
}

/// 向导与批量建模可录入的技术特性表字段。
///
/// `None` 表示规格未断言该字段，合并时保留文档现值；所有写入统一经
/// [`pv_model::ProjectMeta`] 的 typed accessor，同步中文键与兼容英文键。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct WizardTechSpec {
    /// 最高工作压力（MPa）
    pub working_pressure_mpa: Option<f64>,
    /// 最高工作温度（℃）
    pub working_temp_c: Option<f64>,
    /// TSG 21 介质相态
    pub medium_phase: Option<TechSpecMediumPhase>,
    /// TSG 21 介质分组
    pub tsg21_medium_group: Option<TechSpecMediumGroup>,
    /// 气密性 / 泄漏试验要求
    pub leak_test: Option<String>,
    /// 保温材料
    pub insulation_material: Option<String>,
    /// 设计使用年限备注
    pub design_life_note: Option<String>,
    /// 监检说明
    pub supervision_note: Option<String>,
    /// 填料信息
    pub filler_info: Option<String>,
}

/// 仅写入规格明确断言的字段，避免批量建模抹除弹窗已录入值。
pub(crate) fn apply_wizard_tech_spec(meta: &mut ProjectMeta, tech_spec: &WizardTechSpec) {
    if let Some(value) = tech_spec.working_pressure_mpa {
        meta.set_working_pressure_mpa(Some(value));
    }
    if let Some(value) = tech_spec.working_temp_c {
        meta.set_working_temp_c(Some(value));
    }
    if let Some(value) = tech_spec.medium_phase {
        meta.set_medium_phase(Some(value));
    }
    if let Some(value) = tech_spec.tsg21_medium_group {
        meta.set_tsg21_medium_group(Some(value));
    }
    if let Some(value) = &tech_spec.leak_test {
        meta.set_leak_test(Some(value));
    }
    if let Some(value) = &tech_spec.insulation_material {
        meta.set_insulation_material(Some(value));
    }
    if let Some(value) = &tech_spec.design_life_note {
        meta.set_design_life_note(Some(value));
    }
    if let Some(value) = &tech_spec.supervision_note {
        meta.set_supervision_note(Some(value));
    }
    if let Some(value) = &tech_spec.filler_info {
        meta.set_filler_info(Some(value));
    }
}

fn default_wizard_corr_allow() -> f64 {
    2.0
}
fn default_wizard_weld_phi() -> f64 {
    0.85
}
fn default_wizard_medium() -> String {
    "水/工艺介质".to_string()
}
fn default_wizard_fluid_density() -> f64 {
    1000.0
}
fn default_wizard_design_life() -> u32 {
    20
}
fn default_wizard_flange_standard() -> String {
    "HG/T 20592-2009".to_string()
}
fn default_wizard_pn_mpa() -> f64 {
    1.6
}
fn default_wizard_pipe_standard() -> String {
    "GB/T 8163-2018".to_string()
}
fn default_wizard_elevation_datum() -> String {
    "下封头切线 T.L.".to_string()
}

impl Default for EquipmentWizardSpec {
    fn default() -> Self {
        Self {
            equipment_type: WizardEquipmentType::HorizontalVessel,
            equipment_tag: "V-201".to_string(),
            equipment_name: "卧式工艺储罐".to_string(),
            material: "Q345R".to_string(),
            inner_diameter_mm: 1600.0,
            shell_length_mm: 4000.0,
            shell_thickness_mm: 14.0,
            design_pressure_mpa: 1.0,
            design_temp_c: 120.0,
            include_supports: true,
            corr_allow_mm: default_wizard_corr_allow(),
            weld_joint_efficiency: default_wizard_weld_phi(),
            medium: default_wizard_medium(),
            fluid_density_kg_m3: default_wizard_fluid_density(),
            design_life_years: default_wizard_design_life(),
            insulation_thickness_mm: 0.0,
            lining_kind: pv_model::LiningKind::None,
            lining_thickness_mm: 0.0,
            design_pressure_b_mpa: 0.0,
            design_temp_b_c: 0.0,
            corr_allow_b_mm: 0.0,
            tech_spec: WizardTechSpec::default(),
            init_mode: WizardInitMode::BuildSkeleton,
            material_preset: Box::default(),
            default_flange_standard: default_wizard_flange_standard(),
            default_pn_mpa: default_wizard_pn_mpa(),
            default_pipe_standard: default_wizard_pipe_standard(),
            elevation_datum: default_wizard_elevation_datum(),
            site_wind_pressure_kpa: None,
            seismic_intensity: None,
            site_soil_class: None,
            mdmt_c: None,
            ndt_requirement: None,
            pwht: None,
            orientation_override: None,
        }
    }
}

/// 清理模板名避免路径穿越，返回安全 `.json` 文件名
fn sanitize_wizard_template_filename(raw: &str) -> Result<String, String> {
    let trimmed = raw
        .trim()
        .trim_end_matches(".json")
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err("向导模板名称不能为空或包含非法路径字符".to_string());
    }
    Ok(format!("{trimmed}.json"))
}

/// 根据介质名称推断合理的 TSG 21 介质相态默认值
fn infer_default_medium_phase(medium: &str, design_p_mpa: f64) -> TechSpecMediumPhase {
    if design_p_mpa < 0.0 {
        return TechSpecMediumPhase::LiquidBelowBoilingPoint;
    }
    let m = medium;
    if m.contains("气")
        || m.contains("汽")
        || m.contains("氨")
        || m.contains("氯")
        || m.contains("H2")
        || m.contains("NH3")
        || m.contains("N2")
        || m.contains("CO")
    {
        TechSpecMediumPhase::GasOrLiquefiedGas
    } else {
        TechSpecMediumPhase::LiquidBelowBoilingPoint
    }
}

/// 根据介质名称与标准危害表推断 TSG 21 介质分组默认值
fn infer_default_medium_group(medium: &str) -> TechSpecMediumGroup {
    let lower = medium.to_ascii_lowercase();
    for rec in pv_standards::MEDIUM_HAZARD_TABLE {
        if rec.tsg21_group.contains("第一")
            && (rec
                .medium_name
                .split(['/', ' '])
                .any(|part| !part.is_empty() && medium.contains(part))
                || (!rec.formula.is_empty() && lower.contains(&rec.formula.to_ascii_lowercase())))
        {
            return TechSpecMediumGroup::Group1ToxicOrExplosive;
        }
    }
    TechSpecMediumGroup::Group2General
}

/// 将计算推荐壁厚向上圆整至 GB 钢板常见供货规格
fn round_up_standard_plate_thickness_mm(raw_mm: f64) -> f64 {
    const PLATES: [f64; 22] = [
        4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 30.0, 32.0,
        34.0, 36.0, 40.0, 45.0, 50.0, 60.0,
    ];
    for p in PLATES {
        if p + 1e-6 >= raw_mm {
            return p;
        }
    }
    (raw_mm / 2.0).ceil() * 2.0
}

impl EquipmentWizardSpec {
    /// 切换初始化模式为「仅建空白项目（应用预设）」
    pub fn set_empty_with_defaults(&mut self) {
        self.init_mode = WizardInitMode::EmptyWithDefaults;
    }

    /// 切换初始化模式为「生成三维设备骨架」
    pub fn set_build_skeleton(&mut self) {
        self.init_mode = WizardInitMode::BuildSkeleton;
    }

    /// 判断当前是否为「仅建空白项目」模式
    #[must_use]
    pub fn is_empty_with_defaults(&self) -> bool {
        self.init_mode == WizardInitMode::EmptyWithDefaults
    }

    /// 返回当前实际设备姿态（显式指定优先，否则按设备型式决定）
    #[must_use]
    pub fn resolved_orientation(&self) -> Orientation {
        if let Some(ori) = self.orientation_override {
            return ori;
        }
        match self.equipment_type {
            WizardEquipmentType::VerticalVessel | WizardEquipmentType::Tower => {
                Orientation::Vertical
            }
            WizardEquipmentType::HorizontalVessel
            | WizardEquipmentType::FixedHeatExchanger
            | WizardEquipmentType::UTubeHeatExchanger => Orientation::Horizontal,
        }
    }

    /// 设置显式设备姿态并按常规习惯同步推荐标高基准
    pub fn set_orientation(&mut self, orientation: Orientation) {
        self.orientation_override = Some(orientation);
        self.elevation_datum = match (self.equipment_type, orientation) {
            (WizardEquipmentType::Tower, Orientation::Vertical) => "裙座底面".to_string(),
            (_, Orientation::Vertical) => "下封头切线 T.L.".to_string(),
            (_, Orientation::Horizontal) => "卧式中心线".to_string(),
            _ => "装配基准面".to_string(),
        };
    }

    /// 一键切换标准套系（`HG/T 20592 欧标` / `HG/T 20615 美标` / `SH/T 3406`）
    pub fn apply_standard_suite(&mut self, suite: &str) {
        if suite.contains("20615") || suite.contains("美标") {
            self.default_flange_standard = "HG/T 20615-2009".to_string();
            self.default_pipe_standard = "SH/T 3405-2017".to_string();
        } else if suite.contains("3406") {
            self.default_flange_standard = "SH/T 3406-2022 (PN)".to_string();
            self.default_pipe_standard = "SH/T 3405-2017".to_string();
        } else {
            self.default_flange_standard = "HG/T 20592-2009".to_string();
            self.default_pipe_standard = "GB/T 8163-2018".to_string();
        }
    }

    /// 返回用户向导工况模板目录（统一经 `AppPaths::resolve().config_dir.join("wizard_templates")`）
    #[must_use]
    pub fn wizard_templates_dir() -> PathBuf {
        pv_storage::app_paths::AppPaths::resolve()
            .config_dir
            .join("wizard_templates")
    }

    /// 保存当前向导工况至指定目录下的模板 JSON 文件
    pub fn save_template_to_dir(&self, dir: &Path, name: &str) -> Result<PathBuf, String> {
        let fname = sanitize_wizard_template_filename(name)?;
        std::fs::create_dir_all(dir).map_err(|e| format!("创建向导模板目录失败: {e}"))?;
        let path = dir.join(fname);
        let text =
            serde_json::to_string_pretty(self).map_err(|e| format!("序列化向导模板失败: {e}"))?;
        std::fs::write(&path, text).map_err(|e| format!("写入向导模板失败: {e}"))?;
        Ok(path)
    }

    /// 保存当前向导工况至标准配置目录 `wizard_templates/`
    pub fn save_template(&self, name: &str) -> Result<PathBuf, String> {
        let dir = Self::wizard_templates_dir();
        self.save_template_to_dir(&dir, name)
    }

    /// 从指定目录加载向导工况模板
    pub fn load_template_from_dir(dir: &Path, name: &str) -> Result<Self, String> {
        let fname = sanitize_wizard_template_filename(name)?;
        let path = dir.join(fname);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("读取向导模板失败: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("解析向导模板失败: {e}"))
    }

    /// 从标准配置目录加载向导工况模板
    pub fn load_template(name: &str) -> Result<Self, String> {
        let dir = Self::wizard_templates_dir();
        Self::load_template_from_dir(&dir, name)
    }

    /// 列出指定目录下所有已保存模板名
    #[must_use]
    pub fn list_templates_in_dir(dir: &Path) -> Vec<String> {
        let mut names = Vec::new();
        if let Ok(rd) = std::fs::read_dir(dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json")
                    && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                {
                    names.push(stem.to_string());
                }
            }
        }
        names.sort();
        names
    }

    /// 列出标准配置目录下所有已保存模板名
    #[must_use]
    pub fn list_templates() -> Vec<String> {
        let dir = Self::wizard_templates_dir();
        Self::list_templates_in_dir(&dir)
    }

    /// 实时估算右栏摘要：返回 `(TSG 21 预划类, GB/T 150 推荐名义壁厚 mm, 估算总容积 m³, 估算干重 kg)`
    #[must_use]
    pub fn recommend_thickness_and_preview(&self) -> (String, f64, f64, f64) {
        let (di, len, cur_thk) = effective_wizard_dimensions(self);
        let p = self.design_pressure_mpa.clamp(
            WIZARD_FIELD_LIMITS.design_pressure_mpa[0],
            WIZARD_FIELD_LIMITS.design_pressure_mpa[1],
        );
        let phi = self.weld_joint_efficiency.clamp(0.6, 1.0);
        let mat_info = lookup_gb150_material(&self.material, cur_thk, self.design_temp_c);
        let sigma_t = mat_info.sigma_t_mpa.max(80.0);
        let calc_thk = if p < 0.0 {
            // 外压/全真空简化刚度与临界失稳初估（含外压防失稳经验下限与 C2）
            let p_ext = p.abs().max(0.1);
            let approx_crit = (p_ext * di * len.min(4000.0)).powf(0.4) * 0.42;
            approx_crit.max(di / 160.0).max(5.0) + self.corr_allow_mm.max(0.0)
        } else {
            let denom = (2.0 * sigma_t * phi - p).max(20.0);
            (p * di) / denom + self.corr_allow_mm.max(0.0) + 1.0
        };
        let min_stiff = (di / 300.0).clamp(4.0, 14.0);
        let rec_thk = round_up_standard_plate_thickness_mm(calc_thk.max(min_stiff)).clamp(
            WIZARD_FIELD_LIMITS.shell_thickness_mm[0],
            WIZARD_FIELD_LIMITS.shell_thickness_mm[1],
        );

        let r_m = di * 0.0005;
        let l_m = len * 0.001;
        let cyl_v = std::f64::consts::PI * r_m * r_m * l_m;
        let two_heads_v = (4.0 / 3.0) * std::f64::consts::PI * r_m * r_m * (di * 0.00025);
        let est_vol_m3 = cyl_v + two_heads_v;

        let t_m = cur_thk * 0.001;
        let shell_wt =
            std::f64::consts::PI * (di * 0.001 + t_m) * l_m * t_m * mat_info.density_kg_m3;
        let head_wt = 2.0 * 1.18 * std::f64::consts::PI * r_m * r_m * t_m * mat_info.density_kg_m3;
        let est_wt_kg = (shell_wt + head_wt) * 1.12;

        let mut preview_spec = self.clone();
        preview_spec.init_mode = WizardInitMode::BuildSkeleton;
        let doc = build_wizard_document(&preview_spec);
        let hazard = match doc.meta.tsg21_medium_group() {
            Some(TechSpecMediumGroup::Group1ToxicOrExplosive) => {
                pv_calc::MediumHazardGroup::Group1ToxicOrExplosive
            }
            _ => pv_calc::MediumHazardGroup::Group2General,
        };
        let tsg_label = if p < 0.0 {
            "全真空 / 外压容器（按 GB/T 150 外压校核）".to_string()
        } else {
            let report = StrengthReportEngine::evaluate(&doc, hazard, false);
            report.tsg21.category_name
        };

        (tsg_label, rec_thk, est_vol_m3, est_wt_kg)
    }
}

/// 向导建模关键字段的上下限单一真源（票1 P4：引擎 clamp 与桌面弹窗输入范围同源）
///
/// 元素含义：`[下限, 上限]`；桌面弹窗的 DragValue `.range()` 直接引用本表，
/// 引擎侧 `build_wizard_document` 的 clamp 也引用本表——两处上下限永不漂移。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WizardFieldLimits {
    /// 主壳体内径 Di（mm）
    pub inner_diameter_mm: [f64; 2],
    /// 直筒段长度 L（mm）
    pub shell_length_mm: [f64; 2],
    /// 壳体名义壁厚 δn（mm）
    pub shell_thickness_mm: [f64; 2],
    /// 设计/工作压力范围（MPa，开放 `-0.1` 支持全真空/外压）
    pub design_pressure_mpa: [f64; 2],
}

/// 向导建模字段上下限（GB/T 150 常规设备与全真空容器适用范围）
pub const WIZARD_FIELD_LIMITS: WizardFieldLimits = WizardFieldLimits {
    inner_diameter_mm: [300.0, 12_000.0],
    shell_length_mm: [500.0, 40_000.0],
    shell_thickness_mm: [4.0, 150.0],
    design_pressure_mpa: [-0.1, 35.0],
};

/// 计算向导参数收敛后的实际生成尺寸（票1 P4：完成提示按实际生成值而非原始输入）
#[must_use]
pub fn effective_wizard_dimensions(spec: &EquipmentWizardSpec) -> (f64, f64, f64) {
    (
        spec.inner_diameter_mm.clamp(
            WIZARD_FIELD_LIMITS.inner_diameter_mm[0],
            WIZARD_FIELD_LIMITS.inner_diameter_mm[1],
        ),
        spec.shell_length_mm.clamp(
            WIZARD_FIELD_LIMITS.shell_length_mm[0],
            WIZARD_FIELD_LIMITS.shell_length_mm[1],
        ),
        spec.shell_thickness_mm.clamp(
            WIZARD_FIELD_LIMITS.shell_thickness_mm[0],
            WIZARD_FIELD_LIMITS.shell_thickness_mm[1],
        ),
    )
}

/// 票1 P4：超限参数显式收敛提示（不再静默 clamp）——返回空切片表示全部在限内
#[must_use]
pub fn wizard_clamp_warnings(spec: &EquipmentWizardSpec) -> Vec<String> {
    let mut out = Vec::new();
    let (di, len, thk) = effective_wizard_dimensions(spec);
    if (di - spec.inner_diameter_mm).abs() > 1e-9 {
        out.push(format!(
            "主壳体内径 Di {:.0}→{di:.0} mm（限 {:.0}~{:.0}）",
            spec.inner_diameter_mm,
            WIZARD_FIELD_LIMITS.inner_diameter_mm[0],
            WIZARD_FIELD_LIMITS.inner_diameter_mm[1]
        ));
    }
    if (len - spec.shell_length_mm).abs() > 1e-9 {
        out.push(format!(
            "直筒段长度 {:.0}→{len:.0} mm（限 {:.0}~{:.0}）",
            spec.shell_length_mm,
            WIZARD_FIELD_LIMITS.shell_length_mm[0],
            WIZARD_FIELD_LIMITS.shell_length_mm[1]
        ));
    }
    if (thk - spec.shell_thickness_mm).abs() > 1e-9 {
        out.push(format!(
            "壳体壁厚 δn {:.1}→{thk:.1} mm（限 {:.0}~{:.0}）",
            spec.shell_thickness_mm,
            WIZARD_FIELD_LIMITS.shell_thickness_mm[0],
            WIZARD_FIELD_LIMITS.shell_thickness_mm[1]
        ));
    }
    let clamped_p = spec.design_pressure_mpa.clamp(
        WIZARD_FIELD_LIMITS.design_pressure_mpa[0],
        WIZARD_FIELD_LIMITS.design_pressure_mpa[1],
    );
    if (clamped_p - spec.design_pressure_mpa).abs() > 1e-9 {
        out.push(format!(
            "设计压力 {:.2}→{clamped_p:.2} MPa（限 -0.1~35.0）",
            spec.design_pressure_mpa
        ));
    }
    out
}

/// 批量管口导入单行标注（票4 X2）：标记哪些单元格为默认值/推断值，供导入预览逐格提示
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatchNozzleRowAnnotations {
    /// CSV 原始行号（1 起始，按文本行计，含表头与注释行）
    pub line_no: usize,
    /// 外伸 H 缺列或无法解析，按默认外伸补齐
    pub projection_mm_is_default: bool,
    /// 壁厚缺列或无法解析，按 DN 分档推断
    pub wall_thickness_mm_is_inferred: bool,
    /// 轴向距缺列或无法解析，按默认 500 mm 补齐
    pub axial_offset_mm_is_default: bool,
    /// 方位角缺列或无法解析，按默认 0° 补齐
    pub angle_deg_is_default: bool,
    /// PN 缺列或无法解析，按默认 1.6 MPa 补齐
    pub pn_mpa_is_default: bool,
    /// 材料缺列或为空，回退默认材料
    pub material_is_default: bool,
    /// 人孔判定为自动推断（非 CSV 显式给出）
    pub manhole_is_inferred: bool,
    /// 人孔推断依据（`DN≥450` / `位号以 M 开头` / `位号含「人孔」`）
    pub manhole_reason: &'static str,
    /// 补强圈因人孔推断被强制置真（逐行取消人孔时应一并回退）
    pub repad_forced_by_manhole: bool,
}

/// 批量管口导入解析结果行：规格 + 标注（票4 X2）
#[derive(Debug, Clone, PartialEq)]
pub struct BatchNozzleRowParsed {
    /// 管口规格（与旧接口字段一致）
    pub spec: BatchNozzleSpec,
    /// 本行默认值/推断值标注
    pub annotations: BatchNozzleRowAnnotations,
}

impl BatchNozzleRowParsed {
    /// CSV 原始行号（1 起始）
    #[must_use]
    pub const fn line_no(&self) -> usize {
        self.annotations.line_no
    }
}

/// 批量管口导入被跳过的文本行及原因（票4 X2：不再静默丢弃）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchNozzleSkippedLine {
    /// CSV 原始行号（1 起始）
    pub line_no: usize,
    /// 跳过原因（如「DN 列无法解析为数字」「位号为空」）
    pub reason: String,
}

/// 批量管口导入预检结果：成功行 + 跳过行（票4 X2）
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BatchNozzleParseOutcome {
    /// 解析成功的行（含默认值/推断值标注）
    pub rows: Vec<BatchNozzleRowParsed>,
    /// 被跳过的行（带行号与原因）
    pub skipped: Vec<BatchNozzleSkippedLine>,
}

/// 壁厚按 DN 分档推断（与高惠 4.6 节惯例一致：DN≥450 → 12，DN≥200 → 10，其余 → 6）
#[must_use]
pub fn infer_nozzle_wall_thickness_mm(dn_mm: f64) -> f64 {
    if dn_mm >= 450.0 {
        12.0
    } else if dn_mm >= 200.0 {
        10.0
    } else {
        6.0
    }
}

/// 智能解析管口表 CSV / Excel 制表符粘贴文本（自动跳过表头、支持中英文列、兼容 6~13 列）
///
/// 列顺序：`位号, DN, 外伸H, 壁厚, 轴向距, 方位角[, 补强1/0[, PN[, 材料[, 法兰标准[, 型式[, 密封面[, Class]]]]]]]`
/// 票4 X2：本函数为兼容旧调用方的薄包装；需要默认值/推断值标注与跳过行原因时，
/// 请使用 [`parse_nozzle_csv_text_outcome`]。
#[must_use]
pub fn parse_nozzle_csv_text(
    text: &str,
    default_material: &str,
    default_proj_mm: f64,
) -> Vec<BatchNozzleSpec> {
    parse_nozzle_csv_text_outcome(text, default_material, default_proj_mm)
        .rows
        .into_iter()
        .map(|row| row.spec)
        .collect()
}

/// 智能解析管口表 CSV / Excel 制表符粘贴文本，并返回逐行默认值/推断值标注与跳过行原因（票4 X2 导入预检）
///
/// 缺列单元格仍按原有规则补默认值（外伸按调用方默认、壁厚按 DN 分档、轴向 500、
/// 方位 0、PN 1.6、材料回退），但每个补值单元格都会在返回标注中显式标出；
/// 位号以 M 开头或 DN≥450 自动判人孔同样标注为「推断」，供预览界面逐行取消。
#[must_use]
pub fn parse_nozzle_csv_text_outcome(
    text: &str,
    default_material: &str,
    default_proj_mm: f64,
) -> BatchNozzleParseOutcome {
    let mut out = BatchNozzleParseOutcome::default();
    let fallback_mat = if default_material.trim().is_empty() {
        "20#"
    } else {
        default_material.trim()
    };
    for (line_idx, raw_line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split([',', '\t', ';']).map(str::trim).collect();
        if parts.len() < 2 {
            out.skipped.push(BatchNozzleSkippedLine {
                line_no,
                reason: "列数不足（至少需要 位号, DN 两列）".to_string(),
            });
            continue;
        }
        if parts[0].is_empty() {
            out.skipped.push(BatchNozzleSkippedLine {
                line_no,
                reason: "位号为空".to_string(),
            });
            continue;
        }
        // 自动跳过表头行（第 2 列无法解析为数字，如 "DN" / "公称直径"）
        let dn_raw = parts[1];
        let dn_clean = if dn_raw
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("dn"))
        {
            dn_raw[2..].trim()
        } else {
            dn_raw
        };
        let Ok(dn) = dn_clean.parse::<f64>() else {
            out.skipped.push(BatchNozzleSkippedLine {
                line_no,
                reason: format!("DN 列「{dn_raw}」无法解析为数字（可能为表头行）"),
            });
            continue;
        };
        let mut ann = BatchNozzleRowAnnotations {
            line_no,
            ..BatchNozzleRowAnnotations::default()
        };
        let proj = match parts.get(2).and_then(|v| v.parse::<f64>().ok()) {
            Some(v) => v,
            None => {
                ann.projection_mm_is_default = true;
                default_proj_mm
            }
        };
        let wt = match parts.get(3).and_then(|v| v.parse::<f64>().ok()) {
            Some(v) => v,
            None => {
                ann.wall_thickness_mm_is_inferred = true;
                infer_nozzle_wall_thickness_mm(dn)
            }
        };
        let ax = match parts.get(4).and_then(|v| v.parse::<f64>().ok()) {
            Some(v) => v,
            None => {
                ann.axial_offset_mm_is_default = true;
                500.0
            }
        };
        let ang = match parts.get(5).and_then(|v| v.parse::<f64>().ok()) {
            Some(v) => v,
            None => {
                ann.angle_deg_is_default = true;
                0.0
            }
        };
        let repad = parts.get(6).is_some_and(|v| {
            *v == "1" || *v == "是" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("y")
        });
        let pn = match parts.get(7).and_then(|v| {
            let cleaned = if v.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("pn")) {
                v[2..].trim()
            } else {
                *v
            };
            cleaned.parse::<f64>().ok()
        }) {
            Some(v) => v,
            None => {
                ann.pn_mpa_is_default = true;
                1.6
            }
        };
        let mat = match parts.get(8).filter(|s| !s.is_empty()) {
            Some(s) => (*s).to_string(),
            None => {
                ann.material_is_default = true;
                fallback_mat.to_string()
            }
        };
        let mut flange_spec = pv_model::NozzleFlangeSpec::default();
        if let Some(std) = parts.get(9).filter(|s| !s.is_empty()) {
            flange_spec.standard = (*std).to_string();
        }
        if let Some(ft) = parts.get(10).filter(|s| !s.is_empty()) {
            flange_spec.flange_type = (*ft).to_string();
        }
        if let Some(fc) = parts.get(11).filter(|s| !s.is_empty()) {
            flange_spec.facing = (*fc).to_string();
        }
        if let Some(cl_raw) = parts.get(12).filter(|s| !s.is_empty()) {
            let cl_clean = cl_raw
                .trim_start_matches(|c: char| !c.is_ascii_digit())
                .trim();
            flange_spec.class_rating = cl_clean.parse::<u32>().ok();
        }
        let tag = parts[0].to_string();
        // 票 4 T4-B：取消 dn >= 450 强转人孔；仅按明确人孔位号（M 开头或含“人孔”）识别
        let (is_mh, mh_reason) = if tag.starts_with('M') || tag.starts_with('m') {
            (true, "位号以 M 开头")
        } else if tag.contains("人孔") {
            (true, "位号含「人孔」")
        } else {
            (false, "")
        };
        if is_mh {
            ann.manhole_is_inferred = true;
            ann.manhole_reason = mh_reason;
        }
        if is_mh && !repad {
            ann.repad_forced_by_manhole = true;
        }
        out.rows.push(BatchNozzleRowParsed {
            spec: BatchNozzleSpec {
                name: tag,
                dn_mm: dn,
                projection_mm: proj,
                wall_thickness_mm: wt,
                axial_offset_mm: ax,
                angle_deg: ang,
                has_repad: repad || is_mh,
                pn_mpa: pn,
                is_manhole: is_mh,
                material: mat,
                flange_spec,
            },
            annotations: ann,
        });
    }
    out
}

/// 批量管口导入单行规格（对齐高惠说明书 4.6 节表格一次生成多个管口）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BatchNozzleSpec {
    /// 管口位号（如 `N1` / `M1`）
    pub name: String,
    /// 公称直径 DN（mm）
    pub dn_mm: f64,
    /// 外伸高度（mm，从壳体中心轴算起）
    pub projection_mm: f64,
    /// 接管壁厚（mm）
    pub wall_thickness_mm: f64,
    /// 轴向偏移（mm，距父主构件起点）
    pub axial_offset_mm: f64,
    /// 方位角（度）
    pub angle_deg: f64,
    /// 是否带补强圈
    pub has_repad: bool,
    /// 公称压力（MPa）
    pub pn_mpa: f64,
    /// 是否为人孔
    pub is_manhole: bool,
    /// 材料牌号
    pub material: String,
    /// 管法兰选型规格（标准/型式/密封面/Class等级）
    #[serde(default)]
    pub flange_spec: pv_model::NozzleFlangeSpec,
}

/// 根据向导参数构建完整参数化设备文档（支持立/卧容器、塔器、固定管板/U形管换热器）
pub(crate) fn build_wizard_document(spec: &EquipmentWizardSpec) -> PvDocument {
    // 票1 P4：clamp 上下限单一真源（WIZARD_FIELD_LIMITS），桌面弹窗同源引用
    let di = spec.inner_diameter_mm.clamp(
        WIZARD_FIELD_LIMITS.inner_diameter_mm[0],
        WIZARD_FIELD_LIMITS.inner_diameter_mm[1],
    );
    let len = spec.shell_length_mm.clamp(
        WIZARD_FIELD_LIMITS.shell_length_mm[0],
        WIZARD_FIELD_LIMITS.shell_length_mm[1],
    );
    let thk = spec.shell_thickness_mm.clamp(
        WIZARD_FIELD_LIMITS.shell_thickness_mm[0],
        WIZARD_FIELD_LIMITS.shell_thickness_mm[1],
    );
    let design_p_a = spec.design_pressure_mpa.clamp(
        WIZARD_FIELD_LIMITS.design_pressure_mpa[0],
        WIZARD_FIELD_LIMITS.design_pressure_mpa[1],
    );
    let design_p_b = spec.design_pressure_b_mpa.clamp(
        WIZARD_FIELD_LIMITS.design_pressure_mpa[0],
        WIZARD_FIELD_LIMITS.design_pressure_mpa[1],
    );
    let mut preset = (*spec.material_preset).clone();
    if !spec.material.trim().is_empty() {
        preset.shell_plate = spec.material.clone();
    }
    let support_mat = if preset.support_steel.trim().is_empty() {
        "Q235B"
    } else {
        preset.support_steel.as_str()
    };
    let flange_mat = if preset.flange_forging.trim().is_empty() {
        "16MnIII"
    } else {
        preset.flange_forging.as_str()
    };
    let internal_mat = if preset.internal_part.trim().is_empty() {
        "S30408"
    } else {
        preset.internal_part.as_str()
    };
    let wizard_density =
        lookup_gb150_material(&spec.material, thk, spec.design_temp_c).density_kg_m3;
    let support_density = lookup_gb150_material(support_mat, 12.0, 20.0).density_kg_m3;
    let tubesheet_density =
        lookup_gb150_material(flange_mat, (thk * 4.5).clamp(45.0, 120.0), 20.0).density_kg_m3;
    let internal_density = lookup_gb150_material(internal_mat, 6.0, 20.0).density_kg_m3;
    let orientation = spec.resolved_orientation();
    let is_hx = matches!(
        spec.equipment_type,
        WizardEquipmentType::FixedHeatExchanger | WizardEquipmentType::UTubeHeatExchanger
    );

    let mut doc = PvDocument {
        schema_version: 1,
        title: format!(
            "{}_{}.pvdoc",
            spec.equipment_tag,
            spec.equipment_type.label()
        ),
        dirty: true,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: spec.equipment_tag.clone(),
            equipment_name: spec.equipment_name.clone(),
            equipment_type: spec.equipment_type.label().to_string(),
            design_code: if is_hx {
                "GB/T 150.1~150.4-2024 《压力容器》 / GB/T 151-2026 《热交换器》".to_string()
            } else {
                "GB/T 150.1~150.4-2024 《压力容器》".to_string()
            },
            design_pressure_a_mpa: design_p_a,
            // 票1 P4 修复：B 腔（管程/夹套）独立输入，仅换热器型式生效，不再误抄 A 腔
            design_pressure_b_mpa: if is_hx { design_p_b } else { 0.0 },
            design_temp_a_c: spec.design_temp_c,
            design_temp_b_c: if is_hx { spec.design_temp_b_c } else { 0.0 },
            corr_allow_a_mm: spec.corr_allow_mm,
            corr_allow_b_mm: if is_hx { spec.corr_allow_b_mm } else { 0.0 },
            weld_joint_efficiency: spec.weld_joint_efficiency,
            medium: spec.medium.clone(),
            fluid_density_kg_m3: spec.fluid_density_kg_m3,
            design_life_years: spec.design_life_years,
            material_preset: preset.clone(),
            default_flange_standard: if spec.default_flange_standard.trim().is_empty() {
                default_wizard_flange_standard()
            } else {
                spec.default_flange_standard.clone()
            },
            default_pn_mpa: spec.default_pn_mpa,
            default_pipe_standard: if spec.default_pipe_standard.trim().is_empty() {
                default_wizard_pipe_standard()
            } else {
                spec.default_pipe_standard.clone()
            },
            elevation_datum: if spec.elevation_datum.trim().is_empty() {
                default_wizard_elevation_datum()
            } else {
                spec.elevation_datum.clone()
            },
            site_wind_pressure_kpa: spec.site_wind_pressure_kpa,
            seismic_intensity: spec.seismic_intensity,
            site_soil_class: spec.site_soil_class.clone(),
            mdmt_c: spec.mdmt_c,
            extra_params: ProjectMeta::default_engineering_extra_params(),
            ..ProjectMeta::default()
        },
        lining: LiningSpec {
            kind: spec.lining_kind,
            thickness_mm: if spec.lining_kind == pv_model::LiningKind::None {
                0.0
            } else {
                spec.lining_thickness_mm
            },
            ..LiningSpec::default()
        },
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 100,
        standard_snapshot: None,
    };
    doc.meta
        .set_insulation_thickness_mm(Some(spec.insulation_thickness_mm));
    // 先写入零 TBD 完整技术特性默认值，再用用户显式 tech_spec 覆盖
    doc.meta.set_working_pressure_mpa(Some(if design_p_a < 0.0 {
        design_p_a
    } else {
        (design_p_a * 0.85).max(0.0)
    }));
    doc.meta.set_working_temp_c(Some(spec.design_temp_c));
    doc.meta
        .set_medium_phase(Some(infer_default_medium_phase(&spec.medium, design_p_a)));
    doc.meta
        .set_tsg21_medium_group(Some(infer_default_medium_group(&spec.medium)));
    doc.meta.set_leak_test(Some(if design_p_a < 0.0 {
        "按设计图执行真空氦质谱检漏或0.1MPa气密性试验"
    } else {
        "按GB/T 150.1水压试验；一类极度/高度毒性介质另行气密试验"
    }));
    doc.meta
        .set_insulation_material(Some(if spec.insulation_thickness_mm > 0.0 {
            "岩棉/硅酸铝保温"
        } else {
            "无保温"
        }));
    doc.meta.set_design_life_note(Some("正常操作使用年限"));
    doc.meta.set_supervision_note(Some(if design_p_a < 0.0 {
        "真空/外压设备，按图检验并出厂耐压/检漏报告"
    } else {
        "按 TSG 21-2016 规定确定制造监督检验"
    }));
    doc.meta
        .set_filler_info(Some(if spec.equipment_type == WizardEquipmentType::Tower {
            "规整/散堆塔填料（详内件表）"
        } else {
            "无填料"
        }));
    if let Some(ref ndt) = spec.ndt_requirement
        && !ndt.trim().is_empty()
    {
        doc.meta.set_ndt_requirement(Some(ndt));
    }
    if let Some(ref pwht) = spec.pwht
        && !pwht.trim().is_empty()
    {
        doc.meta.set_pwht(Some(pwht));
    }
    if let Some(w) = spec.site_wind_pressure_kpa {
        doc.meta
            .extra_params
            .insert("基本风压Po(Pa)".to_string(), format!("{:.0}", w * 1000.0));
    }
    if let Some(seis) = spec.seismic_intensity {
        doc.meta
            .extra_params
            .insert("抗震设防烈度".to_string(), format!("{seis}度"));
    }
    if let Some(ref sc) = spec.site_soil_class
        && !sc.trim().is_empty()
    {
        doc.meta
            .extra_params
            .insert("场地类别".to_string(), format!("{sc}类"));
    }
    apply_wizard_tech_spec(&mut doc.meta, &spec.tech_spec);

    let ap_id = doc.alloc_id();
    if spec.init_mode == WizardInitMode::EmptyWithDefaults {
        doc.assemblies.push(AssemblyPoint {
            id: ap_id,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation,
            custom_frame: None,
            main_chain: Vec::new(),
        });
        return doc;
    }
    let mut chain = Vec::new();

    if spec.equipment_type == WizardEquipmentType::Tower && spec.include_supports {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "塔器裙座".to_string(),
            material: support_mat.to_string(),
            density_kg_m3: support_density,
            kind: MainComponentKind::Skirt {
                top_diameter_mm: di,
                bottom_diameter_mm: di + 160.0,
                thickness_mm: (thk + 2.0).max(12.0),
                height_mm: 2400.0,
                overlap_bottom_head: true,
                base_ring_od_mm: di + 320.0,
                base_ring_thickness_mm: 24.0,
                anchor_bolt_count: 16,
                anchor_bolt_size: "M36".to_string(),
                anchor_bolt_circle_mm: di + 200.0,
                chair_spec: Default::default(),
            },
            visual: PartVisual::rgb(112, 134, 158),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: if orientation == Orientation::Vertical {
            "下椭圆封头".to_string()
        } else {
            "左椭圆封头".to_string()
        },
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: di,
            thickness_mm: thk,
            blank_thickness_mm: thk + 2.0,
            min_formed_thickness_mm: thk * 0.85,
            straight_flange_mm: if di >= 2000.0 { 40.0 } else { 25.0 },
            flipped: true,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    if is_hx {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "前管箱筒体".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: thk,
                length_mm: (di * 0.55).clamp(400.0, 900.0),
            },
            visual: PartVisual::rgba(86, 178, 218, 190),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "主管板1".to_string(),
            material: flange_mat.to_string(),
            density_kg_m3: tubesheet_density,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: di + 160.0,
                thickness_mm: (thk * 4.5).clamp(45.0, 120.0),
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: ((di / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
            },
            visual: PartVisual::rgb(214, 58, 98),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    let mut shell_atts = Vec::new();
    if spec.include_supports {
        match spec.equipment_type {
            WizardEquipmentType::HorizontalVessel
            | WizardEquipmentType::FixedHeatExchanger
            | WizardEquipmentType::UTubeHeatExchanger => {
                let h_center = di * 0.65 + 220.0;
                for (lbl, pos) in [("鞍座1(固定)", len * 0.2), ("鞍座2(滑动)", len * 0.8)] {
                    shell_atts.push(Attachment {
                        id: doc.alloc_id(),
                        name: lbl.to_string(),
                        material: support_mat.to_string(),
                        density_kg_m3: support_density,
                        kind: AttachmentKind::Saddle {
                            axial_offset_mm: pos,
                            center_height_mm: h_center,
                            wrap_angle_deg: 120.0,
                            width_mm: 240.0,
                            spec: Default::default(),
                        },
                        visual: PartVisual::rgb(138, 184, 52),
                        mfg: MfgStatus::default(),
                    });
                }
            }
            WizardEquipmentType::VerticalVessel => {
                shell_atts.push(Attachment {
                    id: doc.alloc_id(),
                    name: "耳座×4".to_string(),
                    material: support_mat.to_string(),
                    density_kg_m3: support_density,
                    kind: AttachmentKind::SupportLug {
                        axial_offset_mm: len * 0.55,
                        count: 4,
                        start_angle_deg: 45.0,
                        slotted_hole: true,
                    },
                    visual: PartVisual::rgb(166, 186, 56),
                    mfg: MfgStatus::default(),
                });
            }
            WizardEquipmentType::Tower => {}
        }
    }

    if is_hx {
        let is_u = spec.equipment_type == WizardEquipmentType::UTubeHeatExchanger;
        shell_atts.push(Attachment {
            id: doc.alloc_id(),
            name: if is_u {
                "U形管束".to_string()
            } else {
                "固定管板管束".to_string()
            },
            material: internal_mat.to_string(),
            density_kg_m3: internal_density,
            kind: AttachmentKind::TubeBundle {
                bundle_kind: if is_u {
                    TubeBundleKind::UTube
                } else {
                    TubeBundleKind::FixedTubesheet
                },
                layout_pattern: TubeLayoutPattern::Triangular30,
                tube_od_mm: 25.0,
                tube_wall_thickness_mm: 2.0,
                pitch_mm: 34.0,
                length_mm: if is_u { len * 0.86 } else { len },
                outer_limit_dia_mm: (di - 80.0).max(200.0),
                baffle_count: ((len / 550.0).round() as u32).clamp(3, 18),
                baffle_cut_ratio: 0.25,
                tie_rod_count: 6,
                tie_rod_dia_mm: 12.0,
                pass_partition_lanes: if is_u { 1 } else { 0 },
                u_bend_min_radius_mm: if is_u { 50.0 } else { 0.0 },
                axial_start_mm: 0.0,
                center_exclude_dia_mm: 0.0,
                disabled_tube_indices: Vec::new(),
                tie_rod_tube_indices: Vec::new(),
            },
            visual: PartVisual::rgb(208, 148, 86),
            mfg: MfgStatus::default(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "主壳体筒体".to_string(),
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: di,
            thickness_mm: thk,
            length_mm: len,
        },
        visual: if is_hx {
            PartVisual::rgba(222, 84, 152, 118)
        } else {
            PartVisual::rgba(82, 178, 224, 215)
        },
        mfg: MfgStatus::default(),
        attachments: shell_atts,
    });

    if spec.equipment_type == WizardEquipmentType::FixedHeatExchanger {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "主管板2".to_string(),
            material: flange_mat.to_string(),
            density_kg_m3: tubesheet_density,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: di + 160.0,
                thickness_mm: (thk * 4.5).clamp(45.0, 120.0),
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: ((di / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
            },
            visual: PartVisual::rgb(44, 188, 128),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "后管箱筒体".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: thk,
                length_mm: (di * 0.55).clamp(400.0, 900.0),
            },
            visual: PartVisual::rgba(142, 196, 86, 185),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: if orientation == Orientation::Vertical {
            "上椭圆封头".to_string()
        } else {
            "右椭圆封头".to_string()
        },
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: di,
            thickness_mm: thk,
            blank_thickness_mm: thk + 2.0,
            min_formed_thickness_mm: thk * 0.85,
            straight_flange_mm: if di >= 2000.0 { 40.0 } else { 25.0 },
            flipped: false,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation,
        custom_frame: None,
        main_chain: chain,
    });
    doc
}

#[cfg(test)]
mod tech_spec_tests {
    use super::*;
    use pv_model::{TechSpecKey, TechSpecMediumGroup, TechSpecMediumPhase};

    fn populated_spec() -> EquipmentWizardSpec {
        EquipmentWizardSpec {
            equipment_type: WizardEquipmentType::FixedHeatExchanger,
            design_pressure_b_mpa: 1.6,
            design_temp_b_c: 180.0,
            corr_allow_b_mm: 3.0,
            tech_spec: WizardTechSpec {
                working_pressure_mpa: Some(0.8),
                working_temp_c: Some(110.0),
                medium_phase: Some(TechSpecMediumPhase::LiquidBelowBoilingPoint),
                tsg21_medium_group: Some(TechSpecMediumGroup::Group2General),
                leak_test: Some("气密性试验 0.9 MPa".to_string()),
                insulation_material: Some("岩棉".to_string()),
                design_life_note: Some("不含衬里".to_string()),
                supervision_note: Some("按压力容器设计制造但不属于压力容器".to_string()),
                filler_info: Some("陶瓷规整填料 250Y".to_string()),
            },
            ..EquipmentWizardSpec::default()
        }
    }

    #[test]
    fn wizard_tech_spec_writes_typed_fields_and_aliases() {
        let doc = build_wizard_document(&populated_spec());
        let meta = &doc.meta;
        assert_eq!(meta.working_pressure_mpa(), Some(0.8));
        assert_eq!(meta.working_temp_c(), Some(110.0));
        assert_eq!(
            meta.medium_phase(),
            Some(TechSpecMediumPhase::LiquidBelowBoilingPoint)
        );
        assert_eq!(
            meta.tsg21_medium_group(),
            Some(TechSpecMediumGroup::Group2General)
        );
        assert_eq!(meta.leak_test(), Some("气密性试验 0.9 MPa"));
        assert_eq!(meta.insulation_material(), Some("岩棉"));
        assert_eq!(meta.design_life_note(), Some("不含衬里"));
        assert_eq!(
            meta.supervision_note(),
            Some("按压力容器设计制造但不属于压力容器")
        );
        assert_eq!(meta.filler_info(), Some("陶瓷规整填料 250Y"));
        for key in TechSpecKey::ALL {
            assert!(
                meta.tech_spec_text(*key).is_some(),
                "键 {} 应同步别名",
                key.name()
            );
        }
    }

    #[test]
    fn heat_exchanger_b_chamber_remains_independent() {
        let spec = populated_spec();
        let doc = build_wizard_document(&spec);
        assert!((doc.meta.design_pressure_a_mpa - spec.design_pressure_mpa).abs() < 1e-9);
        assert!((doc.meta.design_pressure_b_mpa - spec.design_pressure_b_mpa).abs() < 1e-9);
        assert!((doc.meta.design_temp_a_c - spec.design_temp_c).abs() < 1e-9);
        assert!((doc.meta.design_temp_b_c - spec.design_temp_b_c).abs() < 1e-9);
        assert_eq!(doc.meta.corr_allow_b_mm, 3.0);

        let mut vessel = spec;
        vessel.equipment_type = WizardEquipmentType::HorizontalVessel;
        let doc = build_wizard_document(&vessel);
        assert_eq!(doc.meta.design_pressure_b_mpa, 0.0);
        assert_eq!(doc.meta.design_temp_b_c, 0.0);
        assert_eq!(doc.meta.corr_allow_b_mm, 0.0);
    }

    #[test]
    fn legacy_wizard_json_defaults_new_tech_spec_fields() -> Result<(), String> {
        let raw = r#"{
            "equipment_type":"HorizontalVessel",
            "equipment_tag":"V-1",
            "equipment_name":"旧向导",
            "material":"Q345R",
            "inner_diameter_mm":1600.0,
            "shell_length_mm":4000.0,
            "shell_thickness_mm":14.0,
            "design_pressure_mpa":1.0,
            "design_temp_c":120.0,
            "include_supports":true
        }"#;
        let spec: EquipmentWizardSpec = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        assert_eq!(spec.tech_spec, WizardTechSpec::default());
        assert_eq!(spec.corr_allow_b_mm, 0.0);
        assert_eq!(spec.init_mode, WizardInitMode::BuildSkeleton);
        assert_eq!(spec.default_flange_standard, "HG/T 20592-2009");
        Ok(())
    }

    #[test]
    fn test_wizard_accepts_vacuum_and_writes_zero_tbd_tech_spec() {
        let mut spec = EquipmentWizardSpec {
            equipment_tag: "V-VAC-01".to_string(),
            design_pressure_mpa: -0.1,
            medium: "液氯 / 氯气".to_string(),
            default_flange_standard: "HG/T 20615-2009".to_string(),
            default_pn_mpa: 2.0,
            ..EquipmentWizardSpec::default()
        };
        spec.tech_spec.working_pressure_mpa = Some(-0.08);

        assert!(wizard_clamp_warnings(&spec).is_empty());
        let doc = build_wizard_document(&spec);
        assert!((doc.meta.design_pressure_a_mpa - (-0.1)).abs() < 1e-9);
        assert_eq!(doc.meta.working_pressure_mpa(), Some(-0.08));
        assert_eq!(doc.meta.default_flange_standard, "HG/T 20615-2009");
        assert!((doc.meta.default_pn_mpa - 2.0).abs() < 1e-9);
        for key in TechSpecKey::ALL {
            let val = doc.meta.tech_spec_text(*key);
            assert!(val.is_some(), "键 {} 缺失值", key.name());
            if let Some(txt) = val {
                assert!(
                    !txt.contains("TBD") && !txt.trim().is_empty(),
                    "向导输出键 {} 不得含 TBD 或空值: {txt}",
                    key.name()
                );
            }
        }
        // EmptyWithDefaults 模式不建 3D 骨架但保留完整项目预设
        let mut empty_spec = spec;
        empty_spec.set_empty_with_defaults();
        let empty_doc = build_wizard_document(&empty_spec);
        assert_eq!(empty_doc.assemblies.len(), 1);
        assert!(empty_doc.assemblies[0].main_chain.is_empty());
        assert_eq!(empty_doc.meta.default_flange_standard, "HG/T 20615-2009");
    }

    #[test]
    fn test_wizard_template_save_and_load_roundtrip() -> Result<(), String> {
        let uniq = format!(
            "pv_wiz_tpl_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        );
        let dir = std::env::temp_dir().join(uniq);
        let mut spec = EquipmentWizardSpec {
            equipment_tag: "T-808".to_string(),
            equipment_type: WizardEquipmentType::Tower,
            design_pressure_mpa: -0.1,
            site_wind_pressure_kpa: Some(0.65),
            seismic_intensity: Some(8),
            mdmt_c: Some(-20.0),
            ..EquipmentWizardSpec::default()
        };
        spec.apply_standard_suite("HG/T 20615 美标");

        let saved = spec.save_template_to_dir(&dir, "真空高塔标准模板")?;
        assert!(saved.is_file());
        let list = EquipmentWizardSpec::list_templates_in_dir(&dir);
        assert_eq!(list, vec!["真空高塔标准模板".to_string()]);
        let loaded = EquipmentWizardSpec::load_template_from_dir(&dir, "真空高塔标准模板")?;
        assert_eq!(loaded, spec);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
