use crate::{CadMesh, MeshVertex};
use std::f32::consts::TAU;

/// Return the angular intervals left after subtracting wrapped `(center, half_width)` gaps.
#[must_use]
pub fn angular_complement(gaps: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut blocked = Vec::new();
    for &(center, half_width) in gaps {
        let width = half_width.clamp(0.0, TAU * 0.5);
        let start = (center - width).rem_euclid(TAU);
        let end = (center + width).rem_euclid(TAU);
        if start <= end {
            blocked.push((start, end));
        } else {
            blocked.push((0.0, end));
            blocked.push((start, TAU));
        }
    }
    blocked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32)> = Vec::new();
    for (start, end) in blocked {
        if let Some(last) = merged.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
        } else {
            merged.push((start, end));
        }
    }
    let mut allowed = Vec::new();
    let mut cursor = 0.0;
    for (start, end) in merged {
        if start - cursor > 1.0e-5 {
            allowed.push((cursor, start));
        }
        cursor = cursor.max(end);
    }
    if TAU - cursor > 1.0e-5 {
        allowed.push((cursor, TAU));
    }
    allowed
}

/// Build a closed annular sector with linearly varying inner and outer shell radii.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnnularSector {
    pub inner_radius_start: f32,
    pub outer_radius_start: f32,
    pub inner_radius_end: f32,
    pub outer_radius_end: f32,
    pub z_start: f32,
    pub z_end: f32,
    pub angle_start: f32,
    pub angle_end: f32,
    pub angular_steps: usize,
}

#[must_use]
pub fn annular_sector_mesh(sector: AnnularSector) -> CadMesh {
    let AnnularSector {
        inner_radius_start,
        outer_radius_start,
        inner_radius_end,
        outer_radius_end,
        z_start,
        z_end,
        angle_start,
        angle_end,
        angular_steps,
    } = sector;
    let steps = angular_steps.max(1);
    let full = angle_end - angle_start >= TAU - 1.0e-5;
    let point = |radius: f32, angle: f32, z: f32| [radius * angle.cos(), radius * angle.sin(), z];
    let mut mesh = CadMesh::default();
    for index in 0..steps {
        let a0 = angle_start + (angle_end - angle_start) * index as f32 / steps as f32;
        let a1 = angle_start + (angle_end - angle_start) * (index + 1) as f32 / steps as f32;
        let t0 = index as f32 / steps as f32;
        let t1 = (index + 1) as f32 / steps as f32;
        let ri0 = inner_radius_start + (inner_radius_end - inner_radius_start) * t0;
        let ri1 = inner_radius_start + (inner_radius_end - inner_radius_start) * t1;
        let ro0 = outer_radius_start + (outer_radius_end - outer_radius_start) * t0;
        let ro1 = outer_radius_start + (outer_radius_end - outer_radius_start) * t1;
        let mid = (a0 + a1) * 0.5;
        let outward = [mid.cos(), mid.sin(), 0.0];
        quad(
            &mut mesh,
            [
                point(ro0, a0, z_start),
                point(ro1, a1, z_start),
                point(ro1, a1, z_end),
                point(ro0, a0, z_end),
            ],
            outward,
        );
        quad(
            &mut mesh,
            [
                point(ri1, a1, z_start),
                point(ri0, a0, z_start),
                point(ri0, a0, z_end),
                point(ri1, a1, z_end),
            ],
            [-outward[0], -outward[1], 0.0],
        );
        quad(
            &mut mesh,
            [
                point(ri0, a0, z_end),
                point(ro0, a0, z_end),
                point(ro1, a1, z_end),
                point(ri1, a1, z_end),
            ],
            [0.0, 0.0, 1.0],
        );
        quad(
            &mut mesh,
            [
                point(ro0, a0, z_start),
                point(ri0, a0, z_start),
                point(ri1, a1, z_start),
                point(ro1, a1, z_start),
            ],
            [0.0, 0.0, -1.0],
        );
    }
    if !full {
        for (angle, (ri0, ro0, ri1, ro1), sign) in [
            (
                angle_start,
                (
                    inner_radius_start,
                    outer_radius_start,
                    inner_radius_start,
                    outer_radius_start,
                ),
                -1.0,
            ),
            (
                angle_end,
                (
                    inner_radius_start,
                    outer_radius_start,
                    inner_radius_end,
                    outer_radius_end,
                ),
                1.0,
            ),
        ] {
            let normal = [-angle.sin() * sign, angle.cos() * sign, 0.0];
            let mut points = [
                point(ri0, angle, z_start),
                point(ro0, angle, z_start),
                point(ro1, angle, z_end),
                point(ri1, angle, z_end),
            ];
            if sign > 0.0 {
                points.reverse();
            }
            quad(&mut mesh, points, normal);
        }
    }
    mesh
}

fn quad(mesh: &mut CadMesh, points: [[f32; 3]; 4], normal: [f32; 3]) {
    let base = mesh.vertices.len() as u32;
    for position in points {
        mesh.vertices.push(MeshVertex { position, normal });
    }
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

#[cfg(test)]
mod tests {
    use super::{AnnularSector, angular_complement, annular_sector_mesh};

    #[test]
    fn unbroken_annulus_is_one_closed_mesh() {
        let intervals = angular_complement(&[]);
        assert_eq!(intervals.len(), 1);
        let (start, end) = intervals[0];
        let ring = annular_sector_mesh(AnnularSector {
            inner_radius_start: 100.0,
            outer_radius_start: 120.0,
            inner_radius_end: 100.0,
            outer_radius_end: 120.0,
            z_start: -5.0,
            z_end: 5.0,
            angle_start: start,
            angle_end: end,
            angular_steps: 144,
        });
        assert!(ring.is_watertight_closed());
    }

    #[test]
    fn angular_subtraction_keeps_only_unblocked_intervals() {
        let intervals = angular_complement(&[(0.0, 0.2), (std::f32::consts::TAU - 0.1, 0.2)]);
        let remaining: f32 = intervals.iter().map(|(start, end)| end - start).sum();
        assert!((remaining - (std::f32::consts::TAU - 0.5)).abs() < 1.0e-5);
        assert!(intervals.iter().all(|(start, end)| end > start));
    }
}
