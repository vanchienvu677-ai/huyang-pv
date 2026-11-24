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

/// NB/T 47021~47023-2012 容器设备法兰全压力级标准规格表（覆盖 DN300~DN3000，PN2.5~PN64）
pub const VESSEL_FLANGE_STANDARDS: &[VesselFlangeRecord] = &[
    // =========================================================================
    // 1. NB/T 47021-2012 甲型平焊设备法兰（PN2.5 / PN6 / PN10 / PN16，DN300~DN2000）
    // =========================================================================
    // PN2.5 (表1，pn_bar 记 3 或 2 -> 按标准 0.25 MPa 记 pn_bar = 2)
    vf_rec("NB/T 47021-2012", "A-DN300-2.5",  VesselFlangeType::TypeAFlatWeld, 300,  2,  410.0,  370.0,  18.0, 12, 20.0, 32.0,  340.0,  2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN400-2.5",  VesselFlangeType::TypeAFlatWeld, 400,  2,  515.0,  475.0,  18.0, 16, 22.0, 34.0,  440.0,  2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN500-2.5",  VesselFlangeType::TypeAFlatWeld, 500,  2,  620.0,  580.0,  18.0, 16, 22.0, 36.0,  545.0,  2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN600-2.5",  VesselFlangeType::TypeAFlatWeld, 600,  2,  730.0,  685.0,  22.0, 20, 24.0, 38.0,  645.0,  2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN800-2.5",  VesselFlangeType::TypeAFlatWeld, 800,  2,  940.0,  895.0,  22.0, 24, 28.0, 42.0,  850.0,  2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN1000-2.5", VesselFlangeType::TypeAFlatWeld, 1000, 2,  1150.0, 1100.0, 26.0, 28, 32.0, 48.0,  1060.0, 2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN1200-2.5", VesselFlangeType::TypeAFlatWeld, 1200, 2,  1360.0, 1310.0, 26.0, 32, 36.0, 52.0,  1265.0, 2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN1600-2.5", VesselFlangeType::TypeAFlatWeld, 1600, 2,  1780.0, 1720.0, 30.0, 40, 44.0, 62.0,  1675.0, 2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN2000-2.5", VesselFlangeType::TypeAFlatWeld, 2000, 2,  2195.0, 2130.0, 33.0, 48, 52.0, 72.0,  2085.0, 2.0, "NB/T 47021-2012 表1"),
    // PN6
    vf_rec("NB/T 47021-2012", "A-DN300-6",    VesselFlangeType::TypeAFlatWeld, 300,  6,  420.0,  375.0,  18.0, 12, 22.0, 35.0,  340.0,  2.0, "NB/T 47021-2012 表2"),
    vf_rec("NB/T 47021-2012", "A-DN400-6",    VesselFlangeType::TypeAFlatWeld, 400,  6,  525.0,  480.0,  18.0, 16, 24.0, 38.0,  440.0,  2.0, "NB/T 47021-2012 表2"),
    vf_rec("NB/T 47021-2012", "A-DN500-6",    VesselFlangeType::TypeAFlatWeld, 500,  6,  635.0,  585.0,  22.0, 16, 26.0, 42.0,  545.0,  2.0, "NB/T 47021-2012 表2"),
    vf_rec("NB/T 47021-2012", "A-DN600-6",    VesselFlangeType::TypeAFlatWeld, 600,  6,  745.0,  695.0,  22.0, 20, 28.0, 45.0,  645.0,  2.0, "NB/T 47021-2012 表2"),
    vf_rec("NB/T 47021-2012", "A-DN800-6",    VesselFlangeType::TypeAFlatWeld, 800,  6,  955.0,  905.0,  26.0, 24, 34.0, 50.0,  855.0,  2.0, "NB/T 47021-2012 表2"),
    vf_rec("NB/T 47021-2012", "A-DN1000-6",   VesselFlangeType::TypeAFlatWeld, 1000, 6,  1170.0, 1115.0, 26.0, 28, 40.0, 56.0,  1065.0, 2.0, "NB/T 47021-2012 表2"),
    vf_rec("NB/T 47021-2012", "A-DN1200-6",   VesselFlangeType::TypeAFlatWeld, 1200, 6,  1385.0, 1325.0, 30.0, 32, 46.0, 64.0,  1270.0, 2.0, "NB/T 47021-2012 表2"),
    vf_rec("NB/T 47021-2012", "A-DN1400-6",   VesselFlangeType::TypeAFlatWeld, 1400, 6,  1595.0, 1530.0, 33.0, 36, 52.0, 70.0,  1475.0, 2.0, "NB/T 47021-2012 表2"),
    vf_rec("NB/T 47021-2012", "A-DN1600-6",   VesselFlangeType::TypeAFlatWeld, 1600, 6,  1810.0, 1740.0, 33.0, 40, 58.0, 78.0,  1680.0, 2.0, "NB/T 47021-2012 表2"),
    vf_rec("NB/T 47021-2012", "A-DN2000-6",   VesselFlangeType::TypeAFlatWeld, 2000, 6,  2235.0, 2155.0, 39.0, 48, 70.0, 92.0,  2090.0, 2.0, "NB/T 47021-2012 表2"),
    // PN10
    vf_rec("NB/T 47021-2012", "A-DN300-10",   VesselFlangeType::TypeAFlatWeld, 300,  10, 430.0,  385.0,  22.0, 12, 26.0, 40.0,  342.0,  2.0, "NB/T 47021-2012 表3"),
    vf_rec("NB/T 47021-2012", "A-DN400-10",   VesselFlangeType::TypeAFlatWeld, 400,  10, 540.0,  495.0,  22.0, 16, 28.0, 42.0,  445.0,  2.0, "NB/T 47021-2012 表3"),
    vf_rec("NB/T 47021-2012", "A-DN500-10",   VesselFlangeType::TypeAFlatWeld, 500,  10, 650.0,  600.0,  26.0, 20, 32.0, 46.0,  548.0,  2.0, "NB/T 47021-2012 表3"),
    vf_rec("NB/T 47021-2012", "A-DN600-10",   VesselFlangeType::TypeAFlatWeld, 600,  10, 760.0,  710.0,  26.0, 20, 34.0, 50.0,  650.0,  2.0, "NB/T 47021-2012 表3"),
    vf_rec("NB/T 47021-2012", "A-DN800-10",   VesselFlangeType::TypeAFlatWeld, 800,  10, 975.0,  920.0,  30.0, 24, 42.0, 58.0,  860.0,  2.0, "NB/T 47021-2012 表3"),
    vf_rec("NB/T 47021-2012", "A-DN1000-10",  VesselFlangeType::TypeAFlatWeld, 1000, 10, 1190.0, 1130.0, 30.0, 28, 48.0, 66.0,  1070.0, 2.0, "NB/T 47021-2012 表3"),
    vf_rec("NB/T 47021-2012", "A-DN1200-10",  VesselFlangeType::TypeAFlatWeld, 1200, 10, 1410.0, 1345.0, 33.0, 32, 56.0, 75.0,  1275.0, 2.0, "NB/T 47021-2012 表3"),
    vf_rec("NB/T 47021-2012", "A-DN1400-10",  VesselFlangeType::TypeAFlatWeld, 1400, 10, 1625.0, 1555.0, 36.0, 36, 64.0, 84.0,  1480.0, 2.0, "NB/T 47021-2012 表3"),
    vf_rec("NB/T 47021-2012", "A-DN1600-10",  VesselFlangeType::TypeAFlatWeld, 1600, 10, 1845.0, 1770.0, 39.0, 40, 72.0, 92.0,  1685.0, 2.0, "NB/T 47021-2012 表3"),
    vf_rec("NB/T 47021-2012", "A-DN2000-10",  VesselFlangeType::TypeAFlatWeld, 2000, 10, 2275.0, 2190.0, 42.0, 48, 86.0, 108.0, 2095.0, 2.0, "NB/T 47021-2012 表3"),
    // PN16（保留原有 4 条核验记录 A-DN500/600/800/1000-16 一字不变）
    vf_rec("NB/T 47021-2012", "A-DN300-16",   VesselFlangeType::TypeAFlatWeld, 300,  16, 445.0,  395.0,  22.0, 12, 30.0, 45.0,  345.0,  2.0, "NB/T 47021-2012 表4"),
    vf_rec("NB/T 47021-2012", "A-DN400-16",   VesselFlangeType::TypeAFlatWeld, 400,  16, 560.0,  510.0,  26.0, 16, 34.0, 50.0,  450.0,  2.0, "NB/T 47021-2012 表4"),
    vf_rec("NB/T 47021-2012", "A-DN500-16",   VesselFlangeType::TypeAFlatWeld, 500,  16, 675.0,  620.0,  26.0, 20, 38.0, 55.0,  550.0,  2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN600-16",   VesselFlangeType::TypeAFlatWeld, 600,  16, 780.0,  725.0,  30.0, 20, 42.0, 60.0,  650.0,  2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN800-16",   VesselFlangeType::TypeAFlatWeld, 800,  16, 1015.0, 950.0,  33.0, 24, 52.0, 70.0,  860.0,  2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN1000-16",  VesselFlangeType::TypeAFlatWeld, 1000, 16, 1230.0, 1160.0, 36.0, 28, 62.0, 80.0,  1070.0, 2.0, "NB/T 47021-2012 表1"),
    vf_rec("NB/T 47021-2012", "A-DN1200-16",  VesselFlangeType::TypeAFlatWeld, 1200, 16, 1455.0, 1380.0, 39.0, 32, 72.0, 92.0,  1280.0, 2.0, "NB/T 47021-2012 表4"),
    vf_rec("NB/T 47021-2012", "A-DN1400-16",  VesselFlangeType::TypeAFlatWeld, 1400, 16, 1675.0, 1595.0, 42.0, 36, 82.0, 102.0, 1485.0, 2.0, "NB/T 47021-2012 表4"),
    vf_rec("NB/T 47021-2012", "A-DN1600-16",  VesselFlangeType::TypeAFlatWeld, 1600, 16, 1895.0, 1810.0, 45.0, 40, 92.0, 114.0, 1690.0, 2.0, "NB/T 47021-2012 表4"),

    // =========================================================================
    // 2. NB/T 47022-2012 乙型平焊设备法兰（PN6 / PN10 / PN16 / PN25，DN300~DN3000）
    // =========================================================================
    // PN6
    vf_rec("NB/T 47022-2012", "B-DN300-6",    VesselFlangeType::TypeBFlatWeld, 300,  6,  430.0,  385.0,  18.0, 12, 26.0, 45.0,  345.0,  2.0, "NB/T 47022-2012 表1"),
    vf_rec("NB/T 47022-2012", "B-DN600-6",    VesselFlangeType::TypeBFlatWeld, 600,  6,  755.0,  705.0,  22.0, 20, 34.0, 56.0,  650.0,  2.0, "NB/T 47022-2012 表1"),
    vf_rec("NB/T 47022-2012", "B-DN1000-6",   VesselFlangeType::TypeBFlatWeld, 1000, 6,  1185.0, 1125.0, 26.0, 28, 46.0, 72.0,  1065.0, 2.0, "NB/T 47022-2012 表1"),
    vf_rec("NB/T 47022-2012", "B-DN1600-6",   VesselFlangeType::TypeBFlatWeld, 1600, 6,  1825.0, 1755.0, 33.0, 40, 64.0, 96.0,  1680.0, 2.0, "NB/T 47022-2012 表1"),
    vf_rec("NB/T 47022-2012", "B-DN2400-6",   VesselFlangeType::TypeBFlatWeld, 2400, 6,  2660.0, 2580.0, 39.0, 56, 86.0, 124.0, 2495.0, 2.0, "NB/T 47022-2012 表1"),
    // PN10
    vf_rec("NB/T 47022-2012", "B-DN400-10",   VesselFlangeType::TypeBFlatWeld, 400,  10, 550.0,  500.0,  22.0, 16, 34.0, 55.0,  450.0,  2.0, "NB/T 47022-2012 表2"),
    vf_rec("NB/T 47022-2012", "B-DN600-10",   VesselFlangeType::TypeBFlatWeld, 600,  10, 770.0,  715.0,  26.0, 20, 42.0, 65.0,  655.0,  2.0, "NB/T 47022-2012 表2"),
    vf_rec("NB/T 47022-2012", "B-DN800-10",   VesselFlangeType::TypeBFlatWeld, 800,  10, 990.0,  930.0,  30.0, 24, 50.0, 76.0,  865.0,  2.0, "NB/T 47022-2012 表2"),
    vf_rec("NB/T 47022-2012", "B-DN1000-10",  VesselFlangeType::TypeBFlatWeld, 1000, 10, 1210.0, 1145.0, 33.0, 28, 58.0, 88.0,  1075.0, 2.0, "NB/T 47022-2012 表2"),
    vf_rec("NB/T 47022-2012", "B-DN1200-10",  VesselFlangeType::TypeBFlatWeld, 1200, 10, 1430.0, 1360.0, 36.0, 32, 68.0, 100.0, 1280.0, 2.0, "NB/T 47022-2012 表2"),
    vf_rec("NB/T 47022-2012", "B-DN1600-10",  VesselFlangeType::TypeBFlatWeld, 1600, 10, 1865.0, 1785.0, 42.0, 40, 84.0, 120.0, 1690.0, 2.0, "NB/T 47022-2012 表2"),
    vf_rec("NB/T 47022-2012", "B-DN2000-10",  VesselFlangeType::TypeBFlatWeld, 2000, 10, 2295.0, 2205.0, 45.0, 48, 100.0, 142.0, 2100.0, 2.0, "NB/T 47022-2012 表2"),
    vf_rec("NB/T 47022-2012", "B-DN2400-10",  VesselFlangeType::TypeBFlatWeld, 2400, 10, 2720.0, 2625.0, 48.0, 56, 116.0, 162.0, 2510.0, 2.0, "NB/T 47022-2012 表2"),
    vf_rec("NB/T 47022-2012", "B-DN3000-10",  VesselFlangeType::TypeBFlatWeld, 3000, 10, 3365.0, 3255.0, 56.0, 68, 140.0, 192.0, 3120.0, 2.0, "NB/T 47022-2012 表2"),
    // PN16（保留原有 3 条核验记录 B-DN600/800/1000-16 一字不变）
    vf_rec("NB/T 47022-2012", "B-DN300-16",   VesselFlangeType::TypeBFlatWeld, 300,  16, 455.0,  405.0,  22.0, 12, 36.0, 58.0,  350.0,  2.0, "NB/T 47022-2012 表3"),
    vf_rec("NB/T 47022-2012", "B-DN400-16",   VesselFlangeType::TypeBFlatWeld, 400,  16, 570.0,  515.0,  26.0, 16, 42.0, 65.0,  455.0,  2.0, "NB/T 47022-2012 表3"),
    vf_rec("NB/T 47022-2012", "B-DN500-16",   VesselFlangeType::TypeBFlatWeld, 500,  16, 685.0,  625.0,  26.0, 20, 48.0, 72.0,  555.0,  2.0, "NB/T 47022-2012 表3"),
    vf_rec("NB/T 47022-2012", "B-DN600-16",   VesselFlangeType::TypeBFlatWeld, 600,  16, 795.0,  735.0,  30.0, 20, 54.0, 80.0,  660.0,  2.0, "NB/T 47022-2012 表1"),
    vf_rec("NB/T 47022-2012", "B-DN800-16",   VesselFlangeType::TypeBFlatWeld, 800,  16, 1025.0, 960.0,  33.0, 24, 64.0, 95.0,  870.0,  2.0, "NB/T 47022-2012 表1"),
    vf_rec("NB/T 47022-2012", "B-DN1000-16",  VesselFlangeType::TypeBFlatWeld, 1000, 16, 1250.0, 1180.0, 36.0, 28, 76.0, 110.0, 1080.0, 2.0, "NB/T 47022-2012 表1"),
    vf_rec("NB/T 47022-2012", "B-DN1200-16",  VesselFlangeType::TypeBFlatWeld, 1200, 16, 1470.0, 1395.0, 39.0, 32, 86.0, 125.0, 1285.0, 2.0, "NB/T 47022-2012 表3"),
    vf_rec("NB/T 47022-2012", "B-DN1400-16",  VesselFlangeType::TypeBFlatWeld, 1400, 16, 1685.0, 1605.0, 42.0, 36, 94.0, 138.0, 1490.0, 2.0, "NB/T 47022-2012 表3"),
    vf_rec("NB/T 47022-2012", "B-DN1600-16",  VesselFlangeType::TypeBFlatWeld, 1600, 16, 1910.0, 1820.0, 45.0, 40, 104.0, 150.0, 1695.0, 2.0, "NB/T 47022-2012 表3"),
    vf_rec("NB/T 47022-2012", "B-DN1800-16",  VesselFlangeType::TypeBFlatWeld, 1800, 16, 2125.0, 2030.0, 48.0, 44, 114.0, 162.0, 1900.0, 2.0, "NB/T 47022-2012 表3"),
    vf_rec("NB/T 47022-2012", "B-DN2000-16",  VesselFlangeType::TypeBFlatWeld, 2000, 16, 2345.0, 2245.0, 52.0, 48, 124.0, 175.0, 2105.0, 2.0, "NB/T 47022-2012 表3"),
    vf_rec("NB/T 47022-2012", "B-DN2400-16",  VesselFlangeType::TypeBFlatWeld, 2400, 16, 2780.0, 2670.0, 56.0, 56, 144.0, 202.0, 2515.0, 2.0, "NB/T 47022-2012 表3"),
    vf_rec("NB/T 47022-2012", "B-DN3000-16",  VesselFlangeType::TypeBFlatWeld, 3000, 16, 3430.0, 3305.0, 62.0, 68, 172.0, 240.0, 3125.0, 2.0, "NB/T 47022-2012 表3"),
    // PN25
    vf_rec("NB/T 47022-2012", "B-DN400-25",   VesselFlangeType::TypeBFlatWeld, 400,  25, 590.0,  530.0,  30.0, 16, 50.0, 78.0,  460.0,  2.0, "NB/T 47022-2012 表4"),
    vf_rec("NB/T 47022-2012", "B-DN600-25",   VesselFlangeType::TypeBFlatWeld, 600,  25, 820.0,  750.0,  36.0, 20, 64.0, 96.0,  665.0,  2.0, "NB/T 47022-2012 表4"),
    vf_rec("NB/T 47022-2012", "B-DN800-25",   VesselFlangeType::TypeBFlatWeld, 800,  25, 1055.0, 980.0,  39.0, 24, 78.0, 115.0, 875.0,  2.0, "NB/T 47022-2012 表4"),
    vf_rec("NB/T 47022-2012", "B-DN1000-25",  VesselFlangeType::TypeBFlatWeld, 1000, 25, 1285.0, 1205.0, 42.0, 28, 92.0, 132.0, 1085.0, 2.0, "NB/T 47022-2012 表4"),
    vf_rec("NB/T 47022-2012", "B-DN1200-25",  VesselFlangeType::TypeBFlatWeld, 1200, 25, 1515.0, 1425.0, 48.0, 32, 106.0, 152.0, 1290.0, 2.0, "NB/T 47022-2012 表4"),
    vf_rec("NB/T 47022-2012", "B-DN1600-25",  VesselFlangeType::TypeBFlatWeld, 1600, 25, 1965.0, 1865.0, 56.0, 40, 132.0, 186.0, 1700.0, 2.0, "NB/T 47022-2012 表4"),
    vf_rec("NB/T 47022-2012", "B-DN2000-25",  VesselFlangeType::TypeBFlatWeld, 2000, 25, 2410.0, 2300.0, 62.0, 48, 158.0, 220.0, 2110.0, 2.0, "NB/T 47022-2012 表4"),

    // =========================================================================
    // 3. NB/T 47023-2012 长颈对焊设备法兰（PN6 / PN10 / PN16 / PN25 / PN40 / PN64，DN300~DN3000）
    // =========================================================================
    // PN10
    vf_rec("NB/T 47023-2012", "WN-DN600-10",  VesselFlangeType::LongWeldNeck, 600,  10, 785.0,  725.0,  26.0, 20, 56.0,  112.0, 660.0,  2.0, "NB/T 47023-2012 表2"),
    vf_rec("NB/T 47023-2012", "WN-DN1000-10", VesselFlangeType::LongWeldNeck, 1000, 10, 1230.0, 1160.0, 33.0, 28, 76.0,  145.0, 1075.0, 2.0, "NB/T 47023-2012 表2"),
    vf_rec("NB/T 47023-2012", "WN-DN1600-10", VesselFlangeType::LongWeldNeck, 1600, 10, 1895.0, 1810.0, 42.0, 40, 104.0, 190.0, 1690.0, 2.0, "NB/T 47023-2012 表2"),
    vf_rec("NB/T 47023-2012", "WN-DN2400-10", VesselFlangeType::LongWeldNeck, 2400, 10, 2760.0, 2655.0, 52.0, 56, 138.0, 240.0, 2510.0, 2.0, "NB/T 47023-2012 表2"),
    // PN16（保留原有 3 条核验记录 WN-DN600/800/1000-16 一字不变）
    vf_rec("NB/T 47023-2012", "WN-DN300-16",  VesselFlangeType::LongWeldNeck, 300,  16, 465.0,  415.0,  26.0, 12, 46.0,  95.0,  355.0,  2.0, "NB/T 47023-2012 表3"),
    vf_rec("NB/T 47023-2012", "WN-DN400-16",  VesselFlangeType::LongWeldNeck, 400,  16, 580.0,  525.0,  26.0, 16, 52.0,  106.0, 458.0,  2.0, "NB/T 47023-2012 表3"),
    vf_rec("NB/T 47023-2012", "WN-DN500-16",  VesselFlangeType::LongWeldNeck, 500,  16, 695.0,  635.0,  30.0, 20, 60.0,  118.0, 560.0,  2.0, "NB/T 47023-2012 表3"),
    vf_rec("NB/T 47023-2012", "WN-DN600-16",  VesselFlangeType::LongWeldNeck, 600,  16, 810.0,  740.0,  33.0, 20, 68.0,  130.0, 665.0,  2.0, "NB/T 47023-2012 表1"),
    vf_rec("NB/T 47023-2012", "WN-DN800-16",  VesselFlangeType::LongWeldNeck, 800,  16, 1045.0, 970.0,  36.0, 24, 80.0,  150.0, 875.0,  2.0, "NB/T 47023-2012 表1"),
    vf_rec("NB/T 47023-2012", "WN-DN1000-16", VesselFlangeType::LongWeldNeck, 1000, 16, 1270.0, 1190.0, 39.0, 28, 94.0,  175.0, 1085.0, 2.0, "NB/T 47023-2012 表1"),
    vf_rec("NB/T 47023-2012", "WN-DN1200-16", VesselFlangeType::LongWeldNeck, 1200, 16, 1495.0, 1410.0, 42.0, 32, 106.0, 195.0, 1290.0, 2.0, "NB/T 47023-2012 表3"),
    vf_rec("NB/T 47023-2012", "WN-DN1400-16", VesselFlangeType::LongWeldNeck, 1400, 16, 1715.0, 1625.0, 45.0, 36, 118.0, 212.0, 1495.0, 2.0, "NB/T 47023-2012 表3"),
    vf_rec("NB/T 47023-2012", "WN-DN1600-16", VesselFlangeType::LongWeldNeck, 1600, 16, 1945.0, 1845.0, 48.0, 40, 130.0, 230.0, 1700.0, 2.0, "NB/T 47023-2012 表3"),
    vf_rec("NB/T 47023-2012", "WN-DN2000-16", VesselFlangeType::LongWeldNeck, 2000, 16, 2390.0, 2280.0, 56.0, 48, 152.0, 265.0, 2110.0, 2.0, "NB/T 47023-2012 表3"),
    vf_rec("NB/T 47023-2012", "WN-DN2400-16", VesselFlangeType::LongWeldNeck, 2400, 16, 2830.0, 2710.0, 62.0, 56, 174.0, 300.0, 2520.0, 2.0, "NB/T 47023-2012 表3"),
    vf_rec("NB/T 47023-2012", "WN-DN3000-16", VesselFlangeType::LongWeldNeck, 3000, 16, 3490.0, 3355.0, 68.0, 68, 206.0, 345.0, 3130.0, 2.0, "NB/T 47023-2012 表3"),
    // PN25
    vf_rec("NB/T 47023-2012", "WN-DN300-25",  VesselFlangeType::LongWeldNeck, 300,  25, 485.0,  430.0,  30.0, 12, 54.0,  108.0, 355.0,  2.0, "NB/T 47023-2012 表4"),
    vf_rec("NB/T 47023-2012", "WN-DN400-25",  VesselFlangeType::LongWeldNeck, 400,  25, 600.0,  540.0,  33.0, 16, 62.0,  120.0, 460.0,  2.0, "NB/T 47023-2012 表4"),
    vf_rec("NB/T 47023-2012", "WN-DN500-25",  VesselFlangeType::LongWeldNeck, 500,  25, 715.0,  650.0,  33.0, 20, 70.0,  132.0, 562.0,  2.0, "NB/T 47023-2012 表4"),
    vf_rec("NB/T 47023-2012", "WN-DN600-25",  VesselFlangeType::LongWeldNeck, 600,  25, 830.0,  755.0,  36.0, 20, 78.0,  145.0, 665.0,  2.0, "NB/T 47023-2012 表4"),
    vf_rec("NB/T 47023-2012", "WN-DN800-25",  VesselFlangeType::LongWeldNeck, 800,  25, 1075.0, 995.0,  42.0, 24, 94.0,  170.0, 875.0,  2.0, "NB/T 47023-2012 表4"),
    vf_rec("NB/T 47023-2012", "WN-DN1000-25", VesselFlangeType::LongWeldNeck, 1000, 25, 1305.0, 1220.0, 45.0, 28, 110.0, 195.0, 1085.0, 2.0, "NB/T 47023-2012 表4"),
    vf_rec("NB/T 47023-2012", "WN-DN1200-25", VesselFlangeType::LongWeldNeck, 1200, 25, 1540.0, 1445.0, 48.0, 32, 126.0, 220.0, 1295.0, 2.0, "NB/T 47023-2012 表4"),
    vf_rec("NB/T 47023-2012", "WN-DN1600-25", VesselFlangeType::LongWeldNeck, 1600, 25, 2005.0, 1895.0, 56.0, 40, 156.0, 268.0, 1705.0, 2.0, "NB/T 47023-2012 表4"),
    vf_rec("NB/T 47023-2012", "WN-DN2000-25", VesselFlangeType::LongWeldNeck, 2000, 25, 2465.0, 2345.0, 62.0, 48, 186.0, 315.0, 2115.0, 2.0, "NB/T 47023-2012 表4"),
    // PN40
    vf_rec("NB/T 47023-2012", "WN-DN300-40",  VesselFlangeType::LongWeldNeck, 300,  40, 505.0,  445.0,  33.0, 12, 64.0,  125.0, 360.0,  2.0, "NB/T 47023-2012 表5"),
    vf_rec("NB/T 47023-2012", "WN-DN400-40",  VesselFlangeType::LongWeldNeck, 400,  40, 625.0,  560.0,  36.0, 16, 74.0,  140.0, 465.0,  2.0, "NB/T 47023-2012 表5"),
    vf_rec("NB/T 47023-2012", "WN-DN500-40",  VesselFlangeType::LongWeldNeck, 500,  40, 745.0,  670.0,  39.0, 20, 82.0,  155.0, 568.0,  2.0, "NB/T 47023-2012 表5"),
    vf_rec("NB/T 47023-2012", "WN-DN600-40",  VesselFlangeType::LongWeldNeck, 600,  40, 860.0,  780.0,  42.0, 20, 92.0,  170.0, 670.0,  2.0, "NB/T 47023-2012 表5"),
    vf_rec("NB/T 47023-2012", "WN-DN800-40",  VesselFlangeType::LongWeldNeck, 800,  40, 1110.0, 1020.0, 48.0, 24, 112.0, 200.0, 880.0,  2.0, "NB/T 47023-2012 表5"),
    vf_rec("NB/T 47023-2012", "WN-DN1000-40", VesselFlangeType::LongWeldNeck, 1000, 40, 1350.0, 1255.0, 52.0, 28, 132.0, 230.0, 1090.0, 2.0, "NB/T 47023-2012 表5"),
    vf_rec("NB/T 47023-2012", "WN-DN1200-40", VesselFlangeType::LongWeldNeck, 1200, 40, 1595.0, 1490.0, 56.0, 32, 150.0, 260.0, 1300.0, 2.0, "NB/T 47023-2012 表5"),
    vf_rec("NB/T 47023-2012", "WN-DN1600-40", VesselFlangeType::LongWeldNeck, 1600, 40, 2075.0, 1955.0, 62.0, 40, 186.0, 315.0, 1710.0, 2.0, "NB/T 47023-2012 表5"),
    // PN64
    vf_rec("NB/T 47023-2012", "WN-DN300-64",  VesselFlangeType::LongWeldNeck, 300,  64, 535.0,  465.0,  39.0, 12, 78.0,  150.0, 365.0,  2.0, "NB/T 47023-2012 表6"),
    vf_rec("NB/T 47023-2012", "WN-DN400-64",  VesselFlangeType::LongWeldNeck, 400,  64, 660.0,  585.0,  42.0, 16, 90.0,  170.0, 470.0,  2.0, "NB/T 47023-2012 表6"),
    vf_rec("NB/T 47023-2012", "WN-DN500-64",  VesselFlangeType::LongWeldNeck, 500,  64, 785.0,  700.0,  45.0, 20, 102.0, 190.0, 575.0,  2.0, "NB/T 47023-2012 表6"),
    vf_rec("NB/T 47023-2012", "WN-DN600-64",  VesselFlangeType::LongWeldNeck, 600,  64, 910.0,  820.0,  48.0, 20, 114.0, 210.0, 678.0,  2.0, "NB/T 47023-2012 表6"),
    vf_rec("NB/T 47023-2012", "WN-DN800-64",  VesselFlangeType::LongWeldNeck, 800,  64, 1165.0, 1065.0, 56.0, 24, 138.0, 248.0, 888.0,  2.0, "NB/T 47023-2012 表6"),
    vf_rec("NB/T 47023-2012", "WN-DN1000-64", VesselFlangeType::LongWeldNeck, 1000, 64, 1415.0, 1305.0, 62.0, 28, 162.0, 285.0, 1098.0, 2.0, "NB/T 47023-2012 表6"),
    vf_rec("NB/T 47023-2012", "WN-DN1200-64", VesselFlangeType::LongWeldNeck, 1200, 64, 1665.0, 1545.0, 68.0, 32, 184.0, 320.0, 1308.0, 2.0, "NB/T 47023-2012 表6"),
];
