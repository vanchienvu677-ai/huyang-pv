//! 射线拾取（Möller–Trumbore + 三向剖切/爆炸）与三维净距干涉自检

use crate::{ClashAlert, EvaluatedScene, RenderPart};
use glam::{Mat4, Vec3};
use pv_geom::{Aabb, MeshBvh, SharedInstances, SharedMesh, ray_intersects_aabb_t_min};
use pv_model::NodeId;
use pv_standards::tsg21_chart;

/// 射线拾取命中结果
#[derive(Debug, Clone, Copy)]
pub struct RayHit {
    /// 命中的构件节点 ID
    pub node_id: NodeId,
    /// 射线距离参数 t（mm）
    pub distance_mm: f32,
    /// 世界空间精确命中点（mm，供两点测量）
    pub point_mm: Vec3,
}

/// 简化 TSG 21 划类提示（介质组未知，按图 A-1/A-2 双组并列快速提示）。
/// 分界真源：`pv_standards::tsg21_chart`（2026-11-30 官方 PDF 数字化定版）；
/// 正式划类以 pv-calc `Tsg21Classifier` 逐腔查图为准。
pub(crate) fn classify_tsg21(p_mpa: f64, v_m3: f64) -> String {
    if p_mpa < 0.1 || v_m3 < 0.03 {
        return "非监检范围（常压/微型）".to_string();
    }
    format!(
        "划类参考:Ⅰ组介质{} Ⅱ组介质{}(图A-1/A-2)",
        tsg21_chart::category_group1_name(p_mpa, v_m3),
        tsg21_chart::category_group2_name(p_mpa, v_m3),
    )
}

/// 管口 / 鞍座 / 平台 / 螺旋盘梯 / 吊耳 / 内件三维安全净距与干涉检查
///
/// 对标 SolidCraft `inspect.interference` 调度思路：
/// 1. 纳入外部件与典型内件（折流板、支持板、分布器、搅拌装置）；
/// 2. 采用 X 轴 Sort-and-Sweep 扫掠线加速 AABB 剪枝（提前 `break` 避免无谓 `O(n²)` 枚举）；
/// 3. 候选对 ≥ 4 对时启用 `std::thread::scope` 多线程并发测距，并按确定性序号输出告警。
pub(crate) fn detect_nozzle_clearances(parts: &[RenderPart]) -> Vec<ClashAlert> {
    let is_platform = |p: &RenderPart| p.type_label == "塔器平台" || p.type_label == "卧式平台";
    let is_ladder = |p: &RenderPart| p.type_label == "螺旋盘梯" || p.type_label == "直梯";
    let is_lug = |p: &RenderPart| p.type_label.contains("吊耳") || p.type_label.contains("轴耳");
    let is_internal = |p: &RenderPart| {
        p.type_label.contains("折流板")
            || p.type_label.contains("支持板")
            || p.type_label.contains("分布器")
            || p.type_label.contains("搅拌")
    };
    let is_external = |p: &RenderPart| {
        p.nozzle_label.is_some()
            || p.type_label == "鞍座"
            || is_platform(p)
            || is_ladder(p)
            || is_lug(p)
    };

    // 保留原顺序序号，按 AABB min_x 升序做 Sort-and-Sweep 扫掠剪枝
    let mut targets: Vec<(usize, &RenderPart, bool)> = parts
        .iter()
        .enumerate()
        .filter_map(|(orig_idx, p)| {
            if is_external(p) {
                Some((orig_idx, p, false))
            } else if is_internal(p) {
                Some((orig_idx, p, true))
            } else {
                None
            }
        })
        .collect();
    if targets.len() < 2 {
        return Vec::new();
    }
    targets.sort_by(|a, b| {
        a.1.aabb.min[0]
            .total_cmp(&b.1.aabb.min[0])
            .then_with(|| a.0.cmp(&b.0))
    });

    // (sort_key, a, b, hard_only)：外部对检查 50mm 净距，涉及内件只检真硬干涉(<=0.5mm)避免贴壁误报
    let mut candidates: Vec<(usize, &RenderPart, &RenderPart, bool)> = Vec::new();
    let max_clearance = 50.0_f32;

    for i in 0..targets.len() {
        let (orig_i, a, a_int) = targets[i];
        let a_max_x = a.aabb.max[0] + max_clearance;
        for j in (i + 1)..targets.len() {
            let (orig_j, b, b_int) = targets[j];
            if b.aabb.min[0] > a_max_x {
                // Sort-and-Sweep：后续零件 min_x 必均大于 a_max_x，安全终止内层扫描
                break;
            }
            if a.node_id == b.node_id {
                continue;
            }
            // 两只都是内件时不查彼此（折流板组、搅拌组件内部结构由专用规则保证）
            if a_int && b_int {
                continue;
            }
            let is_normal_access_join = (is_platform(a) && is_ladder(b))
                || (is_ladder(a) && is_platform(b))
                || (is_platform(a) && is_platform(b))
                || (is_ladder(a) && is_ladder(b));
            if is_normal_access_join {
                continue;
            }
            let hard_only = a_int || b_int;
            // 若涉内件，只检管口内伸与内件硬碰撞（鞍座/平台/梯子在壳体外不与内件冲突，跳过）
            if hard_only
                && ((a_int && b.nozzle_label.is_none()) || (b_int && a.nozzle_label.is_none()))
            {
                continue;
            }
            let threshold = if hard_only { 1.0 } else { max_clearance };
            if !a.aabb.intersects_with_clearance(&b.aabb, threshold) {
                continue;
            }
            let order_key = orig_i.min(orig_j) * parts.len() + orig_i.max(orig_j);
            let (first, second) = if orig_i <= orig_j { (a, b) } else { (b, a) };
            candidates.push((order_key, first, second, hard_only));
        }
    }

    if candidates.is_empty() {
        return Vec::new();
    }

    let eval_pair = |&(order_key, a, b, hard_only): &(usize, &RenderPart, &RenderPart, bool)| -> Option<(usize, ClashAlert)> {
        let threshold = if hard_only { 1.0 } else { max_clearance };
        let dist_mm = pv_geom::mesh_pair_clearance_mm(&a.mesh, &a.aabb, &b.mesh, &b.aabb, threshold)?;
        if dist_mm <= 0.5 {
            Some((
                order_key,
                ClashAlert {
                    part_a: a.name.clone(),
                    part_b: b.name.clone(),
                    message: format!("{} 与 {} 存在三维实体干涉", a.name, b.name),
                    is_hard_clash: true,
                },
            ))
        } else if !hard_only {
            Some((
                order_key,
                ClashAlert {
                    part_a: a.name.clone(),
                    part_b: b.name.clone(),
                    message: format!(
                        "{} 与 {} 实测最小净距 {:.1}mm（不足 50mm，扳手/焊缝/梯子避让提醒）",
                        a.name, b.name, dist_mm
                    ),
                    is_hard_clash: false,
                },
            ))
        } else {
            None
        }
    };

    let mut out: Vec<(usize, ClashAlert)> = if candidates.len() >= 4 {
        let workers = std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(4)
            .min(candidates.len())
            .clamp(1, 8);
        let chunk_size = candidates.len().div_ceil(workers);
        let mut results = Vec::new();
        std::thread::scope(|scope| {
            let handles: Vec<_> = candidates
                .chunks(chunk_size)
                .map(|chunk| {
                    scope.spawn(move || chunk.iter().filter_map(eval_pair).collect::<Vec<_>>())
                })
                .collect();
            for h in handles {
                if let Ok(mut chunk_res) = h.join() {
                    results.append(&mut chunk_res);
                }
            }
        });
        results
    } else {
        candidates.iter().filter_map(eval_pair).collect()
    };

    out.sort_by_key(|(k, _)| *k);
    out.into_iter().map(|(_, alert)| alert).collect()
}

/// CPU 射线拾取（支持爆炸偏移、管束独立抽芯与单轴剖切面剔除）
#[must_use]
pub fn pick_ray(
    scene: &EvaluatedScene,
    ray_origin: Vec3,
    ray_dir: Vec3,
    explode_factor: f32,
    bundle_pull_factor: f32,
    clip_plane: Option<(usize, f32)>,
) -> Option<RayHit> {
    let mut planes = [None; 3];
    if let Some((axis, cut_val)) = clip_plane
        && axis < 3
    {
        planes[axis] = Some((cut_val, false));
    }
    pick_ray_multi_clip(
        scene,
        ray_origin,
        ray_dir,
        explode_factor,
        bundle_pull_factor,
        planes,
    )
}

/// CPU 射线拾取（支持爆炸偏移、管束独立抽芯与 X/Y/Z 独立三向正反向剖切剔除）
///
/// `clip_planes[axis] = Some((cut_val, invert))`：
/// - `invert == false`：剔除 `coord > cut_val`
/// - `invert == true`：剔除 `coord < cut_val`
#[must_use]
pub fn pick_ray_multi_clip(
    scene: &EvaluatedScene,
    ray_origin: Vec3,
    ray_dir: Vec3,
    explode_factor: f32,
    bundle_pull_factor: f32,
    clip_planes: [Option<(f32, bool)>; 3],
) -> Option<RayHit> {
    let mut eqs = Vec::with_capacity(3);
    for (axis, plane) in clip_planes.iter().enumerate() {
        if let Some((cut_val, invert)) = *plane {
            let mut eq = [0.0_f32; 4];
            if invert {
                eq[axis] = -1.0;
                eq[3] = -cut_val;
            } else {
                eq[axis] = 1.0;
                eq[3] = cut_val;
            }
            eqs.push(eq);
        }
    }
    pick_ray_with_clip_equations(
        scene,
        ray_origin,
        ray_dir,
        explode_factor,
        bundle_pull_factor,
        &eqs,
    )
}

/// 拾取同源过滤条件（与 GPU 渲染管线共享隔离隐藏、紧固件/垫片显隐、分阶段爆炸与管束抽芯语义）
#[derive(Debug, Clone)]
pub struct PickFilter<'a> {
    /// 若为 `Some(targets)`，仅允许拾取 `targets` 内的节点（对应 `IsolateMode::Hidden`）
    pub isolate_visible_nodes: Option<&'a [NodeId]>,
    /// 是否可拾取紧固件与密封垫片
    pub show_fasteners_gaskets: bool,
    /// 各装配阶段（0..=4）的有效爆炸展开因子
    pub explode_factors_by_stage: [f32; 5],
    /// 有效管束抽芯因子
    pub bundle_pull_factor: f32,
}

impl Default for PickFilter<'_> {
    fn default() -> Self {
        Self::uniform(0.0, 0.0)
    }
}

impl<'a> PickFilter<'a> {
    /// 构造全阶段统一爆炸因子的默认拾取过滤器
    #[must_use]
    pub const fn uniform(explode_factor: f32, bundle_pull_factor: f32) -> Self {
        Self {
            isolate_visible_nodes: None,
            show_fasteners_gaskets: true,
            explode_factors_by_stage: [explode_factor; 5],
            bundle_pull_factor,
        }
    }

    #[inline]
    fn allows_node(&self, node_id: NodeId) -> bool {
        match self.isolate_visible_nodes {
            Some(targets) => targets.contains(&node_id),
            None => true,
        }
    }

    #[inline]
    fn explode_for_stage(&self, stage: u8) -> f32 {
        self.explode_factors_by_stage[usize::from(stage.min(4))]
    }
}

#[inline]
fn is_gasket_part(part: &RenderPart) -> bool {
    part.sub_part_key.as_deref() == Some("垫片")
        || matches!(part.type_label.as_str(), "垫片" | "密封垫片")
}

/// 与 `pv_viewport::part_assembly_stage` 保持同源的装配阶段归属判定
#[inline]
fn infer_part_assembly_stage(type_label: &str, is_shell: bool) -> u8 {
    if type_label == "法兰紧固件" {
        3
    } else if matches!(type_label, "补强圈" | "管口法兰" | "人孔法兰")
        || type_label.contains("接管")
        || type_label.contains("人孔")
        || type_label.contains("手孔")
        || type_label.contains("视镜")
        || type_label.contains("液位")
        || type_label.contains("平台")
        || type_label.contains("梯")
        || type_label.contains("吊耳")
    {
        4
    } else if type_label.contains("管束") || type_label.contains("管板") {
        1
    } else if type_label.contains("法兰")
        || type_label.contains("垫片")
        || type_label.contains("封头")
        || type_label.contains("锥壳")
        || type_label.contains("平盖")
        || type_label.contains("球壳")
    {
        2
    } else if is_shell
        || type_label.contains("鞍座")
        || type_label.contains("筒体")
        || type_label.contains("裙座")
    {
        0
    } else {
        4
    }
}

/// CPU 射线拾取（支持最多 6 个任意法向剖切面 `[nx, ny, nz, d]`，约定 `dot(n, p) > d` 被剖除）
#[must_use]
pub fn pick_ray_with_clip_equations(
    scene: &EvaluatedScene,
    ray_origin: Vec3,
    ray_dir: Vec3,
    explode_factor: f32,
    bundle_pull_factor: f32,
    clip_equations: &[[f32; 4]],
) -> Option<RayHit> {
    let filter = PickFilter::uniform(explode_factor, bundle_pull_factor);
    pick_ray_with_filter(scene, ray_origin, ray_dir, clip_equations, &filter)
}

/// CPU 射线拾取（支持 `PickFilter` 与渲染管线同源过滤及最多 6 个任意法向剖切面）
#[must_use]
pub fn pick_ray_with_filter(
    scene: &EvaluatedScene,
    ray_origin: Vec3,
    ray_dir: Vec3,
    clip_equations: &[[f32; 4]],
    filter: &PickFilter<'_>,
) -> Option<RayHit> {
    let dir = ray_dir.normalize_or_zero();
    if dir.length_squared() < 1e-8 {
        return None;
    }

    let mut best: Option<RayHit> = None;

    // 1. 普通网格按 AABB 射线进入距离从近到远排序，命中更近者后立即对更远部件早退剪枝
    let mut cand_parts: Vec<(f32, usize, Vec3)> = Vec::with_capacity(scene.parts.len());
    for (idx, part) in scene.parts.iter().enumerate() {
        if !part.visual.visible
            || !filter.allows_node(part.node_id)
            || (!filter.show_fasteners_gaskets && is_gasket_part(part))
        {
            continue;
        }
        let stage = infer_part_assembly_stage(&part.type_label, part.is_shell);
        let offset = part.explode_offset_mm * filter.explode_for_stage(stage)
            + part.bundle_pull_offset_mm * filter.bundle_pull_factor;
        let shifted_aabb = Aabb {
            min: [
                part.aabb.min[0] + offset.x,
                part.aabb.min[1] + offset.y,
                part.aabb.min[2] + offset.z,
            ],
            max: [
                part.aabb.max[0] + offset.x,
                part.aabb.max[1] + offset.y,
                part.aabb.max[2] + offset.z,
            ],
        };
        if let Some(t_enter) = ray_intersects_aabb_t_min(ray_origin, dir, &shifted_aabb) {
            cand_parts.push((t_enter, idx, offset));
        }
    }
    cand_parts.sort_by(|a, b| a.0.total_cmp(&b.0));

    for (t_enter, part_idx, offset) in cand_parts {
        let best_t = best.map_or(f32::INFINITY, |b| b.distance_mm);
        if t_enter >= best_t {
            break;
        }
        let Some(part) = scene.parts.get(part_idx) else {
            continue;
        };
        let verts = &part.mesh.vertices;
        let tri_chunks = part.mesh.indices.as_chunks::<3>().0;
        let local_origin = ray_origin - offset;
        if tri_chunks.len() >= 48 {
            let bvh: &MeshBvh = part.mesh.bvh();
            let _ = bvh
                .raw()
                .nearest(local_origin, dir, best_t, |tri_idx, max_t| {
                    let tri = tri_chunks.get(tri_idx as usize)?;
                    let (v0, v1, v2) = (
                        verts.get(tri[0] as usize)?,
                        verts.get(tri[1] as usize)?,
                        verts.get(tri[2] as usize)?,
                    );
                    let t = ray_triangle_intersect(
                        local_origin,
                        dir,
                        Vec3::from(v0.position),
                        Vec3::from(v1.position),
                        Vec3::from(v2.position),
                    )?;
                    if t >= max_t {
                        return None;
                    }
                    let hit_pt = ray_origin + dir * t;
                    if is_point_clipped(hit_pt, clip_equations) {
                        return None;
                    }
                    if best.is_none_or(|b| t < b.distance_mm) {
                        best = Some(RayHit {
                            node_id: part.node_id,
                            distance_mm: t,
                            point_mm: hit_pt,
                        });
                    }
                    Some(t)
                });
        } else {
            for tri in tri_chunks {
                let (Some(v0), Some(v1), Some(v2)) = (
                    verts.get(tri[0] as usize),
                    verts.get(tri[1] as usize),
                    verts.get(tri[2] as usize),
                ) else {
                    continue;
                };
                if let Some(t) = ray_triangle_intersect(
                    local_origin,
                    dir,
                    Vec3::from(v0.position),
                    Vec3::from(v1.position),
                    Vec3::from(v2.position),
                ) && best.is_none_or(|b| t < b.distance_mm)
                {
                    let hit_pt = ray_origin + dir * t;
                    if !is_point_clipped(hit_pt, clip_equations) {
                        best = Some(RayHit {
                            node_id: part.node_id,
                            distance_mm: t,
                            point_mm: hit_pt,
                        });
                    }
                }
            }
        }
    }

    for batch in &scene.instanced_batches {
        if !batch.visible || batch.instances.is_empty() || !filter.allows_node(batch.node_id) {
            continue;
        }
        let offset = batch.explode_offset_mm * filter.explode_for_stage(1)
            + batch.bundle_pull_offset_mm * filter.bundle_pull_factor;
        pick_instanced_mesh(
            batch.node_id,
            &batch.unit_mesh,
            &batch.instances,
            &batch.aabb,
            offset,
            ray_origin,
            dir,
            clip_equations,
            &mut best,
        );
    }

    if filter.show_fasteners_gaskets {
        for batch in &scene.instanced_fasteners {
            if !batch.visible || batch.instances.is_empty() || !filter.allows_node(batch.node_id) {
                continue;
            }
            let offset = batch.explode_offset_mm * filter.explode_for_stage(batch.assembly_stage);
            pick_instanced_mesh(
                batch.node_id,
                &batch.unit_mesh,
                &batch.instances,
                &batch.aabb,
                offset,
                ray_origin,
                dir,
                clip_equations,
                &mut best,
            );
        }
    }

    best
}

fn is_point_clipped(hit_pt: Vec3, clip_equations: &[[f32; 4]]) -> bool {
    clip_equations.iter().any(|eq| {
        let n = Vec3::new(eq[0], eq[1], eq[2]);
        n.length_squared() > 0.25 && n.dot(hit_pt) > eq[3]
    })
}

fn pick_instanced_mesh(
    node_id: NodeId,
    unit_mesh: &SharedMesh,
    instances: &SharedInstances,
    batch_aabb: &Aabb,
    offset: Vec3,
    ray_origin: Vec3,
    dir: Vec3,
    clip_equations: &[[f32; 4]],
    best: &mut Option<RayHit>,
) {
    let shifted_aabb = Aabb {
        min: [
            batch_aabb.min[0] + offset.x,
            batch_aabb.min[1] + offset.y,
            batch_aabb.min[2] + offset.z,
        ],
        max: [
            batch_aabb.max[0] + offset.x,
            batch_aabb.max[1] + offset.y,
            batch_aabb.max[2] + offset.z,
        ],
    };
    let best_t = best.map_or(f32::INFINITY, |b| b.distance_mm);
    let Some(batch_enter) = ray_intersects_aabb_t_min(ray_origin, dir, &shifted_aabb) else {
        return;
    };
    if batch_enter >= best_t {
        return;
    }

    // 复用惰性缓存的实例级 BVH 与单位网格 BVH，2 万管拾取严格 O(log N)
    let unit_aabb = unit_mesh.cached_aabb();
    let verts = &unit_mesh.vertices;
    let tri_chunks = unit_mesh.indices.as_chunks::<3>().0;
    let use_unit_bvh = tri_chunks.len() >= 48;
    let unit_bvh = use_unit_bvh.then(|| unit_mesh.bvh());
    let ray_no_offset = ray_origin - offset;

    let test_instance = |inst_idx: usize, cur_best: f32| -> Option<RayHit> {
        let inst = instances.get(inst_idx)?;
        let model = Mat4::from_cols_array_2d(&inst.model);
        if model.determinant().abs() < 1e-8 {
            return None;
        }
        let inv = model.inverse();
        let local_origin = inv.transform_point3(ray_no_offset);
        let local_dir_raw = inv.transform_vector3(dir);
        let local_dir_len = local_dir_raw.length();
        if !local_dir_len.is_finite() || local_dir_len <= 1e-12 {
            return None;
        }
        let inv_local_len = 1.0 / local_dir_len;
        // 严格归一化局部射线方向，消除极端非均匀缩放（如 R=10mm, L=10000mm 管束）导致的行列式/平行门槛退化
        let local_dir = local_dir_raw * inv_local_len;
        let max_t_local = if cur_best.is_finite() {
            cur_best * local_dir_len
        } else {
            f32::INFINITY
        };
        let min_t_local = (1e-3 * local_dir_len).max(1e-7);
        let mut hit_found: Option<RayHit> = None;
        if let Some(bvh) = unit_bvh {
            let _ = bvh
                .raw()
                .nearest(local_origin, local_dir, max_t_local, |tri_idx, max_t| {
                    let tri = tri_chunks.get(tri_idx as usize)?;
                    let (v0, v1, v2) = (
                        verts.get(tri[0] as usize)?,
                        verts.get(tri[1] as usize)?,
                        verts.get(tri[2] as usize)?,
                    );
                    let t_local = ray_triangle_intersect_with_min_t(
                        local_origin,
                        local_dir,
                        Vec3::from(v0.position),
                        Vec3::from(v1.position),
                        Vec3::from(v2.position),
                        min_t_local,
                    )?;
                    if t_local >= max_t {
                        return None;
                    }
                    let t_world = t_local * inv_local_len;
                    if t_world <= 1e-3 || t_world >= cur_best {
                        return None;
                    }
                    let hit_pt = ray_origin + dir * t_world;
                    if is_point_clipped(hit_pt, clip_equations) {
                        return None;
                    }
                    if hit_found.is_none_or(|h| t_world < h.distance_mm) {
                        hit_found = Some(RayHit {
                            node_id,
                            distance_mm: t_world,
                            point_mm: hit_pt,
                        });
                    }
                    Some(t_local)
                });
        } else {
            if !ray_intersects_aabb(local_origin, local_dir, &unit_aabb) {
                return None;
            }
            let mut local_best = max_t_local;
            for tri in tri_chunks {
                let (Some(v0), Some(v1), Some(v2)) = (
                    verts.get(tri[0] as usize),
                    verts.get(tri[1] as usize),
                    verts.get(tri[2] as usize),
                ) else {
                    continue;
                };
                if let Some(t_local) = ray_triangle_intersect_with_min_t(
                    local_origin,
                    local_dir,
                    Vec3::from(v0.position),
                    Vec3::from(v1.position),
                    Vec3::from(v2.position),
                    min_t_local,
                ) && t_local < local_best
                {
                    let t_world = t_local * inv_local_len;
                    if t_world <= 1e-3 || t_world >= cur_best {
                        continue;
                    }
                    let hit_pt = ray_origin + dir * t_world;
                    if !is_point_clipped(hit_pt, clip_equations) {
                        local_best = t_local;
                        hit_found = Some(RayHit {
                            node_id,
                            distance_mm: t_world,
                            point_mm: hit_pt,
                        });
                    }
                }
            }
        }
        hit_found
    };

    if instances.len() >= 16 {
        let inst_bvh = instances.instance_bvh(&unit_aabb);
        let _ = inst_bvh.nearest(ray_no_offset, dir, best_t, |inst_idx, cur_best| {
            let hit = test_instance(inst_idx as usize, cur_best)?;
            if best.is_none_or(|b| hit.distance_mm < b.distance_mm) {
                *best = Some(hit);
            }
            Some(hit.distance_mm)
        });
    } else {
        let world_aabbs = instances.world_aabbs(&unit_aabb);
        for (inst_idx, wb) in world_aabbs.iter().enumerate() {
            let cur_best = best.map_or(f32::INFINITY, |b| b.distance_mm);
            if ray_intersects_aabb_t_min(ray_no_offset, dir, wb).is_some_and(|t| t < cur_best)
                && let Some(hit) = test_instance(inst_idx, cur_best)
                && best.is_none_or(|b| hit.distance_mm < b.distance_mm)
            {
                *best = Some(hit);
            }
        }
    }
}

fn ray_intersects_aabb(origin: Vec3, dir: Vec3, aabb: &Aabb) -> bool {
    let mut tmin = f32::NEG_INFINITY;
    let mut tmax = f32::INFINITY;
    for i in 0..3 {
        let o = origin[i];
        let d = dir[i];
        if d.abs() < 1e-8 {
            if o < aabb.min[i] || o > aabb.max[i] {
                return false;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (aabb.min[i] - o) * inv;
            let mut t2 = (aabb.max[i] - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return false;
            }
        }
    }
    tmax >= 0.0
}

fn ray_triangle_intersect(origin: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    ray_triangle_intersect_with_min_t(origin, dir, v0, v1, v2, 1e-3)
}

fn ray_triangle_intersect_with_min_t(
    origin: Vec3,
    dir: Vec3,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    min_t: f32,
) -> Option<f32> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-6 {
        return None;
    }
    let f = 1.0 / a;
    let s = origin - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * e2.dot(q);
    if t > min_t { Some(t) } else { None }
}
