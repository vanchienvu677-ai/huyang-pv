use crate::main_parts::{shell_local_inner_radius_mm, shell_wall_thickness_mm};
use crate::mesh_builders::make_box;
use glam::{Mat4, Vec3};
use pv_geom::CadMesh;
use pv_model::{MainComponent, MainComponentKind};
use std::f32::consts::TAU;

pub(super) fn build(
    parent: &MainComponent,
    parent_radius_mm: f64,
    count: u32,
    latitude_deg: f64,
    clip_width_mm: f64,
    clip_height_mm: f64,
    azimuths_deg: &[f64],
) -> (CadMesh, f64, f64, f32) {
    let shell_thickness = shell_wall_thickness_mm(&parent.kind) as f32;
    let radius = parent_radius_mm as f32 + shell_thickness;
    let angles: Vec<f32> = if azimuths_deg.is_empty() {
        let count = count.clamp(2, 48);
        (0..count)
            .map(|index| index as f32 / count as f32 * TAU)
            .collect()
    } else {
        azimuths_deg
            .iter()
            .take(360)
            .map(|angle| (*angle as f32).to_radians())
            .collect()
    };
    let is_sphere = matches!(parent.kind, MainComponentKind::SphereShell { .. });
    let latitude = (latitude_deg as f32).clamp(-75.0, 75.0).to_radians();
    let z = if is_sphere {
        radius + radius * latitude.sin()
    } else {
        parent.kind.axial_advance_mm() as f32 * (0.5 + 0.4 * latitude.sin())
    };
    let shell_radius_at_z =
        shell_local_inner_radius_mm(&parent.kind, f64::from(z), parent_radius_mm) as f32
            + shell_thickness;
    let ring_radius = if is_sphere {
        shell_radius_at_z * latitude.cos()
    } else {
        shell_radius_at_z
    };
    let width = (clip_width_mm as f32).clamp(40.0, 600.0);
    let height = (clip_height_mm as f32).clamp(40.0, 600.0);
    let mut mesh = CadMesh::default();
    for angle in angles.iter().copied() {
        let clip = make_box(width * 0.85, 18.0, height);
        let transform = Mat4::from_translation(Vec3::new(0.0, 0.0, z))
            * Mat4::from_rotation_z(angle)
            * Mat4::from_translation(Vec3::new(ring_radius + width * 0.42, 0.0, 0.0));
        mesh.append_transformed(&clip, transform);
    }
    let count = angles.len() as f64;
    (
        mesh,
        count * clip_width_mm * clip_height_mm * 16.0 / 1e9,
        count * clip_width_mm * clip_height_mm * 2.0 / 1e6,
        z,
    )
}

#[cfg(test)]
mod tests {
    use super::build;
    use pv_model::{MainComponent, MainComponentKind, MfgStatus, PartVisual};

    #[test]
    fn clips_stay_outside_the_cylinder_outer_wall() {
        let parent = MainComponent {
            id: 1,
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: 12.0,
                length_mm: 4000.0,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        };
        let (mesh, _, _, _) = build(&parent, 500.0, 4, 0.0, 100.0, 120.0, &[]);
        let min_radius = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.position[0].hypot(vertex.position[1]))
            .fold(f32::INFINITY, f32::min);
        assert!(min_radius >= 512.0 - 0.5);
    }
}
