use crate::mesh_builders::{make_box, make_hollow_frustum};
use glam::{Mat4, Vec3};
use pv_geom::CadMesh;
use pv_model::ladder_landing_levels;

/// Schematic hardware and landings. The ladder's local frame has Z up and X
/// toward the climber. A landing is on the next flight's side, leaving the
/// incoming climbing opening clear.
pub(super) fn straight_ladder_mesh(
    (start, end): (f64, f64),
    (base, top): (f32, f32),
    width: f32,
    cage: bool,
    fall_arrester: bool,
    platform_levels: &[f64],
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let height = (end - start) as f32;
    if !height.is_finite() || height <= 0.0 {
        return mesh;
    }
    let slope = (top - base) / height;
    let tilt = Mat4::from_rotation_y(slope.atan());
    let radius = |z: f32| base + slope * (z - start as f32);
    let half_rail_spacing = width * 0.5 + 14.0;
    let stagger = 2.0 * half_rail_spacing + 100.0;
    let center = |flight| if flight % 2 == 0 { 0.0 } else { stagger };
    let mut breaks = vec![start];
    breaks.extend(ladder_landing_levels(start, end, platform_levels));
    breaks.push(end);

    for (flight, pair) in breaks.windows(2).enumerate() {
        let low = pair[0] as f32;
        let high = pair[1] as f32;
        let rise = high - low;
        if rise <= 0.0 {
            continue;
        }
        let y = center(flight);
        let mid = low + rise * 0.5;
        let length = rise.hypot(slope * rise);
        for side in [-1.0, 1.0] {
            mesh.append_transformed(
                &make_box(48.0, 28.0, length),
                Mat4::from_translation(Vec3::new(radius(mid), y + side * half_rail_spacing, mid))
                    * tilt,
            );
        }
        if fall_arrester {
            let guide_width = 45.0_f32.min((width - 300.0).max(1.0));
            mesh.append_transformed(
                &make_box(35.0, guide_width, length),
                Mat4::from_translation(Vec3::new(radius(mid) + 28.0, y, mid)) * tilt,
            );
        }
        let rung_count = (rise / 300.0).ceil().clamp(1.0, 320.0) as usize;
        let rung = make_box(24.0, 2.0 * half_rail_spacing, 24.0);
        for i in 1..=rung_count {
            let z = low + i as f32 * (rise / rung_count as f32) - 12.0;
            mesh.append_transformed(&rung, Mat4::from_translation(Vec3::new(radius(z), y, z)));
        }
        if cage && rise > 2200.0 {
            let hoop_count = ((rise - 2100.0) / 1200.0).ceil().clamp(1.0, 60.0) as usize;
            let hoop = make_hollow_frustum(340.0, 360.0, 340.0, 360.0, -18.0, 18.0, 16, false);
            for i in 0..=hoop_count {
                let z = low + 2100.0 + i as f32 * ((rise - 2100.0) / hoop_count as f32);
                mesh.append_transformed(
                    &hoop,
                    Mat4::from_translation(Vec3::new(radius(z) + 320.0, y, z)),
                );
            }
            let cage_mid_z = low + 2100.0 + (rise - 2100.0) * 0.5;
            let cage_center_x = radius(cage_mid_z) + 320.0;
            append_cage_longitudinal_flat_bars(
                &mut mesh,
                cage_center_x,
                y,
                cage_mid_z,
                rise - 2100.0,
                tilt,
            );
        }
        if flight + 2 < breaks.len() {
            append_landing(&mut mesh, radius(high), high, y, center(flight + 1), width);
        }
    }
    mesh
}

fn append_cage_longitudinal_flat_bars(
    mesh: &mut CadMesh,
    center_x: f32,
    center_y: f32,
    center_z: f32,
    height: f32,
    tilt: Mat4,
) {
    let bar_count = 8usize;
    let bar = make_box(6.0, 30.0, height);
    for index in 0..bar_count {
        let angle = index as f32 * std::f32::consts::TAU / bar_count as f32;
        let center = Vec3::new(
            center_x + 350.0 * angle.cos(),
            center_y + 350.0 * angle.sin(),
            center_z,
        );
        mesh.append_transformed(
            &bar,
            Mat4::from_translation(center) * Mat4::from_rotation_z(angle) * tilt,
        );
    }
}

fn append_landing(mesh: &mut CadMesh, radius: f32, z: f32, incoming: f32, next: f32, width: f32) {
    // Side entry keeps the deck beside the incoming flight. Keep a clear
    // opening at the transfer edge and put a guardrail on the three outer sides.
    let side = (next - incoming).signum();
    let near = incoming + side * (width * 0.5 + 30.0).max(360.0);
    let far = next + side * (width * 0.5 + 100.0).max(430.0);
    let deck_width = (far - near).abs();
    let depth = 900.0;
    let x = radius + depth * 0.5;
    let y = (near + far) * 0.5;
    let mut add_box = |size: Vec3, at: Vec3| {
        mesh.append_transformed(
            &make_box(size.x, size.y, size.z),
            Mat4::from_translation(at),
        );
    };
    add_box(
        Vec3::new(depth, deck_width, 60.0),
        Vec3::new(x, y, z - 30.0),
    );
    // Keep the inward edge clear for the ladder and its supports.
    for h in [550.0, 1100.0] {
        add_box(
            Vec3::new(40.0, deck_width, 40.0),
            Vec3::new(x + depth * 0.5 - 20.0, y, z + h),
        );
        add_box(
            Vec3::new(depth, 40.0, 40.0),
            Vec3::new(x, far - side * 20.0, z + h),
        );
    }
    for (px, py) in [
        (x + depth * 0.5 - 20.0, near + side * 20.0),
        (x + depth * 0.5 - 20.0, far - side * 20.0),
        (x - depth * 0.5 + 20.0, far - side * 20.0),
    ] {
        add_box(Vec3::new(40.0, 40.0, 1100.0), Vec3::new(px, py, z + 550.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use pv_geom::CadMesh;

    #[test]
    fn cage_has_eight_longitudinal_flat_bars() {
        let mut mesh = CadMesh::default();
        append_cage_longitudinal_flat_bars(&mut mesh, 0.0, 0.0, 3000.0, 4000.0, Mat4::IDENTITY);
        let first_bar: Vec<_> = mesh
            .vertices
            .iter()
            .filter(|vertex| vertex.position[0] > 340.0 && vertex.position[0] < 360.0)
            .filter(|vertex| vertex.position[1].abs() < 20.0)
            .collect();
        let min_x = first_bar
            .iter()
            .map(|vertex| vertex.position[0])
            .fold(f32::INFINITY, f32::min);
        let max_x = first_bar
            .iter()
            .map(|vertex| vertex.position[0])
            .fold(f32::NEG_INFINITY, f32::max);
        let min_y = first_bar
            .iter()
            .map(|vertex| vertex.position[1])
            .fold(f32::INFINITY, f32::min);
        let max_y = first_bar
            .iter()
            .map(|vertex| vertex.position[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(!first_bar.is_empty());
        assert!((max_x - min_x - 6.0).abs() < 0.01);
        assert!((max_y - min_y - 30.0).abs() < 0.01);
    }

    #[test]
    fn intermediate_landing_splits_flights_and_adds_deck_geometry() {
        let single =
            straight_ladder_mesh((0.0, 6000.0), (1000.0, 1000.0), 450.0, false, false, &[]);
        let segmented = straight_ladder_mesh(
            (0.0, 6000.0),
            (1000.0, 1000.0),
            450.0,
            false,
            false,
            &[3000.0],
        );
        assert!(segmented.vertices.len() > single.vertices.len());
    }

    #[test]
    fn fall_arrester_and_landing_levels_ignore_invalid_levels() {
        let basic = straight_ladder_mesh((0.0, 8000.0), (1500.0, 2000.0), 450.0, false, false, &[]);
        let protected = straight_ladder_mesh(
            (0.0, 8000.0),
            (1500.0, 2000.0),
            450.0,
            true,
            true,
            &[4000.0, f64::NAN, 9000.0, 4000.0],
        );
        assert!(protected.vertices.len() > basic.vertices.len());
        let bounds = protected.compute_aabb();
        assert!(
            bounds
                .min
                .iter()
                .chain(bounds.max.iter())
                .all(|value| value.is_finite())
        );
    }
}
