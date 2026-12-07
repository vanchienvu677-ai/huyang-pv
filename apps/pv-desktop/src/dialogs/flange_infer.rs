//! NB/T 47021~47023 设备法兰型式推断与标签助手（自 dialogs/mod.rs 拆出，行为零变更）

use super::*;

/// 二次编辑设备法兰时，根据现有 Do/H/PN/Di 自动推断最接近的 NB/T 47021~47023 型式
pub(super) fn infer_vessel_flange_type(
    pn_mpa: f64,
    di_mm: f64,
    do_mm: f64,
    height_mm: f64,
) -> VesselFlangeType {
    let pn_bar = (pn_mpa * 10.0).round() as u32;
    let dn_u32 = di_mm.round() as u32;
    let mut best = (VesselFlangeType::LongWeldNeck, f64::INFINITY);
    for ft in [
        VesselFlangeType::LongWeldNeck,
        VesselFlangeType::TypeBFlatWeld,
        VesselFlangeType::TypeAFlatWeld,
    ] {
        if let Some(vf) = StandardsCatalog::find_vessel_flange(ft, pn_bar, dn_u32) {
            let err = (vf.flange_od - do_mm).abs() + (vf.total_height_h - height_mm).abs();
            if err < best.1 {
                best = (ft, err);
            }
        }
    }
    best.0
}

pub(super) fn vessel_flange_type_label(ft: VesselFlangeType) -> &'static str {
    match ft {
        VesselFlangeType::TypeAFlatWeld => "NB/T 47021 甲型平焊 (A)",
        VesselFlangeType::TypeBFlatWeld => "NB/T 47022 乙型平焊 (B)",
        VesselFlangeType::LongWeldNeck => "NB/T 47023 长颈对焊 (WN)",
    }
}

/// 由持久化的设备法兰型式标签 / 执行标准代号反查 NB/T 47021~47023 型式
/// （二次编辑原样还原的唯一真源，命中优先级：标准代号 > 中文型式名 > 英文缩写；
/// 兼容带年份代号（如 `NB/T 47021-2012`）与旧版简写，识别不了返回 None 交由调用方回退推断）
#[must_use]
pub(crate) fn vessel_flange_type_from_stored_label(
    type_label: &str,
    standard: &str,
) -> Option<VesselFlangeType> {
    let combined = format!("{type_label} {standard}");
    if combined.contains("47021") {
        Some(VesselFlangeType::TypeAFlatWeld)
    } else if combined.contains("47022") {
        Some(VesselFlangeType::TypeBFlatWeld)
    } else if combined.contains("47023")
        || combined.contains("长颈")
        || combined.contains("对焊")
        || combined.contains("WN")
    {
        Some(VesselFlangeType::LongWeldNeck)
    } else if combined.contains("甲型") || combined.contains("(A)") {
        Some(VesselFlangeType::TypeAFlatWeld)
    } else if combined.contains("乙型") || combined.contains("(B)") {
        Some(VesselFlangeType::TypeBFlatWeld)
    } else {
        None
    }
}
