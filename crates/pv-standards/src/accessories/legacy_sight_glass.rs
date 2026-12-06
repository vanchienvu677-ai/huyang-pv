//! HG/T 21619–21620-1986（原 HGJ 501–502-86），圆形视镜表 2、表 4。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LegacySightGlassRecord {
    pub standard: &'static str,
    pub table: u16,
    pub printed_page: u16,
    pub pdf_page: u16,
    pub necked: bool,
    pub dn_mm: u32,
    pub pg_kgf_cm2: u32,
    pub pressure_mpa: f64,
    pub outer_dia_mm: u16,
    pub bolt_circle_mm: u16,
    pub b1_mm: u16,
    pub b2_mm: u16,
    pub approx_height_mm: u16,
    /// 原表 d_B × S 与 h，单位 mm。
    pub neck_od_wall_height_mm: Option<[f64; 3]>,
    pub stud_count: u32,
    pub stud_thread: &'static str,
    pub mass_kg: f64,
    /// 碳钢图号尾缀，不锈钢图号尾缀为此值加 10。
    pub drawing_index: u8,
}

const fn row(
    necked: bool,
    drawing_index: u8,
    dn_mm: u32,
    pg_kgf_cm2: u32,
    dimensions: [u16; 5],
    stud: (u32, &'static str),
    mass_kg: f64,
) -> LegacySightGlassRecord {
    let [outer_dia_mm, bolt_circle_mm, b1_mm, b2_mm, approx_height_mm] = dimensions;
    LegacySightGlassRecord {
        standard: if necked {
            "HG/T 21620-1986"
        } else {
            "HG/T 21619-1986"
        },
        table: if necked { 4 } else { 2 },
        printed_page: if necked { 4 } else { 2 },
        pdf_page: if necked { 9 } else { 7 },
        necked,
        dn_mm,
        pg_kgf_cm2,
        pressure_mpa: match pg_kgf_cm2 {
            10 => 0.98,
            16 => 1.57,
            _ => 2.45,
        },
        outer_dia_mm,
        bolt_circle_mm,
        b1_mm,
        b2_mm,
        approx_height_mm,
        neck_od_wall_height_mm: match (necked, dn_mm) {
            (true, 50) => Some([57.0, 3.5, 70.0]),
            (true, 80) => Some([89.0, 4.0, 70.0]),
            (true, 100) => Some([108.0, 4.0, 80.0]),
            (true, 125) => Some([133.0, 4.0, 80.0]),
            (true, 150) => Some([159.0, 4.5, 80.0]),
            _ => None,
        },
        stud_count: stud.0,
        stud_thread: stud.1,
        mass_kg,
        drawing_index,
    }
}

pub const LEGACY_SIGHT_GLASS_STANDARDS: &[LegacySightGlassRecord] = &[
    row(false, 1, 50, 10, [130, 100, 34, 22, 79], (6, "M12"), 4.7),
    row(false, 2, 50, 16, [130, 100, 34, 24, 79], (6, "M12"), 4.9),
    row(false, 3, 50, 25, [130, 100, 34, 26, 84], (6, "M12"), 5.1),
    row(false, 4, 80, 10, [160, 130, 36, 24, 86], (8, "M12"), 6.8),
    row(false, 5, 80, 16, [160, 130, 36, 26, 91], (8, "M12"), 7.1),
    row(false, 6, 80, 25, [160, 130, 36, 28, 96], (8, "M12"), 7.4),
    row(false, 7, 100, 10, [200, 165, 40, 26, 100], (8, "M16"), 12.0),
    row(false, 8, 100, 16, [200, 165, 40, 28, 105], (8, "M16"), 12.5),
    row(false, 9, 125, 10, [225, 190, 40, 28, 105], (8, "M16"), 14.7),
    row(
        false,
        10,
        150,
        10,
        [250, 215, 40, 30, 110],
        (12, "M16"),
        17.6,
    ),
    row(true, 1, 50, 10, [130, 100, 22, 22, 113], (6, "M12"), 4.2),
    row(true, 2, 50, 16, [130, 100, 24, 24, 116], (6, "M12"), 4.5),
    row(true, 3, 50, 25, [130, 100, 26, 26, 120], (6, "M12"), 5.0),
    row(true, 4, 80, 10, [160, 130, 24, 24, 120], (8, "M12"), 6.4),
    row(true, 5, 80, 16, [160, 130, 26, 26, 127], (8, "M12"), 7.0),
    row(true, 6, 80, 25, [160, 130, 28, 28, 128], (8, "M12"), 7.4),
    row(true, 7, 100, 10, [200, 165, 26, 26, 142], (8, "M16"), 10.9),
    row(true, 8, 100, 16, [200, 165, 28, 28, 143], (8, "M16"), 11.6),
    row(true, 9, 125, 10, [225, 190, 28, 28, 143], (8, "M16"), 13.6),
    row(
        true,
        10,
        150,
        10,
        [250, 215, 30, 30, 150],
        (12, "M16"),
        17.4,
    ),
];

/// 标准图 Pg 使用 kgf/cm²。按结构、DN 和 Pg 精确查原表。
pub fn find_legacy_sight_glass(
    necked: bool,
    dn_mm: u32,
    pg_kgf_cm2: u32,
) -> Option<&'static LegacySightGlassRecord> {
    LEGACY_SIGHT_GLASS_STANDARDS
        .iter()
        .find(|row| row.necked == necked && row.dn_mm == dn_mm && row.pg_kgf_cm2 == pg_kgf_cm2)
}
