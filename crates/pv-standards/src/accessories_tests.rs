use super::*;
use std::collections::HashSet;

#[test]
fn all_standard_citations_have_unique_codes() {
    let mut seen = HashSet::new();
    for c in ALL_STANDARD_CITATIONS {
        assert!(
            seen.insert(c.code_with_year),
            "duplicate standard citation: {}",
            c.code_with_year
        );
    }
}

#[test]
fn standard_options_cover_straight_inclined_ladders_fittings_and_linings() {
    let straight = standard_options_for_component("直梯");
    assert!(straight.contains(&"D-CV510901C-2024"));
    assert!(straight.contains(&"GB 4053.1-2009"));
    assert!(straight.contains(&"GB 4053.3-2009"));

    let inclined = standard_options_for_component("斜梯");
    assert!(inclined.contains(&"GB 4053.2-2009"));
    assert!(inclined.contains(&"YB/T 4001.1-2019"));

    let elbow = standard_options_for_component("90°弯头");
    assert!(elbow.contains(&"GB/T 12459-2025"));
    assert!(elbow.contains(&"GB/T 14383-2021"));

    let lining = standard_options_for_component("钢衬四氟");
    assert!(lining.contains(&"HG/T 20678-2023"));
    assert!(lining.contains(&"GB/T 23711.1-2019"));
}

#[test]
fn welding_consumable_and_ndt_citations_match_verified_editions() {
    let codes: HashSet<&str> = ALL_STANDARD_CITATIONS
        .iter()
        .map(|c| c.code_with_year)
        .collect();
    for expected in [
        "NB/T 47018.1-2017",
        "NB/T 47018.2-2017",
        "NB/T 47018.3-2017",
        "NB/T 47018.4-2022",
        "NB/T 47018.5-2017",
        "NB/T 47018.6-2022",
        "NB/T 47018.7-2022",
        "NB/T 47018.8-2022",
        "NB/T 47013.3-2023",
        "HG/T 21639-2005",
    ] {
        assert!(
            codes.contains(expected),
            "missing verified standard citation: {expected}"
        );
    }
}

#[test]
fn flange_json_all_facing_dims_and_stud_lengths_loaded() -> Result<(), &'static str> {
    use crate::catalog::StandardsCatalog;
    use crate::flange::{FlangeStandard, FlangeType};

    assert_eq!(
        StandardsCatalog::raw_flange_count(),
        1866,
        "4 套管法兰 JSON 必须零丢行全量加载"
    );

    let wn_20592 = StandardsCatalog::find_flange(
        FlangeStandard::Hgt20592_2009,
        FlangeType::WeldNeck,
        16.0,
        100.0,
    )
    .ok_or("20592 wn dn100")?;
    assert!(wn_20592.facing_dims.w.is_some(), "缺少 TG 尺寸 W");
    assert!(wn_20592.facing_dims.x.is_some(), "缺少 MFM/TG 尺寸 X");
    assert!(wn_20592.facing_dims.f2.is_some(), "缺少密封面高度 f2");
    assert!(wn_20592.stud_lengths.lsr_mm.is_some(), "缺少螺柱长度 LSR");

    let wn_20615 = StandardsCatalog::find_flange(
        FlangeStandard::Hgt20615_2009,
        FlangeType::WeldNeck,
        300.0,
        100.0,
    )
    .ok_or("20615 wn cl300 dn100")?;
    assert!(wn_20615.facing_dims.rj_ring_no.is_some() || wn_20615.stud_lengths.lzm_mm.is_some());
    assert!(wn_20615.stud_length_for_facing("TG").is_some());

    let gb_lookup = StandardsCatalog::find_flange_by_standard_name(
        "GB/T 9124.1-2019",
        FlangeType::WeldNeck,
        16.0,
        100.0,
    )
    .ok_or("gb9124")?;
    assert_eq!(gb_lookup.target_standard, "GB/T 9124.1-2019");
    assert_eq!(gb_lookup.record.flange_od, wn_20592.flange_od);

    if crate::vessel_flange::VESSEL_FLANGE_TRANSCRIPTION_REVIEWED {
        let vf =
            StandardsCatalog::find_vessel_flange(crate::VesselFlangeType::TypeBFlatWeld, 16, 700)
                .ok_or("vessel flange dn700")?;
        let stud = vf.recommended_stud("MFM", 4.5);
        assert!(stud.standard_length_mm > 2.0 * vf.thickness_c);
    } else {
        assert!(
            StandardsCatalog::find_vessel_flange(crate::VesselFlangeType::TypeBFlatWeld, 16, 700,)
                .is_none()
        );
    }
    let vg =
        crate::vessel_gaskets::find_vessel_gasket(crate::VesselGasketKind::SpiralWound, 700, None);
    assert!(vg.is_some());

    Ok(())
}
