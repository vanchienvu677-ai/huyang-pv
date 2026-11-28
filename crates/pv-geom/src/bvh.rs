//! L0 轴对齐包围盒层次结构（BVH）与三角网格空间加速索引
//!
//! 借鉴 SolidCraft `geom::bvh` 架构：采用中心最长轴中位切分、4 图元紧凑叶节点，
//! 支持距离优先遍历与提前终止（早退剪枝），以及双树协同最小间距剪枝 (`visit_pairs`)，
//! 用于显著加速大型多孔管板/壳体射线拾取与三维网格最小净距计算。

use glam::Vec3;

use crate::{Aabb, CadMesh};

/// 每个叶节点最多容纳的图元数量
const LEAF_MAX_ITEMS: usize = 4;

/// BVH 扁平节点
#[derive(Debug, Clone, Copy)]
struct BvhNode {
    bounds: Aabb,
    /// `count > 0` 表示叶节点：对应 `order[first .. first + count]`；
    /// `count == 0` 表示内部节点：左右子节点下标为 `first` 与 `first + 1`。
    first: u32,
    count: u32,
}

/// 基于 AABB 数组的轻量级静态 BVH
#[derive(Debug, Clone, Default)]
pub struct Bvh {
    nodes: Vec<BvhNode>,
    order: Vec<u32>,
}

impl Bvh {
    /// 根据包围盒切片构造 BVH（自动忽略无效或含非有限坐标的包围盒）
    #[must_use]
    pub fn new(boxes: &[Aabb]) -> Self {
        let count = boxes.len().min(u32::MAX as usize);
        let mut order = Vec::with_capacity(count);
        for (i, b) in boxes.iter().take(count).enumerate() {
            if b.is_valid() && aabb_is_finite(b) {
                order.push(i as u32);
            }
        }
        if order.is_empty() {
            return Self::default();
        }

        let est_nodes = (order.len() / LEAF_MAX_ITEMS).saturating_mul(2).max(1);
        let mut nodes = Vec::with_capacity(est_nodes);
        nodes.push(BvhNode {
            bounds: Aabb::empty(),
            first: 0,
            count: 0,
        });

        let mut stack = Vec::with_capacity(64);
        stack.push((0usize, 0usize, order.len()));

        while let Some((node_idx, start, end)) = stack.pop() {
            let Some(span) = order.get_mut(start..end) else {
                continue;
            };
            let mut bounds = Aabb::empty();
            let mut centers = Aabb::empty();
            for &idx in span.iter() {
                if let Some(b) = boxes.get(idx as usize) {
                    bounds.union(b);
                    let c = b.center();
                    centers.expand_point([c.x, c.y, c.z]);
                }
            }

            let cx = centers.max[0] - centers.min[0];
            let cy = centers.max[1] - centers.min[1];
            let cz = centers.max[2] - centers.min[2];
            let (axis, extent) = if cx >= cy && cx >= cz {
                (0usize, cx)
            } else if cy >= cz {
                (1usize, cy)
            } else {
                (2usize, cz)
            };

            if span.len() <= LEAF_MAX_ITEMS || extent <= 0.0 || !extent.is_finite() {
                if let Some(node) = nodes.get_mut(node_idx) {
                    *node = BvhNode {
                        bounds,
                        first: start as u32,
                        count: span.len() as u32,
                    };
                }
                continue;
            }

            let mid = span.len() / 2;
            span.select_nth_unstable_by(mid, |&a, &b| {
                let ka = boxes
                    .get(a as usize)
                    .map_or(0.0, |bb| 0.5 * (bb.min[axis] + bb.max[axis]));
                let kb = boxes
                    .get(b as usize)
                    .map_or(0.0, |bb| 0.5 * (bb.min[axis] + bb.max[axis]));
                ka.total_cmp(&kb)
            });

            let left_idx = nodes.len();
            nodes.push(BvhNode {
                bounds: Aabb::empty(),
                first: 0,
                count: 0,
            });
            nodes.push(BvhNode {
                bounds: Aabb::empty(),
                first: 0,
                count: 0,
            });
            if let Some(node) = nodes.get_mut(node_idx) {
                *node = BvhNode {
                    bounds,
                    first: left_idx as u32,
                    count: 0,
                };
            }
            stack.push((left_idx, start, start + mid));
            stack.push((left_idx + 1, start + mid, end));
        }

        Self { nodes, order }
    }

    /// BVH 是否为空
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 根节点联合包围盒
    #[must_use]
    pub fn bounds(&self) -> Aabb {
        self.nodes.first().map_or(Aabb::empty(), |n| n.bounds)
    }

    /// 沿射线寻找最近命中图元（近子盒优先访问，超过当前最优距离 `max_t` 自动早退剪枝）
    pub fn nearest(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_t: f32,
        mut hit: impl FnMut(u32, f32) -> Option<f32>,
    ) -> Option<(f32, u32)> {
        if self.nodes.is_empty()
            || !origin.is_finite()
            || !dir.is_finite()
            || dir.length_squared() <= 1e-24
            || max_t.is_nan()
            || max_t <= 0.0
        {
            return None;
        }
        let inv_dir = Vec3::new(
            if dir.x.abs() >= 1e-12 {
                1.0 / dir.x
            } else {
                f32::INFINITY
            },
            if dir.y.abs() >= 1e-12 {
                1.0 / dir.y
            } else {
                f32::INFINITY
            },
            if dir.z.abs() >= 1e-12 {
                1.0 / dir.z
            } else {
                f32::INFINITY
            },
        );
        let root_node = self.nodes.first()?;
        let root_t = ray_aabb_t_min_with_inv(origin, dir, inv_dir, &root_node.bounds)?;
        let mut best_t = max_t;
        if root_t >= best_t {
            return None;
        }
        let mut best_idx: Option<u32> = None;

        let mut stack = Vec::with_capacity(64);
        stack.push((0usize, root_t));

        while let Some((node_idx, t_entry)) = stack.pop() {
            if t_entry >= best_t {
                continue;
            }
            let Some(node) = self.nodes.get(node_idx) else {
                continue;
            };
            if node.count > 0 {
                let start = node.first as usize;
                let end = start + node.count as usize;
                for &item_idx in self.order.get(start..end).unwrap_or(&[]) {
                    if let Some(t) = hit(item_idx, best_t)
                        && t.is_finite()
                        && t >= 0.0
                        && t < best_t
                    {
                        best_t = t;
                        best_idx = Some(item_idx);
                    }
                }
                continue;
            }

            let left = node.first as usize;
            let right = left + 1;
            let tl = self
                .nodes
                .get(left)
                .and_then(|n| ray_aabb_t_min_with_inv(origin, dir, inv_dir, &n.bounds))
                .filter(|&t| t < best_t);
            let tr = self
                .nodes
                .get(right)
                .and_then(|n| ray_aabb_t_min_with_inv(origin, dir, inv_dir, &n.bounds))
                .filter(|&t| t < best_t);

            // 近孩子最后压栈 -> 下次优先弹出
            match (tl, tr) {
                (Some(a), Some(b)) if a <= b => {
                    stack.push((right, b));
                    stack.push((left, a));
                }
                (Some(a), Some(b)) => {
                    stack.push((left, a));
                    stack.push((right, b));
                }
                (Some(a), None) => stack.push((left, a)),
                (None, Some(b)) => stack.push((right, b)),
                (None, None) => {}
            }
        }

        best_idx.map(|idx| (best_t, idx))
    }

    /// 双 BVH 协同遍历对撞（每当候选紧界收紧时动态跳过更远子树，优先探索质心距离近的节点对）
    pub fn visit_pairs(
        &self,
        other: &Bvh,
        mut enter: impl FnMut(&Aabb, &Aabb) -> bool,
        mut item: impl FnMut(u32, u32) -> bool,
    ) {
        if self.nodes.is_empty() || other.nodes.is_empty() {
            return;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push((0usize, 0usize));

        while let Some((i, j)) = stack.pop() {
            let (Some(a), Some(b)) = (self.nodes.get(i), other.nodes.get(j)) else {
                continue;
            };
            if !enter(&a.bounds, &b.bounds) {
                continue;
            }
            match (a.count > 0, b.count > 0) {
                (true, true) => {
                    let la = self
                        .order
                        .get(a.first as usize..a.first as usize + a.count as usize)
                        .unwrap_or(&[]);
                    let lb = other
                        .order
                        .get(b.first as usize..b.first as usize + b.count as usize)
                        .unwrap_or(&[]);
                    for &x in la {
                        for &y in lb {
                            if !item(x, y) {
                                return;
                            }
                        }
                    }
                }
                (leaf_a, leaf_b) => {
                    let split_a = !leaf_a && (leaf_b || a.bounds.diagonal() >= b.bounds.diagonal());
                    let (p, q) = if split_a {
                        ((a.first as usize, j), (a.first as usize + 1, j))
                    } else {
                        ((i, b.first as usize), (i, b.first as usize + 1))
                    };
                    let gap_sq = |(x, y): (usize, usize)| -> f32 {
                        match (self.nodes.get(x), other.nodes.get(y)) {
                            (Some(nx), Some(ny)) => {
                                nx.bounds.center().distance_squared(ny.bounds.center())
                            }
                            _ => f32::INFINITY,
                        }
                    };
                    if gap_sq(p) <= gap_sq(q) {
                        stack.push(q);
                        stack.push(p);
                    } else {
                        stack.push(p);
                        stack.push(q);
                    }
                }
            }
        }
    }
}

/// 基于 `CadMesh` 三角形的局部 BVH 索引
#[derive(Debug, Clone, Default)]
pub struct MeshBvh {
    bvh: Bvh,
}

impl MeshBvh {
    /// 从三角网格惰性构建三角形 BVH
    #[must_use]
    pub fn from_mesh(mesh: &CadMesh) -> Self {
        let tri_chunks = mesh.indices.as_chunks::<3>().0;
        if tri_chunks.is_empty() {
            return Self::default();
        }
        let mut boxes = Vec::with_capacity(tri_chunks.len());
        let verts = &mesh.vertices;
        for tri in tri_chunks {
            if let (Some(v0), Some(v1), Some(v2)) = (
                verts.get(tri[0] as usize),
                verts.get(tri[1] as usize),
                verts.get(tri[2] as usize),
            ) {
                let mut b = Aabb::empty();
                b.expand_point(v0.position);
                b.expand_point(v1.position);
                b.expand_point(v2.position);
                // 给平面薄盒增加极微膨胀，避免轴对齐面射线因浮点舍入丢弃
                let pad = 1e-4_f32;
                b.min[0] -= pad;
                b.min[1] -= pad;
                b.min[2] -= pad;
                b.max[0] += pad;
                b.max[1] += pad;
                b.max[2] += pad;
                boxes.push(b);
            } else {
                boxes.push(Aabb::empty());
            }
        }
        Self {
            bvh: Bvh::new(&boxes),
        }
    }

    /// 获取内部底层 BVH 引用
    #[must_use]
    pub fn raw(&self) -> &Bvh {
        &self.bvh
    }
}

/// 快速计算射线与 AABB 相交进入距离 `t_min`（不相交或在射线负方向返回 `None`）
#[must_use]
pub fn ray_intersects_aabb_t_min(origin: Vec3, dir: Vec3, aabb: &Aabb) -> Option<f32> {
    if !aabb.is_valid() {
        return None;
    }
    let inv_dir = Vec3::new(
        if dir.x.abs() >= 1e-12 {
            1.0 / dir.x
        } else {
            f32::INFINITY
        },
        if dir.y.abs() >= 1e-12 {
            1.0 / dir.y
        } else {
            f32::INFINITY
        },
        if dir.z.abs() >= 1e-12 {
            1.0 / dir.z
        } else {
            f32::INFINITY
        },
    );
    ray_aabb_t_min_with_inv(origin, dir, inv_dir, aabb)
}

#[inline]
fn ray_aabb_t_min_with_inv(origin: Vec3, dir: Vec3, inv_dir: Vec3, aabb: &Aabb) -> Option<f32> {
    let mut tmin = 0.0_f32;
    let mut tmax = f32::INFINITY;
    for i in 0..3 {
        let o = origin[i];
        let d = dir[i];
        if d.abs() < 1e-12 {
            if o < aabb.min[i] || o > aabb.max[i] {
                return None;
            }
        } else {
            let inv = inv_dir[i];
            let mut t1 = (aabb.min[i] - o) * inv;
            let mut t2 = (aabb.max[i] - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    (tmax >= 0.0).then_some(tmin)
}

#[inline]
fn aabb_is_finite(b: &Aabb) -> bool {
    b.min.iter().all(|v| v.is_finite()) && b.max.iter().all(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshVertex;

    fn make_box(cx: f32, cy: f32, cz: f32, half: f32) -> Aabb {
        Aabb {
            min: [cx - half, cy - half, cz - half],
            max: [cx + half, cy + half, cz + half],
        }
    }

    #[test]
    fn empty_bvh_and_invalid_rays_behave_safely() {
        let empty = Bvh::new(&[]);
        assert!(empty.nodes.is_empty());
        assert!(
            empty
                .nearest(Vec3::ZERO, Vec3::X, 1e6, |_, _| Some(1.0))
                .is_none()
        );

        let mut pair_calls = 0usize;
        empty.visit_pairs(
            &Bvh::new(&[make_box(0.0, 0.0, 0.0, 1.0)]),
            |_, _| true,
            |_, _| {
                pair_calls += 1;
                true
            },
        );
        assert_eq!(pair_calls, 0);

        let one = Bvh::new(&[make_box(10.0, 0.0, 0.0, 1.0)]);
        assert!(
            one.nearest(Vec3::NAN, Vec3::X, 1e6, |_, _| Some(1.0))
                .is_none()
        );
        assert!(
            one.nearest(Vec3::ZERO, Vec3::INFINITY, 1e6, |_, _| Some(1.0))
                .is_none()
        );
        assert!(
            one.nearest(Vec3::ZERO, Vec3::NEG_X, 1e6, |_, _| Some(1.0))
                .is_none()
        );
    }

    #[test]
    fn bvh_nearest_matches_exhaustive_scan_and_prunes() {
        let mut boxes = Vec::with_capacity(120);
        for i in 0..120_u32 {
            let x = (i as f32) * 3.0 - 150.0;
            let y = ((i * 7) % 13) as f32 - 6.0;
            let z = ((i * 11) % 9) as f32 - 4.0;
            boxes.push(make_box(x, y, z, 0.8));
        }
        let bvh = Bvh::new(&boxes);
        let origin = Vec3::new(-200.0, 0.0, 0.0);
        let dir = Vec3::X;

        let mut bvh_hit_checks = 0usize;
        let got = bvh.nearest(origin, dir, f32::INFINITY, |idx, best_t| {
            bvh_hit_checks += 1;
            ray_intersects_aabb_t_min(origin, dir, &boxes[idx as usize]).filter(|&t| t < best_t)
        });

        let expected = boxes
            .iter()
            .enumerate()
            .filter_map(|(i, b)| ray_intersects_aabb_t_min(origin, dir, b).map(|t| (t, i as u32)))
            .min_by(|a, b| a.0.total_cmp(&b.0));

        assert_eq!(got, expected);
        assert!(got.is_some());
        assert!(
            bvh_hit_checks < boxes.len(),
            "BVH 应裁剪掉远距离无关节点: checked={bvh_hit_checks}"
        );
    }

    #[test]
    fn bvh_visit_pairs_finds_closest_pair_with_tightening() {
        fn aabb_dist_sq(a: &Aabb, b: &Aabb) -> f32 {
            let mut sum = 0.0_f32;
            for axis in 0..3 {
                let d = if a.max[axis] < b.min[axis] {
                    b.min[axis] - a.max[axis]
                } else if b.max[axis] < a.min[axis] {
                    a.min[axis] - b.max[axis]
                } else {
                    0.0
                };
                sum += d * d;
            }
            sum
        }

        let a_boxes: Vec<Aabb> = (0..64)
            .map(|i| make_box((i as f32) * 10.0, 0.0, 0.0, 1.0))
            .collect();
        let b_boxes: Vec<Aabb> = (0..64)
            .map(|i| make_box((i as f32) * 10.0, 5.0 + ((i % 7) as f32) * 4.0, 0.0, 1.0))
            .collect();
        // 在第 23 对设置严格更近的小间隙 (gap = 2.5 - 1 - 1 = 0.5)
        let mut b_mod = b_boxes;
        b_mod[23] = make_box(230.0, 2.5, 0.0, 1.0);

        let bvh_a = Bvh::new(&a_boxes);
        let bvh_b = Bvh::new(&b_mod);

        let best_sq = std::cell::Cell::new(f32::INFINITY);
        let mut best_pair = (u32::MAX, u32::MAX);
        let mut leaf_pairs = 0usize;
        bvh_a.visit_pairs(
            &bvh_b,
            |ba, bb| aabb_dist_sq(ba, bb) < best_sq.get(),
            |ia, ib| {
                leaf_pairs += 1;
                let d2 = aabb_dist_sq(&a_boxes[ia as usize], &b_mod[ib as usize]);
                if d2 < best_sq.get() {
                    best_sq.set(d2);
                    best_pair = (ia, ib);
                }
                true
            },
        );
        assert_eq!(best_pair, (23, 23));
        assert!((best_sq.get() - 0.25).abs() < 1e-4);
        assert!(
            leaf_pairs < 64 * 64,
            "双树协同剪枝应跳过绝大部分远距离对: leaf_pairs={leaf_pairs}"
        );
    }

    #[test]
    fn mesh_bvh_handles_flat_axis_aligned_and_degenerate_indices() {
        let mesh = CadMesh {
            vertices: vec![
                MeshVertex {
                    position: [5.0, -2.0, -2.0],
                    normal: [1.0, 0.0, 0.0],
                },
                MeshVertex {
                    position: [5.0, 2.0, -2.0],
                    normal: [1.0, 0.0, 0.0],
                },
                MeshVertex {
                    position: [5.0, 0.0, 2.0],
                    normal: [1.0, 0.0, 0.0],
                },
            ],
            indices: vec![0, 1, 2, 0, 1, 999],
            ..Default::default()
        };
        let mbvh = MeshBvh::from_mesh(&mesh);
        let hit = mbvh
            .raw()
            .nearest(Vec3::new(0.0, 0.0, 0.0), Vec3::X, 100.0, |idx, _| {
                Some(5.0 + idx as f32)
            });
        assert_eq!(hit, Some((5.0, 0)));

        // 退化零方向、NaN max_t 与非正 max_t 均安全返回 None，同时支持 f32::INFINITY 初值
        assert_eq!(
            mbvh.raw()
                .nearest(Vec3::ZERO, Vec3::ZERO, 100.0, |_, _| Some(1.0)),
            None
        );
        assert_eq!(
            mbvh.raw()
                .nearest(Vec3::ZERO, Vec3::X, f32::NAN, |_, _| Some(1.0)),
            None
        );
        assert_eq!(
            mbvh.raw()
                .nearest(Vec3::ZERO, Vec3::X, 0.0, |_, _| Some(1.0)),
            None
        );
        assert_eq!(
            mbvh.raw()
                .nearest(Vec3::ZERO, Vec3::X, f32::INFINITY, |idx, _| Some(
                    5.0 + idx as f32
                )),
            Some((5.0, 0))
        );
        // 回调若返回负数或 NaN，必须被安全忽略，不能污染最近命中结果
        assert_eq!(
            mbvh.raw().nearest(Vec3::ZERO, Vec3::X, 100.0, |idx, _| {
                if idx == 0 { Some(-3.0) } else { Some(f32::NAN) }
            }),
            None
        );
        // 含两个有效三角形的 BVH：第一个回调返回负数、第二个返回合法正距时，忽略负数并返回第二个
        let two_tri_mesh = CadMesh {
            vertices: vec![
                MeshVertex {
                    position: [5.0, -2.0, -2.0],
                    normal: [1.0, 0.0, 0.0],
                },
                MeshVertex {
                    position: [5.0, 2.0, -2.0],
                    normal: [1.0, 0.0, 0.0],
                },
                MeshVertex {
                    position: [5.0, 0.0, 2.0],
                    normal: [1.0, 0.0, 0.0],
                },
            ],
            indices: vec![0, 1, 2, 0, 1, 2],
            ..Default::default()
        };
        let mbvh2 = MeshBvh::from_mesh(&two_tri_mesh);
        assert_eq!(
            mbvh2.raw().nearest(Vec3::ZERO, Vec3::X, 100.0, |idx, _| {
                if idx == 0 { Some(-1.0) } else { Some(6.0) }
            }),
            Some((6.0, 1))
        );
    }
}
