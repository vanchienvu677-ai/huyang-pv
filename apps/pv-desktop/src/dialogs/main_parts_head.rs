use pv_standards::{
    HeadActual, HeadSpecRecord, HeadStandardType, StandardConformance, StandardsCatalog,
    check_head_conformance, check_head_conformance_for_type,
};

pub(super) fn selected_record(
    head_type_code: &str,
    diameter_mm: f64,
) -> (Option<HeadStandardType>, Option<&'static HeadSpecRecord>) {
    let head_type = HeadStandardType::from_code(head_type_code);
    let record = head_type.and_then(|head_type| {
        StandardsCatalog::find_head_by_type(head_type, diameter_mm.round() as u32)
    });
    (head_type, record)
}

pub(super) fn conformance(
    head_type: Option<HeadStandardType>,
    record: Option<&HeadSpecRecord>,
    diameter_mm: f64,
    straight_flange_mm: f64,
) -> StandardConformance {
    let actual = HeadActual {
        inner_diameter_mm: Some(diameter_mm),
        straight_flange_mm: Some(straight_flange_mm),
        inner_depth_hi_mm: Some(diameter_mm * 0.25),
        crown_radius_mm: None,
        knuckle_radius_mm: None,
    };
    head_type.map_or_else(
        || check_head_conformance(None, actual, None),
        |head_type| check_head_conformance_for_type(head_type, record, actual, None),
    )
}
