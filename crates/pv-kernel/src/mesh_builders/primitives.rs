//! 标准参数化回转/实体/法兰/封头/球壳/膨胀节网格原语生成器

use super::{ShellOpening, SphereOpening, build_revolved_shell_with_openings, push_quad};
use crate::{
    bolt_hole_angle_deg, mesh_precision, scale_hole_refine, scale_meridional_segs,
    scale_radial_segs,
};
use glam::{Mat4, Vec3};
use pv_geom::{CadMesh, MeshVertex};
use pv_model::SphericalHeadKind;
use std::f32::consts::TAU;

/// 生成带壁厚的空心圆筒/锥壳，同时生成两端圆环黑色轮廓硬边
pub(crate) fn make_hollow_frustum(
    r0_in: f32,
    r0_out: f32,
    r1_in: f32,
    r1_out: f32,
    z0: f32,
    z1: f32,
    segs: usize,
    with_edges: bool,
) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    let dz = z1 - z0;
    let dr_out = r1_out - r0_out;
    let dr_in = r1_in - r0_in;

    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        // 外壁
        let o00 = Vec3::new(r0_out * c0, r0_out * s0, z0);
        let o01 = Vec3::new(r0_out * c1, r0_out * s1, z0);
        let o11 = Vec3::new(r1_out * c1, r1_out * s1, z1);
        let o10 = Vec3::new(r1_out * c0, r1_out * s0, z1);
        let no0 = Vec3::new(c0 * dz, s0 * dz, -dr_out).normalize_or_zero();
        let no1 = Vec3::new(c1 * dz, s1 * dz, -dr_out).normalize_or_zero();
        push_quad(&mut mesh, o00, o01, o11, o10, no0, no1, no1, no0);

        // 内壁
        let i00 = Vec3::new(r0_in * c0, r0_in * s0, z0);
        let i01 = Vec3::new(r0_in * c1, r0_in * s1, z0);
        let i11 = Vec3::new(r1_in * c1, r1_in * s1, z1);
        let i10 = Vec3::new(r1_in * c0, r1_in * s0, z1);
        let ni0 = Vec3::new(-c0 * dz, -s0 * dz, dr_in).normalize_or_zero();
        let ni1 = Vec3::new(-c1 * dz, -s1 * dz, dr_in).normalize_or_zero();
        push_quad(&mut mesh, i00, i10, i11, i01, ni0, ni0, ni1, ni1);

        // 起始端环面
        let n_start = -Vec3::Z;
        push_quad(
            &mut mesh, i00, i01, o01, o00, n_start, n_start, n_start, n_start,
        );

        // 终止端环面
        let n_end = Vec3::Z;
        push_quad(&mut mesh, o10, o11, i11, i10, n_end, n_end, n_end, n_end);

        if with_edges {
            mesh.edge_positions.extend_from_slice(&[
                o00.to_array(),
                o01.to_array(),
                o10.to_array(),
                o11.to_array(),
            ]);
            // 4 条轴向母线增加工业轮廓清晰度
            if i % (segs / 4).max(1) == 0 {
                mesh.edge_positions
                    .extend_from_slice(&[o00.to_array(), o10.to_array()]);
            }
        }
    }
    mesh
}

/// 生成起终截面中心偏置的斜接空心锥壳 / 偏心圆台网格（如釜式换热器 `3E-128` 上切平齐偏心锥壳）
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_eccentric_hollow_frustum(
    r0_in: f32,
    r0_out: f32,
    r1_in: f32,
    r1_out: f32,
    z0: f32,
    z1: f32,
    dx_end: f32,
    dy_end: f32,
    segs: usize,
    with_edges: bool,
) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    let end_off = Vec3::new(dx_end, dy_end, 0.0);

    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let o00 = Vec3::new(r0_out * c0, r0_out * s0, z0);
        let o01 = Vec3::new(r0_out * c1, r0_out * s1, z0);
        let o10 = end_off + Vec3::new(r1_out * c0, r1_out * s0, z1);
        let o11 = end_off + Vec3::new(r1_out * c1, r1_out * s1, z1);
        let t0 = Vec3::new(-s0, c0, 0.0);
        let t1 = Vec3::new(-s1, c1, 0.0);
        let no0 = t0.cross(o10 - o00).normalize_or_zero();
        let no1 = t1.cross(o11 - o01).normalize_or_zero();
        push_quad(&mut mesh, o00, o01, o11, o10, no0, no1, no1, no0);

        let i00 = Vec3::new(r0_in * c0, r0_in * s0, z0);
        let i01 = Vec3::new(r0_in * c1, r0_in * s1, z0);
        let i10 = end_off + Vec3::new(r1_in * c0, r1_in * s0, z1);
        let i11 = end_off + Vec3::new(r1_in * c1, r1_in * s1, z1);
        let ni0 = (i10 - i00).cross(t0).normalize_or_zero();
        let ni1 = (i11 - i01).cross(t1).normalize_or_zero();
        push_quad(&mut mesh, i00, i10, i11, i01, ni0, ni0, ni1, ni1);

        let n_start = -Vec3::Z;
        push_quad(
            &mut mesh, i00, i01, o01, o00, n_start, n_start, n_start, n_start,
        );
        let n_end = Vec3::Z;
        push_quad(&mut mesh, o10, o11, i11, i10, n_end, n_end, n_end, n_end);

        if with_edges {
            mesh.edge_positions.extend_from_slice(&[
                o00.to_array(),
                o01.to_array(),
                o10.to_array(),
                o11.to_array(),
            ]);
            if i % (segs / 4).max(1) == 0 {
                mesh.edge_positions
                    .extend_from_slice(&[o00.to_array(), o10.to_array()]);
            }
        }
    }
    mesh
}

/// 生成连续空间螺旋盘管 / 贴壁外半管实体网格
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_helical_tube_mesh(
    coil_r: f32,
    coil_r_end: f32,
    tube_r: f32,
    z0: f32,
    length: f32,
    pitch: f32,
    half_pipe_outer: bool,
    start_angle_rad: f32,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    // 盘管半径沿轴向从 coil_r 线性变化到 coil_r_end：
    // 圆柱体上二者相等（等径螺旋），锥体上不相等（锥面螺旋，贴合渐缩母线）。
    let r_start = coil_r.max(40.0);
    let r_end = coil_r_end.max(40.0);
    let dr = r_end - r_start;
    let tr = tube_r.clamp(6.0, 90.0);
    let len = length.max(60.0);
    let p = pitch.max(tr * 1.8);
    let turns = (len / p).clamp(0.4, 60.0);
    let sweep_rad = turns * TAU;
    let steps = ((turns * 36.0).ceil() as usize).clamp(24, 720);
    let ring_segs = scale_radial_segs(12).clamp(16, 36);

    let phis: Vec<f32> = if half_pipe_outer {
        // 半圆外半管弧从 -90° 至 +90° 外凸，再封闭内侧贴壳底平面
        (0..=ring_segs)
            .map(|j| {
                -std::f32::consts::FRAC_PI_2 + (j as f32 / ring_segs as f32) * std::f32::consts::PI
            })
            .collect()
    } else {
        (0..=ring_segs)
            .map(|j| (j as f32 / ring_segs as f32) * TAU)
            .collect()
    };

    let sample_ring = |k: usize| -> (Vec3, Vec3, Vec<Vec3>, Vec<Vec3>) {
        let frac = k as f32 / steps as f32;
        let theta = start_angle_rad + sweep_rad * frac;
        let z = z0 + len * frac;
        // 半径按轴向进度线性插值：圆柱体 dr=0 时退化为等径，锥体贴合渐缩母线
        let r_k = r_start + dr * frac;
        let (ct, st) = (theta.cos(), theta.sin());
        let center = Vec3::new(r_k * ct, r_k * st, z);
        // 切线 = d(center)/d(frac)：
        //   x = r_k·cosθ → dr·cosθ − r_k·sinθ·dθ/dfrac
        //   y = r_k·sinθ → dr·sinθ + r_k·cosθ·dθ/dfrac
        //   z = len
        let tangent = Vec3::new(
            dr * ct - r_k * st * sweep_rad,
            dr * st + r_k * ct * sweep_rad,
            len,
        )
        .normalize_or_zero();
        let radial = Vec3::new(ct, st, 0.0);
        let binorm = tangent.cross(radial).normalize_or_zero();
        let mut pts = Vec::with_capacity(phis.len() + usize::from(half_pipe_outer));
        let mut norms = Vec::with_capacity(phis.len() + usize::from(half_pipe_outer));
        for &phi in &phis {
            let n = (radial * phi.cos() + binorm * phi.sin()).normalize_or_zero();
            pts.push(center + n * tr);
            norms.push(n);
        }
        if half_pipe_outer {
            // 闭合半圆底边连接
            let p_close = center - binorm * tr;
            pts.push(p_close);
            norms.push(-radial);
        }
        (center, tangent, pts, norms)
    };

    let (c0, t0, mut prev_pts, mut prev_norms) = sample_ring(0);
    // 起始端盖
    for j in 0..prev_pts.len().saturating_sub(1) {
        let p_a = prev_pts[j];
        let p_b = prev_pts[j + 1];
        push_quad(&mut mesh, c0, p_b, p_a, c0, -t0, -t0, -t0, -t0);
    }

    for k in 1..=steps {
        let (ck, tk, cur_pts, cur_norms) = sample_ring(k);
        let n_seg = cur_pts.len().min(prev_pts.len()).saturating_sub(1);
        for j in 0..n_seg {
            push_quad(
                &mut mesh,
                prev_pts[j],
                prev_pts[j + 1],
                cur_pts[j + 1],
                cur_pts[j],
                prev_norms[j],
                prev_norms[j + 1],
                cur_norms[j + 1],
                cur_norms[j],
            );
        }
        if k == steps {
            for j in 0..n_seg {
                push_quad(
                    &mut mesh,
                    ck,
                    cur_pts[j],
                    cur_pts[j + 1],
                    ck,
                    tk,
                    tk,
                    tk,
                    tk,
                );
            }
        }
        prev_pts = cur_pts;
        prev_norms = cur_norms;
    }
    mesh
}

/// 生成标准 90° 空心环面弯管段（外管壁 + 内管壁 + 两端圆环轮廓硬边）
///
/// 弯管曲率中心位于 `(0, bend_r, 0)`，在 YZ 平面上从 `alpha=0`（切向为 +Z）平滑弯转 90° 至 `alpha=PI/2`（切向为 +Y）
pub(crate) fn make_hollow_elbow_90(
    r_in: f32,
    r_out: f32,
    bend_r: f32,
    arc_segs: usize,
    ring_segs: usize,
    with_edges: bool,
) -> CadMesh {
    let arc_segs = scale_meridional_segs(arc_segs.max(16));
    let ring_segs = scale_radial_segs(ring_segs.max(20));
    let mut mesh = CadMesh::default();
    let r_b = bend_r.max(r_out * 1.05);

    // 沿 90° 圆弧划分 arc_segs 个微元段
    for i in 0..arc_segs {
        let a0 = (i as f32 / arc_segs as f32) * std::f32::consts::FRAC_PI_2;
        let a1 = ((i + 1) as f32 / arc_segs as f32) * std::f32::consts::FRAC_PI_2;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();

        // 弯管中心线上点：alpha=0 -> (0, 0, 0); alpha=PI/2 -> (0, r_b, r_b)
        let center0 = Vec3::new(0.0, r_b * (1.0 - c0), r_b * s0);
        let center1 = Vec3::new(0.0, r_b * (1.0 - c1), r_b * s1);

        // 主曲率法向单位向量 N（朝向弯管弯曲外侧，即 +Y / -Z 方向）
        let rad0 = Vec3::new(0.0, -c0, s0);
        let rad1 = Vec3::new(0.0, -c1, s1);

        for j in 0..ring_segs {
            let p0 = (j as f32 / ring_segs as f32) * TAU;
            let p1 = ((j + 1) as f32 / ring_segs as f32) * TAU;
            let (sp0, cp0) = p0.sin_cos();
            let (sp1, cp1) = p1.sin_cos();

            // 截面局部径向单位向量
            let n00 = Vec3::new(cp0, rad0.y * sp0, rad0.z * sp0).normalize_or_zero();
            let n01 = Vec3::new(cp1, rad0.y * sp1, rad0.z * sp1).normalize_or_zero();
            let n11 = Vec3::new(cp1, rad1.y * sp1, rad1.z * sp1).normalize_or_zero();
            let n10 = Vec3::new(cp0, rad1.y * sp0, rad1.z * sp0).normalize_or_zero();

            // 外管壁
            let o00 = center0 + n00 * r_out;
            let o01 = center0 + n01 * r_out;
            let o11 = center1 + n11 * r_out;
            let o10 = center1 + n10 * r_out;
            push_quad(&mut mesh, o00, o01, o11, o10, n00, n01, n11, n10);

            // 内管壁
            let i00 = center0 + n00 * r_in;
            let i01 = center0 + n01 * r_in;
            let i11 = center1 + n11 * r_in;
            let i10 = center1 + n10 * r_in;
            push_quad(&mut mesh, i00, i10, i11, i01, -n00, -n10, -n11, -n01);

            // 起始端环面（alpha = 0, 切向为 -Z）
            if i == 0 {
                let nb = -Vec3::Z;
                push_quad(&mut mesh, i00, i01, o01, o00, nb, nb, nb, nb);
            }
            // 终止端环面（alpha = PI/2, 切向为 +Y）
            if i == arc_segs - 1 {
                let nt = Vec3::Y;
                push_quad(&mut mesh, o10, o11, i11, i10, nt, nt, nt, nt);
            }

            if with_edges {
                if i == 0 {
                    mesh.edge_positions
                        .extend_from_slice(&[o00.to_array(), o01.to_array()]);
                }
                if i == arc_segs - 1 {
                    mesh.edge_positions
                        .extend_from_slice(&[o10.to_array(), o11.to_array()]);
                }
                if j % (ring_segs / 4).max(1) == 0 {
                    mesh.edge_positions
                        .extend_from_slice(&[o00.to_array(), o10.to_array()]);
                }
            }
        }
    }
    mesh
}

/// 设备法兰螺栓孔排布参数统一计算：返回 `(孔数, 螺栓中心圆半径 bcd_r, 螺栓孔半径 hole_r)`
pub(crate) fn equipment_flange_bolt_layout(ri: f32, ro: f32, bolt_count: u32) -> (u32, f32, f32) {
    let n_bolts = bolt_count.clamp(8, 48);
    let bcd_r = (ri + ro) * 0.5 + (ro - ri) * 0.12;
    let hole_r = ((ro - ri) * 0.15).clamp(8.0, 22.0);
    (n_bolts, bcd_r, hole_r)
}

/// 生成带真实圆形螺栓通孔的法兰环网格（按 SEC-17 跨对称轴均布 `n_bolts` 个通孔，含内孔壁与孔口硬边）
pub(crate) fn make_perforated_flange_ring(
    r_in: f32,
    r_out: f32,
    z0: f32,
    z1: f32,
    bcd_r: f32,
    hole_r: f32,
    n_bolts: u32,
    with_edges: bool,
) -> CadMesh {
    let z_lo = z0.min(z1);
    let z_hi = z0.max(z1);
    if n_bolts < 3 || r_out <= r_in + 4.0 || (z_hi - z_lo) < 1e-3 {
        return make_hollow_frustum(r_in, r_out, r_in, r_out, z_lo, z_hi, 36, with_edges);
    }
    let half_sector = std::f32::consts::PI / (n_bolts as f32);
    // 保证孔扇区 [-beta, +beta] 对孔心 (bcd_r, 0) 严格星形可见（内圆弧切角上限）
    let tan_limit = (r_in / bcd_r.max(1e-3)).clamp(-0.998, 0.998).acos();
    let beta = half_sector.min(tan_limit * 0.90);
    let max_r_radial = ((bcd_r - r_in).min(r_out - bcd_r) - 1.5).max(0.0);
    let max_r_chord = bcd_r * beta.sin() * 0.82;
    let hr = hole_r.min(max_r_radial).min(max_r_chord);
    if hr < 1.5 || beta < 1e-3 {
        return make_hollow_frustum(r_in, r_out, r_in, r_out, z_lo, z_hi, 36, with_edges);
    }

    let (arc_segs, rad_segs, side_step) = match mesh_precision() {
        1 => (8_usize, 3_usize, 0.10_f32),
        2 => (12_usize, 4_usize, 0.07_f32),
        3 => (16_usize, 6_usize, 0.045_f32), // 默认 3 档：螺栓孔周 44 段，外圆弧 16 段，圆润细腻
        4 => (22_usize, 8_usize, 0.030_f32), // 4 档：螺栓孔 60 段
        _ => (28_usize, 10_usize, 0.020_f32), // 5 档：螺栓孔 76 段
    };

    // 统一径向步长表与相邻扇区共享边界单位方向表：确保跨扇区接缝顶点按位完全一致（消除 0.005mm 量化边界抖动）
    let mut r_steps = Vec::with_capacity(rad_segs + 1);
    r_steps.push(r_in);
    for j in 1..rad_segs {
        r_steps.push(r_in + (r_out - r_in) * (j as f32 / rad_segs as f32));
    }
    r_steps.push(r_out);

    let seam_dirs: Vec<glam::Vec2> = (0..n_bolts)
        .map(|bi| {
            let a = (bolt_hole_angle_deg(n_bolts, bi) as f32).to_radians() - half_sector;
            glam::Vec2::new(a.cos(), a.sin())
        })
        .collect();

    let side_span = half_sector - beta;
    let has_bridge = side_span > 1e-4;
    let n_top = Vec3::Z;
    let n_bot = -Vec3::Z;
    let mut mesh = CadMesh::default();

    for bi in 0..n_bolts {
        let hole_ang = (bolt_hole_angle_deg(n_bolts, bi) as f32).to_radians();
        let hole_dir = glam::Vec2::new(hole_ang.cos(), hole_ang.sin());
        let center = hole_dir * bcd_r;

        let dir_seam_lo = seam_dirs[bi as usize];
        let dir_seam_hi = seam_dirs[((bi + 1) % n_bolts) as usize];
        let (dir_beta_lo, dir_beta_hi) = if has_bridge {
            let a_lo = hole_ang - beta;
            let a_hi = hole_ang + beta;
            (
                glam::Vec2::new(a_lo.cos(), a_lo.sin()),
                glam::Vec2::new(a_hi.cos(), a_hi.sin()),
            )
        } else {
            (dir_seam_lo, dir_seam_hi)
        };

        let mut arc_dirs = Vec::with_capacity(arc_segs + 1);
        arc_dirs.push(dir_beta_lo);
        for i in 1..arc_segs {
            let a = hole_ang - beta + 2.0 * beta * (i as f32 / arc_segs as f32);
            arc_dirs.push(glam::Vec2::new(a.cos(), a.sin()));
        }
        arc_dirs.push(dir_beta_hi);

        let mut perim = Vec::with_capacity(2 * (arc_segs + rad_segs));
        // 1. 外圆弧：-beta -> +beta
        for &d in &arc_dirs[..arc_segs] {
            perim.push(d * r_out);
        }
        // 2. 上径向边（+beta）：r_out -> r_in
        for j in 0..rad_segs {
            perim.push(dir_beta_hi * r_steps[rad_segs - j]);
        }
        // 3. 内圆弧：+beta -> -beta
        for i in 0..arc_segs {
            perim.push(arc_dirs[arc_segs - i] * r_in);
        }
        // 4. 下径向边（-beta）：r_in -> r_out
        for &r in &r_steps[..rad_segs] {
            perim.push(dir_beta_lo * r);
        }

        let m = perim.len();
        for k in 0..m {
            let q0 = perim[k];
            let q1 = perim[(k + 1) % m];
            let d0 = (q0 - center).normalize_or_zero();
            let d1 = (q1 - center).normalize_or_zero();
            let h0 = center + d0 * hr;
            let h1 = center + d1 * hr;

            let h0_lo = Vec3::new(h0.x, h0.y, z_lo);
            let h1_lo = Vec3::new(h1.x, h1.y, z_lo);
            let h0_hi = Vec3::new(h0.x, h0.y, z_hi);
            let h1_hi = Vec3::new(h1.x, h1.y, z_hi);

            let q0_lo = Vec3::new(q0.x, q0.y, z_lo);
            let q1_lo = Vec3::new(q1.x, q1.y, z_lo);
            let q0_hi = Vec3::new(q0.x, q0.y, z_hi);
            let q1_hi = Vec3::new(q1.x, q1.y, z_hi);

            // 上端面 (+Z) 与下端面 (-Z)
            push_quad(
                &mut mesh, h0_hi, q0_hi, q1_hi, h1_hi, n_top, n_top, n_top, n_top,
            );
            push_quad(
                &mut mesh, h0_lo, h1_lo, q1_lo, q0_lo, n_bot, n_bot, n_bot, n_bot,
            );

            // 螺栓孔圆柱内壁（法向指向孔心）
            let nh0 = Vec3::new(-d0.x, -d0.y, 0.0);
            let nh1 = Vec3::new(-d1.x, -d1.y, 0.0);
            push_quad(&mut mesh, h0_lo, h0_hi, h1_hi, h1_lo, nh0, nh0, nh1, nh1);

            if with_edges {
                mesh.edge_positions.extend_from_slice(&[
                    h0_lo.to_array(),
                    h1_lo.to_array(),
                    h0_hi.to_array(),
                    h1_hi.to_array(),
                ]);
            }
        }

        // 孔扇区 [-beta, +beta] 的外柱壁与内柱壁
        for i in 0..arc_segs {
            let d0 = arc_dirs[i];
            let d1 = arc_dirs[i + 1];

            let o00 = Vec3::new(r_out * d0.x, r_out * d0.y, z_lo);
            let o01 = Vec3::new(r_out * d1.x, r_out * d1.y, z_lo);
            let o11 = Vec3::new(r_out * d1.x, r_out * d1.y, z_hi);
            let o10 = Vec3::new(r_out * d0.x, r_out * d0.y, z_hi);
            let no0 = Vec3::new(d0.x, d0.y, 0.0);
            let no1 = Vec3::new(d1.x, d1.y, 0.0);
            push_quad(&mut mesh, o00, o01, o11, o10, no0, no1, no1, no0);

            let i00 = Vec3::new(r_in * d0.x, r_in * d0.y, z_lo);
            let i01 = Vec3::new(r_in * d1.x, r_in * d1.y, z_lo);
            let i11 = Vec3::new(r_in * d1.x, r_in * d1.y, z_hi);
            let i10 = Vec3::new(r_in * d0.x, r_in * d0.y, z_hi);
            let ni0 = Vec3::new(-d0.x, -d0.y, 0.0);
            let ni1 = Vec3::new(-d1.x, -d1.y, 0.0);
            push_quad(&mut mesh, i00, i10, i11, i01, ni0, ni0, ni1, ni1);

            if with_edges {
                mesh.edge_positions.extend_from_slice(&[
                    o00.to_array(),
                    o01.to_array(),
                    o10.to_array(),
                    o11.to_array(),
                    i00.to_array(),
                    i01.to_array(),
                    i10.to_array(),
                    i11.to_array(),
                ]);
            }
        }

        // 若 beta < half_sector，补齐左右两侧纯环形桥接带 [-half_sector, -beta] 与 [+beta, +half_sector]
        if has_bridge {
            let side_segs = ((side_span / side_step).ceil() as usize).clamp(2, 16);
            for (a_start, a_end, d_start, d_end) in [
                (
                    hole_ang - half_sector,
                    hole_ang - beta,
                    dir_seam_lo,
                    dir_beta_lo,
                ),
                (
                    hole_ang + beta,
                    hole_ang + half_sector,
                    dir_beta_hi,
                    dir_seam_hi,
                ),
            ] {
                let mut bridge_dirs = Vec::with_capacity(side_segs + 1);
                bridge_dirs.push(d_start);
                for s in 1..side_segs {
                    let a = a_start + (a_end - a_start) * (s as f32 / side_segs as f32);
                    bridge_dirs.push(glam::Vec2::new(a.cos(), a.sin()));
                }
                bridge_dirs.push(d_end);

                for s in 0..side_segs {
                    let d0 = bridge_dirs[s];
                    let d1 = bridge_dirs[s + 1];

                    let o00 = Vec3::new(r_out * d0.x, r_out * d0.y, z_lo);
                    let o01 = Vec3::new(r_out * d1.x, r_out * d1.y, z_lo);
                    let o11 = Vec3::new(r_out * d1.x, r_out * d1.y, z_hi);
                    let o10 = Vec3::new(r_out * d0.x, r_out * d0.y, z_hi);
                    let no0 = Vec3::new(d0.x, d0.y, 0.0);
                    let no1 = Vec3::new(d1.x, d1.y, 0.0);
                    push_quad(&mut mesh, o00, o01, o11, o10, no0, no1, no1, no0);

                    let i00 = Vec3::new(r_in * d0.x, r_in * d0.y, z_lo);
                    let i01 = Vec3::new(r_in * d1.x, r_in * d1.y, z_lo);
                    let i11 = Vec3::new(r_in * d1.x, r_in * d1.y, z_hi);
                    let i10 = Vec3::new(r_in * d0.x, r_in * d0.y, z_hi);
                    let ni0 = Vec3::new(-d0.x, -d0.y, 0.0);
                    let ni1 = Vec3::new(-d1.x, -d1.y, 0.0);
                    push_quad(&mut mesh, i00, i10, i11, i01, ni0, ni0, ni1, ni1);

                    for rs in 0..rad_segs {
                        let ra = r_steps[rs];
                        let rb = r_steps[rs + 1];
                        let a_lo = Vec3::new(ra * d0.x, ra * d0.y, z_lo);
                        let b_lo = Vec3::new(ra * d1.x, ra * d1.y, z_lo);
                        let c_lo = Vec3::new(rb * d1.x, rb * d1.y, z_lo);
                        let d_lo = Vec3::new(rb * d0.x, rb * d0.y, z_lo);
                        push_quad(
                            &mut mesh, a_lo, b_lo, c_lo, d_lo, n_bot, n_bot, n_bot, n_bot,
                        );

                        let a_hi = Vec3::new(ra * d0.x, ra * d0.y, z_hi);
                        let b_hi = Vec3::new(ra * d1.x, ra * d1.y, z_hi);
                        let c_hi = Vec3::new(rb * d1.x, rb * d1.y, z_hi);
                        let d_hi = Vec3::new(rb * d0.x, rb * d0.y, z_hi);
                        push_quad(
                            &mut mesh, d_hi, c_hi, b_hi, a_hi, n_top, n_top, n_top, n_top,
                        );
                    }

                    if with_edges {
                        mesh.edge_positions.extend_from_slice(&[
                            o00.to_array(),
                            o01.to_array(),
                            o10.to_array(),
                            o11.to_array(),
                            i00.to_array(),
                            i01.to_array(),
                            i10.to_array(),
                            i11.to_array(),
                        ]);
                    }
                }
            }
        }
    }
    mesh
}

/// 生成带周边螺栓通孔的盲板法兰盖（实心中心圆盘 + 外圈带孔法兰环）
pub(crate) fn make_perforated_blind_flange(
    r_out: f32,
    z0: f32,
    z1: f32,
    bcd_r: f32,
    hole_r: f32,
    n_bolts: u32,
    with_edges: bool,
) -> CadMesh {
    let z_lo = z0.min(z1);
    let z_hi = z0.max(z1);
    let r_core = (bcd_r - hole_r * 1.45).max(r_out * 0.20);
    if r_core >= bcd_r - hole_r - 1.5 || r_core <= 2.0 {
        let mut m = CadMesh::default();
        let cyl = make_solid_cylinder(r_out, z_hi - z_lo, 32);
        m.append_transformed(&cyl, Mat4::from_translation(Vec3::new(0.0, 0.0, z_lo)));
        return m;
    }
    let mut mesh = make_perforated_flange_ring(
        r_core, r_out, z_lo, z_hi, bcd_r, hole_r, n_bolts, with_edges,
    );
    let core = make_solid_cylinder(r_core, z_hi - z_lo, 20);
    mesh.append_transformed(&core, Mat4::from_translation(Vec3::new(0.0, 0.0, z_lo)));
    mesh
}

/// 生成实心圆柱（管板 / 平盖 / 螺栓 / 换热管模板）
pub(crate) fn make_solid_cylinder(radius: f32, height: f32, segs: usize) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    let bot_c = Vec3::new(0.0, 0.0, 0.0);
    let top_c = Vec3::new(0.0, 0.0, height);
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());
        let b0 = Vec3::new(radius * c0, radius * s0, 0.0);
        let b1 = Vec3::new(radius * c1, radius * s1, 0.0);
        let t1 = Vec3::new(radius * c1, radius * s1, height);
        let t0 = Vec3::new(radius * c0, radius * s0, height);
        let n0 = Vec3::new(c0, s0, 0.0);
        let n1 = Vec3::new(c1, s1, 0.0);
        push_quad(&mut mesh, b0, b1, t1, t0, n0, n1, n1, n0);

        // 顶底盖三角扇
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(MeshVertex {
            position: bot_c.to_array(),
            normal: [0.0, 0.0, -1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: b1.to_array(),
            normal: [0.0, 0.0, -1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: b0.to_array(),
            normal: [0.0, 0.0, -1.0],
        });
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);

        let base_t = mesh.vertices.len() as u32;
        mesh.vertices.push(MeshVertex {
            position: top_c.to_array(),
            normal: [0.0, 0.0, 1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: t0.to_array(),
            normal: [0.0, 0.0, 1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: t1.to_array(),
            normal: [0.0, 0.0, 1.0],
        });
        mesh.indices
            .extend_from_slice(&[base_t, base_t + 1, base_t + 2]);

        if segs >= 24 {
            mesh.edge_positions.extend_from_slice(&[
                b0.to_array(),
                b1.to_array(),
                t0.to_array(),
                t1.to_array(),
            ]);
        }
    }
    mesh
}

/// 生成 2:1 标准椭圆封头回转壳体（支持极点轴向通孔与非极点径向开孔）
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_elliptical_head(
    r_inner: f32,
    thk: f32,
    straight_h: f32,
    flipped: bool,
    u_segs: usize,
    v_segs: usize,
    polar_hole_r: f32,
    radial_openings: &[ShellOpening],
) -> CadMesh {
    let v_segs = scale_meridional_segs(v_segs);
    let r_out = r_inner + thk;
    let dome_h_out = r_out * 0.5;
    let dome_h_in = r_inner * 0.5;
    let total_h = dome_h_out + straight_h;
    let has_hole = polar_hole_r > 2.0;
    let hr = if has_hole {
        polar_hole_r.min(r_inner * 0.82)
    } else {
        0.0
    };

    let phi_max_out = if has_hole {
        (hr / r_out).clamp(0.0, 0.98).acos()
    } else {
        std::f32::consts::FRAC_PI_2
    };
    let mut outer_profile: Vec<(f32, f32)> = Vec::with_capacity(v_segs + 3);
    outer_profile.push((r_out, 0.0));
    outer_profile.push((r_out, straight_h));
    for j in 1..=v_segs {
        let phi = (j as f32 / v_segs as f32) * phi_max_out;
        outer_profile.push((r_out * phi.cos(), straight_h + dome_h_out * phi.sin()));
    }

    let phi_max_in = if has_hole {
        (hr / r_inner).clamp(0.0, 0.98).acos()
    } else {
        std::f32::consts::FRAC_PI_2
    };
    let mut inner_profile: Vec<(f32, f32)> = Vec::with_capacity(v_segs + 3);
    inner_profile.push((r_inner, 0.0));
    inner_profile.push((r_inner, straight_h));
    for j in 1..=v_segs {
        let phi = (j as f32 / v_segs as f32) * phi_max_in;
        inner_profile.push((r_inner * phi.cos(), straight_h + dome_h_in * phi.sin()));
    }

    build_revolved_shell_with_openings(
        &outer_profile,
        &inner_profile,
        total_h,
        flipped,
        u_segs,
        hr,
        radial_openings,
    )
}

/// 生成球罐 UV 球壳（附带赤道/温带瓜瓣分缝黑线）
pub(crate) fn make_uv_sphere(radius: f32, center: Vec3, u_segs: usize, v_segs: usize) -> CadMesh {
    let u_segs = scale_radial_segs(u_segs);
    let v_segs = scale_meridional_segs(v_segs);
    let mut mesh = CadMesh::default();
    for j in 0..v_segs {
        let theta0 = (j as f32 / v_segs as f32) * std::f32::consts::PI;
        let theta1 = ((j + 1) as f32 / v_segs as f32) * std::f32::consts::PI;
        for i in 0..u_segs {
            let phi0 = (i as f32 / u_segs as f32) * TAU;
            let phi1 = ((i + 1) as f32 / u_segs as f32) * TAU;
            let pt = |th: f32, ph: f32| {
                Vec3::new(
                    radius * th.sin() * ph.cos(),
                    radius * th.sin() * ph.sin(),
                    radius * th.cos(),
                )
            };
            let d00 = pt(theta0, phi0);
            let d01 = pt(theta0, phi1);
            let d11 = pt(theta1, phi1);
            let d10 = pt(theta1, phi0);
            push_quad(
                &mut mesh,
                center + d00,
                center + d10,
                center + d11,
                center + d01,
                d00.normalize_or_zero(),
                d10.normalize_or_zero(),
                d11.normalize_or_zero(),
                d01.normalize_or_zero(),
            );
            // 瓜瓣纬缝与经缝硬边线
            if j == v_segs / 4 || j == v_segs / 2 || j == (3 * v_segs) / 4 {
                mesh.edge_positions
                    .extend_from_slice(&[(center + d00).to_array(), (center + d01).to_array()]);
            }
            if i % (u_segs / 8).max(1) == 0 && j >= v_segs / 4 && j < (3 * v_segs) / 4 {
                mesh.edge_positions
                    .extend_from_slice(&[(center + d00).to_array(), (center + d10).to_array()]);
            }
        }
    }
    mesh
}

/// 生成带真实 3D 极点与径向开孔（含内球壁、壁厚孔壁与相贯线轮廓边）的球罐球壳网格
pub(crate) fn make_uv_sphere_with_openings(
    r_inner: f32,
    thk: f32,
    center: Vec3,
    u_segs: usize,
    v_segs: usize,
    openings: &[SphereOpening],
) -> CadMesh {
    let r_out = r_inner + thk;
    if openings.is_empty() {
        return make_uv_sphere(r_out, center, u_segs, v_segs);
    }
    let u_segs = scale_radial_segs(u_segs);
    let v_segs = scale_meridional_segs(v_segs);
    let hole_refine = scale_hole_refine(14);

    let dedup_sorted = |mut vals: Vec<f32>, eps: f32| -> Vec<f32> {
        vals.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::with_capacity(vals.len());
        for v in vals {
            if out
                .last()
                .map(|&prev| (v - prev).abs() > eps)
                .unwrap_or(true)
            {
                out.push(v);
            }
        }
        out
    };

    let mut th_raw = Vec::with_capacity(v_segs + 1 + openings.len() * (hole_refine + 1));
    let mut ph_raw = Vec::with_capacity(u_segs + 1 + openings.len() * (hole_refine + 1));
    for j in 0..=v_segs {
        th_raw.push((j as f32 / v_segs as f32) * std::f32::consts::PI);
    }
    for i in 0..=u_segs {
        ph_raw.push((i as f32 / u_segs as f32) * TAU);
    }
    for op in openings {
        let d = op.dir.normalize_or_zero();
        let th_c = d.z.clamp(-1.0, 1.0).acos();
        let half_th = ((op.hole_r * 1.28) / r_inner.max(20.0)).clamp(0.05, 1.2);
        for k in 0..=hole_refine {
            let f = (k as f32 / hole_refine as f32) * 2.0 - 1.0;
            th_raw.push((th_c + f * half_th).clamp(0.0, std::f32::consts::PI));
        }
        let sin_c = th_c.sin();
        if sin_c > 0.15 {
            let ph_c = d.y.atan2(d.x).rem_euclid(TAU);
            let half_ph = (half_th / sin_c).clamp(0.08, 1.35);
            for k in 0..=hole_refine {
                let f = (k as f32 / hole_refine as f32) * 2.0 - 1.0;
                ph_raw.push((ph_c + f * half_ph).rem_euclid(TAU));
            }
        }
    }
    th_raw.push(0.0);
    th_raw.push(std::f32::consts::PI);
    ph_raw.push(0.0);
    ph_raw.push(TAU);

    let th_lines = dedup_sorted(th_raw, 1e-4);
    let ph_lines = dedup_sorted(ph_raw, 1e-4);
    let nth = th_lines.len();
    let nph = ph_lines.len();

    let unit_dir = |th: f32, ph: f32| -> Vec3 {
        let (st, ct) = th.sin_cos();
        let (sp, cp) = ph.sin_cos();
        Vec3::new(st * cp, st * sp, ct)
    };
    let eval_sd = |th: f32, ph: f32| -> f32 {
        let p_in = center + unit_dir(th, ph) * r_inner;
        let mut min_sd = f32::INFINITY;
        for op in openings {
            let v = p_in - op.origin;
            let proj = v.dot(op.dir);
            if proj > 0.05 * r_inner {
                let perp = (v - op.dir * proj).length();
                let sd = perp - op.hole_r;
                if sd < min_sd {
                    min_sd = sd;
                }
            }
        }
        min_sd
    };

    let mut sd_grid = vec![0.0f32; nth * nph];
    for j in 0..nth {
        let th = th_lines[j];
        for i in 0..nph {
            sd_grid[j * nph + i] = eval_sd(th, ph_lines[i]);
        }
    }

    let push_tri = |m: &mut CadMesh, a: Vec3, b: Vec3, c: Vec3, na: Vec3, nb: Vec3, nc: Vec3| {
        let base = m.vertices.len() as u32;
        m.vertices.extend([
            MeshVertex {
                position: a.to_array(),
                normal: na.to_array(),
            },
            MeshVertex {
                position: b.to_array(),
                normal: nb.to_array(),
            },
            MeshVertex {
                position: c.to_array(),
                normal: nc.to_array(),
            },
        ]);
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    };

    let mut mesh = CadMesh::default();
    for j in 0..(nth - 1) {
        let th0 = th_lines[j];
        let th1 = th_lines[j + 1];
        for i in 0..(nph - 1) {
            let ph0 = ph_lines[i];
            let ph1 = ph_lines[i + 1];
            // CCW 外法向顺序：(th0, ph0) -> (th1, ph0) -> (th1, ph1) -> (th0, ph1)
            let corners = [(th0, ph0), (th1, ph0), (th1, ph1), (th0, ph1)];
            let sds = [
                sd_grid[j * nph + i],
                sd_grid[(j + 1) * nph + i],
                sd_grid[(j + 1) * nph + (i + 1)],
                sd_grid[j * nph + (i + 1)],
            ];
            if sds.iter().all(|&s| s < 0.0) {
                continue;
            }
            if sds.iter().all(|&s| s >= 0.0) {
                let d0 = unit_dir(th0, ph0);
                let d1 = unit_dir(th1, ph0);
                let d2 = unit_dir(th1, ph1);
                let d3 = unit_dir(th0, ph1);
                push_quad(
                    &mut mesh,
                    center + d0 * r_out,
                    center + d1 * r_out,
                    center + d2 * r_out,
                    center + d3 * r_out,
                    d0,
                    d1,
                    d2,
                    d3,
                );
                push_quad(
                    &mut mesh,
                    center + d0 * r_inner,
                    center + d3 * r_inner,
                    center + d2 * r_inner,
                    center + d1 * r_inner,
                    -d0,
                    -d3,
                    -d2,
                    -d1,
                );
                continue;
            }
            // 对角正负（marching squares 5/10 歧义）：拆成两块独立三角形与两段孔壁，杜绝 bowtie 非水密面
            let pos = [sds[0] >= 0.0, sds[1] >= 0.0, sds[2] >= 0.0, sds[3] >= 0.0];
            let diagonal_ambiguous = (pos[0] && pos[2] && !pos[1] && !pos[3])
                || (!pos[0] && !pos[2] && pos[1] && pos[3]);
            if diagonal_ambiguous {
                let crossing = |k: usize| -> (f32, f32) {
                    let kn = (k + 1) % 4;
                    let s0 = sds[k];
                    let s1 = sds[kn];
                    let denom = s0 - s1;
                    let frac = if denom.abs() > 1e-6 {
                        (s0 / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    (
                        corners[k].0 + (corners[kn].0 - corners[k].0) * frac,
                        corners[k].1 + (corners[kn].1 - corners[k].1) * frac,
                    )
                };
                let emit_tri_pair = |m: &mut CadMesh, p: [(f32, f32); 3]| {
                    let d0 = unit_dir(p[0].0, p[0].1);
                    let da = unit_dir(p[1].0, p[1].1);
                    let db = unit_dir(p[2].0, p[2].1);
                    push_tri(
                        m,
                        center + d0 * r_out,
                        center + da * r_out,
                        center + db * r_out,
                        d0,
                        da,
                        db,
                    );
                    push_tri(
                        m,
                        center + d0 * r_inner,
                        center + db * r_inner,
                        center + da * r_inner,
                        -d0,
                        -db,
                        -da,
                    );
                };
                let emit_bore = |m: &mut CadMesh, a: (f32, f32), b: (f32, f32)| {
                    let da = unit_dir(a.0, a.1);
                    let db = unit_dir(b.0, b.1);
                    let a_out = center + da * r_out;
                    let b_out = center + db * r_out;
                    let a_in = center + da * r_inner;
                    let b_in = center + db * r_inner;
                    let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                    push_quad(m, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore);
                    m.edge_positions.extend_from_slice(&[
                        a_out.to_array(),
                        b_out.to_array(),
                        a_in.to_array(),
                        b_in.to_array(),
                    ]);
                };
                let e = [crossing(0), crossing(1), crossing(2), crossing(3)];
                if pos[0] {
                    emit_tri_pair(&mut mesh, [corners[0], e[0], e[3]]);
                    emit_tri_pair(&mut mesh, [corners[2], e[2], e[1]]);
                    emit_bore(&mut mesh, e[0], e[3]);
                    emit_bore(&mut mesh, e[2], e[1]);
                } else {
                    emit_tri_pair(&mut mesh, [corners[1], e[1], e[0]]);
                    emit_tri_pair(&mut mesh, [corners[3], e[3], e[2]]);
                    emit_bore(&mut mesh, e[1], e[0]);
                    emit_bore(&mut mesh, e[3], e[2]);
                }
                continue;
            }
            let mut poly: Vec<(f32, f32)> = Vec::with_capacity(6);
            let mut exits: Vec<(f32, f32)> = Vec::with_capacity(2);
            let mut entries: Vec<(f32, f32)> = Vec::with_capacity(2);
            for k in 0..4 {
                let kn = (k + 1) % 4;
                let s0 = sds[k];
                let s1 = sds[kn];
                if s0 >= 0.0 {
                    poly.push(corners[k]);
                }
                if (s0 >= 0.0) != (s1 >= 0.0) {
                    let denom = s0 - s1;
                    let frac = if denom.abs() > 1e-6 {
                        (s0 / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    let p = (
                        corners[k].0 + (corners[kn].0 - corners[k].0) * frac,
                        corners[k].1 + (corners[kn].1 - corners[k].1) * frac,
                    );
                    poly.push(p);
                    if s0 >= 0.0 {
                        exits.push(p);
                    } else {
                        entries.push(p);
                    }
                }
            }
            if poly.len() >= 3 {
                let d0 = unit_dir(poly[0].0, poly[0].1);
                let o0 = center + d0 * r_out;
                let i0 = center + d0 * r_inner;
                for m in 1..(poly.len() - 1) {
                    let da = unit_dir(poly[m].0, poly[m].1);
                    let db = unit_dir(poly[m + 1].0, poly[m + 1].1);
                    push_tri(
                        &mut mesh,
                        o0,
                        center + da * r_out,
                        center + db * r_out,
                        d0,
                        da,
                        db,
                    );
                    push_tri(
                        &mut mesh,
                        i0,
                        center + db * r_inner,
                        center + da * r_inner,
                        -d0,
                        -db,
                        -da,
                    );
                }
            }
            for p_idx in 0..exits.len().min(entries.len()) {
                let a = exits[p_idx];
                let b = entries[p_idx];
                let da = unit_dir(a.0, a.1);
                let db = unit_dir(b.0, b.1);
                let a_out = center + da * r_out;
                let b_out = center + db * r_out;
                let a_in = center + da * r_inner;
                let b_in = center + db * r_inner;
                let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                push_quad(
                    &mut mesh, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore,
                );
                mesh.edge_positions.extend_from_slice(&[
                    a_out.to_array(),
                    b_out.to_array(),
                    a_in.to_array(),
                    b_in.to_array(),
                ]);
            }
        }
    }
    mesh
}

/// 生成中心在原点的长方体（附带 12 条黑色硬边）
pub(crate) fn make_box(sx: f32, sy: f32, sz: f32) -> CadMesh {
    let mut mesh = CadMesh::default();
    let hx = sx * 0.5;
    let hy = sy * 0.5;
    let hz = sz * 0.5;
    let c = [
        Vec3::new(-hx, -hy, -hz),
        Vec3::new(hx, -hy, -hz),
        Vec3::new(hx, hy, -hz),
        Vec3::new(-hx, hy, -hz),
        Vec3::new(-hx, -hy, hz),
        Vec3::new(hx, -hy, hz),
        Vec3::new(hx, hy, hz),
        Vec3::new(-hx, hy, hz),
    ];
    let faces = [
        ([0, 3, 2, 1], -Vec3::Z),
        ([4, 5, 6, 7], Vec3::Z),
        ([0, 1, 5, 4], -Vec3::Y),
        ([2, 3, 7, 6], Vec3::Y),
        ([0, 4, 7, 3], -Vec3::X),
        ([1, 2, 6, 5], Vec3::X),
    ];
    for (idx, n) in faces {
        push_quad(
            &mut mesh, c[idx[0]], c[idx[1]], c[idx[2]], c[idx[3]], n, n, n, n,
        );
    }
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, b) in edges {
        mesh.edge_positions
            .extend_from_slice(&[c[a].to_array(), c[b].to_array()]);
    }
    mesh
}

/// 生成球形/碟形/球冠形封头回转壳体（支持极点轴向通孔与非极点径向开孔）
///
/// `dome_h` 为**内表面**曲面净高（与 `spherical_head_dome_height_mm`、`make_dome_head_body` 及
/// `axial_head_outer_surface_z_mm` 严格同口径）；外表面净高为 `dome_h + thk`，碟形封头按
/// GB/T 25198 真实双圆弧（转角半径 `knuckle_r_in` + 球面半径 `crown_r_in`）C1 相切构造。
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_spherical_dished_head(
    head_kind: SphericalHeadKind,
    r_inner: f32,
    thk: f32,
    dome_h: f32,
    crown_r_in: f32,
    knuckle_r_in: f32,
    straight_h: f32,
    flipped: bool,
    u_segs: usize,
    v_segs: usize,
    polar_hole_r: f32,
    radial_openings: &[ShellOpening],
) -> CadMesh {
    let v_segs = scale_meridional_segs(v_segs);
    let r_in = r_inner.max(1.0);
    let r_out = r_in + thk;
    let h_in = dome_h.max(r_in * 0.12);
    let h_out = h_in + thk;
    let total_h = h_out + straight_h;
    let has_hole = polar_hole_r > 2.0;
    let hr = if has_hole {
        polar_hole_r.min(r_in * 0.82)
    } else {
        0.0
    };

    // 碟形封头（GB/T 25198 THA）真实双圆弧参数：转角圆心 (dx, 0)，球冠圆心 (0, z_c)，内外壁同心等厚
    let ri_crown = crown_r_in.max(r_in * 1.6);
    let rk_knuckle = knuckle_r_in.clamp(r_in * 0.12, r_in * 0.8);
    let tori_dx = (r_in - rk_knuckle).max(0.0);
    let tori_span = (ri_crown - rk_knuckle).max(tori_dx + 1.0);
    let tori_zc = -(tori_span * tori_span - tori_dx * tori_dx).max(0.0).sqrt();
    let tori_alpha_t = tori_dx.atan2((-tori_zc).max(1e-3));
    let knuckle_segs = (v_segs / 3).max(4);
    let crown_segs = v_segs.saturating_sub(knuckle_segs).max(6);

    let build_profile = |rad: f32, h_dome: f32, wall_off: f32, min_r: f32| -> Vec<(f32, f32)> {
        let mut prof: Vec<(f32, f32)> = Vec::with_capacity(v_segs + 6);
        prof.push((rad, 0.0));
        if straight_h > 0.5 {
            prof.push((rad, straight_h));
        }
        let push_clipped = |prof: &mut Vec<(f32, f32)>, r: f32, z_cur: f32| -> bool {
            if min_r > 0.0 && r < min_r {
                if let Some(&(rp, zp)) = prof.last() {
                    let denom = (rp - r).abs();
                    let frac = if denom > 1e-5 {
                        ((rp - min_r) / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    prof.push((min_r, zp + (z_cur - zp) * frac));
                }
                return true;
            }
            prof.push((r, z_cur));
            false
        };
        match head_kind {
            SphericalHeadKind::Torispherical => {
                let r_arc = rk_knuckle + wall_off;
                let r_cr = ri_crown + wall_off;
                let theta_max = (std::f32::consts::FRAC_PI_2 - tori_alpha_t).max(1e-3);
                for j in 1..=knuckle_segs {
                    let theta = (j as f32 / knuckle_segs as f32) * theta_max;
                    let r = tori_dx + r_arc * theta.cos();
                    let z_cur = straight_h + r_arc * theta.sin();
                    if push_clipped(&mut prof, r, z_cur) {
                        return prof;
                    }
                }
                for j in 1..=crown_segs {
                    let alpha = (1.0 - j as f32 / crown_segs as f32) * tori_alpha_t;
                    let r = r_cr * alpha.sin();
                    let z_cur = straight_h + tori_zc + r_cr * alpha.cos();
                    if push_clipped(&mut prof, r, z_cur) {
                        return prof;
                    }
                }
            }
            SphericalHeadKind::Hemispherical => {
                for j in 1..=v_segs {
                    let t = j as f32 / v_segs as f32;
                    let phi = t * std::f32::consts::FRAC_PI_2;
                    if push_clipped(&mut prof, rad * phi.cos(), straight_h + h_dome * phi.sin()) {
                        break;
                    }
                }
            }
            SphericalHeadKind::SphericalCap => {
                let r_cap = (rad * rad + h_dome * h_dome) / (2.0 * h_dome.max(1.0));
                let max_alpha = (rad / r_cap).clamp(0.05, 1.0).asin();
                for j in 1..=v_segs {
                    let t = j as f32 / v_segs as f32;
                    let alpha = (1.0 - t) * max_alpha;
                    let r = r_cap * alpha.sin();
                    let z = h_dome - (r_cap - r_cap * alpha.cos());
                    if push_clipped(&mut prof, r, straight_h + z) {
                        break;
                    }
                }
            }
        }
        prof
    };

    let outer_profile = build_profile(r_out, h_out, thk, hr);
    let inner_profile = build_profile(r_in, h_in, 0.0, hr);
    build_revolved_shell_with_openings(
        &outer_profile,
        &inner_profile,
        total_h,
        flipped,
        u_segs,
        hr,
        radial_openings,
    )
}

/// 生成金属波纹膨胀节回转网格（两端直管 + 多波正弦波纹）
pub(crate) fn make_expansion_joint_mesh(
    r_in: f32,
    thk: f32,
    total_len: f32,
    wave_count: u32,
    wave_height: f32,
    wave_pitch: f32,
    u_segs: usize,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let r_out = r_in + thk;
    let bellows_len = (wave_count as f32 * wave_pitch).min(total_len * 0.82);
    let end_stub = ((total_len - bellows_len) * 0.5).max(15.0);

    let stub_a = make_hollow_frustum(r_in, r_out, r_in, r_out, 0.0, end_stub, u_segs, true);
    let stub_b = make_hollow_frustum(
        r_in,
        r_out,
        r_in,
        r_out,
        total_len - end_stub,
        total_len,
        u_segs,
        true,
    );
    mesh.append_transformed(&stub_a, Mat4::IDENTITY);
    mesh.append_transformed(&stub_b, Mat4::IDENTITY);

    let u_segs = scale_radial_segs(u_segs);
    let steps_per_wave = 16usize;
    let steps = (wave_count as usize * steps_per_wave).clamp(16, 256);
    let mut profile: Vec<(f32, f32)> = Vec::with_capacity(steps + 1);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let z = end_stub + t * bellows_len;
        let wave_phase = t * wave_count as f32 * TAU;
        let r = r_out + wave_height * 0.5 * (1.0 - wave_phase.cos());
        profile.push((r, z));
    }
    let mut prof_normals: Vec<(f32, f32)> = Vec::with_capacity(profile.len());
    for j in 0..profile.len() {
        let (r_prev, z_prev) = profile[j.saturating_sub(1)];
        let (r_next, z_next) = profile[(j + 1).min(profile.len().saturating_sub(1))];
        let dr = r_next - r_prev;
        let dz = z_next - z_prev;
        let len = dz.hypot(dr).max(1e-6);
        prof_normals.push((dz / len, -dr / len));
    }
    for j in 0..(profile.len().saturating_sub(1)) {
        let (r0, z0) = profile[j];
        let (r1, z1) = profile[j + 1];
        let (nr0, nz0) = prof_normals[j];
        let (nr1, nz1) = prof_normals[j + 1];
        let is_crest = j % steps_per_wave == steps_per_wave / 2;
        for i in 0..u_segs {
            let a0 = (i as f32 / u_segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let p00 = Vec3::new(r0 * c0, r0 * s0, z0);
            let p01 = Vec3::new(r0 * c1, r0 * s1, z0);
            let p11 = Vec3::new(r1 * c1, r1 * s1, z1);
            let p10 = Vec3::new(r1 * c0, r1 * s0, z1);
            let n00 = Vec3::new(nr0 * c0, nr0 * s0, nz0).normalize_or_zero();
            let n01 = Vec3::new(nr0 * c1, nr0 * s1, nz0).normalize_or_zero();
            let n11 = Vec3::new(nr1 * c1, nr1 * s1, nz1).normalize_or_zero();
            let n10 = Vec3::new(nr1 * c0, nr1 * s0, nz1).normalize_or_zero();
            push_quad(&mut mesh, p00, p01, p11, p10, n00, n01, n11, n10);
            if is_crest {
                mesh.edge_positions
                    .extend_from_slice(&[p00.to_array(), p01.to_array()]);
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::make_spherical_dished_head;
    use glam::Vec3;
    use pv_model::{SphericalHeadKind, spherical_head_dome_height_mm};

    #[test]
    fn torispherical_head_outer_apex_matches_inner_dome_plus_thickness() {
        let di = 1200.0_f64;
        let thk = 14.0_f32;
        let crown_r = 1080.0_f64;
        let knuckle_r = 120.0_f64;
        let straight_h = 40.0_f32;
        let dome_h =
            spherical_head_dome_height_mm(SphericalHeadKind::Torispherical, di, crown_r, knuckle_r)
                as f32;
        let mesh = make_spherical_dished_head(
            SphericalHeadKind::Torispherical,
            (di * 0.5) as f32,
            thk,
            dome_h,
            crown_r as f32,
            knuckle_r as f32,
            straight_h,
            false,
            36,
            18,
            0.0,
            &[],
        );
        assert!(!mesh.indices.is_empty());
        let mut max_z = f32::NEG_INFINITY;
        for v in &mesh.vertices {
            let p = Vec3::from_array(v.position);
            assert!(p.is_finite());
            if p.z > max_z {
                max_z = p.z;
            }
        }
        let expected_apex = straight_h + dome_h + thk;
        assert!(
            (max_z - expected_apex).abs() < 1.0,
            "碟形封头外顶点 {max_z} 与预期 {expected_apex} 偏差过大"
        );
    }
}
