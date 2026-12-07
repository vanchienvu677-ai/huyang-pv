//! Shell-conformal support clips for helical pipe coils.

use super::coil_taper::{coil_radii, is_coil_half_pipe};
use crate::main_parts::{shell_local_inner_radius_mm, shell_wall_thickness_mm};
use crate::mesh_builders::{make_box, push_quad};
use glam::{Mat4, Vec3};
use pv_geom::CadMesh;
use pv_geom::smooth_normals::{CREASE_COS_35_DEG, smooth_normals};
use pv_model::{AttachmentExtraSpec, MainComponentKind};
use std::f32::consts::TAU;

fn conformal_back_plate(
    parent_kind: &MainComponentKind,
    parent_radius_mm: f64,
    z_center: f32,
    shell_radius_at_center: f32,
    width: f32,
    height: f32,
) -> CadMesh {
    let half_y = 3.0;
    let half_z = height * 0.5;
    let axial = [z_center - half_z, z_center + half_z];
    let side = [-half_y, half_y];
    let point = |y: f32, z: f32, radial_offset: f32| {
        let shell_radius = shell_local_inner_radius_mm(parent_kind, f64::from(z), parent_radius_mm)
            as f32
            + shell_wall_thickness_mm(parent_kind) as f32;
        let radial = (shell_radius * shell_radius - y * y).max(0.0).sqrt() - shell_radius_at_center
            + radial_offset;
        Vec3::new(radial, y, z - z_center)
    };
    let inner = [
        point(side[0], axial[0], 0.0),
        point(side[1], axial[0], 0.0),
        point(side[1], axial[1], 0.0),
        point(side[0], axial[1], 0.0),
    ];
    let outer = [
        point(side[0], axial[0], width),
        point(side[1], axial[0], width),
        point(side[1], axial[1], width),
        point(side[0], axial[1], width),
    ];
    let mut mesh = CadMesh::default();
    let radial = Vec3::X;
    let tangential = Vec3::Y;
    let axial_normal = Vec3::Z;
    push_quad(
        &mut mesh, inner[0], inner[3], inner[2], inner[1], -radial, -radial, -radial, -radial,
    );
    push_quad(
        &mut mesh, outer[0], outer[1], outer[2], outer[3], radial, radial, radial, radial,
    );
    push_quad(
        &mut mesh,
        inner[0],
        inner[1],
        outer[1],
        outer[0],
        -axial_normal,
        -axial_normal,
        -axial_normal,
        -axial_normal,
    );
    push_quad(
        &mut mesh,
        inner[3],
        outer[3],
        outer[2],
        inner[2],
        axial_normal,
        axial_normal,
        axial_normal,
        axial_normal,
    );
    push_quad(
        &mut mesh,
        inner[0],
        outer[0],
        outer[3],
        inner[3],
        -tangential,
        -tangential,
        -tangential,
        -tangential,
    );
    push_quad(
        &mut mesh, inner[1], inner[2], outer[2], outer[1], tangential, tangential, tangential,
        tangential,
    );
    mesh
}

/// Build shell-rooted clips at the same interpolated radii and phase as the coil.
#[must_use]
pub(crate) fn build_coil_support_clips_mesh(
    parent_kind: &MainComponentKind,
    parent_radius_mm: f64,
    z0: f32,
    length: f32,
    pipe_radius: f32,
    extra: &AttachmentExtraSpec,
    pitch: f32,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let clip_count = extra.coil_support_count;
    if clip_count == 0 || length <= 10.0 || pitch <= 10.0 {
        return mesh;
    }

    let half_pipe = is_coil_half_pipe(extra);
    let (coil_r0, coil_r1) = coil_radii(
        parent_kind,
        z0,
        length,
        half_pipe,
        pipe_radius,
        parent_radius_mm,
        extra.coil_radius_mm,
    );
    let turns = (length / pitch).max(0.5);
    let inlet_angle = (extra.coil_inlet_angle_deg as f32).to_radians();
    let clip_height = (pipe_radius * 2.0 + 36.0).clamp(68.0, 96.0);
    let clip_width = if half_pipe {
        (pipe_radius + 12.0).clamp(48.0, 82.0)
    } else {
        (pipe_radius * 2.0 + 12.0).clamp(56.0, 82.0)
    };
    let arm_width = (pipe_radius * 2.0 + 14.0).clamp(32.0, clip_width * 0.78);
    let leg_height = ((clip_height - pipe_radius * 2.0 - 2.0) * 0.5).clamp(14.0, 24.0);
    let back_width = (clip_width - arm_width).max(14.0);
    let arm = make_box(arm_width, 6.0, leg_height);

    for index in 0..clip_count {
        let fraction = (index as f32 + 0.5) / clip_count as f32;
        let z = z0 + fraction * length;
        let angle = inlet_angle + fraction * turns * TAU;
        let shell_radius = shell_local_inner_radius_mm(parent_kind, f64::from(z), parent_radius_mm)
            as f32
            + shell_wall_thickness_mm(parent_kind) as f32;
        let coil_radius = coil_r0 + (coil_r1 - coil_r0) * fraction;
        let clip_center = if half_pipe {
            shell_radius + pipe_radius * 0.5
        } else {
            coil_radius
        };
        let (plate_width, arm_root_offset) = if half_pipe {
            let radial_shift = clip_center - shell_radius - clip_width * 0.5;
            (back_width, (radial_shift + back_width).max(0.0))
        } else {
            let arm_root_offset = (clip_center - arm_width * 0.5 - shell_radius).max(0.0);
            (arm_root_offset + 0.5, arm_root_offset)
        };
        let back = conformal_back_plate(
            parent_kind,
            parent_radius_mm,
            z,
            shell_radius,
            plate_width,
            clip_height,
        );
        let base =
            Mat4::from_rotation_z(angle) * Mat4::from_translation(Vec3::new(shell_radius, 0.0, z));
        mesh.append_transformed(&back, base);

        for z_sign in [-1.0_f32, 1.0] {
            mesh.append_transformed(
                &arm,
                Mat4::from_rotation_z(angle)
                    * Mat4::from_translation(Vec3::new(shell_radius + arm_root_offset, 0.0, z))
                    * Mat4::from_translation(Vec3::new(
                        arm_width * 0.5,
                        0.0,
                        z_sign * (clip_height - leg_height) * 0.5,
                    )),
            );
        }
    }
    smooth_normals(&mut mesh, CREASE_COS_35_DEG);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn support_clip_back_tracks_the_cylindrical_shell() {
        let parent = MainComponentKind::Cylinder {
            inner_diameter_mm: 2000.0,
            thickness_mm: 12.0,
            length_mm: 4000.0,
        };
        let clip = build_coil_support_clips_mesh(
            &parent,
            1000.0,
            1000.0,
            800.0,
            38.0,
            &AttachmentExtraSpec {
                coil_half_pipe: true,
                coil_support_count: 1,
                ..Default::default()
            },
            160.0,
        );
        let shell_radius = 1012.0_f32;
        assert!(clip.vertices.iter().any(|vertex| {
            (vertex.position[0].hypot(vertex.position[1]) - shell_radius).abs() < 0.01
        }));
    }

    #[test]
    fn full_pipe_clip_bridges_the_shell_to_a_radially_spaced_coil() {
        let parent = MainComponentKind::Cylinder {
            inner_diameter_mm: 2000.0,
            thickness_mm: 12.0,
            length_mm: 4000.0,
        };
        let coil_radius = 1200.0_f32;
        let shell_radius = 1012.0_f32;
        let pipe_radius = 38.0_f32;
        let clip_width = (pipe_radius * 2.0 + 12.0).clamp(56.0, 82.0);
        let arm_width = (pipe_radius * 2.0 + 14.0).clamp(32.0, clip_width * 0.78);
        let arm_root = coil_radius - arm_width * 0.5;
        let clip = build_coil_support_clips_mesh(
            &parent,
            1000.0,
            1000.0,
            800.0,
            pipe_radius,
            &AttachmentExtraSpec {
                coil_radius_mm: f64::from(coil_radius),
                coil_inlet_angle_deg: 180.0,
                sub_mode: "full_pipe".to_string(),
                coil_support_count: 1,
                ..Default::default()
            },
            160.0,
        );

        assert!(clip.vertices.iter().any(|vertex| {
            (vertex.position[0].hypot(vertex.position[1]) - shell_radius).abs() < 0.01
        }));
        assert!(
            clip.vertices
                .iter()
                .any(|vertex| { (vertex.position[0] - arm_root).abs() < 0.01 })
        );
        assert!(clip.vertices.iter().any(|vertex| {
            vertex.position[0] >= arm_root + 0.4 && vertex.position[0] <= arm_root + 0.6
        }));
    }
}
