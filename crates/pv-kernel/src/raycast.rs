//! 射线拾取（Möller–Trumbore + 三向剖切/爆炸）与三维净距干涉自检

use crate::{ClashAlert, EvaluatedScene, RenderPart};
use glam::{Mat4, Vec3};
use pv_geom::{Aabb, CadMesh, InstanceRaw};
use pv_model::NodeId;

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


/// 简化 TSG 21 划类提示（第一组/第二组常规介质快速提示）
pub(crate) fn classify_tsg21(p_mpa: f64, v_m3: f64) -> String {
    if p_mpa < 0.1 || v_m3 < 0.03 {
        return "非标常压容器".to_string();
    }
    let pv = p_mpa * v_m3;
    if p_mpa >= 1.6 && pv >= 1.0 {
        "第 III 类压力容器（参考）".to_string()
    } else if p_mpa >= 0.1 && pv >= 0.25 {
        "第 II 类压力容器（参考）".to_string()
    } else {
        "第 I 类压力容器（参考）".to_string()
    }
}

/// 管口 / 鞍座 / 平台 / 螺旋盘梯 / 吊耳三维安全净距与干涉检查（基于三角网格精确净距，红线阈值 50mm）
pub(crate) fn detect_nozzle_clearances(parts: &[RenderPart]) -> Vec<ClashAlert> {
    let mut alerts = Vec::new();
    let is_platform = |p: &RenderPart| p.type_label == "塔器平台" || p.type_label == "卧式平台";
    let is_ladder = |p: &RenderPart| p.type_label == "螺旋盘梯" || p.type_label == "直梯";
    let is_lug = |p: &RenderPart| p.type_label.contains("吊耳") || p.type_label.contains("轴耳");

    let targets: Vec<&RenderPart> = parts
        .iter()
        .filter(|p| {
            p.nozzle_label.is_some()
                || p.type_label == "鞍座"
                || is_platform(p)
                || is_ladder(p)
                || is_lug(p)
        })
        .collect();
    for i in 0..targets.len() {
        for j in (i + 1)..targets.len() {
            let a = targets[i];
            let b = targets[j];
            // 同一节点拆分出的多个子部件（如接管+法兰+补强圈）允许相连，不计为干涉
            if a.node_id == b.node_id {
                continue;
            }
            // 平台与直连梯子、同标高分段拼接平台之间、以及两段连续盘梯之间允许正常搭接
            let is_normal_access_join = (is_platform(a) && is_ladder(b))
                || (is_ladder(a) && is_platform(b))
                || (is_platform(a) && is_platform(b))
                || (is_ladder(a) && is_ladder(b));
            if is_normal_access_join {
                continue;
            }
            if !a.aabb.intersects_with_clearance(&b.aabb, 50.0) {
                continue;
            }
            if let Some(dist_mm) =
                pv_geom::mesh_pair_clearance_mm(&a.mesh, &a.aabb, &b.mesh, &b.aabb, 50.0)
            {
                if dist_mm <= 0.5 {
                    alerts.push(ClashAlert {
                        part_a: a.name.clone(),
                        part_b: b.name.clone(),
                        message: format!("{} 与 {} 存在三维实体干涉", a.name, b.name),
                        is_hard_clash: true,
                    });
                } else {
                    alerts.push(ClashAlert {
                        part_a: a.name.clone(),
                        part_b: b.name.clone(),
                        message: format!(
                            "{} 与 {} 实测最小净距 {:.1}mm（不足 50mm，扳手/焊缝/梯子避让提醒）",
                            a.name, b.name, dist_mm
                        ),
                        is_hard_clash: false,
                    });
                }
            }
        }
    }
    alerts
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
    let dir = ray_dir.normalize_or_zero();
    if dir.length_squared() < 1e-8 {
        return None;
    }

    let mut best: Option<RayHit> = None;
    for part in &scene.parts {
        if !part.visual.visible {
            continue;
        }
        let offset =
            part.explode_offset_mm * explode_factor + part.bundle_pull_offset_mm * bundle_pull_factor;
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
        if !ray_intersects_aabb(ray_origin, dir, &shifted_aabb) {
            continue;
        }

        let verts = &part.mesh.vertices;
        for tri in part.mesh.indices.as_chunks::<3>().0 {
            let (Some(v0), Some(v1), Some(v2)) = (
                verts.get(tri[0] as usize),
                verts.get(tri[1] as usize),
                verts.get(tri[2] as usize),
            ) else {
                continue;
            };
            let p0 = Vec3::from(v0.position) + offset;
            let p1 = Vec3::from(v1.position) + offset;
            let p2 = Vec3::from(v2.position) + offset;

            if let Some(t) = ray_triangle_intersect(ray_origin, dir, p0, p1, p2) {
                let hit_pt = ray_origin + dir * t;
                let clipped = clip_planes.iter().enumerate().any(|(axis, plane)| {
                    plane.is_some_and(|(cut_val, invert)| {
                        let coord = match axis {
                            0 => hit_pt.x,
                            1 => hit_pt.y,
                            _ => hit_pt.z,
                        };
                        if invert {
                            coord < cut_val
                        } else {
                            coord > cut_val
                        }
                    })
                });
                if clipped {
                    continue;
                }
                let is_closer = best.is_none_or(|b| t < b.distance_mm);
                if is_closer {
                    best = Some(RayHit {
                        node_id: part.node_id,
                        distance_mm: t,
                        point_mm: hit_pt,
                    });
                }
            }
        }
    }

    for batch in &scene.instanced_batches {
        if !batch.visible || batch.instances.is_empty() {
            continue;
        }
        let offset =
            batch.explode_offset_mm * explode_factor + batch.bundle_pull_offset_mm * bundle_pull_factor;
        pick_instanced_mesh(
            batch.node_id,
            &batch.unit_mesh,
            &batch.instances,
            &batch.aabb,
            offset,
            ray_origin,
            dir,
            clip_planes,
            &mut best,
        );
    }

    for batch in &scene.instanced_fasteners {
        if !batch.visible || batch.instances.is_empty() {
            continue;
        }
        let offset = batch.explode_offset_mm * explode_factor;
        pick_instanced_mesh(
            batch.node_id,
            &batch.unit_mesh,
            &batch.instances,
            &batch.aabb,
            offset,
            ray_origin,
            dir,
            clip_planes,
            &mut best,
        );
    }

    best
}

fn is_point_clipped(hit_pt: Vec3, clip_planes: [Option<(f32, bool)>; 3]) -> bool {
    clip_planes.iter().enumerate().any(|(axis, plane)| {
        plane.is_some_and(|(cut_val, invert)| {
            let coord = match axis {
                0 => hit_pt.x,
                1 => hit_pt.y,
                _ => hit_pt.z,
            };
            if invert {
                coord < cut_val
            } else {
                coord > cut_val
            }
        })
    })
}

fn pick_instanced_mesh(
    node_id: NodeId,
    unit_mesh: &CadMesh,
    instances: &[InstanceRaw],
    batch_aabb: &Aabb,
    offset: Vec3,
    ray_origin: Vec3,
    dir: Vec3,
    clip_planes: [Option<(f32, bool)>; 3],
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
    if !ray_intersects_aabb(ray_origin, dir, &shifted_aabb) {
        return;
    }
    let unit_aabb = unit_mesh.compute_aabb();
    let verts = &unit_mesh.vertices;
    for inst in instances {
        let model = Mat4::from_cols_array_2d(&inst.model);
        if model.determinant().abs() < 1e-8 {
            continue;
        }
        let inv = model.inverse();
        let local_origin = inv.transform_point3(ray_origin - offset);
        let local_dir = inv.transform_vector3(dir);
        if !ray_intersects_aabb(local_origin, local_dir, &unit_aabb) {
            continue;
        }
        for tri in unit_mesh.indices.as_chunks::<3>().0 {
            let (Some(v0), Some(v1), Some(v2)) = (
                verts.get(tri[0] as usize),
                verts.get(tri[1] as usize),
                verts.get(tri[2] as usize),
            ) else {
                continue;
            };
            if let Some(t) = ray_triangle_intersect(
                local_origin,
                local_dir,
                Vec3::from(v0.position),
                Vec3::from(v1.position),
                Vec3::from(v2.position),
            ) {
                let hit_pt = ray_origin + dir * t;
                if is_point_clipped(hit_pt, clip_planes) {
                    continue;
                }
                let is_closer = best.is_none_or(|b| t < b.distance_mm);
                if is_closer {
                    *best = Some(RayHit {
                        node_id,
                        distance_mm: t,
                        point_mm: hit_pt,
                    });
                }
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
    if t > 1e-3 { Some(t) } else { None }
}

