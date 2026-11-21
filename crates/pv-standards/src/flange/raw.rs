use serde::Deserialize;
use super::de::*;

/// 4 套 JSON 资产统一容错反序列化中间结构体
#[derive(Debug, Deserialize)]
pub struct RawFlangeRow {
    #[serde(alias = "公称压力PN", alias = "公称压力Class", deserialize_with = "de_lenient_f64")]
    pub pressure: f64,

    #[serde(rename = "公称尺寸DN", deserialize_with = "de_lenient_f64")]
    pub dn_mm: f64,

    #[serde(rename = "公称尺寸NPS", default, deserialize_with = "de_lenient_opt_f64")]
    pub nps_inch: Option<f64>,

    #[serde(alias = "钢管外径A", alias = "钢管外径", default, deserialize_with = "de_lenient_opt_f64")]
    pub pipe_od_a: Option<f64>,

    #[serde(alias = "钢管外径B", default, deserialize_with = "de_lenient_opt_f64")]
    pub pipe_od_b: Option<f64>,

    #[serde(rename = "法兰外径D", deserialize_with = "de_lenient_f64")]
    pub flange_od_d: f64,

    #[serde(rename = "螺栓孔中心圆直径K", deserialize_with = "de_lenient_f64")]
    pub bolt_circle_k: f64,

    #[serde(rename = "螺栓孔直径L", deserialize_with = "de_lenient_f64")]
    pub bolt_hole_l: f64,

    #[serde(rename = "螺栓孔数量n", deserialize_with = "de_lenient_u32")]
    pub bolt_count_n: u32,

    #[serde(alias = "螺栓Th", alias = "螺栓规格", default, deserialize_with = "de_lenient_string")]
    pub bolt_spec: String,

    #[serde(alias = "法兰厚度C", alias = "法兰盖厚度C", deserialize_with = "de_lenient_f64")]
    pub thickness_c: f64,

    #[serde(rename = "法兰高度H", default, deserialize_with = "de_lenient_opt_f64")]
    pub flange_height_h: Option<f64>,

    #[serde(rename = "对焊环高度h", default, deserialize_with = "de_lenient_opt_f64")]
    pub ring_height_h: Option<f64>,

    #[serde(alias = "法兰颈N", alias = "法兰颈大端N", alias = "法兰颈大端NA", alias = "法兰颈大端外径N", default, deserialize_with = "de_lenient_opt_f64")]
    pub neck_n: Option<f64>,

    #[serde(rename = "RF密封面尺寸d", alias = "密封面尺寸(RF)d", default, deserialize_with = "de_lenient_opt_f64")]
    pub rf_dia_d: Option<f64>,

    #[serde(rename = "RF密封面尺寸f1", alias = "密封面尺寸(RF)f1", default, deserialize_with = "de_lenient_opt_f64")]
    pub rf_f1: Option<f64>,

    #[serde(rename = "RF密封面尺寸f2", default, deserialize_with = "de_lenient_opt_f64")]
    pub rf_f2: Option<f64>,

    #[serde(alias = "法兰质量kg", alias = "质量kg", default, deserialize_with = "de_lenient_opt_f64")]
    pub mass_kg: Option<f64>,

    #[serde(rename = "松套PJ质量kg", default, deserialize_with = "de_lenient_opt_f64")]
    pub pj_mass_kg: Option<f64>,

    #[serde(rename = "对焊环SE质量kg", default, deserialize_with = "de_lenient_opt_f64")]
    pub se_mass_kg: Option<f64>,

    #[serde(rename = "平焊环RJ质量kg", default, deserialize_with = "de_lenient_opt_f64")]
    pub rj_mass_kg: Option<f64>,
}
