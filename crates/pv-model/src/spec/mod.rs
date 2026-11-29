//! DesignSpec——可版本化的设备设计意图规格（AI 建模闭环的中介表示）。
//!
//! 定位（设计文档 §3）：AI 只产出 DesignSpec，不直接产出几何；每个工程数值带来源标注，
//! 拿不到写 `Provenance::Tbd` 并列入 `open_questions`，严禁静默猜值。
//! 本模块只做类型与**纯静态校验**（含向导几何域），不做几何编译（L4）与反提（`extract` 子模块）。

use serde::{Deserialize, Serialize};

/// 当前 DesignSpec 结构版本（只升不降；更高版本由解析层拒绝并提示"文件较新请升级"）
pub const CURRENT_SPEC_VERSION: u32 = 1;

/// 数值来源（五档，缺依据必须落 Tbd）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind")]
pub enum Provenance {
    /// 用户原文给定
    UserGiven,
    /// 标准查表（标准号 + 表号/式号）
    StandardLookup { std_id: String, table: String },
    /// 模板/底模继承（模板 ID）
    TemplateInherited { template_id: String },
    /// 工程经验默认（待确认后方可用于交付）
    EngineeringDefault { needs_confirm: bool },
    /// 拿不到依据——待澄清
    Tbd,
}

/// 带来源标注的数值
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Sourced<T> {
    pub value: T,
    pub provenance: Provenance,
}

impl<T> Sourced<T> {
    /// 构造用户给定来源的值
    #[must_use]
    pub fn user(value: T) -> Self {
        Self {
            value,
            provenance: Provenance::UserGiven,
        }
    }
}

impl<T: Default> Default for Sourced<T> {
    fn default() -> Self {
        Self {
            value: T::default(),
            provenance: Provenance::Tbd,
        }
    }
}

/// 设备型式（首版收敛为可 round-trip 的 7 种；球罐/料仓待 v2 扩 ShellKind）
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
pub enum EquipmentKind {
    /// 立式压力容器（向导）
    #[default]
    VerticalVessel,
    /// 卧式压力容器（向导）
    HorizontalVessel,
    /// 塔器（向导，裙座）
    Tower,
    /// 固定管板换热器（向导）
    FixedHeatExchanger,
    /// U 形管换热器（向导）
    UTubeHeatExchanger,
    /// 立式常压储罐（直筒规格化；罐顶不入 spec）
    AtmosphericStorageTank,
    /// 喷淋塔（常压；内件不入 spec）
    SprayTower,
}

impl EquipmentKind {
    /// 是否换热器型式（主壳体定位规则与不变量选取与容器不同）
    #[must_use]
    pub fn is_heat_exchanger(self) -> bool {
        matches!(self, Self::FixedHeatExchanger | Self::UTubeHeatExchanger)
    }

    /// 是否经 `GenerateFromWizard` 构建（受向导几何域约束）
    #[must_use]
    pub fn uses_wizard(self) -> bool {
        matches!(
            self,
            Self::VerticalVessel
                | Self::HorizontalVessel
                | Self::Tower
                | Self::FixedHeatExchanger
                | Self::UTubeHeatExchanger
        )
    }
}

/// 设备身份（文本类，不做来源标注）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct EquipmentIdentity {
    /// 设备位号（如 V-201）
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 建设单位/客户
    pub client: String,
    /// 设计单位（缺省沿用引擎侧）
    pub company_name: Option<String>,
    /// 设计规范（如 `GB/T 150`；None 表示沿用向导判定，避免覆盖）
    pub design_code: Option<String>,
}

/// 设计条件（逐项来源标注）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct DesignConditions {
    /// 壳程/主腔设计压力（MPa）
    pub design_pressure_a_mpa: Sourced<f64>,
    /// 管程/夹套设计压力（MPa）
    pub design_pressure_b_mpa: Option<Sourced<f64>>,
    /// 壳程/主腔设计温度（℃）
    pub design_temp_a_c: Sourced<f64>,
    /// 管程/夹套设计温度（℃）
    pub design_temp_b_c: Option<Sourced<f64>>,
    /// 壳程腐蚀裕量（mm）
    pub corr_allow_a_mm: Sourced<f64>,
    /// 管程腐蚀裕量（mm）
    pub corr_allow_b_mm: Option<Sourced<f64>>,
    /// 介质名称
    pub medium: String,
    /// 介质密度（kg/m³）
    pub fluid_density_kg_m3: Option<Sourced<f64>>,
    /// 焊接接头系数 φ
    pub weld_joint_efficiency: Sourced<f64>,
    /// 设计寿命（年）
    pub design_life_years: Option<u32>,
}

/// 主壳体（圆筒直段）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct ShellSpec {
    /// 内径 Di（mm）
    pub di_mm: Sourced<f64>,
    /// 直筒段长度（mm）
    pub straight_length_mm: Sourced<f64>,
    /// 名义壁厚 δn（mm）
    pub thickness_mm: Sourced<f64>,
    /// 材料牌号
    pub material: Sourced<String>,
}

/// 端部封头型式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum HeadKind {
    /// 标准椭圆封头 EHA（GB/T 25198）
    Elliptical,
    /// 球形封头/碟形封头
    SphericalDished,
    /// 平盖
    Flat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct HeadSpec {
    /// 封头型式
    pub kind: HeadKind,
    /// 名义壁厚（mm）
    pub thickness_mm: Sourced<f64>,
    /// 材料牌号
    pub material: Sourced<String>,
}

/// 管口规格（字段对齐 pv-engine BatchNozzleSpec；法兰选型复用 NozzleFlangeSpec）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct NozzleSpec {
    /// 管口位号（如 N1 / M1）
    pub name: String,
    /// 公称直径 DN（mm）
    pub dn_mm: Sourced<f64>,
    /// 外伸高度（mm，从壳体中心轴算起；None 用引擎默认）
    pub projection_mm: Option<Sourced<f64>>,
    /// 接管壁厚（mm）
    pub wall_thickness_mm: Option<Sourced<f64>>,
    /// 轴向偏移（mm，距父主构件起点；None 交由排布策略）
    pub axial_offset_mm: Option<Sourced<f64>>,
    /// 方位角（度）
    pub angle_deg: Option<Sourced<f64>>,
    /// 是否带补强圈
    pub has_repad: bool,
    /// 公称压力（MPa）
    pub pn_mpa: Option<Sourced<f64>>,
    /// 是否为人孔
    pub is_manhole: bool,
    /// 材料牌号
    pub material: Option<Sourced<String>>,
    /// 管法兰选型（标准/型式/密封面/Class）
    pub flange: Option<crate::NozzleFlangeSpec>,
}

impl Default for NozzleSpec {
    fn default() -> Self {
        Self {
            name: "N1".to_string(),
            dn_mm: Sourced::default(),
            projection_mm: None,
            wall_thickness_mm: None,
            axial_offset_mm: None,
            angle_deg: None,
            has_repad: false,
            pn_mpa: None,
            is_manhole: false,
            material: None,
            flange: None,
        }
    }
}

/// 支座型式（附件类；裙座属主构件，由 Tower/立式向导生成，不走此字段）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum SupportKind {
    /// 鞍座（卧式）
    Saddle,
    /// 耳座（立式）
    SupportLug,
    /// 支腿（立式）
    SupportLeg,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SupportsSpec {
    /// 支座型式
    pub kind: SupportKind,
    /// 数量
    pub count: u32,
    /// 材料牌号
    pub material: Sourced<String>,
}

/// DesignSpec 主体
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct DesignSpec {
    /// 结构版本（当前 1）
    pub spec_version: u32,
    /// 设备身份
    pub identity: EquipmentIdentity,
    /// 设备型式
    pub kind: EquipmentKind,
    /// 设计条件
    pub conditions: DesignConditions,
    /// 主壳体
    pub shell: ShellSpec,
    /// 端部封头（≤2）
    pub heads: Vec<HeadSpec>,
    /// 管口表
    pub nozzles: Vec<NozzleSpec>,
    /// 支座
    pub supports: Option<SupportsSpec>,
    /// 内衬（直接复用引擎平结构）
    pub lining: Option<crate::LiningSpec>,
    /// 底模出处（模板 ID）
    pub template_ref: Option<String>,
    /// 待澄清问题（所有 Tbd 项必须在此罗列）
    pub open_questions: Vec<String>,
}

impl Default for DesignSpec {
    fn default() -> Self {
        Self {
            spec_version: CURRENT_SPEC_VERSION,
            identity: EquipmentIdentity::default(),
            kind: EquipmentKind::default(),
            conditions: DesignConditions::default(),
            shell: ShellSpec::default(),
            heads: Vec::new(),
            nozzles: Vec::new(),
            supports: None,
            lining: None,
            template_ref: None,
            open_questions: Vec::new(),
        }
    }
}

impl DesignSpec {
    /// 由 `Provenance::Tbd` 自动派生的待澄清问题（逐项点名，保序去重）
    #[must_use]
    pub fn derived_open_questions(&self) -> Vec<String> {
        tbd_paths(self)
            .into_iter()
            .map(|p| format!("{p} 缺少依据（TBD）：请补充数值与来源，或确认采用工程默认"))
            .collect()
    }

    /// 同步 `open_questions` = 派生问题 ∪ 人工补充（去重、保序）。
    /// 调用后"每个 TBD 都被逐项罗列"由构造保证，`validate_spec` 随即不再报 TbdUnlisted。
    pub fn sync_open_questions(&mut self) {
        let mut merged = self.derived_open_questions();
        for q in std::mem::take(&mut self.open_questions) {
            if !merged.contains(&q) {
                merged.push(q);
            }
        }
        self.open_questions = merged;
    }
}

/// 静态校验问题
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SpecIssue {
    /// 字段路径（如 `shell.di_mm`）
    pub field_path: String,
    /// 问题分类
    pub category: SpecIssueCategory,
    /// 人读说明
    pub message: String,
}

/// 问题分类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum SpecIssueCategory {
    /// 数值越界（含向导几何域）
    OutOfRange,
    /// TBD 值未列入 open_questions
    TbdUnlisted,
    /// 管口位号重复
    DuplicateTag,
    /// 结构不一致（如封头数超限）
    Inconsistent,
    /// 缺少必填
    Missing,
}

impl SpecIssue {
    /// 是否数值越界
    #[must_use]
    pub fn is_out_of_range(&self) -> bool {
        matches!(self.category, SpecIssueCategory::OutOfRange)
    }
    /// 是否 TBD 未罗列
    #[must_use]
    pub fn is_tbd_unlisted(&self) -> bool {
        matches!(self.category, SpecIssueCategory::TbdUnlisted)
    }
    /// 是否位号重复
    #[must_use]
    pub fn is_duplicate_tag(&self) -> bool {
        matches!(self.category, SpecIssueCategory::DuplicateTag)
    }
    /// 字段路径
    #[must_use]
    pub fn field_path(&self) -> &str {
        &self.field_path
    }
}

/// 向导几何域（GenerateFromWizard 的 clamp 边界——静态校验在此拦截，杜绝"静默 clamp 后永不收敛"）
pub const WIZARD_DI_RANGE_MM: (f64, f64) = (300.0, 12_000.0);
/// 向导直段长度域（mm）
pub const WIZARD_LENGTH_RANGE_MM: (f64, f64) = (500.0, 40_000.0);
/// 向导壁厚域（mm）
pub const WIZARD_THICKNESS_RANGE_MM: (f64, f64) = (4.0, 150.0);

/// 纯静态校验（全量返回，不首错截断）
#[must_use]
pub fn validate_spec(spec: &DesignSpec) -> Vec<SpecIssue> {
    let mut issues = Vec::new();
    let wizard = spec.kind.uses_wizard();
    let push = |issues: &mut Vec<SpecIssue>, path: &str, cat: SpecIssueCategory, msg: String| {
        issues.push(SpecIssue {
            field_path: path.to_string(),
            category: cat,
            message: msg,
        });
    };

    // 主壳体几何域
    let (di, len, thk) = (
        spec.shell.di_mm.value,
        spec.shell.straight_length_mm.value,
        spec.shell.thickness_mm.value,
    );
    let range_check =
        |issues: &mut Vec<SpecIssue>, path: &str, v: f64, range: (f64, f64), wizard: bool| {
            if !v.is_finite() || v <= 0.0 {
                push(
                    issues,
                    path,
                    SpecIssueCategory::OutOfRange,
                    format!("{path} 必须为正数"),
                );
            } else if wizard && (v < range.0 || v > range.1) {
                push(
                    issues,
                    path,
                    SpecIssueCategory::OutOfRange,
                    format!(
                        "{path}={v} 超出向导几何域 [{},{}]，须改型式或调整参数",
                        range.0, range.1
                    ),
                );
            }
        };
    range_check(&mut issues, "shell.di_mm", di, WIZARD_DI_RANGE_MM, wizard);
    range_check(
        &mut issues,
        "shell.straight_length_mm",
        len,
        WIZARD_LENGTH_RANGE_MM,
        wizard,
    );
    range_check(
        &mut issues,
        "shell.thickness_mm",
        thk,
        WIZARD_THICKNESS_RANGE_MM,
        wizard,
    );

    // TBD 必须逐项列入 open_questions（硬规则：拿不到依据就写 Tbd 并列入待澄清，严禁静默猜值）。
    // 路径全集由来源标注自动求得——新增字段自动纳入，不靠手工清单。
    for path in tbd_paths(spec) {
        if !spec.open_questions.iter().any(|q| q.contains(&path)) {
            push(
                &mut issues,
                &path,
                SpecIssueCategory::TbdUnlisted,
                format!(
                    "{path} 为 TBD，必须在 open_questions 中逐项点名（可调用 sync_open_questions 自动补齐）"
                ),
            );
        }
    }

    // 封头数量
    if spec.heads.len() > 2 {
        push(
            &mut issues,
            "heads.len()",
            SpecIssueCategory::Inconsistent,
            format!("封头最多 2 个，当前 {}", spec.heads.len()),
        );
    }

    // 管口位号唯一
    let mut seen = std::collections::BTreeSet::new();
    for (i, n) in spec.nozzles.iter().enumerate() {
        let key = n.name.trim().to_uppercase();
        if key.is_empty() {
            push(
                &mut issues,
                &format!("nozzles[{i}].name"),
                SpecIssueCategory::Missing,
                "管口位号不得为空".to_string(),
            );
        } else if !seen.insert(key) {
            push(
                &mut issues,
                &format!("nozzles[{i}].name"),
                SpecIssueCategory::DuplicateTag,
                format!("管口位号 {} 重复", n.name),
            );
        }
    }

    // 支座数量
    if let Some(s) = &spec.supports
        && s.count == 0
    {
        push(
            &mut issues,
            "supports.count",
            SpecIssueCategory::OutOfRange,
            "支座数量必须 ≥1".to_string(),
        );
    }

    issues
}

/// 带版本闸门的解析：spec_version 高于当前时返回错误（"文件较新请升级"）
pub fn parse_spec_json(text: &str) -> Result<DesignSpec, String> {
    #[derive(serde::Deserialize)]
    struct VersionProbe {
        spec_version: u32,
    }
    let probe: VersionProbe =
        serde_json::from_str(text).map_err(|e| format!("DesignSpec JSON 解析失败: {e}"))?;
    if probe.spec_version > CURRENT_SPEC_VERSION {
        return Err(format!(
            "DesignSpec 版本 {} 高于当前支持 {}（文件较新，请升级 PVStudio）",
            probe.spec_version, CURRENT_SPEC_VERSION
        ));
    }
    let mut spec: DesignSpec =
        serde_json::from_str(text).map_err(|e| format!("DesignSpec 反序列化失败: {e}"))?;
    spec.sync_open_questions();
    Ok(spec)
}

pub mod extract;
pub use extract::{
    ExtractError, diff_specs, extract_spec, primary_shell_id, spec_score_map, tbd_paths,
    value_matches,
};

/// 反提/比对产生的单条字段差异
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SpecDiffItem {
    /// 字段路径（如 `shell.di_mm`、`nozzles[2].dn_mm`）
    pub field_path: String,
    /// 期望值（序列化字面量）
    pub expected: String,
    /// 实际值（序列化字面量）
    pub actual: String,
}

/// 底模/模板摘要（参考底模库与规划器检索的规格化投影）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TemplateDigest {
    /// 模板 ID
    pub template_id: String,
    /// 模板名（人读）
    pub name: String,
    /// 型式
    pub kind: EquipmentKind,
    /// 主壳体内径（mm）
    pub di_mm: f64,
    /// 直段长（mm）
    pub shell_length_mm: f64,
    /// 壁厚（mm）
    pub thickness_mm: f64,
    /// 主材
    pub material: String,
}
