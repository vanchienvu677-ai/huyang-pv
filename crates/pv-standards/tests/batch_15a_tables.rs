use std::collections::HashSet;

use pv_standards::*;

#[test]
fn vessel_flange_tables_have_distinct_keys_and_pdf_sources() -> Result<(), &'static str> {
    let all = StandardsCatalog::list_vessel_flanges();
    let mut keys = HashSet::new();
    for row in all {
        assert!(keys.insert((row.flange_type, row.pn_bar, row.dn_mm)));
        assert!(row.source.contains("表 1") && row.source.contains("表 2"));
        assert!(row.flange_od > row.bolt_circle && row.bolt_circle > row.concave_rim_od_mm);
        assert_eq!(
            StandardsCatalog::find_vessel_flange(row.flange_type, row.pn_bar, row.dn_mm),
            Some(row)
        );
    }
    assert_eq!(all.len(), 224);
    let a = VesselFlangeType::TypeAFlatWeld;
    let wn = VesselFlangeType::LongWeldNeck;
    let row = StandardsCatalog::select_vessel_flange(a, 1.6, 500.0).ok_or("甲型 DN 500")?;
    assert_eq!(
        (
            row.flange_od,
            row.bolt_circle,
            row.bolt_spec_label(),
            row.bolt_count
        ),
        (630.0, 590.0, "M20", 28)
    );
    assert_eq!(row.mass_kg("RF"), Some(36.8));
    assert_eq!(
        StandardsCatalog::select_vessel_flange(a, 0.25, 500.0).map(|r| r.pn_bar),
        Some(10)
    );
    assert!(StandardsCatalog::select_vessel_flange(a, 1.61, 500.0).is_none());
    assert!(StandardsCatalog::find_vessel_flange(wn, 25, 2200).is_none());
    let row = StandardsCatalog::find_vessel_flange(wn, 16, 600).ok_or("长颈 DN 600")?;
    assert_eq!(row.long_weld_neck_height_for_shell(6), Some(105.0));
    assert_eq!(row.long_weld_neck_height_for_shell(5), None);
    Ok(())
}

#[test]
fn gasket_profiles_and_stud_dimensions_follow_table_geometry() -> Result<(), &'static str> {
    let mut keys = HashSet::new();
    for row in VESSEL_GASKET_STANDARDS {
        assert!(keys.insert((row.kind, row.type_a, row.dn_mm, row.pn_bar)));
        assert!(row.inner_dia_mm < row.outer_dia_mm && row.source.contains("PDF"));
    }
    assert_eq!(keys.len(), 442);
    let spiral = VesselGasketKind::SpiralWound;
    let gasket = StandardsCatalog::find_vessel_gasket(spiral, 500, Some(25)).ok_or("缠绕垫片")?;
    assert_eq!(gasket.diameters_for_facing("RF"), Some((505.0, 591.0)));
    assert_eq!(gasket.diameters_for_facing("FM"), Some((505.0, 565.0)));
    assert_eq!(gasket.diameters_for_facing("G"), Some((525.0, 565.0)));
    let spec = find_nbt47027_thread(36).ok_or("M36×3")?;
    assert_eq!(
        (spec.thread, spec.threaded_length_mm, spec.pitch_mm),
        ("M36×3", 90.0, 3.0)
    );
    assert_eq!(spec.max_nut_height_mm(), 36.5);
    assert!(find_nbt47027_thread(33).is_none());
    assert_eq!(
        StandardsCatalog::calc_nbt47027_stud(33.0, 50.0, 4.5, 0.0).bolt_dia_mm,
        33
    );
    Ok(())
}

#[test]
fn handholes_retain_all_fascicles_and_material_variants() -> Result<(), &'static str> {
    let series: HashSet<_> = HANDHOLE_TABLE_ROWS
        .iter()
        .map(|row| row.assembly.series_code)
        .collect();
    assert_eq!(series.len(), 8);
    assert_eq!(HANDHOLE_TABLE_ROWS.len(), 54);
    assert_eq!(
        HANDHOLE_TABLE_ROWS
            .iter()
            .filter(|row| row.h2_is_approximate)
            .count(),
        4
    );
    let row = HANDHOLE_TABLE_ROWS
        .iter()
        .find(|row| {
            row.assembly.series_code == "21535"
                && row.assembly.dn_mm == 250
                && row.assembly.facing == "FS"
        })
        .ok_or("HG/T 21535 DN 250")?;
    assert_eq!(
        (
            row.cover_od_mm,
            row.assembly.flange_od_mm,
            row.printed_page,
            row.pdf_page
        ),
        (396.0, 320.0, 305, 8)
    );
    assert!(StandardsCatalog::find_handhole(200, 0.6, false).is_none());
    Ok(())
}

#[test]
fn floating_head_flange_dimensions_and_masses_join_by_table_dn_and_pn() -> Result<(), &'static str>
{
    for (rows, count) in [
        (GB29465_SHELL_FLANGE_STANDARDS, 103),
        (GB29465_COVER_FLANGE_STANDARDS, 22),
    ] {
        assert_eq!(rows.len(), count);
        let mut keys = HashSet::new();
        for row in rows {
            assert!(keys.insert((row.pn_bar, row.dn_mm)));
            let mass = row.mass().ok_or("缺对应质量")?;
            assert_eq!(
                (mass.table, mass.dn_mm, mass.pn_bar),
                (row.table + 2, row.dn_mm, row.pn_bar)
            );
            assert_eq!(mass.pdf_page, mass.printed_page + 4);
        }
    }
    let row = find_gb29465_shell_flange(6, 1200).ok_or("浮头侧法兰 DN 1200")?;
    assert_eq!(
        (row.flange_od_mm, row.bcd_mm, row.bolt_count, row.bolt_spec),
        (1460.0, 1415.0, 40, "M24")
    );
    assert_eq!(row.mass().map(|r| r.flange_kg[0]), Some(305.0));
    assert!(find_gb29465_cover_flange(6, 1200).is_none());
    Ok(())
}

#[test]
fn attachment_tables_preserve_types_and_off_table_gaps() -> Result<(), &'static str> {
    let zx = find_bellows_wave(BellowsForm::Zx, 1600).ok_or("ZX DN 1600")?;
    assert_eq!(
        (
            zx.wave_height_mm,
            zx.arc_radius_mm,
            zx.straight_end_mm,
            zx.max_plies
        ),
        (60.0, 14.25, Some(30.0), 5)
    );
    assert!(find_bellows_wave(BellowsForm::Zx, 1601).is_none());
    let sg = find_legacy_sight_glass(true, 100, 16).ok_or("带颈 DN 100 Pg 16")?;
    assert_eq!((sg.table, sg.pdf_page, sg.pressure_mpa), (4, 9, 1.57));
    assert_eq!(LEGACY_SIGHT_GLASS_STANDARDS.len(), 20);
    assert!(find_legacy_sight_glass(false, 101, 10).is_none());
    assert_eq!(DEMISTER_ASSEMBLY_ROWS.len(), 122);
    let top = find_demister_assembly(DemisterInstallation::Top, 1600, 150).ok_or("上装 DN 1600")?;
    let bottom =
        find_demister_assembly(DemisterInstallation::Bottom, 1600, 150).ok_or("下装 DN 1600")?;
    assert_eq!(
        (top.assembly_height_h1_mm, top.sp_mesh_mass_kg, top.pdf_page),
        (278, 50.64, 9)
    );
    assert_eq!(
        (
            bottom.assembly_height_h1_mm,
            bottom.support_mass_kg,
            bottom.pdf_page
        ),
        (226, 26.98, 13)
    );
    assert!(find_demister_assembly(DemisterInstallation::Bottom, 4800, 150).is_none());
    assert!(find_demister_assembly(DemisterInstallation::Top, 1600, 120).is_none());
    Ok(())
}

#[test]
fn exchanger_version_and_baffle_shell_notes_are_explicit() {
    assert_eq!(gb151_project_standard(""), GB151_CURRENT_STANDARD);
    assert_eq!(
        gb151_project_standard("GB/T 150 / GB/T 151-2014"),
        GB151_LEGACY_STANDARD
    );
    assert_eq!(
        gb151_baffle_outer_diameter_for_shell(400.0, Some(399.0), None),
        Some((397.0, 0.5))
    );
    assert_eq!(
        gb151_baffle_outer_diameter_for_shell(1200.0, None, Some(1195.0)),
        Some((1197.0, 0.8))
    );
}
