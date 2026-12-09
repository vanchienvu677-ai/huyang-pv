//! 壳体/封头/平盖开孔裁剪与马鞍口相贯网格生成器

use super::{ShellOpening, make_hollow_frustum, make_solid_cylinder, push_quad};
use crate::{scale_hole_refine, scale_radial_segs};
use glam::Vec3;
use pv_geom::smooth_normals::{CREASE_COS_35_DEG, smooth_normals};
use pv_geom::{CadMesh, MeshVertex};
use std::f32::consts::TAU;

/// 生成带任意中心/偏心多通孔的平盖/底板圆盘网格（含完整内孔壁与双侧轮廓硬边）
pub(crate) fn make_perforated_disc_with_openings(
    r_outer: f32,
    height: f32,
    holes: &[(f32, f32, f32)],
    segs: usize,
) -> CadMesh {
    if holes.is_empty() {
        return make_solid_cylinder(r_outer, height, segs);
    }
    if holes.len() == 1 && holes[0].0.hypot(holes[0].1) < 1.0 {
        let hr = holes[0].2.clamp(2.0, (r_outer - 4.0).max(2.0));
        return make_hollow_frustum(hr, r_outer, hr, r_outer, 0.0, height, segs.max(48), true);
    }

    make_perforated_profile_with_openings(r_outer, r_outer, height, holes, segs, |x, y| {
        r_outer - x.hypot(y)
    })
}

/// 以有符号距离场生成带贯穿孔的平面轮廓网格。`profile_sdf` 在材料内部为正。
pub(crate) fn make_perforated_profile_with_openings(
    half_x: f32,
    half_y: f32,
    height: f32,
    holes: &[(f32, f32, f32)],
    segs: usize,
    profile_sdf: impl Fn(f32, f32) -> f32,
) -> CadMesh {
    if half_x <= 1.0 || half_y <= 1.0 || height <= 0.0 {
        return CadMesh::default();
    }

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

    let base_n = scale_radial_segs(segs.max(28));
    // 网格必须严格包住材料区域：若 SDF 零等值线与网格边界重合（跑道短轴极值处），
    // 边界单元没有内外穿越点，侧壁不会被创建，网格留下开口边。外扩一个裕量让穿越落在网格内部。
    let margin_x = 1.0 + half_x * 0.01;
    let margin_y = 1.0 + half_y * 0.01;
    let grid_half_x = half_x + margin_x;
    let grid_half_y = half_y + margin_y;
    let mut xs = Vec::with_capacity(base_n + 1 + holes.len() * 15);
    let mut ys = Vec::with_capacity(base_n + 1 + holes.len() * 15);
    for i in 0..=base_n {
        let t = i as f32 / base_n as f32;
        xs.push(-grid_half_x + t * (2.0 * grid_half_x));
        ys.push(-grid_half_y + t * (2.0 * grid_half_y));
    }
    let refine = scale_hole_refine(14);
    for &(cx, cy, hr) in holes {
        let span = hr * 1.25;
        for k in 0..=refine {
            let f = (k as f32 / refine as f32) * 2.0 - 1.0;
            xs.push((cx + f * span).clamp(-half_x, half_x));
            ys.push((cy + f * span).clamp(-half_y, half_y));
        }
    }
    let x_lines = dedup_sorted(xs, 0.25);
    let y_lines = dedup_sorted(ys, 0.25);
    let nx = x_lines.len();
    let ny = y_lines.len();
    if nx < 2 || ny < 2 {
        return CadMesh::default();
    }

    let eval_sd = |x: f32, y: f32| -> f32 {
        let mut sd = profile_sdf(x, y);
        for &(cx, cy, hr) in holes {
            sd = sd.min((x - cx).hypot(y - cy) - hr);
        }
        sd
    };
    let mut sd_grid = vec![0.0f32; nx * ny];
    for j in 0..ny {
        let y = y_lines[j];
        for i in 0..nx {
            sd_grid[j * nx + i] = eval_sd(x_lines[i], y);
        }
    }

    let push_tri = |m: &mut CadMesh, a: Vec3, b: Vec3, c: Vec3, n: Vec3| {
        let base = m.vertices.len() as u32;
        let nn = n.to_array();
        m.vertices.extend([
            MeshVertex {
                position: a.to_array(),
                normal: nn,
            },
            MeshVertex {
                position: b.to_array(),
                normal: nn,
            },
            MeshVertex {
                position: c.to_array(),
                normal: nn,
            },
        ]);
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    };

    let mut mesh = CadMesh::default();
    for j in 0..(ny - 1) {
        let ya = y_lines[j];
        let yb = y_lines[j + 1];
        for i in 0..(nx - 1) {
            let xa = x_lines[i];
            let xb = x_lines[i + 1];
            let corners = [(xa, ya), (xb, ya), (xb, yb), (xa, yb)];
            let sds = [
                sd_grid[j * nx + i],
                sd_grid[j * nx + (i + 1)],
                sd_grid[(j + 1) * nx + (i + 1)],
                sd_grid[(j + 1) * nx + i],
            ];
            if sds.iter().all(|&s| s < 0.0) {
                continue;
            }
            if sds.iter().all(|&s| s >= 0.0) {
                let t0 = Vec3::new(xa, ya, height);
                let t1 = Vec3::new(xb, ya, height);
                let t2 = Vec3::new(xb, yb, height);
                let t3 = Vec3::new(xa, yb, height);
                push_quad(
                    &mut mesh,
                    t0,
                    t1,
                    t2,
                    t3,
                    Vec3::Z,
                    Vec3::Z,
                    Vec3::Z,
                    Vec3::Z,
                );
                let b0 = Vec3::new(xa, ya, 0.0);
                let b1 = Vec3::new(xb, ya, 0.0);
                let b2 = Vec3::new(xb, yb, 0.0);
                let b3 = Vec3::new(xa, yb, 0.0);
                push_quad(
                    &mut mesh,
                    b0,
                    b3,
                    b2,
                    b1,
                    -Vec3::Z,
                    -Vec3::Z,
                    -Vec3::Z,
                    -Vec3::Z,
                );
                continue;
            }

            // 对角正负（marching squares 5/10 歧义）：材料实际分成两块三角形，
            // 不能用一个 bowtie 多边形扇形三角化，否则孔壁留开口、网格不水密。
            let pos = [sds[0] >= 0.0, sds[1] >= 0.0, sds[2] >= 0.0, sds[3] >= 0.0];
            let diagonal_ambiguous = (pos[0] && pos[2] && !pos[1] && !pos[3])
                || (!pos[0] && !pos[2] && pos[1] && pos[3]);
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
            let emit_tri_poly = |m: &mut CadMesh, p: [(f32, f32); 3]| {
                let t0 = Vec3::new(p[0].0, p[0].1, height);
                let b0 = Vec3::new(p[0].0, p[0].1, 0.0);
                for k in 1..2 {
                    let ta = Vec3::new(p[k].0, p[k].1, height);
                    let tb = Vec3::new(p[k + 1].0, p[k + 1].1, height);
                    push_tri(m, t0, ta, tb, Vec3::Z);
                    let ba = Vec3::new(p[k].0, p[k].1, 0.0);
                    let bb = Vec3::new(p[k + 1].0, p[k + 1].1, 0.0);
                    push_tri(m, b0, bb, ba, -Vec3::Z);
                }
            };
            let emit_wall = |m: &mut CadMesh, a: (f32, f32), b: (f32, f32)| {
                let ab = Vec3::new(a.0, a.1, 0.0);
                let bb = Vec3::new(b.0, b.1, 0.0);
                let bt = Vec3::new(b.0, b.1, height);
                let at = Vec3::new(a.0, a.1, height);
                let nw = (bb - ab).cross(Vec3::Z).normalize_or_zero();
                push_quad(m, ab, bb, bt, at, nw, nw, nw, nw);
                m.edge_positions.extend_from_slice(&[
                    at.to_array(),
                    bt.to_array(),
                    ab.to_array(),
                    bb.to_array(),
                ]);
            };
            if diagonal_ambiguous {
                let e = [crossing(0), crossing(1), crossing(2), crossing(3)];
                if pos[0] {
                    emit_tri_poly(&mut mesh, [corners[0], e[0], e[3]]);
                    emit_tri_poly(&mut mesh, [corners[2], e[2], e[1]]);
                    emit_wall(&mut mesh, e[0], e[3]);
                    emit_wall(&mut mesh, e[2], e[1]);
                } else {
                    emit_tri_poly(&mut mesh, [corners[1], e[1], e[0]]);
                    emit_tri_poly(&mut mesh, [corners[3], e[3], e[2]]);
                    emit_wall(&mut mesh, e[1], e[0]);
                    emit_wall(&mut mesh, e[3], e[2]);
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
                let t0 = Vec3::new(poly[0].0, poly[0].1, height);
                let b0 = Vec3::new(poly[0].0, poly[0].1, 0.0);
                for m in 1..(poly.len() - 1) {
                    let ta = Vec3::new(poly[m].0, poly[m].1, height);
                    let tb = Vec3::new(poly[m + 1].0, poly[m + 1].1, height);
                    push_tri(&mut mesh, t0, ta, tb, Vec3::Z);
                    let ba = Vec3::new(poly[m].0, poly[m].1, 0.0);
                    let bb = Vec3::new(poly[m + 1].0, poly[m + 1].1, 0.0);
                    push_tri(&mut mesh, b0, bb, ba, -Vec3::Z);
                }
            }
            for p_idx in 0..exits.len().min(entries.len()) {
                let a = exits[p_idx];
                let b = entries[p_idx];
                let ab = Vec3::new(a.0, a.1, 0.0);
                let bb = Vec3::new(b.0, b.1, 0.0);
                let bt = Vec3::new(b.0, b.1, height);
                let at = Vec3::new(a.0, a.1, height);
                let nw = (bb - ab).cross(Vec3::Z).normalize_or_zero();
                push_quad(&mut mesh, ab, bb, bt, at, nw, nw, nw, nw);
                mesh.edge_positions.extend_from_slice(&[
                    at.to_array(),
                    bt.to_array(),
                    ab.to_array(),
                    bb.to_array(),
                ]);
            }
        }
    }
    mesh
}

/// 通用回转封头壳体网格生成器（同时支持极点轴向通孔与任意非极点径向开孔裁剪）
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_revolved_shell_with_openings(
    outer_profile: &[(f32, f32)],
    inner_profile: &[(f32, f32)],
    total_h: f32,
    flipped: bool,
    u_segs: usize,
    polar_hole_r: f32,
    radial_openings: &[ShellOpening],
) -> CadMesh {
    let u_segs = scale_radial_segs(u_segs);
    let mut mesh = CadMesh::default();
    let map_z = |z: f32| if flipped { total_h - z } else { z };
    let has_polar = polar_hole_r > 2.0;

    if radial_openings.is_empty() {
        let emit_revolve =
            |m: &mut CadMesh, prof: &[(f32, f32)], inward: bool, emit_base_edges: bool| {
                let mut prof_normals: Vec<(f32, f32)> = Vec::with_capacity(prof.len());
                for j in 0..prof.len() {
                    let (r_cur, _) = prof[j];
                    let (mut nr, mut nz) = if j == prof.len().saturating_sub(1) && r_cur < 1e-3 {
                        (0.0_f32, 1.0_f32)
                    } else if j <= 1 && prof.len() >= 2 && (prof[1].0 - prof[0].0).abs() < 1e-3 {
                        (1.0_f32, 0.0_f32)
                    } else {
                        let (r_prev, z_prev) = prof[j.saturating_sub(1)];
                        let (r_next, z_next) = prof[(j + 1).min(prof.len().saturating_sub(1))];
                        let dr = r_next - r_prev;
                        let dz_raw = z_next - z_prev;
                        let len = dz_raw.hypot(dr).max(1e-6);
                        (dz_raw / len, -dr / len)
                    };
                    if flipped {
                        nz = -nz;
                    }
                    if inward {
                        nr = -nr;
                        nz = -nz;
                    }
                    prof_normals.push((nr, nz));
                }
                for j in 0..(prof.len().saturating_sub(1)) {
                    let (r0, z0_raw) = prof[j];
                    let (r1, z1_raw) = prof[j + 1];
                    let z0 = map_z(z0_raw);
                    let z1 = map_z(z1_raw);
                    let (nr0, nz0) = prof_normals[j];
                    let (nr1, nz1) = prof_normals[j + 1];
                    let flip_w = flipped ^ inward;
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
                        if flip_w {
                            push_quad(m, p00, p10, p11, p01, n00, n10, n11, n01);
                        } else {
                            push_quad(m, p00, p01, p11, p10, n00, n01, n11, n10);
                        }
                        if emit_base_edges && (j == 0 || j == 1) {
                            m.edge_positions
                                .extend_from_slice(&[p00.to_array(), p01.to_array()]);
                        }
                    }
                }
            };
        emit_revolve(&mut mesh, outer_profile, false, true);
        // 内壁始终发射：无极孔封头同样需要内壁面，缺失会导致实体非水密
        emit_revolve(&mut mesh, inner_profile, true, false);
        // 底部直边端面环形封口（外/内剖面首点连线，参照 build_closed_revolved_cladding）：
        // 非翻转法线朝 -Z、翻转朝 +Z，使外/内壁底环边界边成对闭合
        {
            let (outer_r, outer_z) = outer_profile.first().copied().unwrap_or((0.0, 0.0));
            let (inner_r, inner_z) = inner_profile.first().copied().unwrap_or((0.0, 0.0));
            if (outer_r - inner_r).abs() > 1e-3 {
                let z_out = map_z(outer_z);
                let z_in = map_z(inner_z);
                let annulus_normal = Vec3::new(0.0, 0.0, if flipped { 1.0 } else { -1.0 });
                for i in 0..u_segs {
                    let a0 = (i as f32 / u_segs as f32) * TAU;
                    let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
                    let (c0, s0) = (a0.cos(), a0.sin());
                    let (c1, s1) = (a1.cos(), a1.sin());
                    let p00 = Vec3::new(inner_r * c0, inner_r * s0, z_in);
                    let p01 = Vec3::new(inner_r * c1, inner_r * s1, z_in);
                    let p11 = Vec3::new(outer_r * c1, outer_r * s1, z_out);
                    let p10 = Vec3::new(outer_r * c0, outer_r * s0, z_out);
                    if flipped {
                        push_quad(
                            &mut mesh,
                            p00,
                            p10,
                            p11,
                            p01,
                            annulus_normal,
                            annulus_normal,
                            annulus_normal,
                            annulus_normal,
                        );
                    } else {
                        push_quad(
                            &mut mesh,
                            p00,
                            p01,
                            p11,
                            p10,
                            annulus_normal,
                            annulus_normal,
                            annulus_normal,
                            annulus_normal,
                        );
                    }
                }
            }
        }
        if has_polar {
            let z_out_rim = map_z(outer_profile.last().map(|p| p.1).unwrap_or(total_h));
            let z_in_rim = map_z(inner_profile.last().map(|p| p.1).unwrap_or(total_h));
            let z_lo = z_out_rim.min(z_in_rim);
            let z_hi = z_out_rim.max(z_in_rim);
            // 孔壁半径取外/内剖面末端实际值（与壁面切口环逐位一致，保证边界边成对）；
            // 衬里等内壁偏移轮廓的孔缘半径可能略小于名义孔径，同样能闭合
            let lo_rim_r = if z_out_rim <= z_in_rim {
                outer_profile.last().map(|p| p.0)
            } else {
                inner_profile.last().map(|p| p.0)
            }
            .unwrap_or(polar_hole_r);
            let hi_rim_r = if z_out_rim <= z_in_rim {
                inner_profile.last().map(|p| p.0)
            } else {
                outer_profile.last().map(|p| p.0)
            }
            .unwrap_or(polar_hole_r);
            for i in 0..u_segs {
                let a0 = (i as f32 / u_segs as f32) * TAU;
                let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
                let (c0, s0) = (a0.cos(), a0.sin());
                let (c1, s1) = (a1.cos(), a1.sin());
                let p00 = Vec3::new(lo_rim_r * c0, lo_rim_r * s0, z_lo);
                let p01 = Vec3::new(lo_rim_r * c1, lo_rim_r * s1, z_lo);
                let p11 = Vec3::new(hi_rim_r * c1, hi_rim_r * s1, z_hi);
                let p10 = Vec3::new(hi_rim_r * c0, hi_rim_r * s0, z_hi);
                let n0 = Vec3::new(-c0, -s0, 0.0);
                let n1 = Vec3::new(-c1, -s1, 0.0);
                push_quad(&mut mesh, p00, p10, p11, p01, n0, n0, n1, n1);
                mesh.edge_positions.extend_from_slice(&[
                    p00.to_array(),
                    p01.to_array(),
                    p10.to_array(),
                    p11.to_array(),
                ]);
            }
        }
        smooth_normals(&mut mesh, CREASE_COS_35_DEG);
        return mesh;
    }

    // 存在非极点径向开孔：在 (theta, s) 参数网格上执行自适应 cut-cell 裁剪，生成双壁与开孔厚度壁
    let sample_prof = |prof: &[(f32, f32)], s: f32| -> (f32, f32) {
        let n = prof.len();
        if n == 0 {
            return (0.0, 0.0);
        }
        if n == 1 {
            return prof[0];
        }
        let f = s.clamp(0.0, 1.0) * ((n - 1) as f32);
        let idx = (f.floor() as usize).min(n - 2);
        let frac = (f - idx as f32).clamp(0.0, 1.0);
        let (r0, z0) = prof[idx];
        let (r1, z1) = prof[idx + 1];
        (r0 + (r1 - r0) * frac, z0 + (z1 - z0) * frac)
    };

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

    let r_ref = inner_profile
        .first()
        .map(|p| p.0)
        .unwrap_or(200.0)
        .max(20.0);
    let mut theta_raw = Vec::with_capacity(u_segs + 1 + radial_openings.len() * 17);
    for i in 0..=u_segs {
        theta_raw.push((i as f32 / u_segs as f32) * TAU);
    }
    let base_s = (outer_profile.len() * 2).max(24);
    let mut s_raw = Vec::with_capacity(base_s + 1 + radial_openings.len() * 13);
    for j in 0..=base_s {
        s_raw.push(j as f32 / base_s as f32);
    }
    let theta_refine = scale_hole_refine(16);
    let s_refine = scale_hole_refine(12);
    for op in radial_openings {
        let ecc_ang = (op.eccentricity / r_ref).clamp(-0.92, 0.92).asin();
        let a_mid = (op.angle_rad + ecc_ang).rem_euclid(TAU);
        let half_a = ((op.hole_r * 1.3) / (r_ref * ecc_ang.cos().max(0.35))).clamp(0.08, 1.4);
        for k in 0..=theta_refine {
            let f = (k as f32 / theta_refine as f32) * 2.0 - 1.0;
            theta_raw.push((a_mid + f * half_a).rem_euclid(TAU));
        }
        let target_raw_z = if flipped {
            total_h - op.axial_z
        } else {
            op.axial_z
        };
        let s_est = (target_raw_z / total_h.max(1.0)).clamp(0.0, 1.0);
        let half_s = ((op.hole_r * 1.4) / total_h.max(20.0)).clamp(0.08, 0.45);
        for k in 0..=s_refine {
            let f = (k as f32 / s_refine as f32) * 2.0 - 1.0;
            s_raw.push((s_est + f * half_s).clamp(0.0, 1.0));
        }
    }
    theta_raw.push(0.0);
    theta_raw.push(TAU);
    s_raw.push(0.0);
    s_raw.push(1.0);

    let theta_lines = dedup_sorted(theta_raw, 1e-4);
    let s_lines = dedup_sorted(s_raw, 1e-4);
    let nt = theta_lines.len();
    let ns = s_lines.len();

    let eval_sd = |theta: f32, s: f32| -> f32 {
        let (r_in, z_raw) = sample_prof(inner_profile, s);
        let z_m = map_z(z_raw);
        let mut min_sd = f32::INFINITY;
        for op in radial_openings {
            let mut d_ang = (theta - op.angle_rad).rem_euclid(TAU);
            if d_ang > std::f32::consts::PI {
                d_ang -= TAU;
            }
            let x_base = r_in * d_ang.sin() - op.eccentricity;
            let z_base = r_in * d_ang.cos();
            let y_base = z_m - op.axial_z;
            let (st, ct) = op.tilt_rad.sin_cos();
            let z_noz = -y_base * st + z_base * ct;
            if z_noz > 0.05 * r_in.max(20.0) {
                let y_noz = y_base * ct + z_base * st;
                let sd = x_base.hypot(y_noz) - op.hole_r;
                if sd < min_sd {
                    min_sd = sd;
                }
            }
        }
        min_sd
    };

    let pt_on = |prof: &[(f32, f32)], theta: f32, s: f32, inward: bool| -> (Vec3, Vec3) {
        let (r, z_raw) = sample_prof(prof, s);
        let (sa, ca) = theta.sin_cos();
        let p = Vec3::new(r * ca, r * sa, map_z(z_raw));
        let s_lo = (s - 0.01).max(0.0);
        let s_hi = (s + 0.01).min(1.0);
        let (r0, z0) = sample_prof(prof, s_lo);
        let (r1, z1) = sample_prof(prof, s_hi);
        let dr = r1 - r0;
        let dz = map_z(z1) - map_z(z0);
        let t_theta = Vec3::new(-sa, ca, 0.0);
        let t_s = Vec3::new(dr * ca, dr * sa, dz);
        let raw_n = t_theta.cross(t_s).normalize_or_zero();
        let flip_w = flipped ^ inward;
        let n = if flip_w { -raw_n } else { raw_n };
        (p, n)
    };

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

    let mut sd_grid = vec![0.0f32; nt * ns];
    for j in 0..ns {
        let sv = s_lines[j];
        for i in 0..nt {
            sd_grid[j * nt + i] = eval_sd(theta_lines[i], sv);
        }
    }

    for j in 0..(ns - 1) {
        let sa = s_lines[j];
        let sb = s_lines[j + 1];
        for i in 0..(nt - 1) {
            let ta = theta_lines[i];
            let tb = theta_lines[i + 1];
            let corners = [(ta, sa), (tb, sa), (tb, sb), (ta, sb)];
            let sds = [
                sd_grid[j * nt + i],
                sd_grid[j * nt + (i + 1)],
                sd_grid[(j + 1) * nt + (i + 1)],
                sd_grid[(j + 1) * nt + i],
            ];
            if sds.iter().all(|&s| s < 0.0) {
                continue;
            }
            if sds.iter().all(|&s| s >= 0.0) {
                let (o00, no00) = pt_on(outer_profile, ta, sa, false);
                let (o01, no01) = pt_on(outer_profile, tb, sa, false);
                let (o11, no11) = pt_on(outer_profile, tb, sb, false);
                let (o10, no10) = pt_on(outer_profile, ta, sb, false);
                let (i00, ni00) = pt_on(inner_profile, ta, sa, true);
                let (i01, ni01) = pt_on(inner_profile, tb, sa, true);
                let (i11, ni11) = pt_on(inner_profile, tb, sb, true);
                let (i10, ni10) = pt_on(inner_profile, ta, sb, true);
                if flipped {
                    push_quad(&mut mesh, o00, o10, o11, o01, no00, no10, no11, no01);
                    push_quad(&mut mesh, i00, i01, i11, i10, ni00, ni01, ni11, ni10);
                } else {
                    push_quad(&mut mesh, o00, o01, o11, o10, no00, no01, no11, no10);
                    push_quad(&mut mesh, i00, i10, i11, i01, ni00, ni10, ni11, ni01);
                }
                if j == 0 {
                    mesh.edge_positions
                        .extend_from_slice(&[o00.to_array(), o01.to_array()]);
                }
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
                    let (o0, no0) = pt_on(outer_profile, p[0].0, p[0].1, false);
                    let (oa, noa) = pt_on(outer_profile, p[1].0, p[1].1, false);
                    let (ob, nob) = pt_on(outer_profile, p[2].0, p[2].1, false);
                    let (i0, ni0) = pt_on(inner_profile, p[0].0, p[0].1, true);
                    let (ia, nia) = pt_on(inner_profile, p[1].0, p[1].1, true);
                    let (ib, nib) = pt_on(inner_profile, p[2].0, p[2].1, true);
                    if flipped {
                        push_tri(m, o0, ob, oa, no0, nob, noa);
                        push_tri(m, i0, ia, ib, ni0, nia, nib);
                    } else {
                        push_tri(m, o0, oa, ob, no0, noa, nob);
                        push_tri(m, i0, ib, ia, ni0, nib, nia);
                    }
                };
                let emit_bore = |m: &mut CadMesh, a: (f32, f32), b: (f32, f32)| {
                    let (a_out, _) = pt_on(outer_profile, a.0, a.1, false);
                    let (b_out, _) = pt_on(outer_profile, b.0, b.1, false);
                    let (a_in, _) = pt_on(inner_profile, a.0, a.1, true);
                    let (b_in, _) = pt_on(inner_profile, b.0, b.1, true);
                    if flipped {
                        let n_bore = (a_out - a_in).cross(b_in - a_in).normalize_or_zero();
                        push_quad(m, a_in, a_out, b_out, b_in, n_bore, n_bore, n_bore, n_bore);
                    } else {
                        let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                        push_quad(m, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore);
                    }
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
                let (o0, no0) = pt_on(outer_profile, poly[0].0, poly[0].1, false);
                let (i0, ni0) = pt_on(inner_profile, poly[0].0, poly[0].1, true);
                for m in 1..(poly.len() - 1) {
                    let (oa, noa) = pt_on(outer_profile, poly[m].0, poly[m].1, false);
                    let (ob, nob) = pt_on(outer_profile, poly[m + 1].0, poly[m + 1].1, false);
                    let (ia, nia) = pt_on(inner_profile, poly[m].0, poly[m].1, true);
                    let (ib, nib) = pt_on(inner_profile, poly[m + 1].0, poly[m + 1].1, true);
                    if flipped {
                        push_tri(&mut mesh, o0, ob, oa, no0, nob, noa);
                        push_tri(&mut mesh, i0, ia, ib, ni0, nia, nib);
                    } else {
                        push_tri(&mut mesh, o0, oa, ob, no0, noa, nob);
                        push_tri(&mut mesh, i0, ib, ia, ni0, nib, nia);
                    }
                }
            }
            for p_idx in 0..exits.len().min(entries.len()) {
                let a = exits[p_idx];
                let b = entries[p_idx];
                let (a_out, _) = pt_on(outer_profile, a.0, a.1, false);
                let (b_out, _) = pt_on(outer_profile, b.0, b.1, false);
                let (a_in, _) = pt_on(inner_profile, a.0, a.1, true);
                let (b_in, _) = pt_on(inner_profile, b.0, b.1, true);
                if flipped {
                    let n_bore = (a_out - a_in).cross(b_in - a_in).normalize_or_zero();
                    push_quad(
                        &mut mesh, a_in, a_out, b_out, b_in, n_bore, n_bore, n_bore, n_bore,
                    );
                } else {
                    let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                    push_quad(
                        &mut mesh, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore,
                    );
                }
                mesh.edge_positions.extend_from_slice(&[
                    a_out.to_array(),
                    b_out.to_array(),
                    a_in.to_array(),
                    b_in.to_array(),
                ]);
            }
        }
    }

    if has_polar {
        let z_out_rim = map_z(outer_profile.last().map(|p| p.1).unwrap_or(total_h));
        let z_in_rim = map_z(inner_profile.last().map(|p| p.1).unwrap_or(total_h));
        let z_lo = z_out_rim.min(z_in_rim);
        let z_hi = z_out_rim.max(z_in_rim);
        for i in 0..(nt - 1) {
            let a0 = theta_lines[i];
            let a1 = theta_lines[i + 1];
            if eval_sd(0.5 * (a0 + a1), 1.0) < 0.0 {
                continue;
            }
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let p00 = Vec3::new(polar_hole_r * c0, polar_hole_r * s0, z_lo);
            let p01 = Vec3::new(polar_hole_r * c1, polar_hole_r * s1, z_lo);
            let p11 = Vec3::new(polar_hole_r * c1, polar_hole_r * s1, z_hi);
            let p10 = Vec3::new(polar_hole_r * c0, polar_hole_r * s0, z_hi);
            let n0 = Vec3::new(-c0, -s0, 0.0);
            let n1 = Vec3::new(-c1, -s1, 0.0);
            push_quad(&mut mesh, p00, p10, p11, p01, n0, n0, n1, n1);
            mesh.edge_positions.extend_from_slice(&[
                p00.to_array(),
                p01.to_array(),
                p10.to_array(),
                p11.to_array(),
            ]);
        }
    }
    smooth_normals(&mut mesh, CREASE_COS_35_DEG);
    mesh
}

/// 生成带真实 3D 径向开孔（含孔壁厚度面与相贯线轮廓边）的空心圆台/圆筒网格
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_hollow_frustum_with_openings(
    r1_in: f32,
    r1_out: f32,
    r2_in: f32,
    r2_out: f32,
    z0: f32,
    z1: f32,
    segs: usize,
    with_edges: bool,
    openings: &[ShellOpening],
) -> CadMesh {
    super::perforated_grid::make_hollow_frustum_with_openings_sparse(
        super::perforated_grid::HollowFrustumOpeningsSpec {
            r1_in,
            r1_out,
            r2_in,
            r2_out,
            z0,
            z1,
            segs,
            with_edges,
            openings,
        },
    )
}

/// 生成径向圆筒接管的精确柱-柱相贯线马鞍口网格（支持偏心距 ecc 与斜交角 tilt_rad）
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_saddle_cut_nozzle_pipe(
    r_in: f32,
    r_out: f32,
    shell_r: f32,
    z_end: f32,
    ecc: f32,
    tilt_rad: f32,
    segs: usize,
    with_edges: bool,
) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    let sin_t = tilt_rad.sin();
    let cos_t = tilt_rad.cos().abs().max(0.25);
    let z_shell = |x: f32, y: f32| -> f32 {
        let xe = x + ecc;
        let sq = (shell_r * shell_r - xe * xe).max(0.0);
        ((sq.sqrt() - y * sin_t) / cos_t).clamp(0.0, (z_end - 8.0).max(0.0))
    };
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let zo0 = z_shell(r_out * c0, r_out * s0);
        let zo1 = z_shell(r_out * c1, r_out * s1);
        let zi0 = z_shell(r_in * c0, r_in * s0);
        let zi1 = z_shell(r_in * c1, r_in * s1);

        // 外壁
        let o00 = Vec3::new(r_out * c0, r_out * s0, zo0);
        let o01 = Vec3::new(r_out * c1, r_out * s1, zo1);
        let o11 = Vec3::new(r_out * c1, r_out * s1, z_end);
        let o10 = Vec3::new(r_out * c0, r_out * s0, z_end);
        let no0 = Vec3::new(c0, s0, 0.0);
        let no1 = Vec3::new(c1, s1, 0.0);
        push_quad(&mut mesh, o00, o01, o11, o10, no0, no1, no1, no0);

        // 内壁
        let i00 = Vec3::new(r_in * c0, r_in * s0, zi0);
        let i01 = Vec3::new(r_in * c1, r_in * s1, zi1);
        let i11 = Vec3::new(r_in * c1, r_in * s1, z_end);
        let i10 = Vec3::new(r_in * c0, r_in * s0, z_end);
        let ni0 = Vec3::new(-c0, -s0, 0.0);
        let ni1 = Vec3::new(-c1, -s1, 0.0);
        push_quad(&mut mesh, i00, i10, i11, i01, ni0, ni0, ni1, ni1);

        // 马鞍口底环面与外端环面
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

/// 生成贴合母壳外圆柱曲率的马鞍曲面补强圈网格（支持偏心距 `ecc`、斜交角 `tilt_rad` 与同心等厚外表面）
///
/// 严格消除与接管、母壳的共面串色（Z-fighting）：
/// 1. 曲面方程与 `make_saddle_cut_nozzle_pipe` 完全一致（含 `ecc` 与 `tilt_rad`），底面附加 +0.35mm 显示微偏置；
/// 2. 顶面取同心外圆柱 `shell_r_out + repad_thk` 交线，保证曲面各处法向壁厚一致（与 B-Rep 布尔求交对齐）；
/// 3. 补全内孔圆柱壁四边形，避免背向透视穿孔，并保留内外上下轮廓硬边。
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_saddle_cut_repad(
    r_in: f32,
    r_out: f32,
    shell_r_out: f32,
    repad_thk: f32,
    ecc: f32,
    tilt_rad: f32,
    segs: usize,
) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    let sin_t = tilt_rad.sin();
    let cos_t = tilt_rad.cos().abs().max(0.25);
    let z_cyl = |r_cyl: f32, x: f32, y: f32| -> f32 {
        let xe = x + ecc;
        let sq = (r_cyl * r_cyl - xe * xe).max(0.0);
        ((sq.sqrt() - y * sin_t) / cos_t).max(0.0)
    };
    // 底面贴合母壳外圆柱并附加 +0.35mm 微偏置；顶面贴合同心外圆柱 shell_r_out + repad_thk
    let z_bot = |x: f32, y: f32| -> f32 { z_cyl(shell_r_out, x, y) + 0.35 };
    let z_top = |x: f32, y: f32, zb: f32| -> f32 {
        (z_cyl(shell_r_out + repad_thk, x, y) + 0.35).max(zb + repad_thk * 0.5)
    };
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let (xi0, yi0) = (r_in * c0, r_in * s0);
        let (xi1, yi1) = (r_in * c1, r_in * s1);
        let (xo0, yo0) = (r_out * c0, r_out * s0);
        let (xo1, yo1) = (r_out * c1, r_out * s1);

        let zi0 = z_bot(xi0, yi0);
        let zi1 = z_bot(xi1, yi1);
        let zo0 = z_bot(xo0, yo0);
        let zo1 = z_bot(xo1, yo1);

        let zit0 = z_top(xi0, yi0, zi0);
        let zit1 = z_top(xi1, yi1, zi1);
        let zot0 = z_top(xo0, yo0, zo0);
        let zot1 = z_top(xo1, yo1, zo1);

        let ib0 = Vec3::new(xi0, yi0, zi0);
        let ib1 = Vec3::new(xi1, yi1, zi1);
        let it0 = Vec3::new(xi0, yi0, zit0);
        let it1 = Vec3::new(xi1, yi1, zit1);

        let ob0 = Vec3::new(xo0, yo0, zo0);
        let ob1 = Vec3::new(xo1, yo1, zo1);
        let ot0 = Vec3::new(xo0, yo0, zot0);
        let ot1 = Vec3::new(xo1, yo1, zot1);

        // 外圆柱壁（法向朝外）
        let no0 = Vec3::new(c0, s0, 0.0);
        let no1 = Vec3::new(c1, s1, 0.0);
        push_quad(&mut mesh, ob0, ob1, ot1, ot0, no0, no1, no1, no0);

        // 顶面马鞍环面（法向朝 +Z）
        let nt = Vec3::Z;
        push_quad(&mut mesh, ot0, ot1, it1, it0, nt, nt, nt, nt);

        // 底面马鞍环面（法向朝 -Z）
        let nb = -Vec3::Z;
        push_quad(&mut mesh, ib0, ib1, ob1, ob0, nb, nb, nb, nb);

        // 内孔圆柱壁（法向朝孔心，补齐内壁完整实体）
        let ni0 = -Vec3::new(c0, s0, 0.0);
        let ni1 = -Vec3::new(c1, s1, 0.0);
        push_quad(&mut mesh, ib0, it0, it1, ib1, ni0, ni0, ni1, ni1);

        // 轮廓硬边：外圆上下边与内孔上下边
        mesh.edge_positions.extend_from_slice(&[
            ot0.to_array(),
            ot1.to_array(),
            ob0.to_array(),
            ob1.to_array(),
            it0.to_array(),
            it1.to_array(),
            ib0.to_array(),
            ib1.to_array(),
        ]);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::{
        ShellOpening, make_hollow_frustum_with_openings, make_perforated_profile_with_openings,
        make_saddle_cut_repad,
    };
    use glam::Vec3;

    #[test]
    fn perforated_profile_leaves_bolt_and_center_openings_clear() {
        let inner_radius = 20.0_f32;
        let outer_radius = 42.0_f32;
        let half_flat = 12.0_f32;
        let hole_center = (32.0_f32, 0.0_f32);
        let hole_radius = 4.0_f32;
        let height = 8.0_f32;
        let mesh = make_perforated_profile_with_openings(
            outer_radius,
            half_flat + outer_radius,
            height,
            &[(hole_center.0, hole_center.1, hole_radius)],
            36,
            |x, y| {
                let center_y = y.clamp(-half_flat, half_flat);
                let distance = x.hypot(y - center_y);
                (outer_radius - distance).min(distance - inner_radius)
            },
        );

        assert!(!mesh.indices.is_empty());
        let top_triangles: Vec<[Vec3; 3]> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|triangle| {
                let points = [triangle[0], triangle[1], triangle[2]]
                    .map(|index| Vec3::from_array(mesh.vertices[index as usize].position));
                points
                    .iter()
                    .all(|point| (point.z - height).abs() < 1e-4)
                    .then_some(points)
            })
            .collect();
        assert!(!top_triangles.is_empty());
        for triangle in top_triangles {
            let center = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
            let centerline_y = center.y.clamp(-half_flat, half_flat);
            assert!(center.x.hypot(center.y - centerline_y) >= inner_radius * 0.7);
            assert!(
                (center.x - hole_center.0).hypot(center.y - hole_center.1) >= hole_radius * 0.7
            );
        }
    }

    #[test]
    fn saddle_cut_repad_eccentric_tilted_tracks_outer_cylinder() {
        let shell_r_out = 612.0_f32;
        let repad_thk = 12.0_f32;
        let ecc = 120.0_f32;
        let tilt_rad = 15.0_f32.to_radians();
        let mesh = make_saddle_cut_repad(110.0, 195.0, shell_r_out, repad_thk, ecc, tilt_rad, 36);
        assert!(!mesh.indices.is_empty());
        let (sin_t, cos_t) = tilt_rad.sin_cos();
        let mut checked = 0usize;
        for v in &mesh.vertices {
            let p = Vec3::from_array(v.position);
            assert!(p.is_finite());
            // 验证所有顶点落在母壳外表面与补强圈同心外表面之间
            let z_adj = p.z - 0.35;
            let x_shell = p.x + ecc;
            let z_shell = p.y * sin_t + z_adj * cos_t;
            let r_actual = x_shell.hypot(z_shell);
            assert!(
                ((shell_r_out - 0.5)..=(shell_r_out + repad_thk + 0.5)).contains(&r_actual),
                "顶点半径 {r_actual} 偏离同心母壳范围 [{shell_r_out}, {}]",
                shell_r_out + repad_thk
            );
            checked += 1;
        }
        assert!(checked > 0);
    }

    #[test]
    fn hollow_frustum_with_eccentric_tilted_opening_produces_valid_mesh() {
        let openings = [ShellOpening {
            axial_z: 800.0,
            angle_rad: 0.5,
            hole_r: 120.0,
            eccentricity: 100.0,
            tilt_rad: 12.0_f32.to_radians(),
        }];
        let mesh = make_hollow_frustum_with_openings(
            600.0, 612.0, 600.0, 612.0, 0.0, 1600.0, 48, true, &openings,
        );
        assert!(!mesh.indices.is_empty());
        assert!(
            mesh.vertices
                .iter()
                .all(|v| Vec3::from_array(v.position).is_finite())
        );
    }
}
