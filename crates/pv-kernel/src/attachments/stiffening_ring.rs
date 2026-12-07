//! Closed revolved sections for internal and external stiffening rings.

use crate::mesh_builders::push_quad;
use glam::Vec3;
use pv_geom::CadMesh;
use pv_geom::smooth_normals::{CREASE_COS_35_DEG, smooth_normals};
use pv_model::StiffeningRingSection;
use std::f32::consts::TAU;

pub(crate) fn stiffening_ring_profile(
    height_mm: f32,
    thickness_mm: f32,
    section: &StiffeningRingSection,
) -> Vec<(f32, f32)> {
    let height = height_mm.max(4.0);
    let thickness = thickness_mm.max(4.0);
    let flange_width = (section.flange_width_mm as f32).max(height * 0.72);
    let flange_thickness = (section.flange_thickness_mm as f32)
        .max(thickness)
        .min(height * 0.45);
    let half_thickness = thickness * 0.5;
    let half_flange = flange_width.max(thickness) * 0.5;
    let kind = section.profile_kind.to_ascii_uppercase();

    let mut profile = if kind.contains('T') || kind.contains("T型") {
        let web_end = height - flange_thickness;
        vec![
            (0.0, -half_thickness),
            (web_end, -half_thickness),
            (web_end, -half_flange),
            (height, -half_flange),
            (height, half_flange),
            (web_end, half_flange),
            (web_end, half_thickness),
            (0.0, half_thickness),
        ]
    } else if kind.contains('I') || kind.contains("工") {
        let web_start = flange_thickness;
        let web_end = height - flange_thickness;
        vec![
            (0.0, -half_flange),
            (web_start, -half_flange),
            (web_start, -half_thickness),
            (web_end, -half_thickness),
            (web_end, -half_flange),
            (height, -half_flange),
            (height, half_flange),
            (web_end, half_flange),
            (web_end, half_thickness),
            (web_start, half_thickness),
            (web_start, half_flange),
            (0.0, half_flange),
        ]
    } else if kind.contains('U') || kind.contains("槽") {
        let web_start = flange_thickness;
        let web_end = height - flange_thickness;
        let flange_end = -half_thickness + flange_width.max(thickness);
        vec![
            (0.0, -half_thickness),
            (height, -half_thickness),
            (height, flange_end),
            (web_end, flange_end),
            (web_end, half_thickness),
            (web_start, half_thickness),
            (web_start, flange_end),
            (0.0, flange_end),
        ]
    } else if kind.contains('L') || kind.contains("角") {
        let flange_end = -half_thickness + flange_width.max(thickness);
        vec![
            (0.0, -half_thickness),
            (height, -half_thickness),
            (height, flange_end),
            (height - flange_thickness, flange_end),
            (height - flange_thickness, half_thickness),
            (0.0, half_thickness),
        ]
    } else {
        vec![
            (0.0, -half_thickness),
            (height, -half_thickness),
            (height, half_thickness),
            (0.0, half_thickness),
        ]
    };

    if section.on_inside {
        profile.reverse();
    }
    profile
}

/// Build one closed revolved polygon section and return its nominal radial bounds.
#[must_use]
pub(crate) fn build_stiffening_ring_mesh(
    shell_ri: f32,
    shell_thk: f32,
    axial_offset_mm: f64,
    height_mm: f64,
    thickness_mm: f64,
    section: &StiffeningRingSection,
    shell_radial_slope: f32,
) -> (CadMesh, f32, f32) {
    let height = (height_mm as f32).max(4.0);
    let thickness = (thickness_mm as f32).max(4.0);
    let z_center = axial_offset_mm as f32;
    let direction = if section.on_inside { -1.0 } else { 1.0 };
    let shell_radius = if section.on_inside {
        shell_ri
    } else {
        shell_ri + shell_thk
    };
    let inner_radius = if section.on_inside {
        (shell_ri - height).max(20.0)
    } else {
        shell_radius
    };
    let outer_radius = if section.on_inside {
        shell_radius
    } else {
        shell_radius + height
    };
    let profile = stiffening_ring_profile(height, thickness, section);
    let segments = crate::scale_radial_segs(56);
    let mut mesh = CadMesh::default();
    for segment in 0..segments {
        let angle0 = segment as f32 / segments as f32 * TAU;
        let angle1 = if segment + 1 == segments {
            0.0
        } else {
            (segment + 1) as f32 / segments as f32 * TAU
        };
        let (cos0, sin0) = angle0.sin_cos();
        let (cos1, sin1) = angle1.sin_cos();
        for edge in 0..profile.len() {
            let (u0, z0) = profile[edge];
            let (u1, z1) = profile[(edge + 1) % profile.len()];
            let r0 = shell_radius + shell_radial_slope * z0 + direction * u0;
            let r1 = shell_radius + shell_radial_slope * z1 + direction * u1;
            let axial0 = z_center + z0;
            let axial1 = z_center + z1;
            let p00 = Vec3::new(r0 * cos0, r0 * sin0, axial0);
            let p01 = Vec3::new(r0 * cos1, r0 * sin1, axial0);
            let p11 = Vec3::new(r1 * cos1, r1 * sin1, axial1);
            let p10 = Vec3::new(r1 * cos0, r1 * sin0, axial1);
            let dr = r1 - r0;
            let dz = axial1 - axial0;
            let normal0 = Vec3::new(dz * cos0, dz * sin0, -dr).normalize_or_zero();
            let normal1 = Vec3::new(dz * cos1, dz * sin1, -dr).normalize_or_zero();
            push_quad(
                &mut mesh, p00, p01, p11, p10, normal0, normal1, normal1, normal0,
            );
            mesh.edge_positions
                .extend_from_slice(&[p00.to_array(), p01.to_array()]);
        }
    }
    smooth_normals(&mut mesh, CREASE_COS_35_DEG);
    (mesh, inner_radius, outer_radius)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(profile_kind: &str, on_inside: bool) -> StiffeningRingSection {
        StiffeningRingSection {
            profile_kind: profile_kind.to_string(),
            flange_width_mm: 80.0,
            flange_thickness_mm: 10.0,
            on_inside,
            ..Default::default()
        }
    }

    #[test]
    fn t_section_is_one_closed_revolved_solid() {
        let (mesh, inner, outer) = build_stiffening_ring_mesh(
            1000.0,
            12.0,
            2200.0,
            80.0,
            10.0,
            &section("T型钢", false),
            0.0,
        );
        assert!(mesh.is_watertight_closed());
        assert!(outer > inner);
        assert!((mesh.compute_aabb().max[2] - mesh.compute_aabb().min[2] - 80.0).abs() < 0.01);
    }

    #[test]
    fn inside_ring_root_tracks_conical_wall_slope() {
        let (mesh, _, _) = build_stiffening_ring_mesh(
            1000.0,
            12.0,
            1000.0,
            80.0,
            10.0,
            &section("槽钢", true),
            0.2,
        );
        assert!(mesh.is_watertight_closed());
        let root_radius_at = |z: f32| {
            mesh.vertices
                .iter()
                .filter(|vertex| (vertex.position[2] - z).abs() < 0.01)
                .map(|vertex| vertex.position[0].hypot(vertex.position[1]))
                .max_by(f32::total_cmp)
                .unwrap_or(0.0)
        };
        assert!(root_radius_at(1075.0) > root_radius_at(995.0) + 10.0);
    }
}
