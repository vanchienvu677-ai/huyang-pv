//! L0 精确三维三角网格相交与最小净距计算模块
//!
//! 采用「包围盒粗筛 → 候选三角形过滤 → AABB 最小距离平方动态剪枝 → 精确三角形相交 / 最小欧氏距离」管线，
//! 彻底消除环形平台、螺旋盘梯与对侧管口因整件大包围盒重叠导致的碰撞虚警。

use glam::DVec3;

use crate::{Aabb, Bvh, CadMesh};

/// 带包围盒的三维三角形图元（双精度运算以消除大坐标下的数值抵消）
#[derive(Debug, Clone, Copy)]
struct TriPrim {
    v: [DVec3; 3],
    aabb: Aabb,
}

impl TriPrim {
    fn from_positions(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3]) -> Option<Self> {
        let valid = [p0, p1, p2].iter().all(|p| p.iter().all(|c| c.is_finite()));
        if !valid {
            return None;
        }
        let mut aabb = Aabb::empty();
        aabb.expand_point(p0);
        aabb.expand_point(p1);
        aabb.expand_point(p2);
        Some(Self {
            v: [
                DVec3::new(f64::from(p0[0]), f64::from(p0[1]), f64::from(p0[2])),
                DVec3::new(f64::from(p1[0]), f64::from(p1[1]), f64::from(p1[2])),
                DVec3::new(f64::from(p2[0]), f64::from(p2[1]), f64::from(p2[2])),
            ],
            aabb,
        })
    }
}

/// 计算两个世界空间三角网格在阈值范围内的最小欧氏距离（mm）。
///
/// - 若两网格三角面相交或重合，返回 `Some(0.0)`；
/// - 若最小距离 `<= max_distance_mm`，返回 `Some(min_dist_mm)`；
/// - 若两网格整体距离 `> max_distance_mm`（或任一网格无有效三角形），返回 `None`。
#[must_use]
pub fn mesh_pair_clearance_mm(
    mesh_a: &CadMesh,
    aabb_a: &Aabb,
    mesh_b: &CadMesh,
    aabb_b: &Aabb,
    max_distance_mm: f32,
) -> Option<f32> {
    if !max_distance_mm.is_finite() || max_distance_mm < 0.0 {
        return None;
    }
    if !aabb_a.intersects_with_clearance(aabb_b, max_distance_mm)
        || mesh_a.indices.len() < 3
        || mesh_b.indices.len() < 3
    {
        return None;
    }

    let cands_a = collect_candidate_triangles(mesh_a, aabb_b, max_distance_mm);
    if cands_a.is_empty() {
        return None;
    }
    // 用候选三角形的实际紧致包围盒替代完整 aabb_a 粗筛 B，可大幅减少环形平台/盘梯场景的候选面数
    let mut cands_a_aabb = Aabb::empty();
    for ta in &cands_a {
        cands_a_aabb.expand_point(ta.aabb.min);
        cands_a_aabb.expand_point(ta.aabb.max);
    }
    let cands_b = collect_candidate_triangles(mesh_b, &cands_a_aabb, max_distance_mm);
    if cands_b.is_empty() {
        return None;
    }

    let max_d = f64::from(max_distance_mm);
    let mut best_sq = max_d * max_d;
    let mut found = false;

    if cands_a.len().saturating_mul(cands_b.len()) > 256 {
        let boxes_a: Vec<Aabb> = cands_a.iter().map(|t| t.aabb).collect();
        let boxes_b: Vec<Aabb> = cands_b.iter().map(|t| t.aabb).collect();
        let bvh_a = Bvh::new(&boxes_a);
        let bvh_b = Bvh::new(&boxes_b);
        let best_cell = std::cell::Cell::new(best_sq);
        let found_cell = std::cell::Cell::new(false);
        bvh_a.visit_pairs(
            &bvh_b,
            |ba, bb| aabb_min_dist_sq(ba, bb) <= best_cell.get(),
            |ia, ib| {
                let (Some(ta), Some(tb)) = (cands_a.get(ia as usize), cands_b.get(ib as usize))
                else {
                    return true;
                };
                if aabb_min_dist_sq(&ta.aabb, &tb.aabb) > best_cell.get() {
                    return true;
                }
                let d_sq = triangle_triangle_distance_sq(&ta.v, &tb.v);
                if d_sq <= 1e-4 {
                    best_cell.set(0.0);
                    found_cell.set(true);
                    return false;
                }
                if d_sq <= best_cell.get() {
                    best_cell.set(d_sq);
                    found_cell.set(true);
                }
                true
            },
        );
        best_sq = best_cell.get();
        found = found_cell.get();
        if found && best_sq <= 1e-4 {
            return Some(0.0);
        }
    } else {
        for ta in &cands_a {
            for tb in &cands_b {
                if aabb_min_dist_sq(&ta.aabb, &tb.aabb) > best_sq {
                    continue;
                }
                let d_sq = triangle_triangle_distance_sq(&ta.v, &tb.v);
                if d_sq <= 1e-4 {
                    return Some(0.0);
                }
                if d_sq <= best_sq {
                    best_sq = d_sq;
                    found = true;
                }
            }
        }
    }

    found.then(|| best_sq.sqrt() as f32)
}

/// 收集网格中所有与对方膨胀包围盒相交的候选三角形
fn collect_candidate_triangles(
    mesh: &CadMesh,
    other_aabb: &Aabb,
    clearance_mm: f32,
) -> Vec<TriPrim> {
    let mut out = Vec::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (Some(v0), Some(v1), Some(v2)) = (
            mesh.vertices.get(tri[0] as usize),
            mesh.vertices.get(tri[1] as usize),
            mesh.vertices.get(tri[2] as usize),
        ) else {
            continue;
        };
        let Some(prim) = TriPrim::from_positions(v0.position, v1.position, v2.position) else {
            continue;
        };
        if prim
            .aabb
            .intersects_with_clearance(other_aabb, clearance_mm)
        {
            out.push(prim);
        }
    }
    out
}

/// 计算两个轴对齐包围盒之间的最小欧氏距离平方（双精度）
#[inline]
fn aabb_min_dist_sq(a: &Aabb, b: &Aabb) -> f64 {
    let mut sum = 0.0_f64;
    for i in 0..3 {
        let d = if a.max[i] < b.min[i] {
            f64::from(b.min[i]) - f64::from(a.max[i])
        } else if b.max[i] < a.min[i] {
            f64::from(a.min[i]) - f64::from(b.max[i])
        } else {
            0.0
        };
        sum += d * d;
    }
    sum
}

/// 精确计算三维空间两三角形的最小欧氏距离平方（相交或共面重叠时返回 0.0）
fn triangle_triangle_distance_sq(a: &[DVec3; 3], b: &[DVec3; 3]) -> f64 {
    // 1. 边-面斜交检测（Möller–Trumbore）：任一三角形的边穿过对方平面且交点在三角形内部即判为硬相交
    for (p, q) in [(a[0], a[1]), (a[1], a[2]), (a[2], a[0])] {
        if segment_intersects_triangle(p, q, b[0], b[1], b[2]) {
            return 0.0;
        }
    }
    for (p, q) in [(b[0], b[1]), (b[1], b[2]), (b[2], b[0])] {
        if segment_intersects_triangle(p, q, a[0], a[1], a[2]) {
            return 0.0;
        }
    }

    // 2. 最小距离计算：6 组顶点-对侧三角面最近距离 + 9 组边-边最近距离（已完整覆盖共面重叠与内部包含情况）
    let mut min_sq = f64::INFINITY;
    for &pt in a {
        min_sq = min_sq.min(point_triangle_distance_sq(pt, b[0], b[1], b[2]));
        if min_sq <= 1e-4 {
            return 0.0;
        }
    }
    for &pt in b {
        min_sq = min_sq.min(point_triangle_distance_sq(pt, a[0], a[1], a[2]));
        if min_sq <= 1e-4 {
            return 0.0;
        }
    }
    let edges_a = [(a[0], a[1]), (a[1], a[2]), (a[2], a[0])];
    let edges_b = [(b[0], b[1]), (b[1], b[2]), (b[2], b[0])];
    for &(pa, qa) in &edges_a {
        for &(pb, qb) in &edges_b {
            min_sq = min_sq.min(segment_segment_distance_sq(pa, qa, pb, qb));
            if min_sq <= 1e-4 {
                return 0.0;
            }
        }
    }
    min_sq
}

/// Möller–Trumbore 线段与三角形相交测试（共面情况交由顶点-面 / 边-边最近距离判定）
fn segment_intersects_triangle(p0: DVec3, p1: DVec3, v0: DVec3, v1: DVec3, v2: DVec3) -> bool {
    let dir = p1 - p0;
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-9 {
        return false;
    }
    let f = 1.0 / a;
    let s = p0 - v0;
    let u = f * s.dot(h);
    if !(-1e-6..=1.0 + 1e-6).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < -1e-6 || u + v > 1.0 + 1e-6 {
        return false;
    }
    let t = f * e2.dot(q);
    (-1e-6..=1.0 + 1e-6).contains(&t)
}

/// 点到三维三角形的最近距离平方（Ericson 区域划分法）
fn point_triangle_distance_sq(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> f64 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;

    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.length_squared();
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return bp.length_squared();
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let denom = d1 - d3;
        let v = if denom.abs() > 1e-12 { d1 / denom } else { 0.0 };
        return p.distance_squared(a + ab * v);
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return cp.length_squared();
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let denom = d2 - d6;
        let w = if denom.abs() > 1e-12 { d2 / denom } else { 0.0 };
        return p.distance_squared(a + ac * w);
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let denom = (d4 - d3) + (d5 - d6);
        let w = if denom.abs() > 1e-12 {
            (d4 - d3) / denom
        } else {
            0.0
        };
        return p.distance_squared(b + (c - b) * w);
    }

    let sum = va + vb + vc;
    if sum.abs() <= 1e-12 {
        return ap.length_squared();
    }
    let denom = 1.0 / sum;
    let v = vb * denom;
    let w = vc * denom;
    let closest = a + ab * v + ac * w;
    p.distance_squared(closest)
}

/// 三维空间两线段之间的最近欧氏距离平方（Ericson 算法）
fn segment_segment_distance_sq(p1: DVec3, q1: DVec3, p2: DVec3, q2: DVec3) -> f64 {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);

    let (s, t) = if a <= 1e-12 && e <= 1e-12 {
        (0.0, 0.0)
    } else if a <= 1e-12 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-12 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom.abs() > 1e-12 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };

    let c1 = p1 + d1 * s;
    let c2 = p2 + d2 * t;
    c1.distance_squared(c2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshVertex;

    fn make_box_mesh(min: [f32; 3], max: [f32; 3]) -> CadMesh {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let corners = [
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y1, z0],
            [x0, y1, z0],
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
        ];
        let vertices = corners
            .iter()
            .map(|&position| MeshVertex {
                position,
                normal: [0.0, 0.0, 1.0],
            })
            .collect();
        let indices = vec![
            0, 2, 1, 0, 3, 2, // 底面
            4, 5, 6, 4, 6, 7, // 顶面
            0, 1, 5, 0, 5, 4, // 前面
            2, 3, 7, 2, 7, 6, // 后面
            1, 2, 6, 1, 6, 5, // 右面
            3, 0, 4, 3, 4, 7, // 左面
        ];
        CadMesh {
            vertices,
            indices,
            edge_positions: Vec::new(),
        }
    }

    #[test]
    fn intersecting_boxes_return_zero_clearance() {
        let m1 = make_box_mesh([0.0, 0.0, 0.0], [100.0, 100.0, 100.0]);
        let m2 = make_box_mesh([50.0, 50.0, 50.0], [150.0, 150.0, 150.0]);
        let d = mesh_pair_clearance_mm(&m1, &m1.compute_aabb(), &m2, &m2.compute_aabb(), 50.0);
        assert_eq!(d, Some(0.0));
    }

    #[test]
    fn nearby_boxes_return_exact_clearance() {
        let m1 = make_box_mesh([0.0, 0.0, 0.0], [100.0, 100.0, 100.0]);
        let m2 = make_box_mesh([130.0, 0.0, 0.0], [230.0, 100.0, 100.0]);
        let d = mesh_pair_clearance_mm(&m1, &m1.compute_aabb(), &m2, &m2.compute_aabb(), 50.0);
        let Some(val) = d else {
            assert!(d.is_some(), "相距 30mm 应在 50mm 阈值内命中");
            return;
        };
        assert!(
            (val - 30.0).abs() < 1e-2,
            "实测最小净距应为 30mm，实际 {val}"
        );
    }

    #[test]
    fn distant_boxes_return_none() {
        let m1 = make_box_mesh([0.0, 0.0, 0.0], [100.0, 100.0, 100.0]);
        let m2 = make_box_mesh([180.0, 0.0, 0.0], [280.0, 100.0, 100.0]);
        let d = mesh_pair_clearance_mm(&m1, &m1.compute_aabb(), &m2, &m2.compute_aabb(), 50.0);
        assert_eq!(d, None);
    }

    #[test]
    fn hollow_ring_frame_vs_center_block_with_overlapping_aabb_has_no_false_clash() {
        // 模拟 270° 环形塔器平台（外围三侧有实体框，内部及 -X 开口区空心）与中央管口：整体 AABB 重叠但三角面距离 > 50mm
        let mut ring = make_box_mesh([-500.0, 400.0, 0.0], [500.0, 500.0, 60.0]);
        ring.append_transformed(
            &make_box_mesh([400.0, -500.0, 0.0], [500.0, 500.0, 60.0]),
            crate::Mat4::IDENTITY,
        );
        ring.append_transformed(
            &make_box_mesh([-500.0, -500.0, 0.0], [500.0, -400.0, 60.0]),
            crate::Mat4::IDENTITY,
        );
        let center_nozzle = make_box_mesh([-300.0, -40.0, 10.0], [50.0, 40.0, 50.0]);

        let ring_aabb = ring.compute_aabb();
        let noz_aabb = center_nozzle.compute_aabb();
        assert!(
            ring_aabb.intersects_with_clearance(&noz_aabb, 0.0),
            "前置条件：两者整体 AABB 必须重叠"
        );
        let d = mesh_pair_clearance_mm(&ring, &ring_aabb, &center_nozzle, &noz_aabb, 50.0);
        assert_eq!(
            d, None,
            "整体 AABB 重叠但实际实体相距 >= 350mm，绝不可误报碰撞"
        );
    }
}
