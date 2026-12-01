use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformFileRoot {
    pub meta: PlatformMeta,
    pub default_type: String,
    pub standards: Vec<PlatformStandardItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformMeta {
    pub standard: String,
    pub title: String,
    pub publisher: String,
    pub pages: String,
    pub unit: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformStandardItem {
    /// 标准图号（由 parser 从文件根 meta.standard 注入，如 `D-CV510901C-2024` / `HG/T 21543-2009`，保证可溯源）
    #[serde(default)]
    pub standard: String,
    pub type_key: String,
    pub title: String,
    pub source: String,
    /// 待对照原版标准图册逐项核定的字段清单（严禁无依据编造参数）
    #[serde(default)]
    pub todo_fields: Vec<String>,
    pub ladder: PlatformLadderSpec,
    pub cage: PlatformCageSpec,
    pub lug_center: PlatformLugCenterSpec,
    pub bracket: PlatformBracketSpec,
    pub platform: PlatformTreadSpec,
    pub gate: PlatformGateSpec,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformLadderSpec {
    pub rail_depth: f64,
    pub rail_thick: f64,
    pub width: f64,
    pub rung_spacing: f64,
    pub rung_diameter: f64,
    pub rung_length_extra: f64,
    pub handrail_diameter: f64,
    pub handrail_wall: f64,
    pub handrail_height: f64,
    #[serde(default, rename = "_note")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformCageSpec {
    pub hoop_height: f64,
    pub hoop_thick: f64,
    pub rod_length: f64,
    pub rod_thick: f64,
    pub width: f64,
    pub depth: f64,
    pub hoop_spacing: f64,
    pub rod_spacing: f64,
    #[serde(default, rename = "_note")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformLugCenterSpec {
    pub pad_diameter: f64,
    pub pad_thick: f64,
    pub tube_diameter: f64,
    pub tube_wall: f64,
    pub end_width: f64,
    pub end_height: f64,
    pub end_thick: f64,
    pub plate_width: f64,
    pub plate_height: f64,
    pub plate_thick: f64,
    pub bolt_diameter: f64,
    pub bolt_half_spacing: f64,
    pub end_offset: f64,
    pub u_plate_len: f64,
    pub u_plate_thick: f64,
    pub u_plate_gap: f64,
    #[serde(default, rename = "_note")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformBracketSpec {
    pub plate_width: f64,
    pub plate_thick: f64,
    pub side_height: f64,
    pub side_thick: f64,
    pub bolt_spacing: f64,
    pub bolt_diameter: f64,
    #[serde(default, rename = "_note")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformTreadSpec {
    pub tread_depth: f64,
    pub width_extra: f64,
    pub opening_clearance: f64,
    pub edge_angle_leg: f64,
    pub edge_angle_thick: f64,
    pub grating_bar_pitch: f64,
    pub grating_bar_thick: f64,
    pub grating_bar_height: f64,
    pub grating_cross_pitch: f64,
    pub grating_cross_thick: f64,
    pub grating_cross_height: f64,
    pub grating_offset: f64,
    pub rail_height: f64,
    pub post_spacing: f64,
    pub rail_tube_diameter: f64,
    pub rail_tube_wall: f64,
    /// 该标准支持的常规平台走道宽度档位（mm）
    #[serde(default)]
    pub supported_widths: Vec<f64>,
    /// 该标准支持的常规平台设计载荷档位（kN/m²）
    #[serde(default)]
    pub design_loads_kn_m2: Vec<f64>,
    /// 相邻托架最大允许弦距参考上限（mm）
    #[serde(default)]
    pub max_bracket_chord_mm: Option<f64>,
    #[serde(default, rename = "_note")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformGateSpec {
    pub width_reduction: f64,
    pub tube_diameter: f64,
    pub tube_wall: f64,
    pub height: f64,
    #[serde(default, rename = "_note")]
    pub note: Option<String>,
}

/// 依据 PROJECT.md 接口契约，提供类型别名 SeiPlatformStandard 指向 PlatformStandardItem
pub type SeiPlatformStandard = PlatformStandardItem;
