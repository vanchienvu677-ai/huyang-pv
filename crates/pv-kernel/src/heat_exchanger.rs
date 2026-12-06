//! 管壳式换热器参数化布管与内件几何引擎（固定管板 / U 形管）
//!
//! 严格遵循 GB/T 151-2014 工程约定：
//! - 支持 30° 正三角形、60° 转角正三角形、90° 正方形、45° 转角正方形 4 种布管排列
//! - 严格校核布管限定圆（`r_center + tube_od/2 <= D_L/2`）与分程隔板槽道净距
//! - U 形管换热器自动成对生成对称直管腿与 180° 弯管段，强制校核最小弯曲半径 `R_min >= 2 * d_o`
//! - 生成单弓形折流板（交替切口）、拉杆与定距管，并支持独立抽芯爆炸位移
//! - 拉杆直径与最少数量已接入 `pv-standards::find_gb151_tie_rod`（GB/T 151-2014 标准表）

use glam::{Mat4, Vec3};
use pv_geom::formulas;
use pv_geom::{Aabb, CadMesh, InstanceRaw, MeshVertex, PhysicalProps};
use pv_model::{TubeBundleKind, TubeLayoutPattern};
use std::f32::consts::{FRAC_PI_8, PI as PI_F32, TAU};
use std::f64::consts::PI;

/// 单根直管中心坐标（局部 XY 平面，mm）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TubeCenter {
    pub x_mm: f32,
    pub y_mm: f32,
}

/// U 形管弯管配对信息（连接 `(x, +y)` 与 `(x, -y)` 两根直管腿）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UBendPair {
    /// 弯管所在 X 坐标（mm）
    pub x_mm: f32,
    /// 弯曲半径 R = |y|（mm）
    pub bend_radius_mm: f32,
}

/// 换热器布管校核与求解结果
#[derive(Debug, Clone, PartialEq)]
pub struct TubeLayoutResult {
    /// 全部直管中心坐标（U 形管包含上下全部管腿）
    pub straight_tubes: Vec<TubeCenter>,
    /// U 形管弯管配对列表（固定管板为空）
    pub u_bends: Vec<UBendPair>,
    /// 有效直管根数（U 形管为总管腿数 = 2 * U形管根数）
    pub straight_leg_count: usize,
    /// U 形管实际根数（固定管板为 0）
    pub u_tube_count: usize,
    /// 全部管子均位于布管限定圆内
    pub within_outer_limit_circle: bool,
    /// 实测最小 U 形弯管半径（mm，固定管板为 0.0）
    pub actual_min_bend_radius_mm: f64,
    /// 理论换热外表面积（m²，含 U 形弯管弧长）
    pub heat_transfer_area_m2: f64,
}

/// 换热管束建模输入参数
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TubeBundleSpec {
    pub bundle_kind: TubeBundleKind,
    pub layout_pattern: TubeLayoutPattern,
    pub tube_od_mm: f64,
    pub tube_wall_thickness_mm: f64,
    pub pitch_mm: f64,
    pub length_mm: f64,
    pub outer_limit_dia_mm: f64,
    pub baffle_count: u32,
    pub baffle_cut_ratio: f64,
    pub tie_rod_count: u32,
    pub tie_rod_dia_mm: f64,
    pub pass_partition_lanes: u32,
    pub u_bend_min_radius_mm: f64,
    pub axial_start_mm: f64,
}

/// 求解固定管板 / U 形管换热器布管网格并校核布管限定圆与最小弯管半径
#[must_use]
pub fn solve_tube_layout(spec: &TubeBundleSpec) -> TubeLayoutResult {
    let r_limit = (spec.outer_limit_dia_mm * 0.5).max(10.0) as f32;
    let tube_r = (spec.tube_od_mm * 0.5).max(1.0) as f32;
    let pitch = (spec.pitch_mm as f32).max(tube_r * 2.0 + 0.5);
    let max_center_r = (r_limit - tube_r).max(0.0);
    let max_center_r2 = max_center_r * max_center_r;

    // 分程槽道半宽：U 形管强制满足 GB/T 151-2014 最小弯曲半径 R_min >= 2 * d_o
    let min_u_radius = (spec.u_bend_min_radius_mm.max(2.0 * spec.tube_od_mm)) as f32;
    let lane_half_y: f32 = match spec.bundle_kind {
        TubeBundleKind::UTube => min_u_radius.max(pitch * 0.6),
        TubeBundleKind::FixedTubesheet => {
            if spec.pass_partition_lanes > 0 {
                (pitch * 0.45).max(tube_r + 6.0)
            } else {
                0.0
            }
        }
    };

    let mut straight_tubes = Vec::new();
    let mut u_bends = Vec::new();

    match spec.bundle_kind {
        TubeBundleKind::FixedTubesheet => {
            generate_grid_points(
                spec.layout_pattern,
                pitch,
                max_center_r,
                max_center_r2,
                lane_half_y,
                spec.pass_partition_lanes,
                &mut straight_tubes,
            );
        }
        TubeBundleKind::UTube => {
            // U 形管关于 Y=0 对称布管：先在上半平面（y >= lane_half_y）布点，再镜像到下半平面成对
            let mut upper = Vec::new();
            generate_grid_points(
                spec.layout_pattern,
                pitch,
                max_center_r,
                max_center_r2,
                lane_half_y,
                1,
                &mut upper,
            );
            for pt in upper {
                if pt.y_mm >= lane_half_y - 1e-3 {
                    straight_tubes.push(TubeCenter {
                        x_mm: pt.x_mm,
                        y_mm: pt.y_mm,
                    });
                    straight_tubes.push(TubeCenter {
                        x_mm: pt.x_mm,
                        y_mm: -pt.y_mm,
                    });
                    u_bends.push(UBendPair {
                        x_mm: pt.x_mm,
                        bend_radius_mm: pt.y_mm,
                    });
                }
            }
        }
    }

    let within_outer_limit_circle = straight_tubes.iter().all(|p| {
        let r = (p.x_mm * p.x_mm + p.y_mm * p.y_mm).sqrt();
        r + tube_r <= r_limit + 1e-2
    });

    let actual_min_bend_radius_mm = u_bends
        .iter()
        .map(|b| f64::from(b.bend_radius_mm))
        .fold(f64::INFINITY, f64::min);
    let actual_min_bend_radius_mm = if actual_min_bend_radius_mm.is_finite() {
        actual_min_bend_radius_mm
    } else {
        0.0
    };

    let straight_len_m = spec.length_mm.max(0.0) / 1000.0;
    let od_m = spec.tube_od_mm.max(0.0) / 1000.0;
    let straight_area = (straight_tubes.len() as f64) * PI * od_m * straight_len_m;
    let bend_area: f64 = u_bends
        .iter()
        .map(|b| PI * od_m * (PI * f64::from(b.bend_radius_mm) / 1000.0))
        .sum();

    TubeLayoutResult {
        straight_leg_count: straight_tubes.len(),
        u_tube_count: u_bends.len(),
        straight_tubes,
        u_bends,
        within_outer_limit_circle,
        actual_min_bend_radius_mm,
        heat_transfer_area_m2: straight_area + bend_area,
    }
}

/// 分程管数均衡校核与分程隔板槽净面积结果（对标 VCAD `tblay` + `151ad`）
#[derive(Debug, Clone, PartialEq)]
pub struct PassBalanceSummary {
    /// 管程数（1 / 2 / 4）
    pub pass_count: u32,
    /// 各管程实际分配管数
    pub per_pass_counts: Vec<usize>,
    /// 各管程最大不均衡度（`((max - min) / avg) * 100%`）
    pub max_imbalance_pct: f64,
    /// 分程隔板槽净面积 A_d（mm²，GB/T 151-2014 隔板槽面积计算）
    pub partition_groove_area_mm2: f64,
}

/// 统计各管程管数均衡度并计算 GB/T 151-2014 分程隔板槽面积（mm²）
#[must_use]
pub fn compute_pass_balance_and_groove_area(
    layout: &TubeLayoutResult,
    pass_partition_lanes: u32,
    outer_limit_dia_mm: f64,
    groove_width_mm: f64,
) -> PassBalanceSummary {
    let gw = if groove_width_mm > 1.0 {
        groove_width_mm
    } else {
        12.0
    };
    let span = outer_limit_dia_mm.max(50.0);
    let (pass_count, per_pass_counts, groove_area) = if pass_partition_lanes == 0 {
        (1_u32, vec![layout.straight_tubes.len()], 0.0)
    } else if pass_partition_lanes == 1 {
        let mut upper = 0_usize;
        let mut lower = 0_usize;
        for t in &layout.straight_tubes {
            if t.y_mm >= 0.0 {
                upper += 1;
            } else {
                lower += 1;
            }
        }
        (2_u32, vec![upper, lower], span * gw)
    } else {
        let mut q = [0_usize; 4];
        for t in &layout.straight_tubes {
            let idx = match (t.x_mm >= 0.0, t.y_mm >= 0.0) {
                (true, true) => 0,
                (false, true) => 1,
                (false, false) => 2,
                (true, false) => 3,
            };
            q[idx] += 1;
        }
        let area = (2.0 * span * gw - gw * gw).max(span * gw);
        (4_u32, q.to_vec(), area)
    };

    let min_c = per_pass_counts.iter().copied().min().unwrap_or(0) as f64;
    let max_c = per_pass_counts.iter().copied().max().unwrap_or(0) as f64;
    let avg_c = if per_pass_counts.is_empty() {
        0.0
    } else {
        per_pass_counts.iter().sum::<usize>() as f64 / per_pass_counts.len() as f64
    };
    let max_imbalance_pct = if avg_c > 0.0 {
        ((max_c - min_c) / avg_c) * 100.0
    } else {
        0.0
    };

    PassBalanceSummary {
        pass_count,
        per_pass_counts,
        max_imbalance_pct,
        partition_groove_area_mm2: groove_area,
    }
}

fn generate_grid_points(
    pattern: TubeLayoutPattern,
    pitch: f32,
    max_center_r: f32,
    max_center_r2: f32,
    lane_half_y: f32,
    pass_lanes: u32,
    out: &mut Vec<TubeCenter>,
) {
    let cos30 = 0.866_025_4_f32;
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;

    match pattern {
        TubeLayoutPattern::Triangular30 => {
            let dy = pitch * cos30;
            let max_rows = (max_center_r / dy).ceil() as i32;
            let max_cols = (max_center_r / pitch).ceil() as i32;
            for row in -max_rows..=max_rows {
                let y = row as f32 * dy;
                if lane_half_y > 0.0 && y.abs() < lane_half_y {
                    continue;
                }
                let shift = if row.rem_euclid(2) == 1 {
                    pitch * 0.5
                } else {
                    0.0
                };
                for col in -max_cols..=max_cols {
                    let x = col as f32 * pitch + shift;
                    if pass_lanes >= 2 && lane_half_y > 0.0 && x.abs() < lane_half_y {
                        continue;
                    }
                    if x * x + y * y <= max_center_r2 {
                        out.push(TubeCenter { x_mm: x, y_mm: y });
                    }
                }
            }
        }
        TubeLayoutPattern::RotatedTriangular60 => {
            let dx = pitch * cos30;
            let max_cols = (max_center_r / dx).ceil() as i32;
            let max_rows = (max_center_r / pitch).ceil() as i32;
            for col in -max_cols..=max_cols {
                let x = col as f32 * dx;
                if pass_lanes >= 2 && lane_half_y > 0.0 && x.abs() < lane_half_y {
                    continue;
                }
                let shift = if col.rem_euclid(2) == 1 {
                    pitch * 0.5
                } else {
                    0.0
                };
                for row in -max_rows..=max_rows {
                    let y = row as f32 * pitch + shift;
                    if lane_half_y > 0.0 && y.abs() < lane_half_y {
                        continue;
                    }
                    if x * x + y * y <= max_center_r2 {
                        out.push(TubeCenter { x_mm: x, y_mm: y });
                    }
                }
            }
        }
        TubeLayoutPattern::Square90 => {
            let max_n = (max_center_r / pitch).ceil() as i32;
            for row in -max_n..=max_n {
                let y = row as f32 * pitch;
                if lane_half_y > 0.0 && y.abs() < lane_half_y {
                    continue;
                }
                for col in -max_n..=max_n {
                    let x = col as f32 * pitch;
                    if pass_lanes >= 2 && lane_half_y > 0.0 && x.abs() < lane_half_y {
                        continue;
                    }
                    if x * x + y * y <= max_center_r2 {
                        out.push(TubeCenter { x_mm: x, y_mm: y });
                    }
                }
            }
        }
        TubeLayoutPattern::RotatedSquare45 => {
            let step = pitch * inv_sqrt2;
            let max_n = (max_center_r / step).ceil() as i32;
            for row in -max_n..=max_n {
                let y = row as f32 * step;
                if lane_half_y > 0.0 && y.abs() < lane_half_y {
                    continue;
                }
                for col in -max_n..=max_n {
                    if (row + col).rem_euclid(2) != 0 {
                        continue;
                    }
                    let x = col as f32 * step;
                    if pass_lanes >= 2 && lane_half_y > 0.0 && x.abs() < lane_half_y {
                        continue;
                    }
                    if x * x + y * y <= max_center_r2 {
                        out.push(TubeCenter { x_mm: x, y_mm: y });
                    }
                }
            }
        }
    }
}

/// 生成单块弓形折流板网格（圆盘切去 `cut_ratio` 弓形缺口，带黑色工程轮廓边线）
///
/// `flip_cut = false` 切去顶部（`+Y` 侧），`flip_cut = true` 切去底部（`-Y` 侧），相邻折流板交替布置。
#[must_use]
pub fn make_segmental_baffle(
    outer_radius: f32,
    thickness: f32,
    z_center: f32,
    cut_ratio: f32,
    flip_cut: bool,
    segs: usize,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let r = outer_radius.max(10.0);
    let cut = cut_ratio.clamp(0.15, 0.45);
    // 弓形切口弦线位置：y_cut = r * (1 - 2 * cut)
    let y_cut_mag = r * (1.0 - 2.0 * cut);
    let half_t = thickness * 0.5;
    let z0 = z_center - half_t;
    let z1 = z_center + half_t;

    // 构造轮廓顶点（逆时针闭环）
    let mut contour: Vec<(f32, f32)> = Vec::with_capacity(segs + 2);
    let sin_a = (y_cut_mag / r).clamp(-1.0, 1.0);
    let alpha = sin_a.asin(); // [-pi/2, pi/2]

    let (start_ang, end_ang) = if !flip_cut {
        // 保留 y <= y_cut_mag：弧从 (pi - alpha) 逆时针扫到 (2*pi + alpha)
        (PI_F32 - alpha, TAU + alpha)
    } else {
        // 保留 y >= -y_cut_mag：弧从 (-alpha) 逆时针扫到 (pi + alpha)
        (-alpha, PI_F32 + alpha)
    };

    let n = segs.max(16);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let ang = start_ang + (end_ang - start_ang) * t;
        contour.push((r * ang.cos(), r * ang.sin()));
    }

    if contour.len() < 3 {
        return mesh;
    }

    // 重心用于前后端面三角扇
    let (cx, cy) = {
        let mut sx = 0.0_f32;
        let mut sy = 0.0_f32;
        for &(x, y) in &contour {
            sx += x;
            sy += y;
        }
        let inv = 1.0 / contour.len() as f32;
        (sx * inv, sy * inv)
    };

    let len = contour.len();
    for i in 0..len {
        let (x0, y0) = contour[i];
        let (x1, y1) = contour[(i + 1) % len];

        let p00 = Vec3::new(x0, y0, z0);
        let p01 = Vec3::new(x1, y1, z0);
        let p11 = Vec3::new(x1, y1, z1);
        let p10 = Vec3::new(x0, y0, z1);

        // 侧面外法线
        let edge_dir = Vec3::new(x1 - x0, y1 - y0, 0.0);
        let side_n = Vec3::new(edge_dir.y, -edge_dir.x, 0.0).normalize_or_zero();
        push_quad(
            &mut mesh, p00, p01, p11, p10, side_n, side_n, side_n, side_n,
        );

        // 前端面 (z0, -Z)
        let b0 = mesh.vertices.len() as u32;
        mesh.vertices.push(MeshVertex {
            position: [cx, cy, z0],
            normal: [0.0, 0.0, -1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: p01.to_array(),
            normal: [0.0, 0.0, -1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: p00.to_array(),
            normal: [0.0, 0.0, -1.0],
        });
        mesh.indices.extend_from_slice(&[b0, b0 + 1, b0 + 2]);

        // 后端面 (z1, +Z)
        let b1 = mesh.vertices.len() as u32;
        mesh.vertices.push(MeshVertex {
            position: [cx, cy, z1],
            normal: [0.0, 0.0, 1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: p10.to_array(),
            normal: [0.0, 0.0, 1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: p11.to_array(),
            normal: [0.0, 0.0, 1.0],
        });
        mesh.indices.extend_from_slice(&[b1, b1 + 1, b1 + 2]);

        // 工程轮廓黑边
        mesh.edge_positions.extend_from_slice(&[
            p00.to_array(),
            p01.to_array(),
            p10.to_array(),
            p11.to_array(),
        ]);
    }

    mesh
}

/// 按 GB/T 151-2014 常用换热管规格推导默认管壁厚（mm）
///
/// Φ19 及以上常用规格默认 2.0 mm（如 Φ19×2、Φ25×2），细径管按 ~10% 外径缩放并保底 0.8 mm。
#[must_use]
pub fn default_tube_wall_thickness_mm(tube_od_mm: f64) -> f64 {
    pv_model::effective_tube_wall_thickness_mm(tube_od_mm, 0.0)
}

/// 生成单根 180° U 形弯管空心网格（外管壁 + 内管壁，在 `z = z_end` 处连接 `(x, +r_bend)` 与 `(x, -r_bend)`）
#[must_use]
pub fn make_hollow_u_bend_tube(
    x_mm: f32,
    bend_radius_mm: f32,
    inner_radius_mm: f32,
    outer_radius_mm: f32,
    z_end_mm: f32,
    arc_segs: usize,
    ring_segs: usize,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let r_out = outer_radius_mm.max(1.0);
    let r_in = inner_radius_mm.clamp(r_out * 0.35, (r_out - 0.2).max(r_out * 0.35));
    let r_b = bend_radius_mm.max(r_out * 1.5);
    let na = arc_segs.max(6);
    let nr = ring_segs.max(6);

    for i in 0..na {
        let theta0 = (i as f32 / na as f32) * PI_F32;
        let theta1 = ((i + 1) as f32 / na as f32) * PI_F32;

        // 弯管中心线在 YZ 平面：theta=0 -> (x, +r_b, z_end), theta=pi/2 -> (x, 0, z_end + r_b), theta=pi -> (x, -r_b, z_end)
        let center_at = |th: f32| Vec3::new(x_mm, r_b * th.cos(), z_end_mm + r_b * th.sin());
        let radial_at = |th: f32| Vec3::new(0.0, th.cos(), th.sin());

        let c0 = center_at(theta0);
        let c1 = center_at(theta1);
        let rad0 = radial_at(theta0);
        let rad1 = radial_at(theta1);

        for j in 0..nr {
            let phi0 = (j as f32 / nr as f32) * TAU;
            let phi1 = ((j + 1) as f32 / nr as f32) * TAU;

            let n00 = (Vec3::X * phi0.cos() + rad0 * phi0.sin()).normalize_or_zero();
            let n01 = (Vec3::X * phi1.cos() + rad0 * phi1.sin()).normalize_or_zero();
            let n11 = (Vec3::X * phi1.cos() + rad1 * phi1.sin()).normalize_or_zero();
            let n10 = (Vec3::X * phi0.cos() + rad1 * phi0.sin()).normalize_or_zero();

            // 外管壁（外法向）
            push_quad(
                &mut mesh,
                c0 + n00 * r_out,
                c0 + n01 * r_out,
                c1 + n11 * r_out,
                c1 + n10 * r_out,
                n00,
                n01,
                n11,
                n10,
            );
            // 内管壁（内法向，保证剖切视图可见真实空心内壁）
            push_quad(
                &mut mesh,
                c0 + n00 * r_in,
                c1 + n10 * r_in,
                c1 + n11 * r_in,
                c0 + n01 * r_in,
                -n00,
                -n10,
                -n11,
                -n01,
            );
        }
    }
    mesh
}

/// 生成单根 180° U 形弯管网格（按默认管壁厚自动生成空心双壁网格）
#[must_use]
pub fn make_u_bend_tube(
    x_mm: f32,
    bend_radius_mm: f32,
    tube_radius_mm: f32,
    z_end_mm: f32,
    arc_segs: usize,
    ring_segs: usize,
) -> CadMesh {
    let wall_t = default_tube_wall_thickness_mm(f64::from(tube_radius_mm) * 2.0) as f32;
    let r_in = (tube_radius_mm - wall_t).max(tube_radius_mm * 0.45);
    make_hollow_u_bend_tube(
        x_mm,
        bend_radius_mm,
        r_in,
        tube_radius_mm,
        z_end_mm,
        arc_segs,
        ring_segs,
    )
}

/// 完整生成换热管束 GPU 实例矩阵、弓形折流板、拉杆与定距管、U 形弯管网格及物理属性
pub struct BuiltTubeBundle {
    /// 直管 GPU 实例数据
    pub instances: Vec<InstanceRaw>,
    /// 折流板 + 拉杆 + 定距管 + U 形弯管（合并网格，支持射线拾取与独立抽芯）
    pub hardware_world_mesh: CadMesh,
    /// 管束包围盒
    pub batch_aabb: Aabb,
    /// 硬件（折流板+拉杆+弯管）包围盒
    pub hardware_aabb: Aabb,
    /// 精确物理属性（含直管、弯管、折流板与拉杆重量）
    pub props: PhysicalProps,
    /// 布管求解统计
    pub layout: TubeLayoutResult,
}

/// 手动布管微调覆写参数（由 2D 交互画布写入 `AttachmentKind::TubeBundle` 并持久化）
#[derive(Debug, Clone, Copy, Default)]
pub struct TubeLayoutOverrides<'a> {
    /// 中心圆禁布直径（mm，<= 0 表示不启用）
    pub center_exclude_dia_mm: f64,
    /// 手动删除的换热管孔位索引（对应 `solve_tube_layout` 基础网格顺序）
    pub disabled_indices: &'a [usize],
    /// 手动转为拉杆的孔位索引（非空时按该坐标集合生成拉杆与定距管）
    pub tie_rod_indices: &'a [usize],
}

/// 计算弓形折流板外半径（与 3D 折流板及 2D 布管画布共用单一口径）
#[must_use]
pub fn baffle_outer_radius_mm(outer_limit_dia_mm: f64) -> f32 {
    (outer_limit_dia_mm * 0.5).max(10.0) as f32 * 1.02
}

/// 计算弓形折流板切口弦线 Y 坐标绝对值 E1（mm，与 `make_segmental_baffle` 严格一致）
#[must_use]
pub fn baffle_cut_y_mm(outer_limit_dia_mm: f64, cut_ratio: f64) -> f32 {
    let baffle_r = baffle_outer_radius_mm(outer_limit_dia_mm);
    let cut = (cut_ratio as f32).clamp(0.15, 0.45);
    baffle_r * (1.0 - 2.0 * cut)
}

/// 生成完整管束内件与 GPU 实例批次（默认无手动微调）
#[must_use]
pub fn build_tube_bundle_assembly(
    spec: &TubeBundleSpec,
    parent_to_world: Mat4,
    density_kg_m3: f64,
    make_cylinder_fn: fn(f32, f32, usize) -> CadMesh,
) -> BuiltTubeBundle {
    build_tube_bundle_assembly_with_overrides(
        spec,
        &TubeLayoutOverrides::default(),
        parent_to_world,
        density_kg_m3,
        make_cylinder_fn,
    )
}

/// 生成完整管束内件与 GPU 实例批次（含 2D 画布中心圆禁布、删管与自定义拉杆孔位）
#[must_use]
pub fn build_tube_bundle_assembly_with_overrides(
    spec: &TubeBundleSpec,
    overrides: &TubeLayoutOverrides<'_>,
    parent_to_world: Mat4,
    density_kg_m3: f64,
    make_cylinder_fn: fn(f32, f32, usize) -> CadMesh,
) -> BuiltTubeBundle {
    let base_layout = solve_tube_layout(spec);
    let r_limit = (spec.outer_limit_dia_mm * 0.5).max(10.0) as f32;
    let tube_r = (spec.tube_od_mm * 0.5).max(1.0) as f32;
    let len = spec.length_mm.max(10.0) as f32;
    let z_start = spec.axial_start_mm as f32;
    let center_excl_r = (overrides.center_exclude_dia_mm * 0.5).max(0.0) as f32;

    let disabled_set: std::collections::BTreeSet<usize> =
        overrides.disabled_indices.iter().copied().collect();
    let tie_rod_set: std::collections::BTreeSet<usize> =
        overrides.tie_rod_indices.iter().copied().collect();

    let is_center_excluded = |tc: &TubeCenter| -> bool {
        center_excl_r > 0.5 && (tc.x_mm * tc.x_mm + tc.y_mm * tc.y_mm).sqrt() < center_excl_r
    };

    let mut active_tubes = Vec::with_capacity(base_layout.straight_tubes.len());
    let mut active_u_bends = Vec::with_capacity(base_layout.u_bends.len());
    let mut manual_rod_positions: Vec<(f32, f32)> = Vec::new();

    match spec.bundle_kind {
        TubeBundleKind::UTube => {
            for (pair_idx, bend) in base_layout.u_bends.iter().enumerate() {
                let idx_a = pair_idx * 2;
                let idx_b = idx_a + 1;
                let (Some(ta), Some(tb)) = (
                    base_layout.straight_tubes.get(idx_a),
                    base_layout.straight_tubes.get(idx_b),
                ) else {
                    continue;
                };
                if is_center_excluded(ta)
                    || is_center_excluded(tb)
                    || disabled_set.contains(&idx_a)
                    || disabled_set.contains(&idx_b)
                {
                    continue;
                }
                let rod_a = tie_rod_set.contains(&idx_a);
                let rod_b = tie_rod_set.contains(&idx_b);
                if rod_a || rod_b {
                    if rod_a {
                        manual_rod_positions.push((ta.x_mm, ta.y_mm));
                    }
                    if rod_b {
                        manual_rod_positions.push((tb.x_mm, tb.y_mm));
                    }
                    continue;
                }
                active_tubes.push(*ta);
                active_tubes.push(*tb);
                active_u_bends.push(*bend);
            }
        }
        TubeBundleKind::FixedTubesheet => {
            for (idx, tc) in base_layout.straight_tubes.iter().enumerate() {
                if is_center_excluded(tc) || disabled_set.contains(&idx) {
                    continue;
                }
                if tie_rod_set.contains(&idx) {
                    manual_rod_positions.push((tc.x_mm, tc.y_mm));
                    continue;
                }
                active_tubes.push(*tc);
            }
        }
    }

    let straight_len_m = spec.length_mm.max(0.0) / 1000.0;
    let od_m = spec.tube_od_mm.max(0.0) / 1000.0;
    let straight_area = (active_tubes.len() as f64) * PI * od_m * straight_len_m;
    let bend_area: f64 = active_u_bends
        .iter()
        .map(|b| PI * od_m * (PI * f64::from(b.bend_radius_mm) / 1000.0))
        .sum();
    let actual_min_bend_radius_mm = active_u_bends
        .iter()
        .map(|b| f64::from(b.bend_radius_mm))
        .fold(f64::INFINITY, f64::min);
    let actual_min_bend_radius_mm = if actual_min_bend_radius_mm.is_finite() {
        actual_min_bend_radius_mm
    } else {
        0.0
    };

    let layout = TubeLayoutResult {
        straight_leg_count: active_tubes.len(),
        u_tube_count: active_u_bends.len(),
        straight_tubes: active_tubes,
        u_bends: active_u_bends,
        within_outer_limit_circle: base_layout.within_outer_limit_circle,
        actual_min_bend_radius_mm,
        heat_transfer_area_m2: straight_area + bend_area,
    };

    let palette: [[f32; 4]; 8] = [
        [0.86, 0.34, 0.32, 1.0],
        [0.92, 0.68, 0.22, 1.0],
        [0.36, 0.78, 0.42, 1.0],
        [0.24, 0.68, 0.84, 1.0],
        [0.64, 0.44, 0.86, 1.0],
        [0.88, 0.46, 0.72, 1.0],
        [0.78, 0.82, 0.28, 1.0],
        [0.92, 0.52, 0.28, 1.0],
    ];

    let mut instances = Vec::with_capacity(layout.straight_tubes.len());
    let mut batch_aabb = Aabb::empty();

    for (idx, tc) in layout.straight_tubes.iter().enumerate() {
        let local = Mat4::from_translation(Vec3::new(tc.x_mm, tc.y_mm, z_start))
            * Mat4::from_scale(Vec3::new(tube_r, tube_r, len));
        let world = parent_to_world * local;
        let p0 = world.transform_point3(Vec3::ZERO);
        let p1 = world.transform_point3(Vec3::Z);
        batch_aabb.expand_point(p0.to_array());
        batch_aabb.expand_point(p1.to_array());

        instances.push(InstanceRaw {
            model: world.to_cols_array_2d(),
            color: palette[idx % palette.len()],
        });
    }

    // 1. 弓形折流板组（交替上下切口）
    let mut hardware_local = CadMesh::default();
    let nb = spec.baffle_count.clamp(2, 32);
    let baffle_thk = 10.0_f32;
    let baffle_r = baffle_outer_radius_mm(spec.outer_limit_dia_mm);
    let cut_ratio = spec.baffle_cut_ratio.clamp(0.15, 0.45) as f32;
    let step = len / (nb as f32 + 1.0);
    let mut last_baffle_z = z_start + step;

    for i in 1..=nb {
        let bz = z_start + step * i as f32;
        last_baffle_z = bz;
        let flip_cut = i % 2 == 0;
        let baffle = make_segmental_baffle(baffle_r, baffle_thk, bz, cut_ratio, flip_cut, 36);
        hardware_local.append_transformed(&baffle, Mat4::IDENTITY);
    }

    // 2. 拉杆与定距管（若用户在 2D 画布指定了拉杆孔位，严格按指定孔位生成；
    //    若未指定直径/数量，按 GB/T 151-2014 标准表自动选用，上限扩展至 32 根以覆盖 DN2600）
    let gb151_rod = pv_standards::find_gb151_tie_rod(spec.tube_od_mm, spec.outer_limit_dia_mm);
    let eff_rod_dia_mm = if spec.tie_rod_dia_mm > 0.0 {
        spec.tie_rod_dia_mm
    } else {
        gb151_rod.map_or(12.0, |r| r.tie_rod_dia_mm)
    };
    let rod_r = (eff_rod_dia_mm * 0.5).clamp(4.0, 14.0) as f32;
    let spacer_r = rod_r + 3.5;
    let rod_ring_r = r_limit * 0.94;
    let rod_len = (last_baffle_z - z_start + 15.0).max(50.0);
    let rod_unit = make_cylinder_fn(rod_r, rod_len, 8);
    let spacer_unit = make_cylinder_fn(spacer_r, (step - baffle_thk - 4.0).max(10.0), 8);

    let rod_positions: Vec<(f32, f32)> = if !manual_rod_positions.is_empty() {
        manual_rod_positions
    } else {
        let raw_rods = if spec.tie_rod_count > 0 {
            spec.tie_rod_count
        } else {
            gb151_rod.map_or(4, |r| r.min_count)
        };
        let n_rods = raw_rods.clamp(4, 32);
        (0..n_rods)
            .map(|r_idx| {
                // 避开正上/正下弓形缺口，从 22.5° 起均布
                let ang = (r_idx as f32 / n_rods as f32) * TAU + FRAC_PI_8;
                (rod_ring_r * ang.cos(), rod_ring_r * ang.sin())
            })
            .collect()
    };
    let n_rods = rod_positions.len() as u32;

    for (rx, ry) in rod_positions {
        hardware_local.append_transformed(
            &rod_unit,
            Mat4::from_translation(Vec3::new(rx, ry, z_start)),
        );
        // 在每两块折流板之间套定距管
        for b_i in 1..nb {
            let sz = z_start + step * b_i as f32 + baffle_thk * 0.5 + 2.0;
            hardware_local
                .append_transformed(&spacer_unit, Mat4::from_translation(Vec3::new(rx, ry, sz)));
        }
    }

    let wall_t =
        pv_model::effective_tube_wall_thickness_mm(spec.tube_od_mm, spec.tube_wall_thickness_mm);
    let tube_r_in = (tube_r - wall_t as f32).max(tube_r * 0.35);

    // 3. U 形管 180° 空心弯管段（常规模数 <= 2000 根时输出光滑双壁弯管几何，2 万管压测自动跳过保 60fps）
    if spec.bundle_kind == TubeBundleKind::UTube && layout.u_bends.len() <= 2000 {
        let z_end = z_start + len;
        let (u_arc_segs, u_ring_segs) = match crate::mesh_precision() {
            1 => (12, 8),
            2 => (16, 10),
            3 => (24, 12),
            4 => (32, 16),
            _ => (40, 20),
        };
        for bend in &layout.u_bends {
            let ub = make_hollow_u_bend_tube(
                bend.x_mm,
                bend.bend_radius_mm,
                tube_r_in,
                tube_r,
                z_end,
                u_arc_segs,
                u_ring_segs,
            );
            hardware_local.append_transformed(&ub, Mat4::IDENTITY);
        }
    }

    let mut hardware_world_mesh = CadMesh::default();
    hardware_world_mesh.append_transformed(&hardware_local, parent_to_world);
    let hardware_aabb = hardware_world_mesh.compute_aabb();
    batch_aabb.union(&hardware_aabb);

    // 精确物理量汇总（直管 + U弯管 + 折流板 + 拉杆定距管）
    let tube_di = (spec.tube_od_mm - 2.0 * wall_t).max(1.0);
    let straight_vol = formulas::cylinder_solid_volume_m3(tube_di, wall_t, spec.length_mm)
        * (layout.straight_leg_count as f64);
    let bend_vol: f64 = layout
        .u_bends
        .iter()
        .map(|b| {
            let arc_len_mm = PI * f64::from(b.bend_radius_mm);
            formulas::cylinder_solid_volume_m3(tube_di, wall_t, arc_len_mm)
        })
        .sum();
    let baffle_area_m2 = PI * (f64::from(baffle_r) / 1000.0).powi(2) * (1.0 - f64::from(cut_ratio));
    let baffles_vol = f64::from(nb) * baffle_area_m2 * (f64::from(baffle_thk) / 1000.0) * 0.65;
    let rods_vol = f64::from(n_rods)
        * PI
        * (f64::from(rod_r) / 1000.0).powi(2)
        * (f64::from(rod_len) / 1000.0);

    let solid_vol = straight_vol + bend_vol + baffles_vol + rods_vol;
    let weight = solid_vol * density_kg_m3;
    let cg = batch_aabb.center();

    let props = PhysicalProps {
        weight_kg: weight,
        solid_volume_m3: solid_vol,
        internal_volume_m3: 0.0,
        outer_area_m2: layout.heat_transfer_area_m2,
        inner_area_m2: layout.heat_transfer_area_m2 * 0.85,
        cg_offset_mm: spec.axial_start_mm + spec.length_mm * 0.5,
        cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
        unfold_length_mm: spec.length_mm,
    };

    BuiltTubeBundle {
        instances,
        hardware_world_mesh,
        batch_aabb,
        hardware_aabb,
        props,
        layout,
    }
}

fn push_quad(
    mesh: &mut CadMesh,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    n0: Vec3,
    n1: Vec3,
    n2: Vec3,
    n3: Vec3,
) {
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(MeshVertex {
        position: p0.to_array(),
        normal: n0.to_array(),
    });
    mesh.vertices.push(MeshVertex {
        position: p1.to_array(),
        normal: n1.to_array(),
    });
    mesh.vertices.push(MeshVertex {
        position: p2.to_array(),
        normal: n2.to_array(),
    });
    mesh.vertices.push(MeshVertex {
        position: p3.to_array(),
        normal: n3.to_array(),
    });
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_spec(kind: TubeBundleKind, pattern: TubeLayoutPattern) -> TubeBundleSpec {
        TubeBundleSpec {
            bundle_kind: kind,
            layout_pattern: pattern,
            tube_od_mm: 25.0,
            tube_wall_thickness_mm: 2.0,
            pitch_mm: 32.0,
            length_mm: 4500.0,
            outer_limit_dia_mm: 920.0,
            baffle_count: 8,
            baffle_cut_ratio: 0.25,
            tie_rod_count: 6,
            tie_rod_dia_mm: 12.0,
            pass_partition_lanes: 0,
            u_bend_min_radius_mm: 50.0,
            axial_start_mm: 0.0,
        }
    }

    #[test]
    fn triangular_packs_more_tubes_than_square_within_limit_circle() {
        let tri = solve_tube_layout(&base_spec(
            TubeBundleKind::FixedTubesheet,
            TubeLayoutPattern::Triangular30,
        ));
        let sq = solve_tube_layout(&base_spec(
            TubeBundleKind::FixedTubesheet,
            TubeLayoutPattern::Square90,
        ));
        assert!(tri.within_outer_limit_circle);
        assert!(sq.within_outer_limit_circle);
        assert!(tri.straight_leg_count > sq.straight_leg_count);
        assert!(tri.heat_transfer_area_m2 > sq.heat_transfer_area_m2);
    }

    /// `pv_model::count_holes_within`（行内区间代数）与本生成器逐点网格在
    /// 四种排列 × 多组工程参数下孔数严格一致（布管门禁核的口径对齐依据）
    #[test]
    fn count_holes_within_matches_generator_grid() {
        const LAYOUTS: [TubeLayoutPattern; 4] = [
            TubeLayoutPattern::Triangular30,
            TubeLayoutPattern::RotatedTriangular60,
            TubeLayoutPattern::Square90,
            TubeLayoutPattern::RotatedSquare45,
        ];
        for &pattern in &LAYOUTS {
            for &(limit_dia, pitch) in &[
                (920.0_f32, 32.0_f32),
                (575.0, 25.4),
                (1025.4, 32.0),
                (193.0, 25.0),
                (687.8, 48.0),
            ] {
                let max_center_r = limit_dia * 0.5 - 25.0 * 0.5;
                let max_center_r2 = max_center_r * max_center_r;
                let mut out = Vec::new();
                generate_grid_points(
                    pattern,
                    pitch,
                    max_center_r,
                    max_center_r2,
                    0.0,
                    0,
                    &mut out,
                );
                let counted = pv_model::count_holes_within(
                    f64::from(max_center_r),
                    pattern,
                    f64::from(pitch),
                );
                assert_eq!(
                    counted,
                    out.len(),
                    "排列 {pattern:?} 限定圆 {limit_dia} 管心距 {pitch} 门禁计数与生成器网格不一致"
                );
            }
        }
    }

    #[test]
    fn u_tube_enforces_symmetric_legs_and_min_bend_radius() {
        let u = solve_tube_layout(&base_spec(
            TubeBundleKind::UTube,
            TubeLayoutPattern::Triangular30,
        ));
        assert!(u.within_outer_limit_circle);
        assert!(u.u_tube_count > 100);
        assert_eq!(u.straight_leg_count, u.u_tube_count * 2);
        assert!(u.actual_min_bend_radius_mm >= 50.0);
    }

    #[test]
    fn segmental_baffle_and_u_bend_generate_valid_geometry() {
        let baffle = make_segmental_baffle(460.0, 10.0, 500.0, 0.25, false, 32);
        assert!(!baffle.vertices.is_empty());
        assert!(!baffle.indices.is_empty());
        assert!(!baffle.edge_positions.is_empty());

        let ub = make_u_bend_tube(100.0, 64.0, 12.5, 4500.0, 8, 8);
        assert!(!ub.vertices.is_empty());
        assert!(!ub.indices.is_empty());
        // 双壁空心 U 形弯管应同时包含外管壁（12.5mm）与内管壁（10.5mm）顶点
        let mut has_inner = false;
        let mut has_outer = false;
        for v in &ub.vertices {
            let dx = v.position[0] - 100.0;
            let dy = v.position[1];
            let dz = v.position[2] - 4500.0;
            let r_center = (dy * dy + dz * dz).sqrt();
            let d_tube = (dx * dx + (r_center - 64.0).powi(2)).sqrt();
            if (d_tube - 10.5).abs() < 0.2 {
                has_inner = true;
            }
            if (d_tube - 12.5).abs() < 0.2 {
                has_outer = true;
            }
        }
        assert!(has_inner && has_outer, "U形弯管应具备真实内外双壁");
    }

    fn dummy_cyl(_r: f32, _h: f32, _segs: usize) -> CadMesh {
        CadMesh::default()
    }

    #[test]
    fn overrides_apply_center_exclusion_deleted_tubes_and_u_tube_symmetric_pairing() {
        let fixed = base_spec(
            TubeBundleKind::FixedTubesheet,
            TubeLayoutPattern::Triangular30,
        );
        let full = build_tube_bundle_assembly(&fixed, Mat4::IDENTITY, 7930.0, dummy_cyl);
        let with_ov = build_tube_bundle_assembly_with_overrides(
            &fixed,
            &TubeLayoutOverrides {
                center_exclude_dia_mm: 200.0,
                disabled_indices: &[0, 1],
                tie_rod_indices: &[2, 3],
            },
            Mat4::IDENTITY,
            7930.0,
            dummy_cyl,
        );
        assert!(with_ov.instances.len() < full.instances.len());
        assert!(with_ov.props.outer_area_m2 < full.props.outer_area_m2);

        // U 形管删除单腿也必须自动成对剔除对应弯管与双腿，保证直管腿数为偶数且等于 2 * u_tube_count
        let u_spec = base_spec(TubeBundleKind::UTube, TubeLayoutPattern::Triangular30);
        let u_full = build_tube_bundle_assembly(&u_spec, Mat4::IDENTITY, 7930.0, dummy_cyl);
        let u_ov = build_tube_bundle_assembly_with_overrides(
            &u_spec,
            &TubeLayoutOverrides {
                center_exclude_dia_mm: 0.0,
                disabled_indices: &[0],
                tie_rod_indices: &[2],
            },
            Mat4::IDENTITY,
            7930.0,
            dummy_cyl,
        );
        assert_eq!(u_ov.layout.u_tube_count + 2, u_full.layout.u_tube_count);
        assert_eq!(u_ov.layout.straight_leg_count, u_ov.layout.u_tube_count * 2);
        assert_eq!(u_ov.instances.len(), u_ov.layout.straight_leg_count);

        // 折流板切口弦线 E1 统一使用 baffle_r = r_limit * 1.02
        let e1 = baffle_cut_y_mm(1000.0, 0.25);
        assert!((e1 - 500.0 * 1.02 * 0.5).abs() < 1e-4);
    }

    #[test]
    fn custom_tube_wall_thickness_affects_weight_and_u_bend_inner_wall() {
        let mut thin = base_spec(TubeBundleKind::UTube, TubeLayoutPattern::Triangular30);
        thin.tube_wall_thickness_mm = 2.0;
        let mut thick = thin;
        thick.tube_wall_thickness_mm = 3.0;

        let built_thin = build_tube_bundle_assembly(&thin, Mat4::IDENTITY, 7930.0, dummy_cyl);
        let built_thick = build_tube_bundle_assembly(&thick, Mat4::IDENTITY, 7930.0, dummy_cyl);
        assert!(built_thick.props.weight_kg > built_thin.props.weight_kg * 1.35);
    }
}
