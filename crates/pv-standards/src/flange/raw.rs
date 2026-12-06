use super::de::*;
use serde::Deserialize;

/// 4 套 JSON 资产统一容错反序列化中间结构体
#[derive(Debug, Deserialize)]
pub struct RawFlangeRow {
    #[serde(
        alias = "公称压力PN",
        alias = "公称压力Class",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub pressure: Option<f64>,

    #[serde(
        rename = "公称尺寸DN",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub dn_mm: Option<f64>,

    #[serde(
        rename = "公称尺寸NPS",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub nps_inch: Option<f64>,

    #[serde(
        alias = "钢管外径A",
        alias = "钢管外径",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub pipe_od_a: Option<f64>,

    #[serde(alias = "钢管外径B", default, deserialize_with = "de_lenient_opt_f64")]
    pub pipe_od_b: Option<f64>,

    #[serde(rename = "法兰外径D", default, deserialize_with = "de_lenient_opt_f64")]
    pub flange_od_d: Option<f64>,

    #[serde(
        rename = "螺栓孔中心圆直径K",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub bolt_circle_k: Option<f64>,

    #[serde(
        rename = "螺栓孔直径L",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub bolt_hole_l: Option<f64>,

    #[serde(
        rename = "螺栓孔数量n",
        default,
        deserialize_with = "de_lenient_opt_u32"
    )]
    pub bolt_count_n: Option<u32>,

    #[serde(
        alias = "螺栓Th",
        alias = "螺栓规格",
        default,
        deserialize_with = "de_lenient_string"
    )]
    pub bolt_spec: String,

    #[serde(
        alias = "法兰厚度C",
        alias = "法兰盖厚度C",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub thickness_c: Option<f64>,

    #[serde(rename = "法兰高度H", default, deserialize_with = "de_lenient_opt_f64")]
    pub flange_height_h: Option<f64>,

    #[serde(
        rename = "对焊环高度h",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub ring_height_h: Option<f64>,

    #[serde(
        alias = "法兰颈N",
        alias = "法兰颈大端N",
        alias = "法兰颈大端NA",
        alias = "法兰颈大端外径N",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub neck_n: Option<f64>,

    #[serde(
        rename = "RF密封面尺寸d",
        alias = "密封面尺寸(RF)d",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub rf_dia_d: Option<f64>,

    #[serde(
        rename = "RF密封面尺寸f1",
        alias = "密封面尺寸(RF)f1",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub rf_f1: Option<f64>,

    #[serde(
        rename = "RF密封面尺寸f2",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub rf_f2: Option<f64>,

    #[serde(
        alias = "法兰质量kg",
        alias = "质量kg",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub mass_kg: Option<f64>,

    #[serde(
        rename = "松套PJ质量kg",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub pj_mass_kg: Option<f64>,

    #[serde(
        rename = "对焊环SE质量kg",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub se_mass_kg: Option<f64>,

    #[serde(
        rename = "平焊环RJ质量kg",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub rj_mass_kg: Option<f64>,

    // ---- 法兰内径、壁厚、坡口与圆弧（严禁把同表可能并存的两列放入同一 alias） ----
    #[serde(rename = "法兰内径A", default, deserialize_with = "de_lenient_opt_f64")]
    pub bore_a: Option<f64>,

    #[serde(
        alias = "承插孔直径A",
        alias = "焊环内径A",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub bore_a_alt: Option<f64>,

    #[serde(
        alias = "法兰内径B",
        alias = "承插孔B2",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub bore_b: Option<f64>,

    #[serde(
        alias = "承插孔直径B",
        alias = "焊环内径B",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub bore_b_alt: Option<f64>,

    #[serde(
        alias = "颈部最小壁厚S",
        alias = "法兰壁厚S0",
        alias = "对焊环壁厚S",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub neck_wall_s: Option<f64>,

    #[serde(
        alias = "法兰壁厚S1",
        alias = "对焊环壁厚S1",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub neck_wall_s1: Option<f64>,

    #[serde(rename = "坡口宽度b", default, deserialize_with = "de_lenient_opt_f64")]
    pub bevel_b: Option<f64>,

    #[serde(
        alias = "法兰颈圆角R",
        alias = "法兰颈R",
        alias = "圆角R1",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub neck_radius_r: Option<f64>,

    #[serde(
        rename = "缠绕部分内径D2",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub spiral_d2: Option<f64>,

    #[serde(
        rename = "缠绕部分外径D3",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub spiral_d3: Option<f64>,

    // ---- 凹凸面(MFM) / 榫槽面(TG) 全密封面特征尺寸 ----
    #[serde(
        rename = "FM、M、T、G密封面尺寸d",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub mfmtg_d: Option<f64>,

    #[serde(
        alias = "密封面尺寸W",
        alias = "FM、M、T、G密封面尺寸W",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub facing_w: Option<f64>,

    #[serde(
        alias = "密封面尺寸X",
        alias = "FM、M、T、G密封面尺寸X",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub facing_x: Option<f64>,

    #[serde(
        alias = "密封面尺寸Y",
        alias = "FM、M、T、G密封面尺寸Y",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub facing_y: Option<f64>,

    #[serde(
        alias = "密封面尺寸Z",
        alias = "FM、M、T、G密封面尺寸Z",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub facing_z: Option<f64>,

    #[serde(
        alias = "密封面尺寸f2",
        alias = "FM、M、T、G密封面尺寸f2",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub facing_f2: Option<f64>,

    #[serde(
        alias = "密封面尺寸f3",
        alias = "FM、M、T、G密封面尺寸f3",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub facing_f3: Option<f64>,

    // ---- 环连接面(RJ / RTJ) 全槽型与环号 ----
    #[serde(
        rename = "RJ密封面尺寸环号",
        default,
        deserialize_with = "de_lenient_opt_string"
    )]
    pub rj_ring_no: Option<String>,

    #[serde(
        alias = "RJ密封面尺寸dmin",
        alias = "环连接面尺寸d",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub rj_dmin: Option<f64>,

    #[serde(
        alias = "RJ密封面尺寸P",
        alias = "环连接面尺寸P",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub rj_p: Option<f64>,

    #[serde(
        alias = "RJ密封面尺寸E",
        alias = "环连接面尺寸E",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub rj_e: Option<f64>,

    #[serde(
        alias = "RJ密封面尺寸F",
        alias = "环连接面尺寸F",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub rj_f: Option<f64>,

    #[serde(
        alias = "RJ密封面尺寸Rmax",
        alias = "环连接面Rmax",
        default,
        deserialize_with = "de_lenient_opt_f64"
    )]
    pub rj_rmax: Option<f64>,

    // ---- 不同密封面下对应的标准螺柱长度 ----
    #[serde(rename = "LSR", default, deserialize_with = "de_lenient_opt_f64")]
    pub stud_lsr: Option<f64>,

    #[serde(rename = "LZR", default, deserialize_with = "de_lenient_opt_f64")]
    pub stud_lzr: Option<f64>,

    #[serde(rename = "LZM", default, deserialize_with = "de_lenient_opt_f64")]
    pub stud_lzm: Option<f64>,

    #[serde(rename = "LZJ", default, deserialize_with = "de_lenient_opt_f64")]
    pub stud_lzj: Option<f64>,
}
