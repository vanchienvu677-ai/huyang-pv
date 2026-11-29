//! 视口三维叠加数据构建器（碰撞红/橙警示分类与立式/卧式容器真实三维液位体网格生成）

use glam::Vec3;
use pv_geom::{Aabb, CadMesh, MeshVertex};
use pv_kernel::EvaluatedScene;
use std::collections::HashSet;
use std::f32::consts::TAU;

/// 场景冲突高亮分组（硬碰撞优先于安全净距提醒）
#[derive(Debug, Clone, Default)]
pub struct ClashHighlightSets {
    /// 硬碰撞涉事构件名集合
    pub hard: HashSet<String>,
    /// 安全净距提醒涉事构件名集合（不含已列入 `hard` 的构件）
    pub warn: HashSet<String>,
}

/// 提取场景中涉事冲突构件名集合供 GPU 与 CPU 软光栅统一复用
#[must_use]
pub fn collect_clash_sets(scene: &EvaluatedScene) -> ClashHighlightSets {
    let mut sets = ClashHighlightSets::default();
    for alert in &scene.clash_alerts {
        if alert.is_hard_clash {
            sets.hard.insert(alert.part_a.clone());
            sets.hard.insert(alert.part_b.clone());
        } else {
            sets.warn.insert(alert.part_a.clone());
            sets.warn.insert(alert.part_b.clone());
        }
    }
    sets.warn.retain(|name| !sets.hard.contains(name));
    sets
}

/// 查询构件的碰撞警示等级（`2` = 硬碰撞，`1` = 安全净距提醒，`0` = 正常）
#[must_use]
pub fn part_clash_level(part_name: &str, clashes: &ClashHighlightSets) -> u8 {
    if clashes.hard.contains(part_name) {
        2
    } else if clashes.warn.contains(part_name) {
        1
    } else {
        0
    }
}

/// 按预缓存碰撞等级快速混入警示猩红或警示橙（零字符串哈希分配）
#[must_use]
pub fn apply_clash_highlight_level(rgba: [f32; 4], clash_level: u8, enabled: bool) -> [f32; 4] {
    if !enabled {
        return rgba;
    }
    match clash_level {
        2 => [
            (rgba[0] * 0.25 + 0.75).min(1.0),
            (rgba[1] * 0.20 + 0.08).min(1.0),
            (rgba[2] * 0.20 + 0.08).min(1.0),
            rgba[3].max(0.95),
        ],
        1 => [
            (rgba[0] * 0.25 + 0.74).min(1.0),
            (rgba[1] * 0.25 + 0.42).min(1.0),
            (rgba[2] * 0.20 + 0.04).min(1.0),
            rgba[3].max(0.92),
        ],
        _ => rgba,
    }
}

/// 当启用碰撞高亮且当前构件处于告警清单时，在原色上融合高饱和警示猩红或警示橙
#[must_use]
pub fn apply_clash_highlight(
    rgba: [f32; 4],
    part_name: &str,
    clashes: &ClashHighlightSets,
    enabled: bool,
) -> [f32; 4] {
    apply_clash_highlight_level(rgba, part_clash_level(part_name, clashes), enabled)
}

/// 按预缓存碰撞等级快速计算轮廓边线色（零字符串哈希分配）
#[must_use]
pub const fn part_clash_edge_rgba_level(clash_level: u8, enabled: bool) -> [f32; 4] {
    if enabled && clash_level == 2 {
        [0.95, 0.08, 0.08, 0.98]
    } else if enabled && clash_level == 1 {
        [0.98, 0.50, 0.05, 0.95]
    } else {
        [0.10, 0.13, 0.18, 0.85]
    }
}

/// 计算零件轮廓边线色（碰撞构件呈高对比警示红/橙轮廓，其余呈高惠深青灰工程硬边）
#[must_use]
pub fn part_clash_edge_rgba(
    part_name: &str,
    clashes: &ClashHighlightSets,
    enabled: bool,
) -> [f32; 4] {
    part_clash_edge_rgba_level(part_clash_level(part_name, clashes), enabled)
}

/// 计算主壳体（优先 `is_shell`）的有效内液位包围盒
fn shell_fluid_bounds(scene: &EvaluatedScene) -> Option<Aabb> {
    let mut aabb = Aabb::empty();
    for p in &scene.parts {
        if p.visual.visible && p.is_shell && p.aabb.is_valid() {
            aabb.union(&p.aabb);
        }
    }
    if aabb.is_valid() {
        return Some(aabb);
    }
    if scene.total_aabb.is_valid() {
        Some(scene.total_aabb)
    } else {
        None
    }
}

/// 为当前激活液位比例（`0.0..=1.0`）构造半透明三维水体网格与液面水平特征边线
///
/// 自动区分立式（圆柱垂向液柱）与卧式（沿长轴拉伸的真实圆弓形横截面液柱），
/// 配合三向剖切视图可直接透视设备内部介质液位高度。
#[must_use]
pub fn build_liquid_level_mesh(scene: &EvaluatedScene, liquid_level: f32) -> Option<CadMesh> {
    if !liquid_level.is_finite() || liquid_level <= 0.005 {
        return None;
    }
    let bounds = shell_fluid_bounds(scene)?;
    let min = Vec3::from(bounds.min);
    let max = Vec3::from(bounds.max);
    let size = max - min;
    if size.x < 10.0 || size.y < 10.0 || size.z < 10.0 {
        return None;
    }

    let ratio = liquid_level.clamp(0.02, 0.98);
    let inset = (size.x.min(size.y).min(size.z) * 0.03).clamp(8.0, 24.0);
    let z_lo = min.z + inset;
    let z_hi = (max.z - inset).max(z_lo + 10.0);
    let z_surf = z_lo + (z_hi - z_lo) * ratio;

    // 当 Z 向尺寸显著高于 XY 水平跨度时视作立式塔/罐（圆柱垂直液柱）；否则视作卧式容器（圆弓形水平液柱）
    if size.z >= size.x.max(size.y) * 1.15 {
        Some(build_vertical_liquid_column(min, max, inset, z_lo, z_surf))
    } else {
        Some(build_horizontal_liquid_prism(
            min, max, inset, z_lo, z_hi, z_surf,
        ))
    }
}

fn build_vertical_liquid_column(
    min: Vec3,
    max: Vec3,
    inset: f32,
    z_lo: f32,
    z_surf: f32,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let cx = (min.x + max.x) * 0.5;
    let cy = (min.y + max.y) * 0.5;
    let rx = ((max.x - min.x) * 0.5 - inset).max(8.0);
    let ry = ((max.y - min.y) * 0.5 - inset).max(8.0);
    let segs = 32usize;

    // 侧面圆环顶点
    let side_base = 0u32;
    for i in 0..=segs {
        let ang = (i as f32 / segs as f32) * TAU;
        let (c, s) = (ang.cos(), ang.sin());
        let nx = c / rx.max(1.0);
        let ny = s / ry.max(1.0);
        let nlen = (nx * nx + ny * ny).sqrt().max(1e-6);
        let normal = [nx / nlen, ny / nlen, 0.0];
        mesh.vertices.push(MeshVertex {
            position: [cx + rx * c, cy + ry * s, z_lo],
            normal,
        });
        mesh.vertices.push(MeshVertex {
            position: [cx + rx * c, cy + ry * s, z_surf],
            normal,
        });
    }
    for i in 0..segs {
        let i0 = side_base + (i * 2) as u32;
        let i1 = i0 + 1;
        let i2 = i0 + 2;
        let i3 = i0 + 3;
        mesh.indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
    }

    // 顶部液面圆盘 + 底部端盖 + 液面高亮环边
    let top_center = mesh.vertices.len() as u32;
    mesh.vertices.push(MeshVertex {
        position: [cx, cy, z_surf],
        normal: [0.0, 0.0, 1.0],
    });
    let top_ring_base = mesh.vertices.len() as u32;
    for i in 0..=segs {
        let ang = (i as f32 / segs as f32) * TAU;
        let p = [cx + rx * ang.cos(), cy + ry * ang.sin(), z_surf];
        mesh.vertices.push(MeshVertex {
            position: p,
            normal: [0.0, 0.0, 1.0],
        });
    }
    for i in 0..segs {
        let a = top_ring_base + i as u32;
        let b = a + 1;
        mesh.indices.extend_from_slice(&[top_center, a, b]);
        let p0 = mesh.vertices[a as usize].position;
        let p1 = mesh.vertices[b as usize].position;
        mesh.edge_positions.push(p0);
        mesh.edge_positions.push(p1);
    }

    let bot_center = mesh.vertices.len() as u32;
    mesh.vertices.push(MeshVertex {
        position: [cx, cy, z_lo],
        normal: [0.0, 0.0, -1.0],
    });
    let bot_ring_base = mesh.vertices.len() as u32;
    for i in 0..=segs {
        let ang = (i as f32 / segs as f32) * TAU;
        mesh.vertices.push(MeshVertex {
            position: [cx + rx * ang.cos(), cy + ry * ang.sin(), z_lo],
            normal: [0.0, 0.0, -1.0],
        });
    }
    for i in 0..segs {
        let a = bot_ring_base + i as u32;
        let b = a + 1;
        mesh.indices.extend_from_slice(&[bot_center, b, a]);
    }

    mesh
}

fn build_horizontal_liquid_prism(
    min: Vec3,
    max: Vec3,
    inset: f32,
    z_lo: f32,
    z_hi: f32,
    z_surf: f32,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let dx = max.x - min.x;
    let dy = max.y - min.y;
    let length_along_x = dx >= dy;
    let (ax_lo, ax_hi, tr_lo, tr_hi) = if length_along_x {
        (
            min.x + inset * 2.0,
            max.x - inset * 2.0,
            min.y + inset,
            max.y - inset,
        )
    } else {
        (
            min.y + inset * 2.0,
            max.y - inset * 2.0,
            min.x + inset,
            max.x - inset,
        )
    };
    let tr_c = (tr_lo + tr_hi) * 0.5;
    let r_tr = ((tr_hi - tr_lo) * 0.5).max(8.0);
    let r_z = ((z_hi - z_lo) * 0.5).max(8.0);
    let z_c = (z_lo + z_hi) * 0.5;

    // 由圆弓形截点 θ ∈ [θ0, θ1] 构造底部弧面 + 顶部液面弦线段
    let t_norm = ((z_surf - z_c) / r_z).clamp(-0.96, 0.96);
    let alpha = t_norm.asin(); // [-pi/2, pi/2]
    let theta_start = -std::f32::consts::PI - alpha;
    let theta_end = alpha;
    let segs = 28usize;

    let mut profile: Vec<[f32; 2]> = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let f = i as f32 / segs as f32;
        let th = theta_start + (theta_end - theta_start) * f;
        let u = tr_c + r_tr * th.cos();
        let z = (z_c + r_z * th.sin()).min(z_surf);
        profile.push([u, z]);
    }

    let make_pt = |ax: f32, p: [f32; 2]| -> [f32; 3] {
        if length_along_x {
            [ax, p[0], p[1]]
        } else {
            [p[0], ax, p[1]]
        }
    };
    let make_norm = |nz_u: f32, nz_v: f32| -> [f32; 3] {
        if length_along_x {
            [0.0, nz_u, nz_v]
        } else {
            [nz_u, 0.0, nz_v]
        }
    };

    // 1. 圆弓形弧壁沿轴向拉伸
    let arc_base = mesh.vertices.len() as u32;
    for &[u, z] in &profile {
        let nu = (u - tr_c) / r_tr.max(1.0);
        let nv = (z - z_c) / r_z.max(1.0);
        let nl = (nu * nu + nv * nv).sqrt().max(1e-6);
        let normal = make_norm(nu / nl, nv / nl);
        mesh.vertices.push(MeshVertex {
            position: make_pt(ax_lo, [u, z]),
            normal,
        });
        mesh.vertices.push(MeshVertex {
            position: make_pt(ax_hi, [u, z]),
            normal,
        });
    }
    for i in 0..segs {
        let i0 = arc_base + (i * 2) as u32;
        let i1 = i0 + 1;
        let i2 = i0 + 2;
        let i3 = i0 + 3;
        mesh.indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
    }

    // 2. 顶部水平矩形液面 + 液面高亮边框
    if let (Some(&left_pt), Some(&right_pt)) = (profile.last(), profile.first()) {
        let p_l0 = make_pt(ax_lo, left_pt);
        let p_l1 = make_pt(ax_hi, left_pt);
        let p_r0 = make_pt(ax_lo, right_pt);
        let p_r1 = make_pt(ax_hi, right_pt);
        let top_base = mesh.vertices.len() as u32;
        let top_n = [0.0, 0.0, 1.0];
        for pos in [p_l0, p_l1, p_r1, p_r0] {
            mesh.vertices.push(MeshVertex {
                position: pos,
                normal: top_n,
            });
        }
        mesh.indices.extend_from_slice(&[
            top_base,
            top_base + 1,
            top_base + 2,
            top_base,
            top_base + 2,
            top_base + 3,
        ]);
        mesh.edge_positions
            .extend_from_slice(&[p_l0, p_l1, p_l1, p_r1, p_r1, p_r0, p_r0, p_l0]);
    }

    // 3. 两端封闭弓形端板
    for &(ax, dir) in &[(ax_lo, -1.0_f32), (ax_hi, 1.0_f32)] {
        let mid_u = tr_c;
        let mid_z = (z_lo + z_surf) * 0.5;
        let cap_n = if length_along_x {
            [dir, 0.0, 0.0]
        } else {
            [0.0, dir, 0.0]
        };
        let center = mesh.vertices.len() as u32;
        mesh.vertices.push(MeshVertex {
            position: make_pt(ax, [mid_u, mid_z]),
            normal: cap_n,
        });
        let rim = mesh.vertices.len() as u32;
        for &[u, z] in &profile {
            mesh.vertices.push(MeshVertex {
                position: make_pt(ax, [u, z]),
                normal: cap_n,
            });
        }
        for i in 0..segs {
            let a = rim + i as u32;
            let b = a + 1;
            if dir > 0.0 {
                mesh.indices.extend_from_slice(&[center, a, b]);
            } else {
                mesh.indices.extend_from_slice(&[center, b, a]);
            }
        }
        // 液面封闭端边
        if let (Some(&lp), Some(&rp)) = (profile.last(), profile.first()) {
            mesh.indices
                .extend_from_slice(&[center, rim + segs as u32, rim]);
            let _ = (lp, rp);
        }
    }

    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets::{preset_3e_128_kettle_exchanger, preset_y101_spray_tower};

    #[test]
    fn liquid_level_mesh_adapts_to_vertical_and_horizontal_vessels() -> Result<(), String> {
        let tower = preset_y101_spray_tower();
        let tower_scene = evaluate_document(&tower);
        assert!(build_liquid_level_mesh(&tower_scene, 0.0).is_none());

        let half_col = build_liquid_level_mesh(&tower_scene, 0.5)
            .ok_or("立式塔器在 50% 液位下应当生成有效水柱网格")?;
        assert!(!half_col.vertices.is_empty());
        assert!(!half_col.indices.is_empty());
        assert!(!half_col.edge_positions.is_empty());
        let aabb_half = half_col.compute_aabb();
        let full_col = build_liquid_level_mesh(&tower_scene, 0.9).ok_or("90% 液位应有效")?;
        let aabb_full = full_col.compute_aabb();
        assert!(
            aabb_full.max[2] > aabb_half.max[2] + 500.0,
            "液位升高时立式液柱顶面 Z 坐标应当显著上升"
        );

        let kettle = preset_3e_128_kettle_exchanger();
        let kettle_scene = evaluate_document(&kettle);
        let h_liq = build_liquid_level_mesh(&kettle_scene, 0.45)
            .ok_or("卧式釜式换热器应当生成弓形液柱网格")?;
        assert!(!h_liq.vertices.is_empty());
        assert!(!h_liq.edge_positions.is_empty());
        assert!(
            h_liq
                .vertices
                .iter()
                .all(|v| v.position.iter().all(|c| c.is_finite()))
        );
        Ok(())
    }

    #[test]
    fn clash_highlight_prioritizes_hard_clash_over_clearance_warning() {
        let mut scene = EvaluatedScene::default();
        scene.clash_alerts.push(pv_kernel::ClashAlert {
            part_a: "N1".to_string(),
            part_b: "N2".to_string(),
            message: "净距不足".to_string(),
            is_hard_clash: false,
        });
        scene.clash_alerts.push(pv_kernel::ClashAlert {
            part_a: "N2".to_string(),
            part_b: "S1".to_string(),
            message: "硬碰撞".to_string(),
            is_hard_clash: true,
        });
        let sets = collect_clash_sets(&scene);
        assert!(sets.hard.contains("N2"));
        assert!(sets.hard.contains("S1"));
        assert!(!sets.warn.contains("N2"));
        assert!(sets.warn.contains("N1"));

        let red = apply_clash_highlight([0.5, 0.5, 0.5, 1.0], "N2", &sets, true);
        assert!(red[0] > 0.8 && red[1] < 0.25, "硬碰撞应呈现醒目警示红色");
        let orange = apply_clash_highlight([0.5, 0.5, 0.5, 1.0], "N1", &sets, true);
        assert!(
            orange[0] > 0.8 && orange[1] > 0.45 && orange[2] < 0.2,
            "提醒应呈现警示橙黄"
        );
    }
}
