use super::types::{VesselFlangeRecord, VesselFlangeType};

#[allow(clippy::too_many_arguments)]
const fn vf_rec(
    standard: &'static str,
    spec_key: &'static str,
    flange_type: VesselFlangeType,
    dn_mm: u32,
    pn_bar: u32,
    d_od: f64,
    k: f64,
    l: f64,
    n: u32,
    c: f64,
    h: f64,
    rf_d: f64,
    f1: f64,
    source: &'static str,
) -> VesselFlangeRecord {
    VesselFlangeRecord {
        standard,
        spec_key,
        flange_type,
        dn_mm,
        pn_bar,
        flange_od: d_od,
        bolt_circle: k,
        bolt_hole_dia: l,
        bolt_count: n,
        thickness_c: c,
        total_height_h: h,
        rf_dia_d: rf_d,
        rf_height_f1: f1,
        source,
    }
}

/// NB/T 47021~47023-2012 容器设备法兰已核验标准规格表（与 SolidCraft-StdParts NB47023-FLANGE 对齐）
pub const VESSEL_FLANGE_STANDARDS: &[VesselFlangeRecord] = &[
    // --- NB/T 47021-2012 甲型平焊设备法兰 (PN16) ---
    vf_rec("NB/T 47021-2012", "A-DN500-16", VesselFlangeType::TypeAFlatWeld, 500, 16, 675.0, 620.0, 26.0, 20, 38.0, 55.0, 550.0, 2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN600-16", VesselFlangeType::TypeAFlatWeld, 600, 16, 780.0, 725.0, 30.0, 20, 42.0, 60.0, 650.0, 2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN800-16", VesselFlangeType::TypeAFlatWeld, 800, 16, 1015.0, 950.0, 33.0, 24, 52.0, 70.0, 860.0, 2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN1000-16", VesselFlangeType::TypeAFlatWeld, 1000, 16, 1230.0, 1160.0, 36.0, 28, 62.0, 80.0, 1070.0, 2.0, "NB/T 47021-2012 表1"),

    // --- NB/T 47022-2012 乙型平焊设备法兰 (PN16，带衬环) ---
    vf_rec("NB/T 47022-2012", "B-DN600-16", VesselFlangeType::TypeBFlatWeld, 600, 16, 795.0, 735.0, 30.0, 20, 54.0, 80.0, 660.0, 2.0, "NB/T 47022-2012 表1"),
    vf_rec("NB/T 47022-2012", "B-DN800-16", VesselFlangeType::TypeBFlatWeld, 800, 16, 1025.0, 960.0, 33.0, 24, 64.0, 95.0, 870.0, 2.0, "NB/T 47022-2012 表1"),
    vf_rec("NB/T 47022-2012", "B-DN1000-16", VesselFlangeType::TypeBFlatWeld, 1000, 16, 1250.0, 1180.0, 36.0, 28, 76.0, 110.0, 1080.0, 2.0, "NB/T 47022-2012 表1"),

    // --- NB/T 47023-2012 长颈对焊设备法兰 (PN16) ---
    vf_rec("NB/T 47023-2012", "WN-DN600-16", VesselFlangeType::LongWeldNeck, 600, 16, 810.0, 740.0, 33.0, 20, 68.0, 130.0, 665.0, 2.0, "NB/T 47023-2012 表1"),
    vf_rec("NB/T 47023-2012", "WN-DN800-16", VesselFlangeType::LongWeldNeck, 800, 16, 1045.0, 970.0, 36.0, 24, 80.0, 150.0, 875.0, 2.0, "NB/T 47023-2012 表1"),
    vf_rec("NB/T 47023-2012", "WN-DN1000-16", VesselFlangeType::LongWeldNeck, 1000, 16, 1270.0, 1190.0, 39.0, 28, 94.0, 175.0, 1085.0, 2.0, "NB/T 47023-2012 表1"),
];
