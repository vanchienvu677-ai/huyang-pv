//! Metal cladding meshes offset normally from the parsed vessel inner contour.

use crate::mesh_builders::{
    DishedHeadProfileSpec, EllipticalHeadProfileSpec, build_revolved_shell_with_openings,
    collect_head_radial_openings, collect_polar_head_opening_radius, collect_shell_openings,
    dished_head_profiles, elliptical_head_profiles, make_hollow_frustum_with_openings,
    offset_profile_inward, push_quad,
};
use glam::Vec3;
use pv_geom::{CadMesh, smooth_normals::smooth_normals};
use pv_model::{MainComponent, MainComponentKind, spherical_head_dome_height_mm};
use std::f32::consts::TAU;

fn build_closed_revolved_cladding(
    outer_profile: &[(f32, f32)],
    inner_profile: &[(f32, f32)],
    total_height: f32,
    flipped: bool,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let segments = 48;
    let map_z = |z: f32| if flipped { total_height - z } else { z };

    for (profile, inward) in [(outer_profile, false), (inner_profile, true)] {
        let flip_winding = flipped ^ inward;
        for profile_index in 0..profile.len().saturating_sub(1) {
            let (r0, z0) = profile[profile_index];
            let (r1, z1) = profile[profile_index + 1];
            let tangent = Vec3::new(r1 - r0, 0.0, z1 - z0).normalize_or_zero();
            let mut normal = Vec3::new(tangent.z, 0.0, -tangent.x);
            if flipped {
                normal.z = -normal.z;
            }
            if inward {
                normal = -normal;
            }
            for segment in 0..segments {
                let angle0 = segment as f32 / segments as f32 * TAU;
                let angle1 = (segment + 1) as f32 / segments as f32 * TAU;
                let (sin0, cos0) = angle0.sin_cos();
                let (sin1, cos1) = angle1.sin_cos();
                let p00 = Vec3::new(r0 * cos0, r0 * sin0, map_z(z0));
                let p01 = Vec3::new(r0 * cos1, r0 * sin1, map_z(z0));
                let p11 = Vec3::new(r1 * cos1, r1 * sin1, map_z(z1));
                let p10 = Vec3::new(r1 * cos0, r1 * sin0, map_z(z1));
                let n00 = Vec3::new(normal.x * cos0, normal.x * sin0, normal.z);
                let n01 = Vec3::new(normal.x * cos1, normal.x * sin1, normal.z);
                if flip_winding {
                    push_quad(&mut mesh, p00, p10, p11, p01, n00, n00, n01, n01);
                } else {
                    push_quad(&mut mesh, p00, p01, p11, p10, n00, n01, n01, n00);
                }
            }
        }
    }

    let (outer_radius, outer_z) = outer_profile[0];
    let (inner_radius, inner_z) = inner_profile[0];
    let end_normal = if flipped { Vec3::Z } else { -Vec3::Z };
    for segment in 0..segments {
        let angle0 = segment as f32 / segments as f32 * TAU;
        let angle1 = (segment + 1) as f32 / segments as f32 * TAU;
        let (sin0, cos0) = angle0.sin_cos();
        let (sin1, cos1) = angle1.sin_cos();
        let p00 = Vec3::new(inner_radius * cos0, inner_radius * sin0, map_z(inner_z));
        let p01 = Vec3::new(inner_radius * cos1, inner_radius * sin1, map_z(inner_z));
        let p11 = Vec3::new(outer_radius * cos1, outer_radius * sin1, map_z(outer_z));
        let p10 = Vec3::new(outer_radius * cos0, outer_radius * sin0, map_z(outer_z));
        if flipped {
            push_quad(
                &mut mesh, p00, p10, p11, p01, end_normal, end_normal, end_normal, end_normal,
            );
        } else {
            push_quad(
                &mut mesh, p00, p01, p11, p10, end_normal, end_normal, end_normal, end_normal,
            );
        }
    }
    smooth_normals(&mut mesh, pv_geom::smooth_normals::CREASE_COS_35_DEG);
    mesh
}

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
            let inner_radius = (radius - thickness).max(1.0);
            let openings = collect_shell_openings(mc, radius);
            Some(make_hollow_frustum_with_openings(
                inner_radius,
                radius,
                inner_radius,
                radius,
                0.0,
                *length_mm as f32,
                48,
                true,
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
            let outer_start = *d1_mm as f32 * 0.5;
            let outer_end = *d2_mm as f32 * 0.5;
            let slope = ((outer_end - outer_start) / length.max(1e-3)).atan();
            let radial_offset = thickness / slope.cos().max(1e-3);
            let inner_start = (outer_start - radial_offset).max(1.0);
            let inner_end = (outer_end - radial_offset).max(1.0);
            let radius_ref = 0.5 * (outer_start + outer_end);
            let openings = collect_shell_openings(mc, radius_ref);
            Some(make_hollow_frustum_with_openings(
                inner_start,
                outer_start,
                inner_end,
                outer_end,
                0.0,
                length,
                48,
                true,
                &openings,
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
            if profiles.polar_hole_radius <= 2.0 && openings.is_empty() {
                Some(build_closed_revolved_cladding(
                    &profiles.outer,
                    &inner,
                    profiles.total_height,
                    *flipped,
                ))
            } else {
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
            if profiles.polar_hole_radius <= 2.0 && openings.is_empty() {
                Some(build_closed_revolved_cladding(
                    &profiles.outer,
                    &inner,
                    profiles.total_height,
                    *flipped,
                ))
            } else {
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
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_builders::{DishedHeadProfileSpec, EllipticalHeadProfileSpec};
    use pv_model::{Attachment, AttachmentKind, PartVisual, SphericalHeadKind};

    fn component(kind: MainComponentKind, attachments: Vec<Attachment>) -> MainComponent {
        MainComponent {
            id: 1,
            name: "试件".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind,
            visual: PartVisual::default(),
            mfg: Default::default(),
            attachments,
        }
    }

    fn radial_nozzle() -> Attachment {
        Attachment {
            id: 2,
            name: "N1".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 80.0,
                projection_mm: 100.0,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 180.0,
                angle_deg: 90.0,
                has_repad: false,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: Default::default(),
            },
            visual: PartVisual::default(),
            mfg: Default::default(),
        }
    }

    fn assert_z_range(mesh: &CadMesh, lower: f32, upper: f32) {
        for vertex in &mesh.vertices {
            assert!(vertex.position[2] >= lower - 0.01);
            assert!(vertex.position[2] <= upper + 0.01);
        }
    }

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

    #[test]
    fn cylindrical_conical_and_closed_head_cladding_are_watertight() {
        let cylinder = component(
            MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: 12.0,
                length_mm: 600.0,
            },
            Vec::new(),
        );
        let cylinder_mesh = build_clad_inner_mesh(&cylinder, 10.0).unwrap_or_default();
        assert!(cylinder_mesh.is_watertight_closed());
        assert_z_range(&cylinder_mesh, 0.0, 600.0);

        let cone = component(
            MainComponentKind::Cone {
                d1_mm: 1000.0,
                d2_mm: 700.0,
                thickness_mm: 12.0,
                length_mm: 500.0,
            },
            Vec::new(),
        );
        let cone_mesh = build_clad_inner_mesh(&cone, 10.0).unwrap_or_default();
        assert!(cone_mesh.is_watertight_closed());
        assert_z_range(&cone_mesh, 0.0, 500.0);
        let alpha = ((350.0 - 500.0) / 500.0_f32).atan();
        let expected_radial_offset = 10.0 / alpha.cos();
        for z in [0.0_f32, 500.0] {
            let radii = cone_mesh
                .vertices
                .iter()
                .filter(|vertex| (vertex.position[2] - z).abs() < 0.01)
                .map(|vertex| vertex.position[0].hypot(vertex.position[1]))
                .fold((f32::INFINITY, 0.0_f32), |(min, max), radius| {
                    (min.min(radius), max.max(radius))
                });
            assert!((radii.1 - radii.0 - expected_radial_offset).abs() < 0.02);
        }

        for kind in [
            MainComponentKind::EllipticalHead {
                inner_diameter_mm: 1200.0,
                thickness_mm: 14.0,
                blank_thickness_mm: 16.0,
                min_formed_thickness_mm: 12.0,
                straight_flange_mm: 40.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            },
            MainComponentKind::SphericalDishedHead {
                head_kind: SphericalHeadKind::Torispherical,
                inner_diameter_mm: 1200.0,
                thickness_mm: 14.0,
                crown_radius_mm: 1080.0,
                knuckle_radius_mm: 120.0,
                straight_flange_mm: 40.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            },
        ] {
            let head = component(kind, Vec::new());
            let mesh = build_clad_inner_mesh(&head, 10.0).unwrap_or_default();
            assert!(mesh.is_watertight_closed());
            assert!(
                mesh.vertices
                    .iter()
                    .all(|vertex| vertex.position[2].is_finite() && vertex.position[2] >= -0.01)
            );
        }
    }

    #[test]
    fn head_cladding_offset_stops_at_the_axis_with_and_without_radial_openings() {
        let profiles = elliptical_head_profiles(EllipticalHeadProfileSpec {
            inner_radius: 600.0,
            thickness: 0.0,
            straight_height: 40.0,
            meridional_segments: 16,
            polar_hole_radius: 0.0,
        });
        let offset = offset_profile_inward(&profiles.outer, 25.0);
        assert!(offset.iter().all(|point| point.0 >= 0.0));
        assert_eq!(offset.last().map(|point| point.0), Some(0.0));

        let dished = dished_head_profiles(DishedHeadProfileSpec {
            head_kind: SphericalHeadKind::Torispherical,
            inner_radius: 600.0,
            thickness: 0.0,
            dome_height: 400.0,
            crown_radius: 1080.0,
            knuckle_radius: 120.0,
            straight_height: 40.0,
            meridional_segments: 16,
            polar_hole_radius: 0.0,
        });
        let dished_offset = offset_profile_inward(&dished.outer, 25.0);
        assert!(dished_offset.iter().all(|point| point.0 >= 0.0));
        assert_eq!(dished_offset.last().map(|point| point.0), Some(0.0));

        let head = component(
            MainComponentKind::EllipticalHead {
                inner_diameter_mm: 1200.0,
                thickness_mm: 14.0,
                blank_thickness_mm: 16.0,
                min_formed_thickness_mm: 12.0,
                straight_flange_mm: 40.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            },
            vec![radial_nozzle()],
        );
        let mesh = build_clad_inner_mesh(&head, 25.0).unwrap_or_default();
        assert!(!mesh.vertices.is_empty());
        assert!(mesh.vertices.iter().all(|vertex| {
            vertex
                .position
                .iter()
                .all(|coordinate| coordinate.is_finite())
                && vertex
                    .normal
                    .iter()
                    .all(|coordinate| coordinate.is_finite())
        }));
        assert!(
            mesh.vertices
                .iter()
                .all(|vertex| { vertex.position[0].hypot(vertex.position[1]) <= 600.01 })
        );
    }
}
