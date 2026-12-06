use super::*;

#[test]
fn test_pipe_flange_exact_and_modified_formats() -> Result<(), String> {
    let rec = crate::StandardsCatalog::find_flange_20592_wn(16.0, 100.0)
        .ok_or_else(|| "缺少 DN100 PN16 WN 标准记录".to_string())?;
    let exact =
        check_pipe_flange_conformance(Some(rec), "HG/T 20592-2009 WN PN16 DN100", None, false);
    assert!(exact.is_exact());
    assert_eq!(
        exact.format_standard_column(),
        "HG/T 20592-2009 WN PN16 DN100"
    );
    assert!(exact.format_deviation_summary().is_none());

    let ov = StandardDimOverride {
        outer_diameter_mm: Some(rec.flange_od + 10.0),
        height_mm: rec.total_height.map(|height| height + 23.0),
        ..Default::default()
    };
    let modified = check_pipe_flange_conformance(Some(rec), "HG/T 20592-2009", Some(&ov), false);
    assert!(modified.is_modified());
    assert_eq!(
        modified.format_standard_column(),
        "非标(改自 HG/T 20592-2009)"
    );
    let summary = modified
        .format_deviation_summary()
        .ok_or_else(|| "应输出偏差详情".to_string())?;
    assert!(summary.contains("与标准不一致:"));
    assert!(summary.contains("外径D="));
    assert!(summary.contains("高度H="));
    Ok(())
}

#[test]
fn test_tolerance_boundary_within_0_1mm_is_exact() -> Result<(), String> {
    let rec = crate::StandardsCatalog::find_head_eha(1200)
        .ok_or_else(|| "缺少 EHA1200 封头记录".to_string())?;
    let exact = check_head_conformance(
        Some(rec),
        HeadActual {
            inner_diameter_mm: Some(1200.05),
            straight_flange_mm: Some(25.08),
            ..Default::default()
        },
        None,
    );
    assert!(exact.is_exact(), "0.1mm 容差内应判为标准一致");

    let modified = check_head_conformance(
        Some(rec),
        HeadActual {
            inner_diameter_mm: Some(1200.0),
            straight_flange_mm: Some(40.0),
            ..Default::default()
        },
        None,
    );
    assert!(modified.is_modified());
    assert_eq!(
        modified.format_standard_column(),
        "非标(改自 GB/T 25198-2023 EHA1200)"
    );
    let wrong_type = check_head_conformance_for_type(
        HeadStandardType::EHB,
        Some(rec),
        HeadActual {
            inner_diameter_mm: Some(1200.0),
            straight_flange_mm: Some(25.0),
            ..Default::default()
        },
        None,
    );
    assert!(!wrong_type.is_exact());
    assert!(wrong_type.format_deviation_summary().is_some());
    Ok(())
}

#[test]
fn test_all_13_standard_part_checkers_cover_exact_and_nonstandard() -> Result<(), String> {
    let cat_head =
        crate::StandardsCatalog::find_head_tha(1000).ok_or_else(|| "缺少 THA1000".to_string())?;
    assert!(
        check_head_conformance(
            Some(cat_head),
            HeadActual {
                inner_diameter_mm: Some(1000.0),
                crown_radius_mm: Some(900.0),
                ..Default::default()
            },
            None
        )
        .is_modified()
    );

    let vf = crate::StandardsCatalog::find_vessel_flange(
        crate::VesselFlangeType::TypeAFlatWeld,
        10,
        1000,
    );
    if let Some(rec) = vf {
        let status = check_vessel_flange_conformance(
            Some(rec),
            VesselFlangeActual {
                outer_diameter_mm: Some(rec.flange_od + 20.0),
                ..Default::default()
            },
            None,
        );
        assert!(status.is_modified());
    }

    let custom = check_pipe_gasket_conformance(None, "", None);
    assert_eq!(custom.format_standard_column(), "非标(按图)");

    let saddle = crate::StandardsCatalog::find_saddle("BI", 120, 1200);
    if let Some(s) = saddle {
        let st = check_saddle_conformance(
            Some(s),
            SaddleActual {
                wrap_angle_deg: Some(150.0),
                ..Default::default()
            },
            None,
        );
        assert!(st.is_modified());
    }

    let leg = crate::StandardsCatalog::find_leg_support("B", 114.0);
    if let Some(l) = leg {
        assert!(
            check_leg_support_conformance(
                Some(l),
                None,
                LegSupportActual {
                    section_size_mm: Some(l.section_size_mm),
                    height_mm: Some(l.default_height_mm),
                    ..Default::default()
                },
                None
            )
            .is_exact()
        );
    }

    let ear = crate::EAR_LUG_SUPPORT_STANDARDS.first();
    if let Some(e) = ear {
        assert!(
            check_ear_lug_conformance(
                Some(e),
                None,
                EarLugActual {
                    base_width_mm: Some(e.base_width_mm + 15.0),
                    ..Default::default()
                },
                None
            )
            .is_modified()
        );
    }

    let rr = crate::RIGID_RING_SUPPORTS_NB47065_5.first();
    if let Some(r) = rr {
        assert!(
            check_rigid_ring_conformance(
                Some(r),
                RigidRingActual {
                    height_h_mm: Some(r.height_h_mm + 12.0),
                    ..Default::default()
                },
                None
            )
            .is_modified()
        );
    }

    let lug = crate::StandardsCatalog::find_lifting_lug("SP", 5.0);
    if let Some(lu) = lug {
        assert!(
            check_lifting_lug_conformance(
                Some(lu),
                LiftingLugActual {
                    projection_mm: Some(lu.projection_mm + 20.0),
                    ..Default::default()
                },
                None
            )
            .is_modified()
        );
    }

    let mh = crate::StandardsCatalog::find_manhole_handhole(false, 450, 1.0);
    if let Some(m) = mh {
        assert!(
            check_manhole_handhole_conformance(
                Some(m),
                ManholeHandholeActual {
                    total_height_mm: Some(m.total_height_mm + 50.0),
                    ..Default::default()
                },
                None
            )
            .is_modified()
        );
    }

    let sg = crate::StandardsCatalog::find_sight_glass(false, 100, 6);
    if let Some(s) = sg {
        assert!(
            check_sight_glass_conformance(
                Some(s),
                SightGlassActual {
                    outer_dia_or_width_mm: Some(s.outer_dia_or_width_mm),
                    bolt_count: Some(s.bolt_count),
                    ..Default::default()
                },
                None
            )
            .is_exact()
        );
    }

    let ej = crate::StandardsCatalog::find_expansion_joint(400);
    if let Some(e) = ej {
        assert!(
            check_expansion_joint_conformance(
                Some(e),
                ExpansionJointActual {
                    wave_height_mm: Some(e.wave_height_mm + 6.0),
                    ..Default::default()
                },
                None
            )
            .is_modified()
        );
    }

    let el = crate::find_elbow(100);
    assert!(
        check_elbow_conformance(
            el,
            "GB/T 12459-2017 DN100",
            false,
            false,
            Some(114.3),
            Some(180.0),
            None
        )
        .is_modified()
    );
    Ok(())
}
