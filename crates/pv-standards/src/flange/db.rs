use super::raw::RawFlangeRow;
use super::types::{
    FlangeFacingDims, FlangeIndexKey, FlangeStandard, FlangeStudLengths, FlangeType,
    PressureDesignation, UnifiedFlangeRecord,
};
use std::collections::HashMap;

const JSON_20592: &str = include_str!("../../../../assets/standards/HGT20592-2009法兰数据.json");
const JSON_20615: &str = include_str!("../../../../assets/standards/20615-2009法兰数据.json");
const JSON_20623A: &str = include_str!("../../../../assets/standards/HG20623A-2009法兰数据.json");
const JSON_20623B: &str = include_str!("../../../../assets/standards/HG20623B-2009法兰数据.json");
const JSON_9124_1: &str = include_str!("../../../../assets/standards/GB9124.1-2019法兰数据.json");
const JSON_9124_2: &str = include_str!("../../../../assets/standards/GB9124.2-2019法兰数据.json");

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

/// 从反序列化原始行构建统一全字段法兰记录（供 4 套 JSON 加载共享，消除重复）
fn required_positive(value: Option<f64>, field: &str, context: &str) -> Result<f64, String> {
    match value {
        Some(value) if value.is_finite() && value > 0.0 => Ok(value),
        _ => Err(format!("{context}: 缺少有效关键字段 {field}")),
    }
}

fn build_unified_flange(
    standard: FlangeStandard,
    ftype: FlangeType,
    nps_inch: Option<f64>,
    row: RawFlangeRow,
    context: &str,
) -> Result<UnifiedFlangeRecord, String> {
    let pressure_value = required_positive(row.pressure, "PN/Class", context)?;
    let dn_mm = required_positive(row.dn_mm, "DN", context)?;
    let flange_od = required_positive(row.flange_od_d, "D", context)?;
    let bolt_circle = required_positive(row.bolt_circle_k, "K", context)?;
    let bolt_hole_dia = required_positive(row.bolt_hole_l, "L", context)?;
    let bolt_count = row
        .bolt_count_n
        .filter(|&value| value > 0)
        .ok_or_else(|| format!("{context}: 缺少有效关键字段 n"))?;
    let flange_thickness = required_positive(row.thickness_c, "C", context)?;
    let total_height = row.flange_height_h.or(row.ring_height_h);
    let pressure_str = match standard {
        FlangeStandard::Hgt20592_2009 | FlangeStandard::Gb9124_1_2019 => {
            format!("PN{pressure_value}")
        }
        FlangeStandard::Hgt20615_2009
        | FlangeStandard::Hgt20623A_2009
        | FlangeStandard::Hgt20623B_2009
        | FlangeStandard::Gb9124_2_2019 => format!("Class {}", pressure_value.round() as u32),
    };
    Ok(UnifiedFlangeRecord {
        standard,
        flange_type: ftype,
        pressure_str,
        pressure_value,
        dn_mm,
        nps_inch,
        pipe_od: row.pipe_od_a,
        pipe_od_b: row.pipe_od_b,
        flange_od,
        bolt_circle,
        bolt_count,
        bolt_hole_dia,
        bolt_spec: row.bolt_spec,
        flange_thickness,
        total_height,
        neck_diameter: row.neck_n,
        rf_diameter: row.rf_dia_d,
        rf_height: row.rf_f1,
        mass_kg: row.mass_kg,
        bore_a: row.bore_a.or(row.bore_a_alt),
        bore_b: row.bore_b.or(row.bore_b_alt),
        neck_wall_s: row.neck_wall_s.or(row.neck_wall_s1),
        bevel_b: row.bevel_b,
        neck_radius_r: row.neck_radius_r,
        spiral_d2: row.spiral_d2,
        spiral_d3: row.spiral_d3,
        facing_dims: FlangeFacingDims {
            mfmtg_dia_d: row.mfmtg_d,
            w: row.facing_w,
            x: row.facing_x,
            y: row.facing_y,
            z: row.facing_z,
            f2: row.facing_f2,
            f3: row.facing_f3,
            rj_ring_no: row.rj_ring_no,
            rj_dmin: row.rj_dmin,
            rj_p: row.rj_p,
            rj_e: row.rj_e,
            rj_f: row.rj_f,
            rj_rmax: row.rj_rmax,
        },
        stud_lengths: FlangeStudLengths {
            lsr_mm: row.stud_lsr,
            lzr_mm: row.stud_lzr,
            lzm_mm: row.stud_lzm,
            lzj_mm: row.stud_lzj,
        },
    })
}

fn parse_groups(source: &str, json: &str) -> Result<HashMap<String, Vec<RawFlangeRow>>, String> {
    serde_json::from_str(json).map_err(|error| format!("法兰数据源 {source} 解码失败: {error}"))
}

fn insert_unique(
    map: &mut HashMap<FlangeIndexKey, UnifiedFlangeRecord>,
    key: FlangeIndexKey,
    record: UnifiedFlangeRecord,
    context: &str,
) -> Result<(), String> {
    match map.entry(key) {
        std::collections::hash_map::Entry::Vacant(entry) => {
            entry.insert(record);
            Ok(())
        }
        std::collections::hash_map::Entry::Occupied(entry) => {
            Err(format!("{context}: 标准件主键重复 {:?}", entry.key()))
        }
    }
}

pub fn load_all_flanges() -> Result<HashMap<FlangeIndexKey, UnifiedFlangeRecord>, String> {
    load_all_flanges_with_count().map(|(map, _)| map)
}

pub fn load_all_flanges_with_count()
-> Result<(HashMap<FlangeIndexKey, UnifiedFlangeRecord>, usize), String> {
    let mut map = HashMap::with_capacity(3200);
    let mut raw_count = 0usize;

    // 1. 加载 HG/T 20592-2009 (欧标 9 大类, 1,010 条)
    let raw_20592 = parse_groups("HG/T 20592-2009", JSON_20592)?;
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
            _ => return Err(format!("HG/T 20592-2009: 未知法兰型式组 {group_name}")),
        };

        for (row_index, row) in rows.into_iter().enumerate() {
            let nps = row.nps_inch;
            let context = format!("HG/T 20592-2009/{group_name}/行 {}", row_index + 1);
            let record =
                build_unified_flange(FlangeStandard::Hgt20592_2009, ftype, nps, row, &context)?;
            let key = FlangeIndexKey {
                standard: record.standard,
                flange_type: record.flange_type,
                pressure: PressureDesignation::for_standard(record.standard, record.pressure_value)
                    .ok_or_else(|| format!("{context}: 压力等级格式无效"))?,
                dn_fixed: record.dn_mm.round() as i64,
            };
            insert_unique(&mut map, key, record, &context)?;
        }
    }

    // 2. 加载 HG/T 20615-2009 (美标 8 大类, 636 条)
    let raw_20615 = parse_groups("HG/T 20615-2009", JSON_20615)?;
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
            _ => return Err(format!("HG/T 20615-2009: 未知法兰型式组 {group_name}")),
        };

        for (row_index, row) in rows.into_iter().enumerate() {
            let nps = row.nps_inch.or_else(|| row.dn_mm.and_then(dn_to_nps_inch));
            let context = format!("HG/T 20615-2009/{group_name}/行 {}", row_index + 1);
            let record =
                build_unified_flange(FlangeStandard::Hgt20615_2009, ftype, nps, row, &context)?;

            // 主键：以 Class 为基准
            let key = FlangeIndexKey {
                standard: record.standard,
                flange_type: ftype,
                pressure: PressureDesignation::for_standard(record.standard, record.pressure_value)
                    .ok_or_else(|| format!("{context}: Class 等级格式无效"))?,
                dn_fixed: record.dn_mm.round() as i64,
            };
            insert_unique(&mut map, key, record, &context)?;
        }
    }

    // 3. 加载 HG/T 20623A-2009 (大口径 A 系列, 124 条) 与 4. HG/T 20623B-2009 (大口径 B 系列, 96 条)
    for (std_enum, json_str, source, wn_key, bl_key) in [
        (
            FlangeStandard::Hgt20623A_2009,
            JSON_20623A,
            "HG/T 20623A-2009",
            "HG20623A-WN",
            "HG20623A-BL",
        ),
        (
            FlangeStandard::Hgt20623B_2009,
            JSON_20623B,
            "HG/T 20623B-2009",
            "HG20623B-WN",
            "HG20623B-BL",
        ),
    ] {
        let raw_groups = parse_groups(source, json_str)?;
        for (group_name, rows) in raw_groups {
            raw_count += rows.len();
            let ftype = if group_name == wn_key {
                FlangeType::WeldNeck
            } else if group_name == bl_key {
                FlangeType::Blind
            } else {
                return Err(format!("{source}: 未知法兰型式组 {group_name}"));
            };
            for (row_index, row) in rows.into_iter().enumerate() {
                let nps = row.nps_inch;
                let context = format!("{source}/{group_name}/行 {}", row_index + 1);
                let record = build_unified_flange(std_enum, ftype, nps, row, &context)?;
                let key = FlangeIndexKey {
                    standard: record.standard,
                    flange_type: ftype,
                    pressure: PressureDesignation::for_standard(
                        record.standard,
                        record.pressure_value,
                    )
                    .ok_or_else(|| format!("{context}: Class 等级格式无效"))?,
                    dn_fixed: record.dn_mm.round() as i64,
                };
                insert_unique(&mut map, key, record, &context)?;
            }
        }
    }

    // 5. 加载 GB/T 9124.1-2019 (PN 系列 5 大类, 1,073 条)
    //
    // 数据为官标 PDF 视觉核录直录：厚度 C 在大 DN 印「主值(括号)脚注」复合值，
    // 括号内为原标准法兰厚度（脚注 b，104 格保真字段法兰厚度C括号，serde 忽略）；
    // 螺栓全部粗牙规格（原文无 × 细牙记法）；运行时 neck 取 A 系列颈值，
    // B 系列 NB 仅存 JSON 保真（与 HG/T 20592 资产既有口径一致）。
    let raw_91241 = parse_groups("GB/T 9124.1-2019", JSON_9124_1)?;
    for (group_name, rows) in raw_91241 {
        raw_count += rows.len();
        let ftype = match group_name.as_str() {
            "9124.1板式平焊(PL)" => FlangeType::PlateWeld,
            "9124.1带颈平焊(SO)" => FlangeType::SlipOn,
            "9124.1带颈对焊(WN)" => FlangeType::WeldNeck,
            "9124.1整体(IF)" => FlangeType::Integral,
            "9124.1法兰盖(BL)" => FlangeType::Blind,
            _ => return Err(format!("GB/T 9124.1-2019: 未知法兰型式组 {group_name}")),
        };

        for (row_index, row) in rows.into_iter().enumerate() {
            let nps = row.nps_inch.or_else(|| row.dn_mm.and_then(dn_to_nps_inch));
            let context = format!("GB/T 9124.1-2019/{group_name}/行 {}", row_index + 1);
            let record =
                build_unified_flange(FlangeStandard::Gb9124_1_2019, ftype, nps, row, &context)?;
            let key = FlangeIndexKey {
                standard: record.standard,
                flange_type: record.flange_type,
                pressure: PressureDesignation::for_standard(record.standard, record.pressure_value)
                    .ok_or_else(|| format!("{context}: 压力等级格式无效"))?,
                dn_fixed: record.dn_mm.round() as i64,
            };
            insert_unique(&mut map, key, record, &context)?;
        }
    }

    // 6. 加载 GB/T 9124.2-2019 (Class 系列 3 大类, 218 条)
    let raw_91242 = parse_groups("GB/T 9124.2-2019", JSON_9124_2)?;
    for (group_name, rows) in raw_91242 {
        raw_count += rows.len();
        let ftype = match group_name.as_str() {
            "9124.2带颈平焊(SO)" => FlangeType::SlipOn,
            "9124.2带颈对焊(WN)" => FlangeType::WeldNeck,
            "9124.2整体(IF)" => FlangeType::Integral,
            _ => return Err(format!("GB/T 9124.2-2019: 未知法兰型式组 {group_name}")),
        };

        for (row_index, row) in rows.into_iter().enumerate() {
            let nps = row.nps_inch.or_else(|| row.dn_mm.and_then(dn_to_nps_inch));
            let context = format!("GB/T 9124.2-2019/{group_name}/行 {}", row_index + 1);
            let record =
                build_unified_flange(FlangeStandard::Gb9124_2_2019, ftype, nps, row, &context)?;
            let key = FlangeIndexKey {
                standard: record.standard,
                flange_type: record.flange_type,
                pressure: PressureDesignation::for_standard(record.standard, record.pressure_value)
                    .ok_or_else(|| format!("{context}: 压力等级格式无效"))?,
                dn_fixed: record.dn_mm.round() as i64,
            };
            insert_unique(&mut map, key, record, &context)?;
        }
    }

    Ok((map, raw_count))
}
