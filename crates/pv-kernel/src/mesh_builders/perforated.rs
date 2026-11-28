//! 壳体/封头/平盖开孔裁剪与马鞍口相贯网格生成器

use super::{ShellOpening, make_hollow_frustum, make_solid_cylinder, push_quad};
use crate::{scale_hole_refine, scale_radial_segs};
use glam::Vec3;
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

    let dedup_sorted = |mut vals: Vec<f32>, eps: f32| -> Vec<f32> {
        vals.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::with_capacity(vals.len());
        for v in vals {
            if out.last().map(|&prev| (v - prev).abs() > eps).unwrap_or(true) {
                out.push(v);
            }
        }
        out
    };

    let base_n = scale_radial_segs(segs.max(28));
    let mut xs = Vec::with_capacity(base_n + 1 + holes.len() * 15);
    let mut ys = Vec::with_capacity(base_n + 1 + holes.len() * 15);
    for i in 0..=base_n {
        let v = -r_outer + (i as f32 / base_n as f32) * (2.0 * r_outer);
        xs.push(v);
        ys.push(v);
    }
    let refine = scale_hole_refine(14);
    for &(cx, cy, hr) in holes {
        let span = hr * 1.25;
        for k in 0..=refine {
            let f = (k as f32 / refine as f32) * 2.0 - 1.0;
            xs.push((cx + f * span).clamp(-r_outer, r_outer));
            ys.push((cy + f * span).clamp(-r_outer, r_outer));
        }
    }
    let x_lines = dedup_sorted(xs, 0.25);
    let y_lines = dedup_sorted(ys, 0.25);
    let nx = x_lines.len();
    let ny = y_lines.len();
    if nx < 2 || ny < 2 {
        return make_solid_cylinder(r_outer, height, segs);
    }

    let eval_sd = |x: f32, y: f32| -> f32 {
        let mut sd = r_outer - x.hypot(y);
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
                push_quad(&mut mesh, t0, t1, t2, t3, Vec3::Z, Vec3::Z, Vec3::Z, Vec3::Z);
                let b0 = Vec3::new(xa, ya, 0.0);
                let b1 = Vec3::new(xb, ya, 0.0);
                let b2 = Vec3::new(xb, yb, 0.0);
                let b3 = Vec3::new(xa, yb, 0.0);
                push_quad(&mut mesh, b0, b3, b2, b1, -Vec3::Z, -Vec3::Z, -Vec3::Z, -Vec3::Z);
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
        let emit_revolve = |m: &mut CadMesh, prof: &[(f32, f32)], inward: bool, emit_base_edges: bool| {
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
        if has_polar {
            emit_revolve(&mut mesh, inner_profile, true, false);
            let z_out_rim = map_z(outer_profile.last().map(|p| p.1).unwrap_or(total_h));
            let z_in_rim = map_z(inner_profile.last().map(|p| p.1).unwrap_or(total_h));
            let z_lo = z_out_rim.min(z_in_rim);
            let z_hi = z_out_rim.max(z_in_rim);
            for i in 0..u_segs {
                let a0 = (i as f32 / u_segs as f32) * TAU;
                let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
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
            if out.last().map(|&prev| (v - prev).abs() > eps).unwrap_or(true) {
                out.push(v);
            }
        }
        out
    };

    let r_ref = inner_profile.first().map(|p| p.0).unwrap_or(200.0).max(20.0);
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
        let target_raw_z = if flipped { total_h - op.axial_z } else { op.axial_z };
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
                    mesh.edge_positions.extend_from_slice(&[o00.to_array(), o01.to_array()]);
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
                    push_quad(&mut mesh, a_in, a_out, b_out, b_in, n_bore, n_bore, n_bore, n_bore);
                } else {
                    let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                    push_quad(&mut mesh, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore);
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
    if openings.is_empty() {
        return make_hollow_frustum(r1_in, r1_out, r2_in, r2_out, z0, z1, segs, with_edges);
    }
    let orig_segs = segs;
    let segs = scale_radial_segs(segs);

    let dz = (z1 - z0).max(1e-3);
    let r_ref = (0.5 * (r1_in + r2_in)).max(20.0);

    let dedup_sorted = |mut vals: Vec<f32>, eps: f32| -> Vec<f32> {
        vals.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::with_capacity(vals.len());
        for v in vals {
            if out.last().map(|&prev| (v - prev).abs() > eps).unwrap_or(true) {
                out.push(v);
            }
        }
        out
    };

    // 自适应 (theta, z) 网格：基础环向 segs 段，零曲率轴向仅用 4 段骨架并在开孔带局部加密
    let refine = scale_hole_refine(16);
    let mut theta_raw: Vec<f32> = Vec::with_capacity(segs + 1 + openings.len() * (refine + 1));
    for i in 0..=segs {
        theta_raw.push((i as f32 / segs as f32) * TAU);
    }
    let base_z_segs = 4_usize;
    let mut z_raw: Vec<f32> = Vec::with_capacity(base_z_segs + 1 + openings.len() * (refine + 1));
    for j in 0..=base_z_segs {
        z_raw.push(z0 + (j as f32 / base_z_segs as f32) * dz);
    }

    for op in openings {
        let ecc_ang = (op.eccentricity / r_ref).clamp(-0.92, 0.92).asin();
        let a_mid = (op.angle_rad + ecc_ang).rem_euclid(TAU);
        let half_a = ((op.hole_r * 1.25) / (r_ref * ecc_ang.cos().max(0.35))).clamp(0.06, 1.35);
        for k in 0..=refine {
            let f = (k as f32 / refine as f32) * 2.0 - 1.0;
            let a = (a_mid + f * half_a).rem_euclid(TAU);
            theta_raw.push(a);
        }
        let cos_t = op.tilt_rad.cos().abs().max(0.35);
        let z_mid = op.axial_z - r_ref * ecc_ang.cos() * op.tilt_rad.tan();
        let half_z = (op.hole_r * 1.25 / cos_t).max(10.0);
        let zlo = (z_mid - half_z).clamp(z0, z1);
        let zhi = (z_mid + half_z).clamp(z0, z1);
        if zhi - zlo > 0.5 {
            for k in 0..=refine {
                z_raw.push(zlo + (k as f32 / refine as f32) * (zhi - zlo));
            }
        }
    }
    theta_raw.push(0.0);
    theta_raw.push(TAU);
    z_raw.push(z0);
    z_raw.push(z1);

    let mut theta_lines = dedup_sorted(theta_raw, 1e-4);
    if let Some(first) = theta_lines.first_mut() {
        *first = 0.0;
    }
    if theta_lines.len() >= 2 {
        if let Some(last) = theta_lines.last_mut()
            && (TAU - *last).abs() < 2e-4
        {
            *last = TAU;
        }
        if theta_lines.last().copied().unwrap_or(0.0) < TAU - 1e-4 {
            theta_lines.push(TAU);
        }
    }
    let mut z_lines = dedup_sorted(z_raw, 0.25);
    if let Some(first) = z_lines.first_mut() {
        *first = z0;
    }
    if z_lines.len() >= 2
        && let Some(last) = z_lines.last_mut()
        && (z1 - *last).abs() < 0.5
    {
        *last = z1;
    }
    if theta_lines.len() < 2 || z_lines.len() < 2 {
        return make_hollow_frustum(r1_in, r1_out, r2_in, r2_out, z0, z1, orig_segs, with_edges);
    }

    let r_in_at = |z: f32| -> f32 {
        let frac = ((z - z0) / dz).clamp(0.0, 1.0);
        r1_in + (r2_in - r1_in) * frac
    };
    let r_out_at = |z: f32| -> f32 {
        let frac = ((z - z0) / dz).clamp(0.0, 1.0);
        r1_out + (r2_out - r1_out) * frac
    };
    let eval_sd = |theta: f32, z: f32| -> f32 {
        let r_mid = r_in_at(z);
        let mut min_sd = f32::INFINITY;
        for op in openings {
            let mut d_ang = (theta - op.angle_rad).rem_euclid(TAU);
            if d_ang > std::f32::consts::PI {
                d_ang -= TAU;
            }
            let x_base = r_mid * d_ang.sin() - op.eccentricity;
            let z_base = r_mid * d_ang.cos();
            let y_base = z - op.axial_z;
            let (st, ct) = op.tilt_rad.sin_cos();
            let z_noz = -y_base * st + z_base * ct;
            if z_noz > 0.05 * r_mid {
                let y_noz = y_base * ct + z_base * st;
                let sd = x_base.hypot(y_noz) - op.hole_r;
                if sd < min_sd {
                    min_sd = sd;
                }
            }
        }
        min_sd
    };

    let slope_out = (r2_out - r1_out) / dz;
    let slope_in = (r2_in - r1_in) / dz;
    let pt_out = |theta: f32, z: f32| -> (Vec3, Vec3) {
        let (s, c) = theta.sin_cos();
        let r = r_out_at(z);
        let n = Vec3::new(c, s, -slope_out).normalize_or_zero();
        (Vec3::new(r * c, r * s, z), n)
    };
    let pt_in = |theta: f32, z: f32| -> (Vec3, Vec3) {
        let (s, c) = theta.sin_cos();
        let r = r_in_at(z);
        let n = Vec3::new(-c, -s, slope_in).normalize_or_zero();
        (Vec3::new(r * c, r * s, z), n)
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

    let nt = theta_lines.len();
    let nz = z_lines.len();
    let mut sd_grid = vec![0.0f32; nt * nz];
    for j in 0..nz {
        let z = z_lines[j];
        for i in 0..nt {
            sd_grid[j * nt + i] = eval_sd(theta_lines[i], z);
        }
        if nt >= 2 {
            sd_grid[j * nt + (nt - 1)] = sd_grid[j * nt];
        }
    }

    // 预计算各网格单元是否完全位于未开孔实体区（四角均 >= 0.0）
    let cols = nt - 1;
    let rows = nz - 1;
    let mut full = vec![false; cols * rows];
    for i in 0..cols {
        for j in 0..rows {
            full[i * rows + j] = sd_grid[j * nt + i] >= 0.0
                && sd_grid[j * nt + (i + 1)] >= 0.0
                && sd_grid[(j + 1) * nt + (i + 1)] >= 0.0
                && sd_grid[(j + 1) * nt + i] >= 0.0;
        }
    }

    let mut mesh = CadMesh::default();
    let mut perim_tz: Vec<(f32, f32)> = Vec::new();
    let mut outer_ring: Vec<(Vec3, Vec3)> = Vec::new();
    let mut inner_ring: Vec<(Vec3, Vec3)> = Vec::new();

    for i in 0..cols {
        let ta = theta_lines[i];
        let tb = theta_lines[i + 1];
        let left = (i + cols - 1) % cols;
        let right = (i + 1) % cols;
        let mut j = 0_usize;
        while j < rows {
            if full[i * rows + j] {
                // 边界一致单列轴向合并：仅当左右相邻列在中间节点实际产生顶点时才注入边界拆分点，
                // 既在全壳体上将未开孔列合并为极低面数，又严格消除与开孔列相邻处的 T-junction。
                let mut j_end = j + 1;
                while j_end < rows && full[i * rows + j_end] {
                    j_end += 1;
                }
                let za = z_lines[j];
                let zb = z_lines[j_end];

                perim_tz.clear();
                perim_tz.push((ta, za));
                perim_tz.push((tb, za));
                let mut has_extra_verts = false;
                for (k, &zk) in z_lines.iter().enumerate().take(j_end).skip(j + 1) {
                    if !(full[right * rows + (k - 1)] && full[right * rows + k]) {
                        perim_tz.push((tb, zk));
                        has_extra_verts = true;
                    }
                }
                perim_tz.push((tb, zb));
                perim_tz.push((ta, zb));
                for (k, &zk) in z_lines.iter().enumerate().take(j_end).skip(j + 1).rev() {
                    if !(full[left * rows + (k - 1)] && full[left * rows + k]) {
                        perim_tz.push((ta, zk));
                        has_extra_verts = true;
                    }
                }

                if !has_extra_verts {
                    let (o00, no00) = pt_out(ta, za);
                    let (o01, no01) = pt_out(tb, za);
                    let (o11, no11) = pt_out(tb, zb);
                    let (o10, no10) = pt_out(ta, zb);
                    push_quad(&mut mesh, o00, o01, o11, o10, no00, no01, no11, no10);

                    let (i00, ni00) = pt_in(ta, za);
                    let (i01, ni01) = pt_in(tb, za);
                    let (i11, ni11) = pt_in(tb, zb);
                    let (i10, ni10) = pt_in(ta, zb);
                    push_quad(&mut mesh, i00, i10, i11, i01, ni00, ni10, ni11, ni01);
                } else {
                    let tc = 0.5 * (ta + tb);
                    let zc = 0.5 * (za + zb);
                    let (oc, noc) = pt_out(tc, zc);
                    let (ic, nic) = pt_in(tc, zc);
                    outer_ring.clear();
                    inner_ring.clear();
                    for &(t, z) in &perim_tz {
                        outer_ring.push(pt_out(t, z));
                        inner_ring.push(pt_in(t, z));
                    }
                    let m = outer_ring.len();
                    for u in 0..m {
                        let v = (u + 1) % m;
                        let (oa, noa) = outer_ring[u];
                        let (ob, nob) = outer_ring[v];
                        push_tri(&mut mesh, oc, oa, ob, noc, noa, nob);

                        let (ia, nia) = inner_ring[u];
                        let (ib, nib) = inner_ring[v];
                        push_tri(&mut mesh, ic, ib, ia, nic, nib, nia);
                    }
                }
                j = j_end;
                continue;
            }
            let sds = [
                sd_grid[j * nt + i],
                sd_grid[j * nt + (i + 1)],
                sd_grid[(j + 1) * nt + (i + 1)],
                sd_grid[(j + 1) * nt + i],
            ];
            let all_in = sds.iter().all(|&s| s < 0.0);
            if all_in {
                j += 1;
                continue;
            }

            let za = z_lines[j];
            let zb = z_lines[j + 1];
            let corners = [(ta, za), (tb, za), (tb, zb), (ta, zb)];

            // 混合单元（cut-cell）：沿零等值面精确线性插值裁剪，并生成孔壁厚度面与相贯线轮廓边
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
                let (o0, no0) = pt_out(poly[0].0, poly[0].1);
                let (i0, ni0) = pt_in(poly[0].0, poly[0].1);
                for m in 1..(poly.len() - 1) {
                    let (oa, noa) = pt_out(poly[m].0, poly[m].1);
                    let (ob, nob) = pt_out(poly[m + 1].0, poly[m + 1].1);
                    push_tri(&mut mesh, o0, oa, ob, no0, noa, nob);

                    let (ia, nia) = pt_in(poly[m].0, poly[m].1);
                    let (ib, nib) = pt_in(poly[m + 1].0, poly[m + 1].1);
                    push_tri(&mut mesh, i0, ib, ia, ni0, nib, nia);
                }
            }

            // 生成开孔处筒体壁厚内孔壁面（法线指向孔内）与外/内表面相贯轮廓边
            let pair_count = exits.len().min(entries.len());
            for p_idx in 0..pair_count {
                let a = exits[p_idx];
                let b = entries[p_idx];
                let (a_out, _) = pt_out(a.0, a.1);
                let (b_out, _) = pt_out(b.0, b.1);
                let (a_in, _) = pt_in(a.0, a.1);
                let (b_in, _) = pt_in(b.0, b.1);
                let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                push_quad(&mut mesh, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore);
                if with_edges {
                    mesh.edge_positions.extend_from_slice(&[
                        a_out.to_array(),
                        b_out.to_array(),
                        a_in.to_array(),
                        b_in.to_array(),
                    ]);
                }
            }
            j += 1;
        }
    }

    // 两端环面（与侧面 cut-cell 共享同一 sd_grid 插值切点，确保边缘贴合开孔完全水密）
    let clipped_span = |ta: f32, tb: f32, sa: f32, sb: f32, forward: bool| -> Option<(f32, f32)> {
        match (sa >= 0.0, sb >= 0.0) {
            (true, true) => Some((ta, tb)),
            (false, false) => None,
            (true, false) | (false, true) => {
                let t_cut = if forward {
                    let denom = sa - sb;
                    let frac = if denom.abs() > 1e-6 {
                        (sa / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    ta + (tb - ta) * frac
                } else {
                    let denom = sb - sa;
                    let frac = if denom.abs() > 1e-6 {
                        (sb / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    tb + (ta - tb) * frac
                };
                if sa >= 0.0 {
                    Some((ta, t_cut))
                } else {
                    Some((t_cut, tb))
                }
            }
        }
    };
    for i in 0..(nt - 1) {
        let ta = theta_lines[i];
        let tb = theta_lines[i + 1];
        if let Some((t0, t1)) = clipped_span(ta, tb, sd_grid[i], sd_grid[i + 1], true)
            && (t1 - t0).abs() > 1e-6
        {
            let (o0, _) = pt_out(t0, z0);
            let (o1, _) = pt_out(t1, z0);
            let (i0, _) = pt_in(t0, z0);
            let (i1, _) = pt_in(t1, z0);
            let nb = -Vec3::Z;
            push_quad(&mut mesh, i0, i1, o1, o0, nb, nb, nb, nb);
            if with_edges {
                mesh.edge_positions.extend_from_slice(&[o0.to_array(), o1.to_array()]);
            }
        }
        let top_row = (nz - 1) * nt;
        if let Some((t0, t1)) =
            clipped_span(ta, tb, sd_grid[top_row + i], sd_grid[top_row + i + 1], false)
            && (t1 - t0).abs() > 1e-6
        {
            let (o0, _) = pt_out(t0, z1);
            let (o1, _) = pt_out(t1, z1);
            let (i0, _) = pt_in(t0, z1);
            let (i1, _) = pt_in(t1, z1);
            let nt_n = Vec3::Z;
            push_quad(&mut mesh, o0, o1, i1, i0, nt_n, nt_n, nt_n, nt_n);
            if with_edges {
                mesh.edge_positions.extend_from_slice(&[o0.to_array(), o1.to_array()]);
            }
        }
    }

    mesh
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
        push_quad(&mut mesh, i00, i01, o01, o00, n_start, n_start, n_start, n_start);
        let n_end = Vec3::Z;
        push_quad(&mut mesh, o10, o11, i11, i10, n_end, n_end, n_end, n_end);

        if with_edges {
            mesh.edge_positions
                .extend_from_slice(&[o00.to_array(), o01.to_array(), o10.to_array(), o11.to_array()]);
            if i % (segs / 4).max(1) == 0 {
                mesh.edge_positions
                    .extend_from_slice(&[o00.to_array(), o10.to_array()]);
            }
        }
    }
    mesh
}

/// 生成贴合母壳外圆柱曲率的马鞍曲面补强圈网格
///
/// 严格消除与接管、母壳的共面串色（Z-fighting）：
/// 1. 曲面方程附加 +0.35mm 显示微偏置，彻底分离母壳外表面三角形，消除底面撕裂闪烁；
/// 2. 补全内孔圆柱壁四边形，避免背向透视穿孔；
/// 3. 轮廓硬边添加内孔上下环边，提升 CAD 渲染品质。
pub(crate) fn make_saddle_cut_repad(
    r_in: f32,
    r_out: f32,
    shell_r_out: f32,
    repad_thk: f32,
    segs: usize,
) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    // 附加 +0.35mm 微偏置，使补强圈底面物理微浮于母壳外表面，杜绝两层异色三角形产生 GPU 深度缓冲冲突
    let z_surf = |x: f32| -> f32 { (shell_r_out * shell_r_out - x * x).max(0.0).sqrt() + 0.35 };
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let zi0 = z_surf(r_in * c0);
        let zi1 = z_surf(r_in * c1);
        let zo0 = z_surf(r_out * c0);
        let zo1 = z_surf(r_out * c1);

        let ib0 = Vec3::new(r_in * c0, r_in * s0, zi0);
        let ib1 = Vec3::new(r_in * c1, r_in * s1, zi1);
        let it0 = Vec3::new(r_in * c0, r_in * s0, zi0 + repad_thk);
        let it1 = Vec3::new(r_in * c1, r_in * s1, zi1 + repad_thk);

        let ob0 = Vec3::new(r_out * c0, r_out * s0, zo0);
        let ob1 = Vec3::new(r_out * c1, r_out * s1, zo1);
        let ot0 = Vec3::new(r_out * c0, r_out * s0, zo0 + repad_thk);
        let ot1 = Vec3::new(r_out * c1, r_out * s1, zo1 + repad_thk);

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

