use serde::{Deserialize, Serialize};

/// 04-1484 通用带颈高压承压锻件接管规格记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForgingNeckSpec {
    #[serde(rename = "标准号")]
    pub standard_no: String,

    #[serde(rename = "锻件类型")]
    pub forging_type: String,

    #[serde(rename = "公称直径DN")]
    pub dn_mm: f64,

    #[serde(rename = "公称压力CLASS")]
    pub class: f64,

    #[serde(rename = "小端外径")]
    pub small_end_od: f64,

    #[serde(rename = "大端外径")]
    pub large_end_od: f64,

    #[serde(rename = "inner_diameter")]
    pub inner_diameter: f64,

    #[serde(rename = "H_total")]
    pub h_total: f64,

    #[serde(rename = "小端高度")]
    pub small_end_height: f64,

    #[serde(rename = "锥段角度")]
    pub taper_angle_deg: f64,

    #[serde(rename = "圆角半径")]
    pub fillet_radius: f64,

    #[serde(rename = "inner_fillet_bottom")]
    pub inner_fillet_bottom: f64,
}

/// 锻件哈希索引键
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ForgingIndexKey {
    pub dn: u32,
    pub class: u32,
}
