//! HG/T 21618-1998 表 4.0.2，印刷第 55 页，PDF 第 7 页。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DemisterStandardRecord {
    pub standard: &'static str,
    pub mesh_type: &'static str,
    pub bulk_density_kg_m3: f64,
    pub specific_surface_m2_m3: f64,
    pub void_fraction: f64,
}

/// 表 4.0.2 注 2 的容积重量基准材料密度。
pub const DEMISTER_REFERENCE_DENSITY_KG_M3: f64 = 7930.0;

const fn mesh(
    mesh_type: &'static str,
    bulk_density_kg_m3: f64,
    specific_surface_m2_m3: f64,
    void_fraction: f64,
) -> DemisterStandardRecord {
    DemisterStandardRecord {
        standard: "HG/T 21618-1998",
        mesh_type,
        bulk_density_kg_m3,
        specific_surface_m2_m3,
        void_fraction,
    }
}

pub const DEMISTER_STANDARDS: &[DemisterStandardRecord] = &[
    mesh("SP", 168.0, 529.6, 0.9788),
    mesh("HP", 128.0, 403.5, 0.9839),
    mesh("DP", 186.0, 625.5, 0.9765),
    mesh("HR", 134.0, 291.6, 0.9832),
];

pub fn find_demister(mesh_type: &str) -> Option<&'static DemisterStandardRecord> {
    DEMISTER_STANDARDS
        .iter()
        .find(|row| row.mesh_type.eq_ignore_ascii_case(mesh_type.trim()))
}
