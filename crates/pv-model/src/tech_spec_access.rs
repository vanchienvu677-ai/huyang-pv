//! 技术特性表统一键名访问层（v2.4.0 票2 T0）
//!
//! 历史遗留两套键名：桌面弹窗写标准中文键（`工作压力(MPa)` 等），
//! 高惠 `.ghpv` 用英文键（`WorkingPressureA` 等）；图纸、导出与下游各自直读其中一套，
//! 导致「弹窗填了图上不出」。本模块把键名收敛到 [`TechSpecKey`] + [`ProjectMeta`] 的
//! typed accessor：每个逻辑键有唯一写入口，同时落到中文键与 GHPV 英文键，读取按
//! 「类型化字段 → 标准中文键 → 兼容中文别名 → GHPV 英文键」优先级回退。
//!
//! 旧文档缺字段时一律返回 `None` / `Option::None`，不虚构数值；数值文本无法解析时
//! [`ProjectMeta::try_tech_spec_number`] 与 [`ProjectMeta::validate_tech_spec_values`]
//! 给出显式错误，由调用方决定如何处理，不静默改写原值。

use crate::ProjectMeta;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

/// 技术特性表逻辑键（写入时同步全部别名，读取时按别名顺序回退）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TechSpecKey {
    /// 最高工作压力（MPa）
    WorkingPressureMpa,
    /// 最高工作温度（℃）
    WorkingTempC,
    /// 无损检测要求
    NdtRequirement,
    /// 焊后热处理
    Pwht,
    /// 气密性 / 泄漏试验
    LeakTest,
    /// 保温材料
    InsulationMaterial,
    /// 保温层厚度（mm）
    InsulationThicknessMm,
    /// TSG 21 介质相态
    MediumPhase,
    /// TSG 21 介质分组
    Tsg21MediumGroup,
    /// 设计使用年限备注（如「不含衬里」）
    DesignLifeNote,
    /// 监检说明（如「按压力容器设计制造，但不属于压力容器」）
    SupervisionNote,
    /// 填料信息
    FillerInfo,
}

impl TechSpecKey {
    /// 全部键名，便于导入导出统一遍历
    pub const ALL: &'static [Self] = &[
        Self::WorkingPressureMpa,
        Self::WorkingTempC,
        Self::NdtRequirement,
        Self::Pwht,
        Self::LeakTest,
        Self::InsulationMaterial,
        Self::InsulationThicknessMm,
        Self::MediumPhase,
        Self::Tsg21MediumGroup,
        Self::DesignLifeNote,
        Self::SupervisionNote,
        Self::FillerInfo,
    ];

    /// 兼容键名列表：首项为标准中文键，末项如有则为 GHPV 原生英文键
    #[must_use]
    pub fn aliases(self) -> &'static [&'static str] {
        match self {
            Self::WorkingPressureMpa => &["工作压力(MPa)", "最高工作压力(MPa)", "WorkingPressureA"],
            Self::WorkingTempC => &["工作温度(℃)", "最高工作温度(℃)", "WorkingTemperatureA"],
            Self::NdtRequirement => &["无损检测要求", "无损检测"],
            Self::Pwht => &["焊后热处理", "pwhtA"],
            Self::LeakTest => &[
                "泄漏试验",
                "气密性试验",
                "气密性/泄漏试验",
                "LEAKAGETESTINGA",
            ],
            Self::InsulationMaterial => &["保温材料", "保温层材料", "insumaterialA"],
            Self::InsulationThicknessMm => &["保温层厚度(mm)", "insuthicknessA"],
            Self::MediumPhase => &["介质相态", "相态", "MEDIUMPHASE"],
            Self::Tsg21MediumGroup => &["TSG21介质分组", "介质分组", "MEDIUMGROUP"],
            Self::DesignLifeNote => &["设计年限备注", "设计使用年限备注", "DESIGNLIFENOTE"],
            Self::SupervisionNote => &["监检说明", "监督检验说明", "SUPERVISIONNOTE"],
            Self::FillerInfo => &["填料信息", "填料", "FILLERINFO"],
        }
    }

    /// 标准中文键（写入主入口，供旧消费者直读）
    #[must_use]
    pub fn canonical_cn_key(self) -> &'static str {
        self.aliases()[0]
    }

    /// GHPV 原生英文键；无原生单键时返回 `None`（如无损检测由多键组合而成）
    #[must_use]
    pub fn ghpv_key(self) -> Option<&'static str> {
        match self {
            Self::WorkingPressureMpa => Some("WorkingPressureA"),
            Self::WorkingTempC => Some("WorkingTemperatureA"),
            Self::NdtRequirement => None,
            Self::Pwht => Some("pwhtA"),
            Self::LeakTest => Some("LEAKAGETESTINGA"),
            Self::InsulationMaterial => Some("insumaterialA"),
            Self::InsulationThicknessMm => Some("insuthicknessA"),
            Self::MediumPhase => Some("MEDIUMPHASE"),
            Self::Tsg21MediumGroup => Some("MEDIUMGROUP"),
            Self::DesignLifeNote => Some("DESIGNLIFENOTE"),
            Self::SupervisionNote => Some("SUPERVISIONNOTE"),
            Self::FillerInfo => Some("FILLERINFO"),
        }
    }

    /// 稳定 snake_case 名（错误报告与文档对照用）
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::WorkingPressureMpa => "working_pressure_mpa",
            Self::WorkingTempC => "working_temp_c",
            Self::NdtRequirement => "ndt_requirement",
            Self::Pwht => "pwht",
            Self::LeakTest => "leak_test",
            Self::InsulationMaterial => "insulation_material",
            Self::InsulationThicknessMm => "insulation_thickness_mm",
            Self::MediumPhase => "medium_phase",
            Self::Tsg21MediumGroup => "tsg21_medium_group",
            Self::DesignLifeNote => "design_life_note",
            Self::SupervisionNote => "supervision_note",
            Self::FillerInfo => "filler_info",
        }
    }
}

/// TSG 21 介质相态（与 `pv_calc::MediumPhase` 判定口径一致，模型层不依赖 L2）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TechSpecMediumPhase {
    /// 气体或液化气体
    GasOrLiquefiedGas,
    /// 最高工作温度 ≥ 标准沸点的液体
    LiquidAtOrAboveBoilingPoint,
    /// 最高工作温度 < 标准沸点的液体
    LiquidBelowBoilingPoint,
}

impl TechSpecMediumPhase {
    /// 图面与导出用中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GasOrLiquefiedGas => "气体或液化气体",
            Self::LiquidAtOrAboveBoilingPoint => "液体（最高工作温度不低于标准沸点）",
            Self::LiquidBelowBoilingPoint => "液体（最高工作温度低于标准沸点）",
        }
    }

    /// 兼容解析：中文标签、snake_case、PascalCase 与常见简称
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let t = raw.trim();
        if t.eq_ignore_ascii_case("gas_or_liquefied_gas")
            || t.eq_ignore_ascii_case("GasOrLiquefiedGas")
            || t.eq_ignore_ascii_case("gas")
            || t.contains("液化气体")
            || t.contains("气体")
        {
            return Some(Self::GasOrLiquefiedGas);
        }
        if t.eq_ignore_ascii_case("liquid_below_boiling_point")
            || t.eq_ignore_ascii_case("LiquidBelowBoilingPoint")
            || t.contains("低于标准沸点")
            || t.contains("低于沸点")
        {
            return Some(Self::LiquidBelowBoilingPoint);
        }
        if t.eq_ignore_ascii_case("liquid_at_or_above_boiling_point")
            || t.eq_ignore_ascii_case("LiquidAtOrAboveBoilingPoint")
            || t.eq_ignore_ascii_case("liquid")
            || t.contains("液体")
        {
            return Some(Self::LiquidAtOrAboveBoilingPoint);
        }
        None
    }
}

impl fmt::Display for TechSpecMediumPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// TSG 21 介质分组（第一组毒性/爆炸危害介质，第二组一般介质）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TechSpecMediumGroup {
    /// 第一组介质（毒性程度为极度/高度危害或易爆）
    Group1ToxicOrExplosive,
    /// 第二组介质（除第一组外的介质）
    Group2General,
}

impl TechSpecMediumGroup {
    /// 图面与导出用中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Group1ToxicOrExplosive => "第一组介质",
            Self::Group2General => "第二组介质",
        }
    }

    /// 兼容解析：中文标签、snake_case、PascalCase 与 `1/2` 组号
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let t = raw.trim();
        if t.eq_ignore_ascii_case("group1_toxic_or_explosive")
            || t.eq_ignore_ascii_case("Group1ToxicOrExplosive")
            || t.eq_ignore_ascii_case("group1")
            || t.eq_ignore_ascii_case("group_1")
            || t.contains("第一组")
            || t == "1"
        {
            return Some(Self::Group1ToxicOrExplosive);
        }
        if t.eq_ignore_ascii_case("group2_general")
            || t.eq_ignore_ascii_case("Group2General")
            || t.eq_ignore_ascii_case("group2")
            || t.eq_ignore_ascii_case("group_2")
            || t.contains("第二组")
            || t == "2"
        {
            return Some(Self::Group2General);
        }
        None
    }
}

impl fmt::Display for TechSpecMediumGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// 显式错误：数值/枚举文本存在但无法解析，调用方不得静默当作 0 或默认分组
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TechSpecValueError {
    /// 数值键文本无法解析
    InvalidNumber { key: &'static str, raw: String },
    /// 介质相态文本无法识别
    InvalidMediumPhase(String),
    /// 介质分组文本无法识别
    InvalidMediumGroup(String),
}

impl fmt::Display for TechSpecValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidNumber { key, raw } => {
                write!(f, "技术特性表键 {key} 数值无效: {raw}")
            }
            Self::InvalidMediumPhase(raw) => write!(f, "介质相态无法识别: {raw}"),
            Self::InvalidMediumGroup(raw) => write!(f, "介质分组无法识别: {raw}"),
        }
    }
}

impl std::error::Error for TechSpecValueError {}

/// 从含单位 / 双腔写法的文本中取第一腔数值（与 GHPV `parse_first_f64_str` 同口径）
#[must_use]
pub fn parse_tech_spec_number(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let head = trimmed
        .split(['/', '|', '（', '('])
        .next()
        .unwrap_or(trimmed);
    let number: String = head
        .chars()
        .skip_while(|c| !(c.is_ascii_digit() || matches!(c, '-' | '+')))
        .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))
        .collect();
    number.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn format_tech_spec_number(value: f64) -> String {
    format!("{value}")
}

impl ProjectMeta {
    /// 按别名优先级读取原始文本（不含类型化字段；类型化值请用 typed getter）
    #[must_use]
    pub fn tech_spec_text(&self, key: TechSpecKey) -> Option<&str> {
        key.aliases().iter().find_map(|alias| {
            self.extra_params
                .get(*alias)
                .map(String::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
    }

    /// 统一写入原始文本：同步全部别名，保证弹窗/图纸/GHPV 三侧同值
    pub fn set_tech_spec_text(&mut self, key: TechSpecKey, value: Option<&str>) {
        match value {
            Some(v) => {
                let trimmed = v.trim();
                for alias in key.aliases() {
                    self.extra_params
                        .insert((*alias).to_string(), trimmed.to_string());
                }
            }
            None => {
                for alias in key.aliases() {
                    self.extra_params.remove(*alias);
                }
            }
        }
    }

    /// 严格数值读取：缺失返回 `Ok(None)`，存在但不可解析返回 `Err`
    pub fn try_tech_spec_number(
        &self,
        key: TechSpecKey,
    ) -> Result<Option<f64>, TechSpecValueError> {
        let typed = match key {
            TechSpecKey::WorkingPressureMpa => self.working_pressure_mpa,
            TechSpecKey::WorkingTempC => self.working_temp_c,
            _ => None,
        };
        if let Some(v) = typed {
            return Ok(Some(v));
        }
        match self.tech_spec_text(key) {
            None => Ok(None),
            Some(raw) => parse_tech_spec_number(raw).map(Some).ok_or_else(|| {
                TechSpecValueError::InvalidNumber {
                    key: key.name(),
                    raw: raw.to_string(),
                }
            }),
        }
    }

    /// 宽松数值读取：缺失或无效均为 `None`；需区分请用 [`Self::try_tech_spec_number`]
    #[must_use]
    pub fn tech_spec_number(&self, key: TechSpecKey) -> Option<f64> {
        self.try_tech_spec_number(key).ok().flatten()
    }

    /// 统一写入数值（含类型化字段的键由 typed setter 负责同步字段）
    pub fn set_tech_spec_number(&mut self, key: TechSpecKey, value: Option<f64>) {
        let text = value.map(format_tech_spec_number);
        self.set_tech_spec_text(key, text.as_deref());
    }

    /// 导出/回显用：按 typed 优先级给出该键的文本值（GHPV 英文键同步入口）
    #[must_use]
    pub fn tech_spec_value_text(&self, key: TechSpecKey) -> Option<String> {
        match key {
            TechSpecKey::WorkingPressureMpa => {
                self.working_pressure_mpa().map(format_tech_spec_number)
            }
            TechSpecKey::WorkingTempC => self.working_temp_c().map(format_tech_spec_number),
            TechSpecKey::InsulationThicknessMm => {
                self.insulation_thickness_mm().map(format_tech_spec_number)
            }
            TechSpecKey::MediumPhase => self.medium_phase().map(|v| v.label().to_string()),
            TechSpecKey::Tsg21MediumGroup => {
                self.tsg21_medium_group().map(|v| v.label().to_string())
            }
            _ => self.tech_spec_text(key).map(str::to_string),
        }
    }

    /// 旧文档/导入回补：仅填类型化字段，不改写原始别名文本（避免双腔 `0.6/0.8` 被压平）
    pub fn hydrate_tech_spec_from_extra_params(&mut self) {
        if self.working_pressure_mpa.is_none() {
            self.working_pressure_mpa = self.tech_spec_number(TechSpecKey::WorkingPressureMpa);
        }
        if self.working_temp_c.is_none() {
            self.working_temp_c = self.tech_spec_number(TechSpecKey::WorkingTempC);
        }
        if self.medium_phase.is_none() {
            self.medium_phase = self
                .tech_spec_text(TechSpecKey::MediumPhase)
                .and_then(TechSpecMediumPhase::parse);
        }
        if self.tsg21_medium_group.is_none() {
            self.tsg21_medium_group = self
                .tech_spec_text(TechSpecKey::Tsg21MediumGroup)
                .and_then(TechSpecMediumGroup::parse);
        }
        if self.leak_test.is_none() {
            self.leak_test = self
                .tech_spec_text(TechSpecKey::LeakTest)
                .map(str::to_string);
        }
        if self.insulation_material.is_none() {
            self.insulation_material = self
                .tech_spec_text(TechSpecKey::InsulationMaterial)
                .map(str::to_string);
        }
        if self.design_life_note.is_none() {
            self.design_life_note = self
                .tech_spec_text(TechSpecKey::DesignLifeNote)
                .map(str::to_string);
        }
        if self.supervision_note.is_none() {
            self.supervision_note = self
                .tech_spec_text(TechSpecKey::SupervisionNote)
                .map(str::to_string);
        }
        if self.filler_info.is_none() {
            self.filler_info = self
                .tech_spec_text(TechSpecKey::FillerInfo)
                .map(str::to_string);
        }
    }

    /// 显式校验：列出所有存在但无法解析的值，供导入报告 / 审图门禁消费
    #[must_use]
    pub fn validate_tech_spec_values(&self) -> Vec<TechSpecValueError> {
        let mut errors = Vec::new();
        for key in [
            TechSpecKey::WorkingPressureMpa,
            TechSpecKey::WorkingTempC,
            TechSpecKey::InsulationThicknessMm,
        ] {
            if let Err(e) = self.try_tech_spec_number(key) {
                errors.push(e);
            }
        }
        if self.medium_phase.is_none()
            && let Some(raw) = self.tech_spec_text(TechSpecKey::MediumPhase)
            && TechSpecMediumPhase::parse(raw).is_none()
        {
            errors.push(TechSpecValueError::InvalidMediumPhase(raw.to_string()));
        }
        if self.tsg21_medium_group.is_none()
            && let Some(raw) = self.tech_spec_text(TechSpecKey::Tsg21MediumGroup)
            && TechSpecMediumGroup::parse(raw).is_none()
        {
            errors.push(TechSpecValueError::InvalidMediumGroup(raw.to_string()));
        }
        errors
    }

    /// 工作压力（MPa）：类型化字段优先，旧中文键 / GHPV 英文键回退
    #[must_use]
    pub fn working_pressure_mpa(&self) -> Option<f64> {
        self.tech_spec_number(TechSpecKey::WorkingPressureMpa)
    }

    /// 写入工作压力并同步中文键与 `WorkingPressureA`
    pub fn set_working_pressure_mpa(&mut self, value: Option<f64>) {
        self.working_pressure_mpa = value;
        self.set_tech_spec_number(TechSpecKey::WorkingPressureMpa, value);
    }

    /// 工作温度（℃）
    #[must_use]
    pub fn working_temp_c(&self) -> Option<f64> {
        self.tech_spec_number(TechSpecKey::WorkingTempC)
    }

    /// 写入工作温度并同步中文键与 `WorkingTemperatureA`
    pub fn set_working_temp_c(&mut self, value: Option<f64>) {
        self.working_temp_c = value;
        self.set_tech_spec_number(TechSpecKey::WorkingTempC, value);
    }

    /// 无损检测要求（仍存 `extra_params`，图纸原「无损检测」键同步）
    #[must_use]
    pub fn ndt_requirement(&self) -> Option<&str> {
        self.tech_spec_text(TechSpecKey::NdtRequirement)
    }

    /// 写入无损检测要求（弹窗中文键 + 图纸中文键同值）
    pub fn set_ndt_requirement(&mut self, value: Option<&str>) {
        self.set_tech_spec_text(TechSpecKey::NdtRequirement, value);
    }

    /// 焊后热处理
    #[must_use]
    pub fn pwht(&self) -> Option<&str> {
        self.tech_spec_text(TechSpecKey::Pwht)
    }

    /// 写入焊后热处理
    pub fn set_pwht(&mut self, value: Option<&str>) {
        self.set_tech_spec_text(TechSpecKey::Pwht, value);
    }

    /// 气密性 / 泄漏试验
    #[must_use]
    pub fn leak_test(&self) -> Option<&str> {
        self.leak_test
            .as_deref()
            .or_else(|| self.tech_spec_text(TechSpecKey::LeakTest))
    }

    /// 写入泄漏试验
    pub fn set_leak_test(&mut self, value: Option<&str>) {
        self.leak_test = value.map(str::to_string);
        self.set_tech_spec_text(TechSpecKey::LeakTest, value);
    }

    /// 保温材料
    #[must_use]
    pub fn insulation_material(&self) -> Option<&str> {
        self.insulation_material
            .as_deref()
            .or_else(|| self.tech_spec_text(TechSpecKey::InsulationMaterial))
    }

    /// 写入保温材料
    pub fn set_insulation_material(&mut self, value: Option<&str>) {
        self.insulation_material = value.map(str::to_string);
        self.set_tech_spec_text(TechSpecKey::InsulationMaterial, value);
    }

    /// 保温层厚度（mm）
    #[must_use]
    pub fn insulation_thickness_mm(&self) -> Option<f64> {
        self.tech_spec_number(TechSpecKey::InsulationThicknessMm)
    }

    /// 写入保温层厚度
    pub fn set_insulation_thickness_mm(&mut self, value: Option<f64>) {
        self.set_tech_spec_number(TechSpecKey::InsulationThicknessMm, value);
    }

    /// TSG 21 介质相态
    #[must_use]
    pub fn medium_phase(&self) -> Option<TechSpecMediumPhase> {
        self.medium_phase.or_else(|| {
            self.tech_spec_text(TechSpecKey::MediumPhase)
                .and_then(TechSpecMediumPhase::parse)
        })
    }

    /// 写入介质相态（同步中文键与 `MEDIUMPHASE`）
    pub fn set_medium_phase(&mut self, value: Option<TechSpecMediumPhase>) {
        self.medium_phase = value;
        let text = value.map(TechSpecMediumPhase::label);
        self.set_tech_spec_text(TechSpecKey::MediumPhase, text);
    }

    /// TSG 21 介质分组
    #[must_use]
    pub fn tsg21_medium_group(&self) -> Option<TechSpecMediumGroup> {
        self.tsg21_medium_group.or_else(|| {
            self.tech_spec_text(TechSpecKey::Tsg21MediumGroup)
                .and_then(TechSpecMediumGroup::parse)
        })
    }

    /// 写入介质分组
    pub fn set_tsg21_medium_group(&mut self, value: Option<TechSpecMediumGroup>) {
        self.tsg21_medium_group = value;
        let text = value.map(TechSpecMediumGroup::label);
        self.set_tech_spec_text(TechSpecKey::Tsg21MediumGroup, text);
    }

    /// 设计年限备注（如「不含衬里」）
    #[must_use]
    pub fn design_life_note(&self) -> Option<&str> {
        self.design_life_note
            .as_deref()
            .or_else(|| self.tech_spec_text(TechSpecKey::DesignLifeNote))
    }

    /// 写入设计年限备注
    pub fn set_design_life_note(&mut self, value: Option<&str>) {
        self.design_life_note = value.map(str::to_string);
        self.set_tech_spec_text(TechSpecKey::DesignLifeNote, value);
    }

    /// 监检说明
    #[must_use]
    pub fn supervision_note(&self) -> Option<&str> {
        self.supervision_note
            .as_deref()
            .or_else(|| self.tech_spec_text(TechSpecKey::SupervisionNote))
    }

    /// 写入监检说明
    pub fn set_supervision_note(&mut self, value: Option<&str>) {
        self.supervision_note = value.map(str::to_string);
        self.set_tech_spec_text(TechSpecKey::SupervisionNote, value);
    }

    /// 填料信息
    #[must_use]
    pub fn filler_info(&self) -> Option<&str> {
        self.filler_info
            .as_deref()
            .or_else(|| self.tech_spec_text(TechSpecKey::FillerInfo))
    }

    /// 写入填料信息
    pub fn set_filler_info(&mut self, value: Option<&str>) {
        self.filler_info = value.map(str::to_string);
        self.set_tech_spec_text(TechSpecKey::FillerInfo, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn assert_aliases(meta: &ProjectMeta, key: TechSpecKey, expected: &str) {
        for alias in key.aliases() {
            assert_eq!(
                meta.extra_params.get(*alias).map(String::as_str),
                Some(expected),
                "键 {alias} 应与逻辑键 {} 同步",
                key.name()
            );
        }
    }

    fn assert_no_aliases(meta: &ProjectMeta, key: TechSpecKey) {
        for alias in key.aliases() {
            assert!(
                !meta.extra_params.contains_key(*alias),
                "清空后不应残留键 {alias}"
            );
        }
    }

    #[test]
    fn roundtrip_working_pressure_mpa() {
        let mut meta = ProjectMeta::default();
        meta.set_working_pressure_mpa(Some(0.7));
        assert_eq!(meta.working_pressure_mpa(), Some(0.7));
        assert_eq!(meta.working_pressure_mpa, Some(0.7));
        assert_aliases(&meta, TechSpecKey::WorkingPressureMpa, "0.7");
        meta.set_working_pressure_mpa(None);
        assert_eq!(meta.working_pressure_mpa(), None);
        assert_no_aliases(&meta, TechSpecKey::WorkingPressureMpa);
    }

    #[test]
    fn roundtrip_working_temp_c() {
        let mut meta = ProjectMeta::default();
        meta.set_working_temp_c(Some(120.0));
        assert_eq!(meta.working_temp_c(), Some(120.0));
        assert_aliases(&meta, TechSpecKey::WorkingTempC, "120");
        meta.set_working_temp_c(None);
        assert_eq!(meta.working_temp_c(), None);
        assert_no_aliases(&meta, TechSpecKey::WorkingTempC);
    }

    #[test]
    fn roundtrip_ndt_requirement() {
        let mut meta = ProjectMeta::default();
        let value = "RT 20% | NB/T 47013.2-2015 AB级 III级合格";
        meta.set_ndt_requirement(Some(value));
        assert_eq!(meta.ndt_requirement(), Some(value));
        assert_aliases(&meta, TechSpecKey::NdtRequirement, value);
        meta.set_ndt_requirement(None);
        assert_eq!(meta.ndt_requirement(), None);
        assert_no_aliases(&meta, TechSpecKey::NdtRequirement);
    }

    #[test]
    fn roundtrip_pwht() {
        let mut meta = ProjectMeta::default();
        meta.set_pwht(Some("需要"));
        assert_eq!(meta.pwht(), Some("需要"));
        assert_aliases(&meta, TechSpecKey::Pwht, "需要");
        meta.set_pwht(None);
        assert_eq!(meta.pwht(), None);
        assert_no_aliases(&meta, TechSpecKey::Pwht);
    }

    #[test]
    fn roundtrip_leak_test() {
        let mut meta = ProjectMeta::default();
        meta.set_leak_test(Some("气密性试验 0.6MPa 保压 30min"));
        assert_eq!(meta.leak_test(), Some("气密性试验 0.6MPa 保压 30min"));
        assert_aliases(&meta, TechSpecKey::LeakTest, "气密性试验 0.6MPa 保压 30min");
        meta.set_leak_test(None);
        assert_eq!(meta.leak_test(), None);
        assert_no_aliases(&meta, TechSpecKey::LeakTest);
    }

    #[test]
    fn roundtrip_insulation_material() {
        let mut meta = ProjectMeta::default();
        meta.set_insulation_material(Some("岩棉"));
        assert_eq!(meta.insulation_material(), Some("岩棉"));
        assert_aliases(&meta, TechSpecKey::InsulationMaterial, "岩棉");
        meta.set_insulation_material(None);
        assert_eq!(meta.insulation_material(), None);
        assert_no_aliases(&meta, TechSpecKey::InsulationMaterial);
    }

    #[test]
    fn roundtrip_insulation_thickness_mm() {
        let mut meta = ProjectMeta::default();
        meta.set_insulation_thickness_mm(Some(90.0));
        assert_eq!(meta.insulation_thickness_mm(), Some(90.0));
        assert_aliases(&meta, TechSpecKey::InsulationThicknessMm, "90");
        meta.set_insulation_thickness_mm(None);
        assert_eq!(meta.insulation_thickness_mm(), None);
        assert_no_aliases(&meta, TechSpecKey::InsulationThicknessMm);
    }

    #[test]
    fn roundtrip_medium_phase() {
        let mut meta = ProjectMeta::default();
        meta.set_medium_phase(Some(TechSpecMediumPhase::LiquidBelowBoilingPoint));
        assert_eq!(
            meta.medium_phase(),
            Some(TechSpecMediumPhase::LiquidBelowBoilingPoint)
        );
        assert_aliases(
            &meta,
            TechSpecKey::MediumPhase,
            TechSpecMediumPhase::LiquidBelowBoilingPoint.label(),
        );
        meta.set_medium_phase(None);
        assert_eq!(meta.medium_phase(), None);
        assert_no_aliases(&meta, TechSpecKey::MediumPhase);
    }

    #[test]
    fn roundtrip_tsg21_medium_group() {
        let mut meta = ProjectMeta::default();
        meta.set_tsg21_medium_group(Some(TechSpecMediumGroup::Group1ToxicOrExplosive));
        assert_eq!(
            meta.tsg21_medium_group(),
            Some(TechSpecMediumGroup::Group1ToxicOrExplosive)
        );
        assert_aliases(
            &meta,
            TechSpecKey::Tsg21MediumGroup,
            TechSpecMediumGroup::Group1ToxicOrExplosive.label(),
        );
        meta.set_tsg21_medium_group(None);
        assert_eq!(meta.tsg21_medium_group(), None);
        assert_no_aliases(&meta, TechSpecKey::Tsg21MediumGroup);
    }

    #[test]
    fn roundtrip_design_life_note() {
        let mut meta = ProjectMeta::default();
        meta.set_design_life_note(Some("15年（不含衬里）"));
        assert_eq!(meta.design_life_note(), Some("15年（不含衬里）"));
        assert_aliases(&meta, TechSpecKey::DesignLifeNote, "15年（不含衬里）");
        meta.set_design_life_note(None);
        assert_eq!(meta.design_life_note(), None);
        assert_no_aliases(&meta, TechSpecKey::DesignLifeNote);
    }

    #[test]
    fn roundtrip_supervision_note() {
        let mut meta = ProjectMeta::default();
        let note = "本设备按压力容器设计制造，但不属于压力容器";
        meta.set_supervision_note(Some(note));
        assert_eq!(meta.supervision_note(), Some(note));
        assert_aliases(&meta, TechSpecKey::SupervisionNote, note);
        meta.set_supervision_note(None);
        assert_eq!(meta.supervision_note(), None);
        assert_no_aliases(&meta, TechSpecKey::SupervisionNote);
    }

    #[test]
    fn roundtrip_filler_info() {
        let mut meta = ProjectMeta::default();
        meta.set_filler_info(Some("陶瓷规整填料 250Y / 6m"));
        assert_eq!(meta.filler_info(), Some("陶瓷规整填料 250Y / 6m"));
        assert_aliases(&meta, TechSpecKey::FillerInfo, "陶瓷规整填料 250Y / 6m");
        meta.set_filler_info(None);
        assert_eq!(meta.filler_info(), None);
        assert_no_aliases(&meta, TechSpecKey::FillerInfo);
    }

    #[test]
    fn legacy_chinese_and_ghpv_keys_are_read_without_typed_fields() {
        let mut meta = ProjectMeta::default();
        meta.extra_params.clear();
        meta.extra_params
            .insert("工作压力(MPa)".into(), "0.8".into());
        meta.extra_params.insert("工作温度(℃)".into(), "95".into());
        meta.extra_params
            .insert("无损检测".into(), "RT 100% II级".into());
        meta.extra_params.insert("pwhtA".into(), "需要".into());
        meta.extra_params
            .insert("LEAKAGETESTINGA".into(), "盛水试漏 48h".into());
        meta.extra_params
            .insert("insumaterialA".into(), "岩棉".into());
        meta.extra_params
            .insert("MEDIUMPHASE".into(), "liquid_below_boiling_point".into());
        meta.extra_params
            .insert("DESIGNLIFENOTE".into(), "不含衬里".into());
        meta.extra_params
            .insert("FILLERINFO".into(), "金属丝网填料".into());
        assert_eq!(meta.working_pressure_mpa(), Some(0.8));
        assert_eq!(meta.working_temp_c(), Some(95.0));
        assert_eq!(meta.ndt_requirement(), Some("RT 100% II级"));
        assert_eq!(meta.pwht(), Some("需要"));
        assert_eq!(meta.leak_test(), Some("盛水试漏 48h"));
        assert_eq!(meta.insulation_material(), Some("岩棉"));
        assert_eq!(
            meta.medium_phase(),
            Some(TechSpecMediumPhase::LiquidBelowBoilingPoint)
        );
        assert_eq!(meta.design_life_note(), Some("不含衬里"));
        assert_eq!(meta.filler_info(), Some("金属丝网填料"));

        // 仅 GHPV 英文键（无中文键）也必须可回退
        let mut ghpv_only = ProjectMeta::default();
        ghpv_only
            .extra_params
            .insert("WorkingPressureA".into(), "1.6".into());
        ghpv_only
            .extra_params
            .insert("WorkingTemperatureA".into(), "200".into());
        assert_eq!(ghpv_only.working_pressure_mpa(), Some(1.6));
        assert_eq!(ghpv_only.working_temp_c(), Some(200.0));
    }

    #[test]
    fn missing_keys_return_none_and_invalid_values_are_explicit() {
        let mut meta = ProjectMeta::default();
        meta.extra_params.clear();
        assert_eq!(meta.working_pressure_mpa(), None);
        assert_eq!(meta.working_temp_c(), None);
        assert_eq!(meta.ndt_requirement(), None);
        assert_eq!(meta.pwht(), None);
        assert_eq!(meta.leak_test(), None);
        assert_eq!(meta.insulation_material(), None);
        assert_eq!(meta.insulation_thickness_mm(), None);
        assert_eq!(meta.medium_phase(), None);
        assert_eq!(meta.tsg21_medium_group(), None);
        assert_eq!(meta.design_life_note(), None);
        assert_eq!(meta.supervision_note(), None);
        assert_eq!(meta.filler_info(), None);
        assert!(meta.validate_tech_spec_values().is_empty());

        let mut bad = ProjectMeta::default();
        bad.extra_params
            .insert("工作压力(MPa)".into(), "待定".into());
        assert_eq!(bad.working_pressure_mpa(), None, "不可解析值不得当作 0");
        assert_eq!(
            bad.try_tech_spec_number(TechSpecKey::WorkingPressureMpa),
            Err(TechSpecValueError::InvalidNumber {
                key: "working_pressure_mpa",
                raw: "待定".to_string(),
            })
        );
        assert_eq!(bad.validate_tech_spec_values().len(), 1);
        // 双腔写法保留原文，只取第一腔数值；hydrate 不压平原始文本
        let mut dual = ProjectMeta::default();
        dual.extra_params
            .insert("工作压力(MPa)".into(), "0.6/0.8".into());
        dual.hydrate_tech_spec_from_extra_params();
        assert_eq!(dual.working_pressure_mpa(), Some(0.6));
        assert_eq!(
            dual.extra_params.get("工作压力(MPa)").map(String::as_str),
            Some("0.6/0.8")
        );
    }

    #[test]
    fn legacy_project_meta_json_without_new_fields_still_loads()
    -> Result<(), Box<dyn std::error::Error>> {
        let legacy = json!({
            "equipment_tag": "V-101",
            "equipment_name": "旧版文档",
            "client": "",
            "company_name": "",
            "design_code": "GB/T 150",
            "design_life_years": 15,
            "equipment_type": "GB立式容器",
            "design_pressure_a_mpa": 0.6,
            "design_pressure_b_mpa": 0.0,
            "design_temp_a_c": 100.0,
            "design_temp_b_c": 0.0,
            "corr_allow_a_mm": 2.0,
            "corr_allow_b_mm": 0.0,
            "fluid_density_kg_m3": 1000.0,
            "medium": "水",
            "weld_joint_efficiency": 0.85,
            "extra_params": {
                "工作压力(MPa)": "0.5",
                "无损检测要求": "RT 20%",
                "保温层厚度(mm)": "50"
            }
        });
        let meta: ProjectMeta = serde_json::from_value(legacy)?;
        assert_eq!(meta.equipment_name, "旧版文档");
        assert_eq!(meta.working_pressure_mpa(), Some(0.5));
        assert_eq!(meta.ndt_requirement(), Some("RT 20%"));
        assert_eq!(meta.insulation_thickness_mm(), Some(50.0));
        assert_eq!(meta.leak_test(), None);
        assert_eq!(meta.medium_phase(), None);
        assert_eq!(meta.tsg21_medium_group(), None);
        assert_eq!(meta.filler_info(), None);
        Ok(())
    }

    #[test]
    fn new_fields_serde_round_trip_and_absent_when_none() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut meta = ProjectMeta::default();
        meta.set_working_pressure_mpa(Some(0.9));
        meta.set_leak_test(Some("氦检漏"));
        meta.set_medium_phase(Some(TechSpecMediumPhase::GasOrLiquefiedGas));
        meta.set_tsg21_medium_group(Some(TechSpecMediumGroup::Group2General));
        meta.set_filler_info(Some("鲍尔环"));
        let json = serde_json::to_string(&meta)?;
        let back: ProjectMeta = serde_json::from_str(&json)?;
        assert_eq!(back.working_pressure_mpa(), Some(0.9));
        assert_eq!(back.leak_test(), Some("氦检漏"));
        assert_eq!(
            back.medium_phase(),
            Some(TechSpecMediumPhase::GasOrLiquefiedGas)
        );
        assert_eq!(
            back.tsg21_medium_group(),
            Some(TechSpecMediumGroup::Group2General)
        );
        assert_eq!(back.filler_info(), Some("鲍尔环"));

        let plain = serde_json::to_value(ProjectMeta::default())?;
        assert!(
            !plain
                .as_object()
                .ok_or("应为对象")?
                .contains_key("leak_test")
        );
        assert!(
            !plain
                .as_object()
                .ok_or("应为对象")?
                .contains_key("medium_phase")
        );
        Ok(())
    }
}
