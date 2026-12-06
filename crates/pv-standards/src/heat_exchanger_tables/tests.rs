use super::*;

#[test]
fn steel_tube_pitch_and_baffles_follow_gb151_2026() -> Result<(), &'static str> {
    let pitch = find_gb151_tube_pitch(25.0).ok_or("25 mm pitch")?;
    assert_eq!(pitch.standard, GB151_CURRENT_STANDARD);
    assert_eq!(
        (pitch.min_pitch_mm, pitch.u_bend_min_radius_mm),
        (32.0, 50.0)
    );
    assert!(find_gb151_tube_pitch(25.4).is_none());
    assert_eq!(gb151_baffle_outer_diameter(500.0), Some((495.5, 0.8)));
    assert_eq!(gb151_baffle_outer_diameter(4000.0), Some((3982.0, 2.0)));
    assert_eq!(gb151_baffle_outer_diameter(6001.0), None);
    assert_eq!(gb151_baffle_min_thickness_mm(2200.0, 1800.0), Some(24.0));
    assert_eq!(gb151_baffle_min_thickness_mm(1600.0, 300.0), None);
    assert_eq!(gb151_baffle_min_thickness_mm(1600.0, 300.1), Some(10.0));
    assert_eq!(
        gb151_baffle_hole(19.0, 900.0, TubeBundleGrade::GradeII),
        Some((19.70, 0.40))
    );
    assert_eq!(
        gb151_baffle_hole(19.0, 900.1, TubeBundleGrade::GradeII),
        Some((19.50, 0.40))
    );
    Ok(())
}

#[test]
fn steel_tubesheet_grades_and_ligaments_follow_gb151_2026() -> Result<(), &'static str> {
    for (grade, diameter) in [
        (TubeBundleGrade::GradeTI, 19.2),
        (TubeBundleGrade::GradeI, 19.25),
        (TubeBundleGrade::GradeII, 19.3),
    ] {
        let hole = find_gb151_tubesheet_hole_tolerance(19.0, grade).ok_or("19 mm hole")?;
        assert_eq!(hole.tubesheet_hole_dia_mm, diameter);
        assert_eq!(hole.tubesheet_hole_upper_tol_mm, 0.1);
        assert_eq!(hole.tubesheet_hole_lower_tol_mm, -0.1);
    }
    let hole =
        find_gb151_tubesheet_hole_tolerance(19.0, TubeBundleGrade::GradeII).ok_or("19 mm II")?;
    let (width, minimum) = gb151_ligament_widths(hole, 25.0, 80.0).ok_or("table 9-3")?;
    assert!((width - 4.59).abs() < 0.005 && (minimum - 3.42).abs() < 1e-6);
    assert_eq!(
        gb151_ligament_widths(hole, 25.0, 160.0),
        gb151_ligament_widths(hole, 25.0, 200.0)
    );
    assert!(find_gb151_tubesheet_hole_tolerance(22.0, TubeBundleGrade::GradeII).is_none());
    assert!(gb151_ligament_widths(hole, 25.0, 0.0).is_none());
    Ok(())
}

#[test]
fn tie_rod_lookup_preserves_nominal_boundaries() -> Result<(), &'static str> {
    let rod = find_gb151_tie_rod(25.0, 1500.0).ok_or("25 mm DN1500")?;
    assert_eq!((rod.tie_rod_dia_mm, rod.min_count), (16.0, 10));
    assert_eq!(
        find_gb151_tie_rod(14.0, 4000.0).map(|r| r.min_count),
        Some(136)
    );
    assert_eq!(
        find_gb151_tie_rod(14.0, 5000.0).map(|r| r.min_count),
        Some(178)
    );
    assert_eq!(
        find_gb151_tie_rod(14.0, 6000.0).map(|r| r.min_count),
        Some(178)
    );
    assert!(find_gb151_tie_rod(14.0, 6001.0).is_none());
    Ok(())
}

#[test]
fn tema_tubesheet_hole_tolerance_lookup_matches_rcb_741() -> Result<(), &'static str> {
    let r19 = find_tema_tubesheet_hole_tolerance(19.05).ok_or("3/4 inch tube exists")?;
    assert_eq!(r19.standard_fit_hole_mm, 19.30);
    assert_eq!(r19.close_fit_hole_mm, 19.25);
    assert_eq!(r19.upper_tol_mm, 0.10);
    assert_eq!(r19.over_tol_4pct_mm, 0.25);

    let r25 = find_tema_tubesheet_hole_tolerance(25.4).ok_or("1 inch tube exists")?;
    assert_eq!(r25.standard_fit_hole_mm, 25.70);
    assert_eq!(r25.close_fit_hole_mm, 25.65);

    assert!(find_tema_tubesheet_hole_tolerance(76.0).is_none());
    assert!(find_tema_tubesheet_hole_tolerance(0.0).is_none());
    Ok(())
}
