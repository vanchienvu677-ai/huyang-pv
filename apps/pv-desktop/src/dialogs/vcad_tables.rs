#![allow(dead_code)]

//! VCAD 压力容器标准工程数据表（源自 `reference/VCAD[2024Autocad试用]/data/`）
//!
//! 收录高惠/VCAD 弹窗直接联动的 4 组高频标准原表：
//! 1. `skirt/qzlsz.dat`：NB/T 47041 裙座圈座螺栓座完整 12 档尺寸表（M24×3 ~ M90×6）
//! 2. `skirt/jcka.dat`：裙座圆形检查孔按直径分级推荐表
//! 3. `xg/707.dat` / `xg/9787.dat` / `xg/706.dat`：GB/T 热轧槽钢、等边角钢、工字钢型材库
//! 4. `pipe/gbel.dat` / `pipe/gbes.dat`：GB/T 12459 长/短半径 90° 弯头弯曲半径 A 与 I/II 系列管外径

/// NB/T 47041 裙座螺栓座标准记录（源自 VCAD `skirt/qzlsz.dat`）
#[derive(Debug, Clone, Copy)]
pub struct SkirtBoltChairSpec {
    pub spec: &'static str,
    pub bolt_short: &'static str,
    /// 螺栓座高度 A (mm)
    pub a_height_mm: f64,
    /// 螺栓中心距外缘距离 B (mm)
    pub b_outer_mm: f64,
    /// 螺栓中心距裙座外壁距离 C (mm)
    pub c_inner_mm: f64,
    /// 环板/盖板标准宽度 D (mm)
    pub d_ring_w_mm: f64,
    /// 筋板间距 L3 (mm)
    pub l3_rib_span_mm: f64,
    /// 筋板厚度 δg (mm)
    pub detg_rib_thk_mm: f64,
    /// 盖板厚度 δc (mm)
    pub detc_cap_thk_mm: f64,
    /// 垫板厚度 δz (mm)
    pub detz_pad_thk_mm: f64,
    /// 盖板长度 L1 (mm)
    pub l1_cap_len_mm: f64,
    /// 垫板长度 L5 (mm)
    pub l5_pad_len_mm: f64,
    /// 垫板宽度 L4 (mm)
    pub l4_pad_w_mm: f64,
    /// 垫板开孔 d2 (mm)
    pub d2_pad_hole_mm: f64,
    /// 盖板开孔 d3 (mm)
    pub d3_cap_hole_mm: f64,
    /// 基础环开孔/槽 d4 (mm)
    pub d4_base_hole_mm: f64,
    /// 基础环最小厚度 δb (mm)
    pub detb_min_base_mm: f64,
}

pub const SKIRT_BOLT_CHAIR_SPECS: &[SkirtBoltChairSpec] = &[
    SkirtBoltChairSpec { spec: "M24×3", bolt_short: "M24", a_height_mm: 200.0, b_outer_mm: 55.0, c_inner_mm: 45.0, d_ring_w_mm: 160.0, l3_rib_span_mm: 70.0, detg_rib_thk_mm: 12.0, detc_cap_thk_mm: 16.0, detz_pad_thk_mm: 12.0, l1_cap_len_mm: 130.0, l5_pad_len_mm: 100.0, l4_pad_w_mm: 50.0, d2_pad_hole_mm: 27.0, d3_cap_hole_mm: 40.0, d4_base_hole_mm: 50.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M27×3", bolt_short: "M27", a_height_mm: 200.0, b_outer_mm: 60.0, c_inner_mm: 50.0, d_ring_w_mm: 170.0, l3_rib_span_mm: 75.0, detg_rib_thk_mm: 12.0, detc_cap_thk_mm: 18.0, detz_pad_thk_mm: 12.0, l1_cap_len_mm: 140.0, l5_pad_len_mm: 110.0, l4_pad_w_mm: 60.0, d2_pad_hole_mm: 30.0, d3_cap_hole_mm: 43.0, d4_base_hole_mm: 50.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M30×3.5", bolt_short: "M30", a_height_mm: 250.0, b_outer_mm: 65.0, c_inner_mm: 55.0, d_ring_w_mm: 180.0, l3_rib_span_mm: 80.0, detg_rib_thk_mm: 14.0, detc_cap_thk_mm: 20.0, detz_pad_thk_mm: 14.0, l1_cap_len_mm: 150.0, l5_pad_len_mm: 120.0, l4_pad_w_mm: 70.0, d2_pad_hole_mm: 33.0, d3_cap_hole_mm: 45.0, d4_base_hole_mm: 50.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M36×4", bolt_short: "M36", a_height_mm: 250.0, b_outer_mm: 70.0, c_inner_mm: 60.0, d_ring_w_mm: 200.0, l3_rib_span_mm: 85.0, detg_rib_thk_mm: 16.0, detc_cap_thk_mm: 22.0, detz_pad_thk_mm: 16.0, l1_cap_len_mm: 160.0, l5_pad_len_mm: 130.0, l4_pad_w_mm: 80.0, d2_pad_hole_mm: 39.0, d3_cap_hole_mm: 50.0, d4_base_hole_mm: 50.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M42×4.5", bolt_short: "M42", a_height_mm: 300.0, b_outer_mm: 75.0, c_inner_mm: 65.0, d_ring_w_mm: 210.0, l3_rib_span_mm: 90.0, detg_rib_thk_mm: 18.0, detc_cap_thk_mm: 24.0, detz_pad_thk_mm: 18.0, l1_cap_len_mm: 170.0, l5_pad_len_mm: 140.0, l4_pad_w_mm: 90.0, d2_pad_hole_mm: 45.0, d3_cap_hole_mm: 60.0, d4_base_hole_mm: 60.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M48×5", bolt_short: "M48", a_height_mm: 300.0, b_outer_mm: 80.0, c_inner_mm: 70.0, d_ring_w_mm: 220.0, l3_rib_span_mm: 100.0, detg_rib_thk_mm: 20.0, detc_cap_thk_mm: 26.0, detz_pad_thk_mm: 20.0, l1_cap_len_mm: 190.0, l5_pad_len_mm: 150.0, l4_pad_w_mm: 100.0, d2_pad_hole_mm: 51.0, d3_cap_hole_mm: 65.0, d4_base_hole_mm: 70.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M56×5.5", bolt_short: "M56", a_height_mm: 350.0, b_outer_mm: 85.0, c_inner_mm: 75.0, d_ring_w_mm: 240.0, l3_rib_span_mm: 110.0, detg_rib_thk_mm: 22.0, detc_cap_thk_mm: 30.0, detz_pad_thk_mm: 22.0, l1_cap_len_mm: 210.0, l5_pad_len_mm: 170.0, l4_pad_w_mm: 110.0, d2_pad_hole_mm: 59.0, d3_cap_hole_mm: 75.0, d4_base_hole_mm: 80.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M64×6", bolt_short: "M64", a_height_mm: 350.0, b_outer_mm: 90.0, c_inner_mm: 80.0, d_ring_w_mm: 260.0, l3_rib_span_mm: 120.0, detg_rib_thk_mm: 22.0, detc_cap_thk_mm: 32.0, detz_pad_thk_mm: 24.0, l1_cap_len_mm: 220.0, l5_pad_len_mm: 180.0, l4_pad_w_mm: 120.0, d2_pad_hole_mm: 67.0, d3_cap_hole_mm: 85.0, d4_base_hole_mm: 90.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M72×6", bolt_short: "M72", a_height_mm: 400.0, b_outer_mm: 95.0, c_inner_mm: 85.0, d_ring_w_mm: 280.0, l3_rib_span_mm: 130.0, detg_rib_thk_mm: 24.0, detc_cap_thk_mm: 36.0, detz_pad_thk_mm: 26.0, l1_cap_len_mm: 240.0, l5_pad_len_mm: 190.0, l4_pad_w_mm: 130.0, d2_pad_hole_mm: 75.0, d3_cap_hole_mm: 95.0, d4_base_hole_mm: 100.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M76×6", bolt_short: "M76", a_height_mm: 400.0, b_outer_mm: 100.0, c_inner_mm: 90.0, d_ring_w_mm: 290.0, l3_rib_span_mm: 135.0, detg_rib_thk_mm: 24.0, detc_cap_thk_mm: 40.0, detz_pad_thk_mm: 26.0, l1_cap_len_mm: 250.0, l5_pad_len_mm: 200.0, l4_pad_w_mm: 140.0, d2_pad_hole_mm: 79.0, d3_cap_hole_mm: 100.0, d4_base_hole_mm: 110.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M80×6", bolt_short: "M80", a_height_mm: 450.0, b_outer_mm: 105.0, c_inner_mm: 95.0, d_ring_w_mm: 310.0, l3_rib_span_mm: 140.0, detg_rib_thk_mm: 26.0, detc_cap_thk_mm: 40.0, detz_pad_thk_mm: 28.0, l1_cap_len_mm: 270.0, l5_pad_len_mm: 220.0, l4_pad_w_mm: 150.0, d2_pad_hole_mm: 83.0, d3_cap_hole_mm: 110.0, d4_base_hole_mm: 120.0, detb_min_base_mm: 16.0 },
    SkirtBoltChairSpec { spec: "M90×6", bolt_short: "M90", a_height_mm: 450.0, b_outer_mm: 115.0, c_inner_mm: 105.0, d_ring_w_mm: 330.0, l3_rib_span_mm: 150.0, detg_rib_thk_mm: 28.0, detc_cap_thk_mm: 46.0, detz_pad_thk_mm: 30.0, l1_cap_len_mm: 280.0, l5_pad_len_mm: 230.0, l4_pad_w_mm: 160.0, d2_pad_hole_mm: 93.0, d3_cap_hole_mm: 120.0, d4_base_hole_mm: 130.0, detb_min_base_mm: 16.0 },
];

/// 按螺栓规格（如 `"M30"` 或 `"M36×4"`）检索 VCAD `skirt/qzlsz.dat` 螺栓座标准记录
#[must_use]
pub fn find_skirt_bolt_chair(bolt_size: &str) -> Option<&'static SkirtBoltChairSpec> {
    let norm = bolt_size.trim().to_ascii_uppercase();
    SKIRT_BOLT_CHAIR_SPECS
        .iter()
        .find(|r| norm.starts_with(r.bolt_short))
}

/// 裙座圆形检查孔按直径分级推荐（源自 VCAD `skirt/jcka.dat`）
/// 返回 `(推荐数量, 推荐通径 DN_mm, 推荐中心高度 H_mm)`
#[must_use]
pub fn recommend_skirt_inspection_hole(skirt_diameter_mm: f64) -> (u32, f64, f64) {
    if skirt_diameter_mm <= 700.0 {
        (1, 250.0, 600.0)
    } else if skirt_diameter_mm <= 900.0 {
        (1, 450.0, 900.0)
    } else if skirt_diameter_mm <= 2800.0 {
        (2, 450.0, 900.0)
    } else if skirt_diameter_mm <= 4600.0 {
        (2, 500.0, 950.0)
    } else {
        (2, 600.0, 1000.0)
    }
}

/// 标准热轧型钢规格（源自 VCAD `xg/9787.dat`、`xg/707.dat`、`xg/706.dat`）
#[derive(Debug, Clone, Copy)]
pub struct SteelSectionSpec {
    pub model: &'static str,
    pub h_mm: f64,
    pub b_mm: f64,
    pub d_web_mm: f64,
    pub t_flange_mm: f64,
    pub kg_per_m: f64,
}

/// GB/T 9787 热轧等边角钢常用加强圈规格（源自 VCAD `xg/9787.dat`）
pub const ANGLE_STEEL_SPECS: &[SteelSectionSpec] = &[
    SteelSectionSpec { model: "L50×50×5", h_mm: 50.0, b_mm: 50.0, d_web_mm: 5.0, t_flange_mm: 5.0, kg_per_m: 3.770 },
    SteelSectionSpec { model: "L63×63×6", h_mm: 63.0, b_mm: 63.0, d_web_mm: 6.0, t_flange_mm: 6.0, kg_per_m: 5.721 },
    SteelSectionSpec { model: "L75×75×8", h_mm: 75.0, b_mm: 75.0, d_web_mm: 8.0, t_flange_mm: 8.0, kg_per_m: 9.030 },
    SteelSectionSpec { model: "L90×90×8", h_mm: 90.0, b_mm: 90.0, d_web_mm: 8.0, t_flange_mm: 8.0, kg_per_m: 10.946 },
    SteelSectionSpec { model: "L100×100×10", h_mm: 100.0, b_mm: 100.0, d_web_mm: 10.0, t_flange_mm: 10.0, kg_per_m: 15.120 },
    SteelSectionSpec { model: "L125×125×10", h_mm: 125.0, b_mm: 125.0, d_web_mm: 10.0, t_flange_mm: 10.0, kg_per_m: 19.133 },
    SteelSectionSpec { model: "L125×125×12", h_mm: 125.0, b_mm: 125.0, d_web_mm: 12.0, t_flange_mm: 12.0, kg_per_m: 22.696 },
    SteelSectionSpec { model: "L140×140×12", h_mm: 140.0, b_mm: 140.0, d_web_mm: 12.0, t_flange_mm: 12.0, kg_per_m: 25.522 },
    SteelSectionSpec { model: "L160×160×14", h_mm: 160.0, b_mm: 160.0, d_web_mm: 14.0, t_flange_mm: 14.0, kg_per_m: 33.987 },
];

/// GB/T 707 热轧普通槽钢常用加强圈规格（源自 VCAD `xg/707.dat`）
pub const CHANNEL_STEEL_SPECS: &[SteelSectionSpec] = &[
    SteelSectionSpec { model: "[6.3", h_mm: 63.0, b_mm: 40.0, d_web_mm: 4.8, t_flange_mm: 7.5, kg_per_m: 6.634 },
    SteelSectionSpec { model: "[8", h_mm: 80.0, b_mm: 43.0, d_web_mm: 5.0, t_flange_mm: 8.0, kg_per_m: 8.045 },
    SteelSectionSpec { model: "[10", h_mm: 100.0, b_mm: 48.0, d_web_mm: 5.3, t_flange_mm: 7.5, kg_per_m: 10.007 },
    SteelSectionSpec { model: "[12.6", h_mm: 126.0, b_mm: 53.0, d_web_mm: 5.5, t_flange_mm: 9.0, kg_per_m: 12.318 },
    SteelSectionSpec { model: "[14a", h_mm: 140.0, b_mm: 58.0, d_web_mm: 6.0, t_flange_mm: 9.5, kg_per_m: 14.535 },
    SteelSectionSpec { model: "[16a", h_mm: 160.0, b_mm: 63.0, d_web_mm: 6.5, t_flange_mm: 10.0, kg_per_m: 21.962 },
    SteelSectionSpec { model: "[18a", h_mm: 180.0, b_mm: 68.0, d_web_mm: 7.0, t_flange_mm: 10.5, kg_per_m: 25.699 },
    SteelSectionSpec { model: "[20a", h_mm: 200.0, b_mm: 73.0, d_web_mm: 7.0, t_flange_mm: 11.0, kg_per_m: 28.837 },
    SteelSectionSpec { model: "[22a", h_mm: 220.0, b_mm: 77.0, d_web_mm: 7.0, t_flange_mm: 11.5, kg_per_m: 31.846 },
];

/// GB/T 706 热轧普通工字钢常用加强圈规格（源自 VCAD `xg/706.dat`）
pub const I_BEAM_STEEL_SPECS: &[SteelSectionSpec] = &[
    SteelSectionSpec { model: "I10", h_mm: 100.0, b_mm: 68.0, d_web_mm: 4.5, t_flange_mm: 7.6, kg_per_m: 11.261 },
    SteelSectionSpec { model: "I12.6", h_mm: 126.0, b_mm: 74.0, d_web_mm: 5.0, t_flange_mm: 8.4, kg_per_m: 14.223 },
    SteelSectionSpec { model: "I14", h_mm: 140.0, b_mm: 80.0, d_web_mm: 5.5, t_flange_mm: 9.1, kg_per_m: 16.890 },
    SteelSectionSpec { model: "I16", h_mm: 160.0, b_mm: 88.0, d_web_mm: 6.0, t_flange_mm: 9.9, kg_per_m: 20.513 },
    SteelSectionSpec { model: "I18", h_mm: 180.0, b_mm: 94.0, d_web_mm: 6.5, t_flange_mm: 10.7, kg_per_m: 24.143 },
    SteelSectionSpec { model: "I20a", h_mm: 200.0, b_mm: 100.0, d_web_mm: 7.0, t_flange_mm: 11.4, kg_per_m: 27.929 },
    SteelSectionSpec { model: "I22a", h_mm: 220.0, b_mm: 110.0, d_web_mm: 7.5, t_flange_mm: 12.3, kg_per_m: 33.070 },
];

/// GB/T 12459 90° 对焊弯头标准规格（源自 VCAD `pipe/gbel.dat` 与 `pipe/gbes.dat`）
#[derive(Debug, Clone, Copy)]
pub struct GbElbowSpec {
    pub dn_mm: u32,
    pub od_series_i_mm: f64,
    pub od_series_ii_mm: f64,
    /// 长半径 1.5D 弯曲半径 A (mm)
    pub long_radius_a_mm: f64,
    /// 短半径 1.0D 弯曲半径 A (mm)（DN15/20 仅提供长半径时为 0）
    pub short_radius_a_mm: f64,
}

pub const GB_ELBOW_SPECS: &[GbElbowSpec] = &[
    GbElbowSpec { dn_mm: 15, od_series_i_mm: 21.3, od_series_ii_mm: 18.0, long_radius_a_mm: 38.0, short_radius_a_mm: 0.0 },
    GbElbowSpec { dn_mm: 20, od_series_i_mm: 26.9, od_series_ii_mm: 25.0, long_radius_a_mm: 38.0, short_radius_a_mm: 0.0 },
    GbElbowSpec { dn_mm: 25, od_series_i_mm: 33.7, od_series_ii_mm: 32.0, long_radius_a_mm: 38.0, short_radius_a_mm: 25.0 },
    GbElbowSpec { dn_mm: 32, od_series_i_mm: 42.4, od_series_ii_mm: 38.0, long_radius_a_mm: 48.0, short_radius_a_mm: 32.0 },
    GbElbowSpec { dn_mm: 40, od_series_i_mm: 48.3, od_series_ii_mm: 45.0, long_radius_a_mm: 57.0, short_radius_a_mm: 38.0 },
    GbElbowSpec { dn_mm: 50, od_series_i_mm: 60.3, od_series_ii_mm: 57.0, long_radius_a_mm: 76.0, short_radius_a_mm: 51.0 },
    GbElbowSpec { dn_mm: 65, od_series_i_mm: 73.0, od_series_ii_mm: 76.0, long_radius_a_mm: 95.0, short_radius_a_mm: 64.0 },
    GbElbowSpec { dn_mm: 80, od_series_i_mm: 88.9, od_series_ii_mm: 89.0, long_radius_a_mm: 114.0, short_radius_a_mm: 76.0 },
    GbElbowSpec { dn_mm: 100, od_series_i_mm: 114.3, od_series_ii_mm: 108.0, long_radius_a_mm: 152.0, short_radius_a_mm: 102.0 },
    GbElbowSpec { dn_mm: 125, od_series_i_mm: 141.3, od_series_ii_mm: 133.0, long_radius_a_mm: 190.0, short_radius_a_mm: 127.0 },
    GbElbowSpec { dn_mm: 150, od_series_i_mm: 168.3, od_series_ii_mm: 159.0, long_radius_a_mm: 229.0, short_radius_a_mm: 152.0 },
    GbElbowSpec { dn_mm: 200, od_series_i_mm: 219.1, od_series_ii_mm: 219.0, long_radius_a_mm: 305.0, short_radius_a_mm: 203.0 },
    GbElbowSpec { dn_mm: 250, od_series_i_mm: 273.0, od_series_ii_mm: 273.0, long_radius_a_mm: 381.0, short_radius_a_mm: 254.0 },
    GbElbowSpec { dn_mm: 300, od_series_i_mm: 323.9, od_series_ii_mm: 325.0, long_radius_a_mm: 457.0, short_radius_a_mm: 305.0 },
    GbElbowSpec { dn_mm: 350, od_series_i_mm: 355.6, od_series_ii_mm: 377.0, long_radius_a_mm: 533.0, short_radius_a_mm: 356.0 },
    GbElbowSpec { dn_mm: 400, od_series_i_mm: 406.4, od_series_ii_mm: 426.0, long_radius_a_mm: 610.0, short_radius_a_mm: 406.0 },
    GbElbowSpec { dn_mm: 450, od_series_i_mm: 457.0, od_series_ii_mm: 480.0, long_radius_a_mm: 686.0, short_radius_a_mm: 457.0 },
    GbElbowSpec { dn_mm: 500, od_series_i_mm: 508.0, od_series_ii_mm: 530.0, long_radius_a_mm: 762.0, short_radius_a_mm: 508.0 },
    GbElbowSpec { dn_mm: 600, od_series_i_mm: 610.0, od_series_ii_mm: 630.0, long_radius_a_mm: 914.0, short_radius_a_mm: 610.0 },
];

/// 按公称直径 DN 检索 GB/T 12459 弯头标准尺寸（源自 VCAD `pipe/gbel.dat` / `gbes.dat`）
#[must_use]
pub fn find_gb_elbow(dn_mm: u32) -> Option<&'static GbElbowSpec> {
    GB_ELBOW_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

/// NB/T 47065.2 立式支腿细部尺寸表（源自 VCAD `nbsupport/nblega.dat` 与 `nblegc.dat`）
#[derive(Debug, Clone, Copy)]
pub struct VcadLegDetailSpec {
    pub series: &'static str,
    pub model_no: u32,
    pub dn_mm: u32,
    pub allow_kn: f64,
    pub rec_count: u32,
    pub max_height_mm: f64,
    pub section_w_mm: f64,
    pub base_b_mm: f64,
    pub base_thk_mm: f64,
    pub pad_a_phi_mm: f64,
    pub pad_ax_mm: f64,
    pub bolt_spec: &'static str,
    pub bolt_hole_db_mm: f64,
    pub bolt_circle_d_mm: f64,
    pub leg_kg: f64,
    pub base_kg: f64,
    pub cap_kg: f64,
    pub total_kg: f64,
}

pub const NB_LEG_A_SPECS: &[VcadLegDetailSpec] = &[
    VcadLegDetailSpec { series: "A", model_no: 1, dn_mm: 300, allow_kn: 4.0, rec_count: 3, max_height_mm: 600.0, section_w_mm: 50.0, base_b_mm: 90.0, base_thk_mm: 12.0, pad_a_phi_mm: 190.0, pad_ax_mm: 105.0, bolt_spec: "M16", bolt_hole_db_mm: 20.0, bolt_circle_d_mm: 260.0, leg_kg: 2.7, base_kg: 0.8, cap_kg: 0.4, total_kg: 3.9 },
    VcadLegDetailSpec { series: "A", model_no: 2, dn_mm: 400, allow_kn: 5.0, rec_count: 3, max_height_mm: 800.0, section_w_mm: 63.0, base_b_mm: 103.0, base_thk_mm: 16.0, pad_a_phi_mm: 220.0, pad_ax_mm: 140.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 362.0, leg_kg: 6.9, base_kg: 1.3, cap_kg: 0.6, total_kg: 8.8 },
    VcadLegDetailSpec { series: "A", model_no: 2, dn_mm: 500, allow_kn: 6.0, rec_count: 3, max_height_mm: 800.0, section_w_mm: 63.0, base_b_mm: 103.0, base_thk_mm: 16.0, pad_a_phi_mm: 220.0, pad_ax_mm: 140.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 463.0, leg_kg: 6.9, base_kg: 1.3, cap_kg: 0.6, total_kg: 8.8 },
    VcadLegDetailSpec { series: "A", model_no: 3, dn_mm: 600, allow_kn: 8.0, rec_count: 3, max_height_mm: 800.0, section_w_mm: 80.0, base_b_mm: 120.0, base_thk_mm: 20.0, pad_a_phi_mm: 260.0, pad_ax_mm: 180.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 563.0, leg_kg: 11.0, base_kg: 2.3, cap_kg: 0.8, total_kg: 14.3 },
    VcadLegDetailSpec { series: "A", model_no: 3, dn_mm: 700, allow_kn: 9.0, rec_count: 3, max_height_mm: 800.0, section_w_mm: 80.0, base_b_mm: 120.0, base_thk_mm: 20.0, pad_a_phi_mm: 260.0, pad_ax_mm: 180.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 665.0, leg_kg: 11.0, base_kg: 2.3, cap_kg: 0.8, total_kg: 14.3 },
    VcadLegDetailSpec { series: "A", model_no: 4, dn_mm: 800, allow_kn: 10.0, rec_count: 4, max_height_mm: 1000.0, section_w_mm: 90.0, base_b_mm: 130.0, base_thk_mm: 20.0, pad_a_phi_mm: 280.0, pad_ax_mm: 200.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 764.0, leg_kg: 16.0, base_kg: 2.7, cap_kg: 0.9, total_kg: 19.2 },
    VcadLegDetailSpec { series: "A", model_no: 4, dn_mm: 900, allow_kn: 11.0, rec_count: 4, max_height_mm: 1000.0, section_w_mm: 90.0, base_b_mm: 130.0, base_thk_mm: 20.0, pad_a_phi_mm: 280.0, pad_ax_mm: 200.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 864.0, leg_kg: 16.0, base_kg: 2.7, cap_kg: 0.9, total_kg: 19.2 },
    VcadLegDetailSpec { series: "A", model_no: 5, dn_mm: 1000, allow_kn: 15.0, rec_count: 4, max_height_mm: 1000.0, section_w_mm: 100.0, base_b_mm: 140.0, base_thk_mm: 22.0, pad_a_phi_mm: 300.0, pad_ax_mm: 220.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 966.0, leg_kg: 21.0, base_kg: 3.4, cap_kg: 1.0, total_kg: 25.4 },
    VcadLegDetailSpec { series: "A", model_no: 5, dn_mm: 1100, allow_kn: 17.0, rec_count: 4, max_height_mm: 1000.0, section_w_mm: 100.0, base_b_mm: 140.0, base_thk_mm: 22.0, pad_a_phi_mm: 300.0, pad_ax_mm: 220.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 1067.0, leg_kg: 21.0, base_kg: 3.4, cap_kg: 1.0, total_kg: 25.4 },
    VcadLegDetailSpec { series: "A", model_no: 6, dn_mm: 1200, allow_kn: 23.0, rec_count: 4, max_height_mm: 1100.0, section_w_mm: 110.0, base_b_mm: 150.0, base_thk_mm: 22.0, pad_a_phi_mm: 320.0, pad_ax_mm: 240.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 1166.0, leg_kg: 26.0, base_kg: 3.9, cap_kg: 1.2, total_kg: 30.6 },
    VcadLegDetailSpec { series: "A", model_no: 6, dn_mm: 1300, allow_kn: 26.0, rec_count: 4, max_height_mm: 1100.0, section_w_mm: 110.0, base_b_mm: 150.0, base_thk_mm: 22.0, pad_a_phi_mm: 320.0, pad_ax_mm: 240.0, bolt_spec: "M20", bolt_hole_db_mm: 24.0, bolt_circle_d_mm: 1266.0, leg_kg: 26.0, base_kg: 3.9, cap_kg: 1.2, total_kg: 30.6 },
];

pub const NB_LEG_C_SPECS: &[VcadLegDetailSpec] = &[
    VcadLegDetailSpec { series: "C", model_no: 1, dn_mm: 1000, allow_kn: 16.0, rec_count: 4, max_height_mm: 1200.0, section_w_mm: 150.0, base_b_mm: 210.0, base_thk_mm: 22.0, pad_a_phi_mm: 260.0, pad_ax_mm: 350.0, bolt_spec: "M24", bolt_hole_db_mm: 28.0, bolt_circle_d_mm: 990.0, leg_kg: 46.1, base_kg: 7.6, cap_kg: 2.8, total_kg: 56.5 },
    VcadLegDetailSpec { series: "C", model_no: 2, dn_mm: 1200, allow_kn: 24.0, rec_count: 4, max_height_mm: 1400.0, section_w_mm: 150.0, base_b_mm: 210.0, base_thk_mm: 22.0, pad_a_phi_mm: 260.0, pad_ax_mm: 350.0, bolt_spec: "M24", bolt_hole_db_mm: 28.0, bolt_circle_d_mm: 1190.0, leg_kg: 59.8, base_kg: 7.6, cap_kg: 2.8, total_kg: 70.2 },
    VcadLegDetailSpec { series: "C", model_no: 3, dn_mm: 1400, allow_kn: 33.0, rec_count: 4, max_height_mm: 1400.0, section_w_mm: 180.0, base_b_mm: 240.0, base_thk_mm: 24.0, pad_a_phi_mm: 290.0, pad_ax_mm: 410.0, bolt_spec: "M30", bolt_hole_db_mm: 34.0, bolt_circle_d_mm: 1390.0, leg_kg: 74.1, base_kg: 10.8, cap_kg: 3.7, total_kg: 88.6 },
    VcadLegDetailSpec { series: "C", model_no: 4, dn_mm: 1600, allow_kn: 42.0, rec_count: 4, max_height_mm: 1600.0, section_w_mm: 180.0, base_b_mm: 240.0, base_thk_mm: 26.0, pad_a_phi_mm: 290.0, pad_ax_mm: 410.0, bolt_spec: "M30", bolt_hole_db_mm: 34.0, bolt_circle_d_mm: 1590.0, leg_kg: 93.0, base_kg: 11.7, cap_kg: 3.7, total_kg: 108.4 },
    VcadLegDetailSpec { series: "C", model_no: 5, dn_mm: 1800, allow_kn: 57.0, rec_count: 4, max_height_mm: 1800.0, section_w_mm: 200.0, base_b_mm: 260.0, base_thk_mm: 26.0, pad_a_phi_mm: 310.0, pad_ax_mm: 450.0, bolt_spec: "M30", bolt_hole_db_mm: 34.0, bolt_circle_d_mm: 1790.0, leg_kg: 116.3, base_kg: 13.7, cap_kg: 4.3, total_kg: 134.3 },
    VcadLegDetailSpec { series: "C", model_no: 6, dn_mm: 2000, allow_kn: 71.0, rec_count: 4, max_height_mm: 2000.0, section_w_mm: 250.0, base_b_mm: 310.0, base_thk_mm: 26.0, pad_a_phi_mm: 360.0, pad_ax_mm: 550.0, bolt_spec: "M30", bolt_hole_db_mm: 34.0, bolt_circle_d_mm: 1990.0, leg_kg: 165.3, base_kg: 19.6, cap_kg: 6.2, total_kg: 191.1 },
];

/// 按支腿系列（`"A"` / `"C"`）与设备内径 DN 查找最接近的 VCAD NB/T 47065.2 支腿细部记录
#[must_use]
pub fn find_vcad_leg_detail(series: &str, dn_mm: u32) -> Option<&'static VcadLegDetailSpec> {
    let table = if series.eq_ignore_ascii_case("C") {
        NB_LEG_C_SPECS
    } else {
        NB_LEG_A_SPECS
    };
    table.iter().min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
}

/// HG/T 21574 侧壁板式吊耳 SP 系列细部尺寸（源自 VCAD `lug/splug.dat`）
#[derive(Debug, Clone, Copy)]
pub struct VcadSpLugDetail {
    pub code: &'static str,
    pub rated_ton: f64,
    pub plate_s_mm: f64,
    pub pin_hole_d_mm: f64,
    pub boss_d1_mm: f64,
    pub boss_s2_mm: f64,
    pub proj_h_mm: f64,
    pub pad_hsp_mm: f64,
    pub pad_lsp_mm: f64,
    pub pad_s1_mm: f64,
    pub mass_kg: f64,
}

pub const VCAD_SP_LUG_SPECS: &[VcadSpLugDetail] = &[
    VcadSpLugDetail { code: "SP-3", rated_ton: 3.0, plate_s_mm: 8.0, pin_hole_d_mm: 50.0, boss_d1_mm: 100.0, boss_s2_mm: 6.0, proj_h_mm: 100.0, pad_hsp_mm: 130.0, pad_lsp_mm: 110.0, pad_s1_mm: 8.0, mass_kg: 3.04 },
    VcadSpLugDetail { code: "SP-5", rated_ton: 5.0, plate_s_mm: 10.0, pin_hole_d_mm: 50.0, boss_d1_mm: 100.0, boss_s2_mm: 6.0, proj_h_mm: 120.0, pad_hsp_mm: 150.0, pad_lsp_mm: 110.0, pad_s1_mm: 8.0, mass_kg: 4.31 },
    VcadSpLugDetail { code: "SP-8", rated_ton: 8.0, plate_s_mm: 10.0, pin_hole_d_mm: 50.0, boss_d1_mm: 100.0, boss_s2_mm: 8.0, proj_h_mm: 150.0, pad_hsp_mm: 180.0, pad_lsp_mm: 135.0, pad_s1_mm: 8.0, mass_kg: 6.30 },
    VcadSpLugDetail { code: "SP-10", rated_ton: 10.0, plate_s_mm: 12.0, pin_hole_d_mm: 80.0, boss_d1_mm: 160.0, boss_s2_mm: 8.0, proj_h_mm: 200.0, pad_hsp_mm: 250.0, pad_lsp_mm: 225.0, pad_s1_mm: 10.0, mass_kg: 14.22 },
    VcadSpLugDetail { code: "SP-15", rated_ton: 15.0, plate_s_mm: 16.0, pin_hole_d_mm: 80.0, boss_d1_mm: 160.0, boss_s2_mm: 10.0, proj_h_mm: 220.0, pad_hsp_mm: 270.0, pad_lsp_mm: 230.0, pad_s1_mm: 12.0, mass_kg: 20.65 },
    VcadSpLugDetail { code: "SP-20", rated_ton: 20.0, plate_s_mm: 20.0, pin_hole_d_mm: 80.0, boss_d1_mm: 160.0, boss_s2_mm: 10.0, proj_h_mm: 230.0, pad_hsp_mm: 290.0, pad_lsp_mm: 240.0, pad_s1_mm: 16.0, mass_kg: 28.21 },
    VcadSpLugDetail { code: "SP-25", rated_ton: 25.0, plate_s_mm: 24.0, pin_hole_d_mm: 90.0, boss_d1_mm: 180.0, boss_s2_mm: 10.0, proj_h_mm: 240.0, pad_hsp_mm: 310.0, pad_lsp_mm: 250.0, pad_s1_mm: 20.0, mass_kg: 37.06 },
    VcadSpLugDetail { code: "SP-35", rated_ton: 35.0, plate_s_mm: 30.0, pin_hole_d_mm: 100.0, boss_d1_mm: 200.0, boss_s2_mm: 12.0, proj_h_mm: 260.0, pad_hsp_mm: 340.0, pad_lsp_mm: 285.0, pad_s1_mm: 24.0, mass_kg: 55.50 },
    VcadSpLugDetail { code: "SP-50", rated_ton: 50.0, plate_s_mm: 40.0, pin_hole_d_mm: 110.0, boss_d1_mm: 220.0, boss_s2_mm: 16.0, proj_h_mm: 280.0, pad_hsp_mm: 380.0, pad_lsp_mm: 310.0, pad_s1_mm: 30.0, mass_kg: 88.80 },
    VcadSpLugDetail { code: "SP-75", rated_ton: 75.0, plate_s_mm: 60.0, pin_hole_d_mm: 120.0, boss_d1_mm: 240.0, boss_s2_mm: 16.0, proj_h_mm: 320.0, pad_hsp_mm: 440.0, pad_lsp_mm: 330.0, pad_s1_mm: 40.0, mass_kg: 168.31 },
    VcadSpLugDetail { code: "SP-100", rated_ton: 100.0, plate_s_mm: 70.0, pin_hole_d_mm: 140.0, boss_d1_mm: 280.0, boss_s2_mm: 28.0, proj_h_mm: 350.0, pad_hsp_mm: 480.0, pad_lsp_mm: 365.0, pad_s1_mm: 40.0, mass_kg: 229.78 },
];

/// 按额定起重量（吨）查找满足要求的最小 VCAD SP 侧壁板式吊耳细部记录
#[must_use]
pub fn find_vcad_sp_lug(rated_ton: f64) -> Option<&'static VcadSpLugDetail> {
    VCAD_SP_LUG_SPECS
        .iter()
        .find(|r| r.rated_ton + 0.01 >= rated_ton)
        .or_else(|| VCAD_SP_LUG_SPECS.last())
}
