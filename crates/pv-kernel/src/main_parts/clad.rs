//! Metal cladding meshes offset normally from the parsed vessel inner contour.

use crate::mesh_builders::{
    DishedHeadProfileSpec, EllipticalHeadProfileSpec, build_revolved_shell_with_openings,
    collect_head_radial_openings, collect_polar_head_opening_radius, collect_shell_openings,
    dished_head_profiles, elliptical_head_profiles, offset_profile_inward,
};
use pv_geom::CadMesh;
use pv_model::{MainComponent, MainComponentKind, spherical_head_dome_height_mm};

/// Build cladding along the parent component's inner contour in local coordinates.
pub(crate) fn build_clad_inner_mesh(mc: &MainComponent, clad_thk_mm: f64) -> Option<CadMesh> {
    let thickness = (clad_thk_mm as f32).clamp(1.5, 25.0);
    match &mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            length_mm,
            ..
        } => {
            let radius = (*inner_diameter_mm * 0.5) as f32;
            let outer = vec![(radius, 0.0), (radius, *length_mm as f32)];
            let inner = offset_profile_inward(&outer, thickness);
            let openings = collect_shell_openings(mc, radius);
            Some(build_revolved_shell_with_openings(
                &outer,
                &inner,
                *length_mm as f32,
                false,
                48,
                0.0,
                &openings,
            ))
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            length_mm,
            ..
        } => {
            let length = *length_mm as f32;
            let outer = vec![(*d1_mm as f32 * 0.5, 0.0), (*d2_mm as f32 * 0.5, length)];
            let inner = offset_profile_inward(&outer, thickness);
            let radius_ref = 0.5 * (outer[0].0 + outer[1].0);
            let openings = collect_shell_openings(mc, radius_ref);
            Some(build_revolved_shell_with_openings(
                &outer, &inner, length, false, 48, 0.0, &openings,
            ))
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let radius = (*inner_diameter_mm as f32 * 0.5).max(10.0);
            let polar_hole = collect_polar_head_opening_radius(mc);
            let profiles = elliptical_head_profiles(EllipticalHeadProfileSpec {
                inner_radius: radius,
                thickness: 0.0,
                straight_height: *straight_flange_mm as f32,
                meridional_segments: 16,
                polar_hole_radius: polar_hole,
            });
            let inner = offset_profile_inward(&profiles.outer, thickness);
            let openings = collect_head_radial_openings(mc, radius);
            Some(build_revolved_shell_with_openings(
                &profiles.outer,
                &inner,
                profiles.total_height,
                *flipped,
                48,
                profiles.polar_hole_radius,
                &openings,
            ))
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let radius = (*inner_diameter_mm as f32 * 0.5).max(10.0);
            let dome_height = spherical_head_dome_height_mm(
                *head_kind,
                *inner_diameter_mm,
                *crown_radius_mm,
                *knuckle_radius_mm,
            ) as f32;
            let polar_hole = collect_polar_head_opening_radius(mc);
            let profiles = dished_head_profiles(DishedHeadProfileSpec {
                head_kind: *head_kind,
                inner_radius: radius,
                thickness: 0.0,
                dome_height,
                crown_radius: *crown_radius_mm as f32,
                knuckle_radius: *knuckle_radius_mm as f32,
                straight_height: *straight_flange_mm as f32,
                meridional_segments: 16,
                polar_hole_radius: polar_hole,
            });
            let inner = offset_profile_inward(&profiles.outer, thickness);
            let openings = collect_head_radial_openings(mc, radius);
            Some(build_revolved_shell_with_openings(
                &profiles.outer,
                &inner,
                profiles.total_height,
                *flipped,
                48,
                profiles.polar_hole_radius,
                &openings,
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::mesh_builders::offset_profile_inward;

    #[test]
    fn conical_cladding_contour_is_offset_by_normal_distance() {
        let outer = [(500.0, 0.0), (1000.0, 1000.0)];
        let inner = offset_profile_inward(&outer, 10.0);
        for index in 0..outer.len() {
            let radial_delta = inner[index].0 - outer[index].0;
            let axial_delta = inner[index].1 - outer[index].1;
            assert!((radial_delta.hypot(axial_delta) - 10.0).abs() < 1.0e-4);
        }
        assert!(inner[0].0 > outer[0].0 - 10.0);
        assert!(inner[0].1 > outer[0].1);
    }
}
