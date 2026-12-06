use glam::Vec3;
use pv_geom::{CadMesh, MeshVertex};

pub(super) fn web_mesh(
    base_x: f32,
    shell_radius: f32,
    half_width: f32,
    thickness: f32,
    z_center: f32,
    pad_thickness: f32,
) -> CadMesh {
    let half_width = half_width.min(shell_radius * 0.98).max(1.0);
    let steps = 48usize;
    let mut profile = Vec::with_capacity(steps + 3);
    profile.push(Vec3::new(base_x, -half_width, 0.0));
    profile.push(Vec3::new(base_x, half_width, 0.0));
    for i in (0..=steps).rev() {
        let y = -half_width + 2.0 * half_width * i as f32 / steps as f32;
        let x = -(shell_radius + pad_thickness)
            .mul_add(shell_radius + pad_thickness, -y * y)
            .max(1.0)
            .sqrt();
        profile.push(Vec3::new(x, y, 0.0));
    }

    let mut mesh = CadMesh::default();
    let z_min = z_center - thickness * 0.5;
    let z_max = z_center + thickness * 0.5;
    for (z, normal) in [(z_min, -Vec3::Z), (z_max, Vec3::Z)] {
        for index in 1..profile.len() - 1 {
            let mut triangle = [profile[0], profile[index], profile[index + 1]];
            if z == z_min {
                triangle.swap(1, 2);
            }
            let base = mesh.vertices.len() as u32;
            for point in triangle {
                push_vertex(&mut mesh, point + Vec3::Z * z, normal);
            }
            mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
    }
    for i in 0..profile.len() {
        let next = (i + 1) % profile.len();
        let edge = profile[next] - profile[i];
        let normal = Vec3::new(edge.y, -edge.x, 0.0).normalize_or_zero();
        let a = push_vertex(&mut mesh, profile[i] + Vec3::Z * z_min, normal);
        let b = push_vertex(&mut mesh, profile[next] + Vec3::Z * z_min, normal);
        let c = push_vertex(&mut mesh, profile[next] + Vec3::Z * z_max, normal);
        let d = push_vertex(&mut mesh, profile[i] + Vec3::Z * z_max, normal);
        mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }
    mesh
}

fn push_vertex(mesh: &mut CadMesh, point: Vec3, normal: Vec3) -> u32 {
    let index = mesh.vertices.len() as u32;
    mesh.vertices.push(MeshVertex {
        position: point.to_array(),
        normal: normal.to_array(),
    });
    index
}

#[cfg(test)]
mod tests {
    use super::web_mesh;

    #[test]
    fn web_top_follows_the_shell_and_stays_outside_its_surface() {
        let shell_radius = 412.0;
        let pad_thickness = 16.0;
        let mesh = web_mesh(-580.0, shell_radius, 350.0, 22.0, 800.0, pad_thickness);
        assert!(!mesh.vertices.is_empty());
        let min_radius = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.position[0].hypot(vertex.position[1]))
            .fold(f32::INFINITY, f32::min);
        assert!(min_radius >= shell_radius + pad_thickness - 0.5);
    }
}
