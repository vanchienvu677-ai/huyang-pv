//! Continuous curved surface members for platforms and spiral ladders.

use crate::mesh_builders::make_box;
use glam::{Mat4, Vec3};
use pv_geom::CadMesh;
use pv_geom::conformal_surface::{AnnularSector, annular_sector_mesh};
use pv_geom::smooth_normals::{CREASE_COS_35_DEG, smooth_normals};

pub(super) struct PlatformSweepSpec {
    pub start_angle: f32,
    pub sweep_angle: f32,
    pub segments: usize,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub elevation: f32,
    pub rail_height: f32,
    pub has_inner_rail: bool,
}

pub(super) struct SpiralLadderSpec {
    pub start_z: f32,
    pub height: f32,
    pub width: f32,
    pub inner_radius: f32,
    pub shell_radius: f32,
    pub start_angle: f32,
    pub sweep_angle: f32,
    pub direction: f32,
    pub steps: usize,
}

fn arc_steps(radius: f32, angle: f32, chord_error_mm: f32) -> usize {
    let radius = radius.max(1.0);
    let max_angle = 2.0 * (1.0 - (chord_error_mm / radius).clamp(0.0, 1.0)).acos();
    if max_angle.is_finite() && max_angle > 1.0e-4 {
        (angle.abs() / max_angle).ceil().clamp(1.0, 512.0) as usize
    } else {
        512
    }
}

fn sector_mesh(
    inner_radius: f32,
    outer_radius: f32,
    z_start: f32,
    z_end: f32,
    angle_start: f32,
    angle_end: f32,
) -> CadMesh {
    let angular_steps = arc_steps(outer_radius, angle_end - angle_start, 0.5);
    let mut mesh = annular_sector_mesh(AnnularSector {
        inner_radius_start: inner_radius,
        outer_radius_start: outer_radius,
        inner_radius_end: inner_radius,
        outer_radius_end: outer_radius,
        z_start,
        z_end,
        angle_start,
        angle_end,
        angular_steps,
    });
    smooth_normals(&mut mesh, CREASE_COS_35_DEG);
    mesh
}

pub(super) fn build_platform_surface(spec: &PlatformSweepSpec) -> CadMesh {
    let mut mesh = CadMesh::default();
    let segment_count = spec.segments.max(1);
    let angle_step = spec.sweep_angle / segment_count as f32;
    for index in 0..segment_count {
        let start = spec.start_angle + angle_step * index as f32;
        let end = start + angle_step;
        let deck = sector_mesh(
            spec.inner_radius,
            spec.outer_radius,
            spec.elevation - 22.5,
            spec.elevation + 22.5,
            start.min(end),
            start.max(end),
        );
        mesh.append_transformed(&deck, Mat4::IDENTITY);

        let post_rotation = Mat4::from_rotation_z(start);
        let outer_post = make_box(42.0, 42.0, spec.rail_height);
        mesh.append_transformed(
            &outer_post,
            Mat4::from_translation(Vec3::new(0.0, 0.0, spec.elevation + spec.rail_height * 0.5))
                * post_rotation
                * Mat4::from_translation(Vec3::new(spec.outer_radius - 25.0, 0.0, 0.0)),
        );
        if spec.has_inner_rail {
            let inner_post = make_box(36.0, 36.0, spec.rail_height);
            mesh.append_transformed(
                &inner_post,
                Mat4::from_translation(Vec3::new(
                    0.0,
                    0.0,
                    spec.elevation + spec.rail_height * 0.5,
                )) * post_rotation
                    * Mat4::from_translation(Vec3::new(spec.inner_radius + 25.0, 0.0, 0.0)),
            );
        }
    }

    let start = spec.start_angle;
    let end = spec.start_angle + spec.sweep_angle;
    let (angle_start, angle_end) = (start.min(end), start.max(end));
    let outer_center = spec.outer_radius - 25.0;
    for (radial_width, vertical_width, center_z) in [
        (38.0, 38.0, spec.elevation + spec.rail_height),
        (30.0, 30.0, spec.elevation + spec.rail_height * 0.52),
        (8.0, 100.0, spec.elevation + 50.0),
    ] {
        let rail = sector_mesh(
            outer_center - radial_width * 0.5,
            outer_center + radial_width * 0.5,
            center_z - vertical_width * 0.5,
            center_z + vertical_width * 0.5,
            angle_start,
            angle_end,
        );
        mesh.append_transformed(&rail, Mat4::IDENTITY);
    }
    if spec.has_inner_rail {
        let inner_center = spec.inner_radius + 25.0;
        let rail = sector_mesh(
            inner_center - 17.0,
            inner_center + 17.0,
            spec.elevation + spec.rail_height - 17.0,
            spec.elevation + spec.rail_height + 17.0,
            angle_start,
            angle_end,
        );
        mesh.append_transformed(&rail, Mat4::IDENTITY);
    }
    smooth_normals(&mut mesh, CREASE_COS_35_DEG);
    mesh
}

fn helix_path(
    start_z: f32,
    height: f32,
    radius: f32,
    start_angle: f32,
    sweep_angle: f32,
    count: usize,
) -> Vec<Vec3> {
    (0..=count)
        .map(|index| {
            let fraction = index as f32 / count.max(1) as f32;
            let angle = start_angle + sweep_angle * fraction;
            let z = start_z + height * fraction;
            Vec3::new(radius * angle.cos(), radius * angle.sin(), z)
        })
        .collect()
}

pub(super) fn build_spiral_ladder(spec: &SpiralLadderSpec) -> CadMesh {
    let mut mesh = CadMesh::default();
    let steps = spec.steps.max(1);
    let angle_step = spec.direction * spec.sweep_angle / steps as f32;
    let outer_radius = spec.inner_radius + spec.width;

    for index in 0..steps {
        let fraction = index as f32 / steps as f32;
        let z = spec.start_z + spec.height * fraction;
        let first_angle = spec.start_angle + spec.direction * spec.sweep_angle * fraction;
        let second_angle = first_angle + angle_step;
        let tread = sector_mesh(
            spec.inner_radius,
            outer_radius,
            z - 17.5,
            z + 17.5,
            first_angle.min(second_angle),
            first_angle.max(second_angle),
        );
        mesh.append_transformed(&tread, Mat4::IDENTITY);
    }

    for radius in [spec.inner_radius, outer_radius] {
        let path = helix_path(
            spec.start_z - 40.0,
            spec.height,
            radius,
            spec.start_angle,
            spec.direction * spec.sweep_angle,
            steps,
        );
        let rail = super::manhole_mech::make_swept_rod_mesh(&path, 27.5, 16);
        mesh.append_transformed(&rail, Mat4::IDENTITY);
    }

    for rail_height in [550.0_f32, 1050.0] {
        let path = helix_path(
            spec.start_z + rail_height,
            spec.height,
            outer_radius,
            spec.start_angle,
            spec.direction * spec.sweep_angle,
            steps,
        );
        let rail = super::manhole_mech::make_swept_rod_mesh(&path, 17.0, 16);
        mesh.append_transformed(&rail, Mat4::IDENTITY);
    }

    let post = make_box(36.0, 36.0, 1050.0);
    for index in (0..steps).step_by(3) {
        let fraction = index as f32 / steps as f32;
        let angle = spec.start_angle + spec.direction * spec.sweep_angle * fraction;
        let z = spec.start_z + spec.height * fraction;
        mesh.append_transformed(
            &post,
            Mat4::from_translation(Vec3::new(0.0, 0.0, z + 525.0))
                * Mat4::from_rotation_z(angle)
                * Mat4::from_translation(Vec3::new(outer_radius, 0.0, 0.0)),
        );
    }

    let brace_span = outer_radius - spec.shell_radius;
    let brace = make_box(brace_span, 60.0, 80.0);
    for index in (0..steps).step_by(6) {
        let fraction = index as f32 / steps as f32;
        let angle = spec.start_angle + spec.direction * spec.sweep_angle * fraction;
        let z = spec.start_z + spec.height * fraction;
        mesh.append_transformed(
            &brace,
            Mat4::from_translation(Vec3::new(0.0, 0.0, z - 110.0))
                * Mat4::from_rotation_z(angle)
                * Mat4::from_translation(Vec3::new(spec.shell_radius + brace_span * 0.5, 0.0, 0.0)),
        );
    }
    smooth_normals(&mut mesh, CREASE_COS_35_DEG);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn platform_deck_uses_closed_fan_blocks_and_continuous_rails() {
        let mesh = build_platform_surface(&PlatformSweepSpec {
            start_angle: 0.0,
            sweep_angle: TAU,
            segments: 12,
            inner_radius: 1000.0,
            outer_radius: 1800.0,
            elevation: 2500.0,
            rail_height: 1050.0,
            has_inner_rail: true,
        });
        assert!(
            mesh.vertices
                .iter()
                .any(|v| (v.position[0].hypot(v.position[1]) - 1800.0).abs() < 0.1)
        );
        assert!(mesh.indices.len() > 12 * 6 * 12);
    }

    #[test]
    fn spiral_ladder_has_continuous_swept_members() {
        let mesh = build_spiral_ladder(&SpiralLadderSpec {
            start_z: 0.0,
            height: 6000.0,
            width: 750.0,
            inner_radius: 1200.0,
            shell_radius: 1000.0,
            start_angle: 0.0,
            sweep_angle: TAU * 1.5,
            direction: 1.0,
            steps: 30,
        });
        assert!(mesh.vertices.len() > 30 * 40);
        assert!(mesh.compute_aabb().max[2] >= 6000.0);
    }
}
