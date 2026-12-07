//! Rebuild triangle-corner normals while preserving geometric creases.

use crate::CadMesh;
use std::collections::HashMap;

/// Cosine of the default 35 degree crease angle.
pub const CREASE_COS_35_DEG: f32 = 0.819_152_07;

/// Summary of the triangles processed by [`smooth_normals`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SmoothNormalsReport {
    pub valid_triangles: usize,
    pub skipped_triangles: usize,
    pub smoothed_edge_pairs: usize,
}

#[derive(Clone, Copy)]
struct EdgeUse {
    triangle: usize,
    low_corner: usize,
    high_corner: usize,
}

#[derive(Default)]
struct UnionFind {
    parents: Vec<usize>,
    ranks: Vec<u8>,
}

impl UnionFind {
    fn new(count: usize) -> Self {
        Self {
            parents: (0..count).collect(),
            ranks: vec![0; count],
        }
    }

    fn find(&mut self, mut item: usize) -> usize {
        let mut root = item;
        while self.parents[root] != root {
            root = self.parents[root];
        }
        while self.parents[item] != item {
            let next = self.parents[item];
            self.parents[item] = root;
            item = next;
        }
        root
    }

    fn union(&mut self, first: usize, second: usize) {
        let mut first_root = self.find(first);
        let mut second_root = self.find(second);
        if first_root == second_root {
            return;
        }
        if self.ranks[first_root] < self.ranks[second_root] {
            std::mem::swap(&mut first_root, &mut second_root);
        }
        self.parents[second_root] = first_root;
        if self.ranks[first_root] == self.ranks[second_root] {
            self.ranks[first_root] = self.ranks[first_root].saturating_add(1);
        }
    }
}

type PointKey = [u32; 3];
type EdgeKey = (PointKey, PointKey);

fn point_key(position: [f32; 3]) -> Option<PointKey> {
    if !position.iter().all(|value| value.is_finite()) {
        return None;
    }
    Some(position.map(|value| if value == 0.0 { 0 } else { value.to_bits() }))
}

fn edge_key(first: PointKey, second: PointKey) -> (EdgeKey, bool) {
    if first <= second {
        ((first, second), true)
    } else {
        ((second, first), false)
    }
}

fn vector_between(first: [f32; 3], second: [f32; 3]) -> [f64; 3] {
    [
        f64::from(second[0]) - f64::from(first[0]),
        f64::from(second[1]) - f64::from(first[1]),
        f64::from(second[2]) - f64::from(first[2]),
    ]
}

fn cross(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [
        first[1] * second[2] - first[2] * second[1],
        first[2] * second[0] - first[0] * second[2],
        first[0] * second[1] - first[1] * second[0],
    ]
}

fn finite_unit(vector: [f64; 3]) -> Option<[f32; 3]> {
    let length = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt();
    if !length.is_finite() || length <= 0.0 {
        return None;
    }
    let normal = [
        (vector[0] / length) as f32,
        (vector[1] / length) as f32,
        (vector[2] / length) as f32,
    ];
    normal
        .iter()
        .all(|value| value.is_finite())
        .then_some(normal)
}

/// Rebuild area-weighted smoothing-fan normals, splitting vertices at hard creases.
///
/// Triangle corners connect only across an exactly shared, finite geometric edge.
/// Edges with more than 16 incident triangles are treated as non-manifold and left
/// sharp. Degenerate and non-finite triangles retain their original vertex normals.
pub fn smooth_normals(mesh: &mut CadMesh, crease_cos: f32) -> SmoothNormalsReport {
    let triangle_count = mesh.indices.len() / 3;
    let mut report = SmoothNormalsReport::default();
    if triangle_count == 0 {
        return report;
    }

    let threshold = if crease_cos.is_finite() {
        crease_cos.clamp(-1.0, 1.0)
    } else {
        CREASE_COS_35_DEG
    };
    let mut area_vectors = vec![[0.0_f64; 3]; triangle_count];
    let mut point_keys = vec![[0_u32; 3]; mesh.indices.len()];
    let mut valid = vec![false; triangle_count];
    let mut edge_uses: HashMap<EdgeKey, Vec<EdgeUse>> = HashMap::new();

    for triangle in 0..triangle_count {
        let corner = triangle * 3;
        let Some(&i0) = mesh.indices.get(corner) else {
            continue;
        };
        let Some(&i1) = mesh.indices.get(corner + 1) else {
            continue;
        };
        let Some(&i2) = mesh.indices.get(corner + 2) else {
            continue;
        };
        let Some(v0) = mesh.vertices.get(i0 as usize) else {
            report.skipped_triangles += 1;
            continue;
        };
        let Some(v1) = mesh.vertices.get(i1 as usize) else {
            report.skipped_triangles += 1;
            continue;
        };
        let Some(v2) = mesh.vertices.get(i2 as usize) else {
            report.skipped_triangles += 1;
            continue;
        };
        let Some(k0) = point_key(v0.position) else {
            report.skipped_triangles += 1;
            continue;
        };
        let Some(k1) = point_key(v1.position) else {
            report.skipped_triangles += 1;
            continue;
        };
        let Some(k2) = point_key(v2.position) else {
            report.skipped_triangles += 1;
            continue;
        };
        let area = cross(
            vector_between(v0.position, v1.position),
            vector_between(v0.position, v2.position),
        );
        let magnitude = (area[0] * area[0] + area[1] * area[1] + area[2] * area[2]).sqrt();
        if !magnitude.is_finite() || magnitude <= 0.0 {
            report.skipped_triangles += 1;
            continue;
        }

        valid[triangle] = true;
        area_vectors[triangle] = area;
        report.valid_triangles += 1;
        point_keys[corner] = k0;
        point_keys[corner + 1] = k1;
        point_keys[corner + 2] = k2;

        for (first, second, first_corner, second_corner) in [
            (k0, k1, corner, corner + 1),
            (k1, k2, corner + 1, corner + 2),
            (k2, k0, corner + 2, corner),
        ] {
            let (key, forward) = edge_key(first, second);
            let (low_corner, high_corner) = if forward {
                (first_corner, second_corner)
            } else {
                (second_corner, first_corner)
            };
            edge_uses.entry(key).or_default().push(EdgeUse {
                triangle,
                low_corner,
                high_corner,
            });
        }
    }

    if report.valid_triangles == 0 {
        return report;
    }

    let mut fans = UnionFind::new(mesh.indices.len());
    for uses in edge_uses.values() {
        if uses.len() < 2 || uses.len() > 16 {
            continue;
        }
        for first in 0..uses.len() {
            for second in first + 1..uses.len() {
                let a = uses[first];
                let b = uses[second];
                if a.triangle == b.triangle {
                    continue;
                }
                let first_area = area_vectors[a.triangle];
                let second_area = area_vectors[b.triangle];
                let first_length = (first_area[0] * first_area[0]
                    + first_area[1] * first_area[1]
                    + first_area[2] * first_area[2])
                    .sqrt();
                let second_length = (second_area[0] * second_area[0]
                    + second_area[1] * second_area[1]
                    + second_area[2] * second_area[2])
                    .sqrt();
                let dot = (first_area[0] * second_area[0]
                    + first_area[1] * second_area[1]
                    + first_area[2] * second_area[2])
                    / (first_length * second_length);
                if !dot.is_finite() || dot <= f64::from(threshold) {
                    continue;
                }
                fans.union(a.low_corner, b.low_corner);
                fans.union(a.high_corner, b.high_corner);
                report.smoothed_edge_pairs += 1;
            }
        }
    }

    let mut root_normals = vec![[0.0_f64; 3]; mesh.indices.len()];
    for (triangle, is_valid) in valid.iter().copied().enumerate() {
        if !is_valid {
            continue;
        }
        let area = area_vectors[triangle];
        for corner in triangle * 3..triangle * 3 + 3 {
            let root = fans.find(corner);
            for axis in 0..3 {
                root_normals[root][axis] += area[axis];
            }
        }
    }

    let mut output_vertices = mesh.vertices.clone();
    let mut output_indices = mesh.indices.clone();
    let mut output_by_fan: HashMap<(PointKey, usize), u32> = HashMap::new();
    for (triangle, is_valid) in valid.iter().copied().enumerate() {
        if !is_valid {
            continue;
        }
        for corner in triangle * 3..triangle * 3 + 3 {
            let root = fans.find(corner);
            let key = (point_keys[corner], root);
            let output_index = if let Some(&index) = output_by_fan.get(&key) {
                index
            } else {
                let source_index = mesh.indices[corner] as usize;
                let Some(source) = mesh.vertices.get(source_index) else {
                    continue;
                };
                let Some(normal) = finite_unit(root_normals[root]) else {
                    continue;
                };
                let Ok(index) = u32::try_from(output_vertices.len()) else {
                    continue;
                };
                let mut vertex = *source;
                vertex.normal = normal;
                output_vertices.push(vertex);
                output_by_fan.insert(key, index);
                index
            };
            output_indices[corner] = output_index;
        }
    }
    mesh.vertices = output_vertices;
    mesh.indices = output_indices;
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshVertex;

    fn append_triangle(mesh: &mut CadMesh, points: [[f32; 3]; 3]) {
        let start = mesh.vertices.len() as u32;
        for position in points {
            mesh.vertices.push(MeshVertex {
                position,
                normal: [0.0, 0.0, 1.0],
            });
        }
        mesh.indices
            .extend_from_slice(&[start, start + 1, start + 2]);
    }

    fn triangle_normal(mesh: &CadMesh, triangle: usize, corner: usize) -> [f32; 3] {
        let index = mesh.indices[triangle * 3 + corner] as usize;
        mesh.vertices[index].normal
    }

    #[test]
    fn smooths_shared_corners_below_crease_angle() {
        let mut mesh = CadMesh::default();
        append_triangle(
            &mut mesh,
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        append_triangle(
            &mut mesh,
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.176_327]],
        );

        let report = smooth_normals(&mut mesh, CREASE_COS_35_DEG);
        assert_eq!(report.valid_triangles, 2);
        assert_eq!(report.smoothed_edge_pairs, 1);
        assert_eq!(mesh.indices[0], mesh.indices[3]);
        let normal = triangle_normal(&mesh, 0, 0);
        assert!(normal[1] < 0.0);
        assert!(normal[2] > 0.99);
    }

    #[test]
    fn preserves_a_crease_above_threshold() {
        let mut mesh = CadMesh::default();
        append_triangle(
            &mut mesh,
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        append_triangle(
            &mut mesh,
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.5, 0.866_025_4]],
        );

        let report = smooth_normals(&mut mesh, CREASE_COS_35_DEG);
        assert_eq!(report.smoothed_edge_pairs, 0);
        assert_ne!(mesh.indices[0], mesh.indices[3]);
        assert_eq!(triangle_normal(&mesh, 0, 0), [0.0, 0.0, 1.0]);
        assert!(triangle_normal(&mesh, 1, 0)[2] < 0.6);
    }

    #[test]
    fn retains_small_valid_triangles_and_skips_degenerate_or_non_finite_ones() {
        let mut mesh = CadMesh::default();
        append_triangle(
            &mut mesh,
            [[0.0, 0.0, 0.0], [1.0e-8, 0.0, 0.0], [0.0, 1.0e-8, 0.0]],
        );
        append_triangle(
            &mut mesh,
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        );
        append_triangle(
            &mut mesh,
            [[f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );

        let report = smooth_normals(&mut mesh, CREASE_COS_35_DEG);
        assert_eq!(report.valid_triangles, 1);
        assert_eq!(report.skipped_triangles, 2);
        assert_eq!(triangle_normal(&mesh, 0, 0), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn skips_non_manifold_edges_with_more_than_sixteen_faces() {
        let mut mesh = CadMesh::default();
        for index in 0..17 {
            let height = index as f32 + 1.0;
            append_triangle(
                &mut mesh,
                [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, height, 0.0]],
            );
        }

        let report = smooth_normals(&mut mesh, CREASE_COS_35_DEG);
        assert_eq!(report.valid_triangles, 17);
        assert_eq!(report.smoothed_edge_pairs, 0);
        assert_ne!(mesh.indices[0], mesh.indices[3]);
    }
}
