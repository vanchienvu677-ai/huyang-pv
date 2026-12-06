use crate::mesh_builders::make_box;
use glam::{Mat4, Vec3};
use pv_geom::CadMesh;
use pv_model::AttachmentExtraSpec;

pub(super) fn build(
    radius: f32,
    height: f32,
    width: f32,
    z_top: f32,
    count: u32,
    start_angle_deg: f64,
    has_repad: bool,
    extra: &AttachmentExtraSpec,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    if extra.sub_mode == "HORIZ_BRACKET" {
        let x_top = (extra.bracket_height_mm as f32).max(radius + 60.0);
        let y_center = extra.bracket_y_mm as f32;
        let span = (extra.channel_width_mm as f32).clamp(240.0, 2200.0);
        let shell_x = if y_center.abs() < radius {
            (radius * radius - y_center * y_center).sqrt()
        } else {
            0.0
        };
        mesh.append_transformed(
            &make_box(120.0, span, 70.0),
            Mat4::from_translation(Vec3::new(x_top - 60.0, y_center, z_top)),
        );
        let strut_height = (x_top - 60.0 - shell_x).max(60.0);
        let y_strut = if y_center.abs() > 10.0 { y_center } else { 0.0 };
        mesh.append_transformed(
            &make_box(strut_height, 75.0, 75.0),
            Mat4::from_translation(Vec3::new(shell_x + strut_height * 0.5, y_strut, z_top)),
        );
        if has_repad {
            mesh.append_transformed(
                &make_box(16.0, 240.0, 170.0),
                Mat4::from_translation(Vec3::new(shell_x + 8.0, y_strut, z_top)),
            );
        }
        return mesh;
    }

    let z_bottom = z_top - height;
    for index in 0..count {
        let angle = (start_angle_deg as f32 + 360.0 / count as f32 * index as f32).to_radians();
        let rotation = Mat4::from_rotation_z(angle);
        mesh.append_transformed(
            &make_box(width * 1.15, width, 22.0),
            rotation
                * Mat4::from_translation(Vec3::new(radius + width * 0.575, 0.0, z_bottom + 11.0)),
        );
        mesh.append_transformed(
            &make_box(width * 0.95, 18.0, height),
            rotation
                * Mat4::from_translation(Vec3::new(
                    radius + width * 0.475,
                    0.0,
                    z_bottom + height * 0.5,
                )),
        );
        for y in [-width * 0.36, width * 0.36] {
            mesh.append_transformed(
                &make_box(width * 0.85, 14.0, height * 0.88),
                rotation
                    * Mat4::from_translation(Vec3::new(
                        radius + width * 0.425,
                        y,
                        z_bottom + height * 0.44,
                    )),
            );
        }
        if has_repad {
            mesh.append_transformed(
                &make_box(16.0, width * 1.2, (height * 0.4).clamp(160.0, 320.0)),
                rotation * Mat4::from_translation(Vec3::new(radius + 8.0, 0.0, z_top - 40.0)),
            );
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::build;
    use pv_model::AttachmentExtraSpec;

    #[test]
    fn support_geometry_starts_at_the_outer_shell_radius() {
        let radius = 1012.0;
        let mesh = build(
            radius,
            600.0,
            240.0,
            1200.0,
            4,
            0.0,
            true,
            &AttachmentExtraSpec::default(),
        );
        let min_radius = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.position[0].hypot(vertex.position[1]))
            .fold(f32::INFINITY, f32::min);
        assert!(min_radius >= radius - 0.5);
    }
}
