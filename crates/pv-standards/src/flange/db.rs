use std::collections::HashMap;
use super::raw::RawFlangeRow;
use super::types::{FlangeIndexKey, FlangeStandard, FlangeType, UnifiedFlangeRecord};

const JSON_20592: &str = include_str!("../../../../assets/standards/HGT20592-2009法兰数据.json");
const JSON_20615: &str = include_str!("../../../../assets/standards/20615-2009法兰数据.json");
const JSON_20623A: &str = include_str!("../../../../assets/standards/HG20623A-2009法兰数据.json");
const JSON_20623B: &str = include_str!("../../../../assets/standards/HG20623B-2009法兰数据.json");

fn dn_to_nps_inch(dn: f64) -> Option<f64> {
    let d = dn.round() as u32;
    match d {
        15 => Some(0.5),
        20 => Some(0.75),
        25 => Some(1.0),
        32 => Some(1.25),
        40 => Some(1.5),
        50 => Some(2.0),
        65 => Some(2.5),
        80 => Some(3.0),
        90 => Some(3.5),
        100 => Some(4.0),
        125 => Some(5.0),
        150 => Some(6.0),
        200 => Some(8.0),
        250 => Some(10.0),
        300 => Some(12.0),
        350 => Some(14.0),
        400 => Some(16.0),
        450 => Some(18.0),
        500 => Some(20.0),
        600 => Some(24.0),
        _ => None,
    }
}

/// 按 HG/T 20592-2009 表 10.1.1 口径分级计算 RF 突面高度 f1 (mm)
fn hgt20592_rf_height(dn_mm: f64) -> f64 {
    if dn_mm <= 50.0 {
        2.0
    } else if dn_mm <= 250.0 {
        3.0
    } else if dn_mm <= 500.0 {
        4.0
    } else {
        5.0
    }
}

pub fn load_all_flanges() -> HashMap<FlangeIndexKey, UnifiedFlangeRecord> {
    let (map, _) = load_all_flanges_with_count();
    map
}

pub fn load_all_flanges_with_count() -> (HashMap<FlangeIndexKey, UnifiedFlangeRecord>, usize) {
    let mut map = HashMap::with_capacity(2500);
    let mut raw_count = 0usize;

    // 1. 加载 HG/T 20592-2009 (欧标 9 大类, 1,010 条)
    let raw_20592: HashMap<String, Vec<RawFlangeRow>> =
        serde_json::from_str(JSON_20592).unwrap_or_default();
    for (group_name, rows) in raw_20592 {
        raw_count += rows.len();
        let ftype = match group_name.as_str() {
            "20592板式平焊(PL)" => FlangeType::PlateWeld,
            "20592带颈平焊(SO)" => FlangeType::SlipOn,
            "20592带颈对焊(WN)" => FlangeType::WeldNeck,
            "20592整体(IF)" => FlangeType::Integral,
            "20592承插焊(SW)" => FlangeType::SocketWeld,
            "20592螺纹(Th)" => FlangeType::Threaded,
            "20592对焊环松套(LFSE)" => FlangeType::LooseRingWelded,
            "20592平焊环松套(PJ/SE)" => FlangeType::LooseRingFlat,
            "20592法兰盖(BL)" => FlangeType::Blind,
            _ => continue,
        };

        for row in rows {
            let total_h = row.flange_height_h.or(row.ring_height_h).unwrap_or(row.thickness_c);
            let mass = row.mass_kg.or({
                if let (Some(pj), Some(se)) = (row.pj_mass_kg, row.se_mass_kg) {
                    Some(pj + se)
                } else if let (Some(pj), Some(rj)) = (row.pj_mass_kg, row.rj_mass_kg) {
                    Some(pj + rj)
                } else {
                    None
                }
            });

            let record = UnifiedFlangeRecord {
                standard: FlangeStandard::Hgt20592_2009,
                flange_type: ftype,
                pressure_str: format!("PN{:.0}", row.pressure),
                pressure_value: row.pressure,
                dn_mm: row.dn_mm,
                nps_inch: row.nps_inch,
                pipe_od: row.pipe_od_a.unwrap_or(0.0),
                pipe_od_b: row.pipe_od_b,
                flange_od: row.flange_od_d,
                bolt_circle: row.bolt_circle_k,
                bolt_count: row.bolt_count_n,
                bolt_hole_dia: row.bolt_hole_l,
                bolt_spec: row.bolt_spec,
                flange_thickness: row.thickness_c,
                total_height: total_h,
                neck_diameter: row.neck_n,
                rf_diameter: row.rf_dia_d,
                rf_height: Some(hgt20592_rf_height(row.dn_mm)),
                mass_kg: mass,
            };

            let key = FlangeIndexKey {
                standard: FlangeStandard::Hgt20592_2009,
                flange_type: ftype,
                pressure_fixed: (row.pressure * 100.0).round() as i64,
                dn_fixed: row.dn_mm.round() as i64,
            };
            map.insert(key, record);
        }
    }

    // 2. 加载 HG/T 20615-2009 (美标 8 大类, 636 条)
    let raw_20615: HashMap<String, Vec<RawFlangeRow>> =
        serde_json::from_str(JSON_20615).unwrap_or_default();
    for (group_name, rows) in raw_20615 {
        raw_count += rows.len();
        let ftype = match group_name.as_str() {
            "20615带颈平焊(SO)" => FlangeType::SlipOn,
            "WN" => FlangeType::WeldNeck,
            "LWN" => FlangeType::LongWeldNeck,
            "20615整体(IF)" => FlangeType::Integral,
            "20615承插焊(SW)" => FlangeType::SocketWeld,
            "20615螺纹(Th)" => FlangeType::Threaded,
            "20615对焊环松套(LFSE)" => FlangeType::LooseRingWelded,
            "BL" => FlangeType::Blind,
            _ => continue,
        };

        for row in rows {
            let total_h = row.flange_height_h.or(row.ring_height_h).unwrap_or(row.thickness_c);
            let nps = row.nps_inch.or_else(|| dn_to_nps_inch(row.dn_mm));
            let rf_h = row.rf_f1.or(row.rf_f2).unwrap_or(if row.pressure <= 300.0 { 2.0 } else { 7.0 });

            let record = UnifiedFlangeRecord {
                standard: FlangeStandard::Hgt20615_2009,
                flange_type: ftype,
                pressure_str: format!("Class {}", row.pressure.round() as u32),
                pressure_value: row.pressure,
                dn_mm: row.dn_mm,
                nps_inch: nps,
                pipe_od: row.pipe_od_a.unwrap_or(0.0),
                pipe_od_b: row.pipe_od_b,
                flange_od: row.flange_od_d,
                bolt_circle: row.bolt_circle_k,
                bolt_count: row.bolt_count_n,
                bolt_hole_dia: row.bolt_hole_l,
                bolt_spec: row.bolt_spec,
                flange_thickness: row.thickness_c,
                total_height: total_h,
                neck_diameter: row.neck_n,
                rf_diameter: row.rf_dia_d,
                rf_height: Some(rf_h),
                mass_kg: row.mass_kg,
            };

            // 主键：以 Class 为基准
            let key = FlangeIndexKey {
                standard: FlangeStandard::Hgt20615_2009,
                flange_type: ftype,
                pressure_fixed: (row.pressure * 100.0).round() as i64,
                dn_fixed: row.dn_mm.round() as i64,
            };
            map.insert(key, record.clone());

            // 补充注入美标等效公制 PN 键映射 (PN20->150, PN50->300, PN110->600, PN150->900, PN260->1500, PN420->2500)
            let pn_equiv: Option<f64> = match row.pressure.round() as u32 {
                150 => Some(20.0),
                300 => Some(50.0),
                600 => Some(110.0),
                900 => Some(150.0),
                1500 => Some(260.0),
                2500 => Some(420.0),
                _ => None,
            };
            if let Some(pn) = pn_equiv {
                let alias_key = FlangeIndexKey {
                    standard: FlangeStandard::Hgt20615_2009,
                    flange_type: ftype,
                    pressure_fixed: (pn * 100.0f64).round() as i64,
                    dn_fixed: row.dn_mm.round() as i64,
                };
                map.entry(alias_key).or_insert(record);
            }
        }
    }

    // 3. 加载 HG/T 20623A-2009 (大口径 A 系列, 124 条)
    let raw_20623a: HashMap<String, Vec<RawFlangeRow>> =
        serde_json::from_str(JSON_20623A).unwrap_or_default();
    for (group_name, rows) in raw_20623a {
        raw_count += rows.len();
        let ftype = match group_name.as_str() {
            "HG20623A-WN" => FlangeType::WeldNeck,
            "HG20623A-BL" => FlangeType::Blind,
            _ => continue,
        };

        for row in rows {
            let total_h = row.flange_height_h.or(row.ring_height_h).unwrap_or(row.thickness_c);
            let rf_h = row.rf_f1.or(row.rf_f2).unwrap_or(if row.pressure <= 300.0 { 2.0 } else { 7.0 });

            let record = UnifiedFlangeRecord {
                standard: FlangeStandard::Hgt20623A_2009,
                flange_type: ftype,
                pressure_str: format!("Class {}", row.pressure.round() as u32),
                pressure_value: row.pressure,
                dn_mm: row.dn_mm,
                nps_inch: row.nps_inch,
                pipe_od: row.pipe_od_a.unwrap_or(0.0),
                pipe_od_b: row.pipe_od_b,
                flange_od: row.flange_od_d,
                bolt_circle: row.bolt_circle_k,
                bolt_count: row.bolt_count_n,
                bolt_hole_dia: row.bolt_hole_l,
                bolt_spec: row.bolt_spec,
                flange_thickness: row.thickness_c,
                total_height: total_h,
                neck_diameter: row.neck_n,
                rf_diameter: row.rf_dia_d,
                rf_height: Some(rf_h),
                mass_kg: row.mass_kg,
            };

            let key = FlangeIndexKey {
                standard: FlangeStandard::Hgt20623A_2009,
                flange_type: ftype,
                pressure_fixed: (row.pressure * 100.0).round() as i64,
                dn_fixed: row.dn_mm.round() as i64,
            };
            map.insert(key, record);
        }
    }

    // 4. 加载 HG/T 20623B-2009 (大口径 B 系列, 96 条)
    let raw_20623b: HashMap<String, Vec<RawFlangeRow>> =
        serde_json::from_str(JSON_20623B).unwrap_or_default();
    for (group_name, rows) in raw_20623b {
        raw_count += rows.len();
        let ftype = match group_name.as_str() {
            "HG20623B-WN" => FlangeType::WeldNeck,
            "HG20623B-BL" => FlangeType::Blind,
            _ => continue,
        };

        for row in rows {
            let total_h = row.flange_height_h.or(row.ring_height_h).unwrap_or(row.thickness_c);
            let rf_h = row.rf_f1.or(row.rf_f2).unwrap_or(if row.pressure <= 300.0 { 2.0 } else { 7.0 });

            let record = UnifiedFlangeRecord {
                standard: FlangeStandard::Hgt20623B_2009,
                flange_type: ftype,
                pressure_str: format!("Class {}", row.pressure.round() as u32),
                pressure_value: row.pressure,
                dn_mm: row.dn_mm,
                nps_inch: row.nps_inch,
                pipe_od: row.pipe_od_a.unwrap_or(0.0),
                pipe_od_b: row.pipe_od_b,
                flange_od: row.flange_od_d,
                bolt_circle: row.bolt_circle_k,
                bolt_count: row.bolt_count_n,
                bolt_hole_dia: row.bolt_hole_l,
                bolt_spec: row.bolt_spec,
                flange_thickness: row.thickness_c,
                total_height: total_h,
                neck_diameter: row.neck_n,
                rf_diameter: row.rf_dia_d,
                rf_height: Some(rf_h),
                mass_kg: row.mass_kg,
            };

            let key = FlangeIndexKey {
                standard: FlangeStandard::Hgt20623B_2009,
                flange_type: ftype,
                pressure_fixed: (row.pressure * 100.0).round() as i64,
                dn_fixed: row.dn_mm.round() as i64,
            };
            map.insert(key, record);
        }
    }

    (map, raw_count)
}
