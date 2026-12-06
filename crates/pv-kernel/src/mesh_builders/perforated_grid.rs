//! 壳体多开孔稀疏区间裁剪网格生成器（与全量 SDF 网格逐单元格数学等价）
//!
//! 当大型塔器单一筒节挂载数十至上百只接管时，全局 `(theta, z)` 加密网格节点数可达千万级。
//! 本模块通过以下等价加速消除 `O(nt * nz * M)` 瓶颈，并维持完全一致的网格拓扑、包围盒与水密性：
//! 1. 为每个开孔预计算三角常量与严格保守的 `(theta, z)` 影响窗口（两端各外扩 2 条格线）；
//! 2. 仅在受开孔覆盖的竖线 `(v, j)` 稀疏求值 `sd`，使用三角恒等式消除内层三角函数调用；
//! 3. 相邻两列共享同一竖线稀疏 `sd` 表，杜绝接缝裂缝；
//! 4. 未开孔实体区直接基于有序非满单元格二分跳跃合并，消除千万级全表扫描与数十 MB 临时内存。

use super::{ShellOpening, make_hollow_frustum, push_quad};
use crate::{scale_hole_refine, scale_radial_segs};
use glam::Vec3;
use pv_geom::{CadMesh, MeshVertex};
use std::f32::consts::TAU;

/// 空心圆台/圆筒多开孔网格参数规格
pub(crate) struct HollowFrustumOpeningsSpec<'a> {
    pub r1_in: f32,
    pub r1_out: f32,
    pub r2_in: f32,
    pub r2_out: f32,
    pub z0: f32,
    pub z1: f32,
    pub segs: usize,
    pub with_edges: bool,
    pub openings: &'a [ShellOpening],
}

/// 预计算三角常量与保守网格索引窗口的开孔描述
struct PreparedOpening {
    axial_z: f32,
    hole_r: f32,
    eccentricity: f32,
    sin_a: f32,
    cos_a: f32,
    sin_t: f32,
    cos_t: f32,
    j_lo: usize,
    j_hi: usize,
}

impl PreparedOpening {
    #[inline]
    fn eval_sd(&self, sin_theta: f32, cos_theta: f32, r_mid: f32, z: f32) -> f32 {
        // sin(theta - angle_rad) = sin_theta * cos_a - cos_theta * sin_a
        // cos(theta - angle_rad) = cos_theta * cos_a + sin_theta * sin_a
        let sin_d = sin_theta * self.cos_a - cos_theta * self.sin_a;
        let cos_d = cos_theta * self.cos_a + sin_theta * self.sin_a;
        let x_base = r_mid * sin_d - self.eccentricity;
        let z_base = r_mid * cos_d;
        let y_base = z - self.axial_z;
        let z_noz = -y_base * self.sin_t + z_base * self.cos_t;
        if z_noz > 0.05 * r_mid {
            let y_noz = y_base * self.cos_t + z_base * self.sin_t;
            x_base.hypot(y_noz) - self.hole_r
        } else {
            f32::INFINITY
        }
    }
}

/// 稀疏竖线 SDF 场（按竖线 `v ∈ 0..cols` 索引，相邻列共享同一竖线确保 100% 接缝水密）
struct SparseSdField {
    theta_sc: Vec<(f32, f32)>,
    z_lines: Vec<f32>,
    r_in_z: Vec<f32>,
    prepared: Vec<PreparedOpening>,
    vert_ops: Vec<Vec<usize>>,
    vert_sd: Vec<Vec<(usize, f32)>>,
}

impl SparseSdField {
    /// 查询竖线 `v` 与行 `row` 交点处的精确 `sd`；稀疏表缺失时兜底实时求值
    #[inline]
    fn lookup(&self, v: usize, row: usize) -> f32 {
        let entries = &self.vert_sd[v];
        if let Ok(pos) = entries.binary_search_by_key(&row, |&(r, _)| r) {
            return entries[pos].1;
        }
        let ops = &self.vert_ops[v];
        if ops.is_empty() {
            return f32::INFINITY;
        }
        let (sin_theta, cos_theta) = self.theta_sc[v];
        let r_mid = self.r_in_z[row];
        let z = self.z_lines[row];
        let mut min_sd = f32::INFINITY;
        for &op_idx in ops {
            let sd = self.prepared[op_idx].eval_sd(sin_theta, cos_theta, r_mid, z);
            if sd < min_sd {
                min_sd = sd;
            }
        }
        min_sd
    }
}

/// 单列中需要走 cut-cell 或被完全挖空的非满单元格
#[derive(Clone, Copy)]
struct NonFullCell {
    row: usize,
    sds: [f32; 4],
}

fn dedup_sorted(mut vals: Vec<f32>, eps: f32) -> Vec<f32> {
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
}

/// 将无序且可能重叠的闭区间 `[lo, hi]` 合并为升序互不相交闭区间
fn merge_closed_ranges(ranges: &mut Vec<(usize, usize)>) {
    if ranges.len() <= 1 {
        return;
    }
    ranges.sort_unstable_by_key(|&(lo, _)| lo);
    let mut write = 0usize;
    for read in 1..ranges.len() {
        let (lo, hi) = ranges[read];
        if lo <= ranges[write].1.saturating_add(1) {
            if hi > ranges[write].1 {
                ranges[write].1 = hi;
            }
        } else {
            write += 1;
            ranges[write] = (lo, hi);
        }
    }
    ranges.truncate(write + 1);
}

/// 计算开孔在 `0..cols` 环向竖线上的严格保守覆盖区间（最多 2 段以处理 `0/TAU` 回绕）
fn opening_theta_vert_ranges(
    op: &ShellOpening,
    sin_t: f32,
    r_lo: f32,
    r_hi: f32,
    theta_lines: &[f32],
    cols: usize,
) -> [(usize, usize); 2] {
    if cols == 0 {
        return [(0, 0), (1, 0)];
    }
    let full_span = [(0, cols - 1), (1, 0)];
    // 斜插开孔或大偏心/超大开孔安全退回全环向，保证绝不遗漏任意格点
    if sin_t.abs() >= 1e-5 {
        return full_span;
    }
    let x_min = op.eccentricity - op.hole_r - 1.0;
    let x_max = op.eccentricity + op.hole_r + 1.0;
    if x_min.abs().max(x_max.abs()) >= 0.95 * r_lo {
        return full_span;
    }
    let s_lo = if x_min >= 0.0 {
        x_min / r_hi
    } else {
        x_min / r_lo
    };
    let s_hi = if x_max >= 0.0 {
        x_max / r_lo
    } else {
        x_max / r_hi
    };
    if !(s_lo > -0.97 && s_hi < 0.97) {
        return full_span;
    }
    let da_lo = s_lo.asin();
    let da_hi = s_hi.asin();
    let a_start = op.angle_rad + da_lo;
    let a_end = op.angle_rad + da_hi;
    if a_end - a_start >= TAU * 0.9 {
        return full_span;
    }

    let lo_mod = a_start.rem_euclid(TAU);
    let hi_mod = a_end.rem_euclid(TAU);
    let expand_range = |ang_lo: f32, ang_hi: f32| -> (usize, usize) {
        let idx_lo = theta_lines.partition_point(|&t| t < ang_lo);
        let idx_hi = theta_lines.partition_point(|&t| t <= ang_hi);
        let lo = idx_lo.saturating_sub(2).min(cols - 1);
        let hi = idx_hi.saturating_add(2).min(cols - 1);
        (lo, hi)
    };
    if lo_mod <= hi_mod {
        let idx_lo = theta_lines.partition_point(|&t| t < lo_mod);
        let idx_hi = theta_lines.partition_point(|&t| t <= hi_mod);
        let wraps_low = idx_lo < 2;
        let wraps_high = idx_hi.saturating_add(2) >= cols;
        if wraps_low || wraps_high {
            let main_lo = idx_lo.saturating_sub(2).min(cols - 1);
            let main_hi = idx_hi.saturating_add(2).min(cols - 1);
            if wraps_low && wraps_high {
                full_span
            } else if wraps_low {
                let tail_lo = cols.saturating_sub(2 - idx_lo);
                [(main_lo, main_hi), (tail_lo, cols - 1)]
            } else {
                let head_hi = (idx_hi + 2 - cols).min(cols - 1);
                [(0, head_hi), (main_lo, main_hi)]
            }
        } else {
            [(idx_lo - 2, idx_hi + 2), (1, 0)]
        }
    } else {
        let r0 = expand_range(0.0, hi_mod);
        let r1 = expand_range(lo_mod, TAU);
        if r0.1.saturating_add(1) >= r1.0 {
            full_span
        } else {
            [r0, r1]
        }
    }
}

/// 收集邻列 `adj_non_full` 在 `(j_start, j_end)` 区间内需注入到 `perim_tz` 的边界拆分点
fn push_adj_extra_verts(
    adj_non_full: &[NonFullCell],
    span: (usize, usize),
    z_lines: &[f32],
    theta: f32,
    reverse: bool,
    perim_tz: &mut Vec<(f32, f32)>,
) -> bool {
    let (j_start, j_end) = span;
    if adj_non_full.is_empty() || j_end <= j_start + 1 {
        return false;
    }
    let first = adj_non_full.partition_point(|c| c.row < j_start);
    let end = first + adj_non_full[first..].partition_point(|c| c.row < j_end);
    if first >= end {
        return false;
    }
    let mut added = false;
    if !reverse {
        let mut last_pushed = 0usize;
        for cell in &adj_non_full[first..end] {
            let r = cell.row;
            if r > j_start && r < j_end && r != last_pushed {
                perim_tz.push((theta, z_lines[r]));
                last_pushed = r;
                added = true;
            }
            let r1 = r + 1;
            if r1 > j_start && r1 < j_end && r1 != last_pushed {
                perim_tz.push((theta, z_lines[r1]));
                last_pushed = r1;
                added = true;
            }
        }
    } else {
        let mut last_pushed = usize::MAX;
        for cell in adj_non_full[first..end].iter().rev() {
            let r1 = cell.row + 1;
            if r1 > j_start && r1 < j_end && r1 != last_pushed {
                perim_tz.push((theta, z_lines[r1]));
                last_pushed = r1;
                added = true;
            }
            let r = cell.row;
            if r > j_start && r < j_end && r != last_pushed {
                perim_tz.push((theta, z_lines[r]));
                last_pushed = r;
                added = true;
            }
        }
    }
    added
}

/// 生成带真实 3D 径向开孔（含孔壁厚度面与相贯线轮廓边）的空心圆台/圆筒网格（稀疏加速版）
pub(crate) fn make_hollow_frustum_with_openings_sparse(
    spec: HollowFrustumOpeningsSpec<'_>,
) -> CadMesh {
    let HollowFrustumOpeningsSpec {
        r1_in,
        r1_out,
        r2_in,
        r2_out,
        z0,
        z1,
        segs: orig_segs,
        with_edges,
        openings,
    } = spec;
    if openings.is_empty() {
        return make_hollow_frustum(r1_in, r1_out, r2_in, r2_out, z0, z1, orig_segs, with_edges);
    }
    let segs = scale_radial_segs(orig_segs);

    let dz = (z1 - z0).max(1e-3);
    let r_ref = (0.5 * (r1_in + r2_in)).max(20.0);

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
    let nt = theta_lines.len();
    let nz = z_lines.len();
    if nt < 2 || nz < 2 {
        return make_hollow_frustum(r1_in, r1_out, r2_in, r2_out, z0, z1, orig_segs, with_edges);
    }

    let cols = nt - 1;
    let rows = nz - 1;
    let r_in_at = |z: f32| -> f32 {
        let frac = ((z - z0) / dz).clamp(0.0, 1.0);
        r1_in + (r2_in - r1_in) * frac
    };
    let r_out_at = |z: f32| -> f32 {
        let frac = ((z - z0) / dz).clamp(0.0, 1.0);
        r1_out + (r2_out - r1_out) * frac
    };

    let mut theta_sc: Vec<(f32, f32)> = theta_lines.iter().map(|&t| t.sin_cos()).collect();
    theta_sc[nt - 1] = theta_sc[0];
    let r_in_z: Vec<f32> = z_lines.iter().map(|&z| r_in_at(z)).collect();
    let r_lo = r1_in.min(r2_in).max(1e-3);
    let r_hi = r1_in.max(r2_in).max(1e-3);

    let mut prepared = Vec::with_capacity(openings.len());
    let mut vert_ops: Vec<Vec<usize>> = vec![Vec::new(); cols];
    for (op_idx, op) in openings.iter().enumerate() {
        let (sin_a, cos_a) = op.angle_rad.sin_cos();
        let (sin_t, cos_t) = op.tilt_rad.sin_cos();
        let (j_lo, j_hi) = if cos_t.abs() > 0.05 {
            let z_span = (op.hole_r + r_hi * sin_t.abs()) / cos_t.abs() + 1.0;
            let z_min = (op.axial_z - z_span).clamp(z0, z1);
            let z_max = (op.axial_z + z_span).clamp(z0, z1);
            let lo = z_lines.partition_point(|&z| z < z_min).saturating_sub(2);
            let hi = (z_lines.partition_point(|&z| z <= z_max) + 2).min(nz - 1);
            (lo, hi)
        } else {
            (0, nz - 1)
        };
        prepared.push(PreparedOpening {
            axial_z: op.axial_z,
            hole_r: op.hole_r,
            eccentricity: op.eccentricity,
            sin_a,
            cos_a,
            sin_t,
            cos_t,
            j_lo,
            j_hi,
        });
        let spans = opening_theta_vert_ranges(op, sin_t, r_lo, r_hi, &theta_lines, cols);
        for &(v_lo, v_hi) in &spans {
            if v_lo <= v_hi {
                for v in v_lo..=v_hi.min(cols - 1) {
                    vert_ops[v].push(op_idx);
                }
            }
        }
    }

    let mut vert_sd: Vec<Vec<(usize, f32)>> = Vec::with_capacity(cols);
    let mut ranges_buf: Vec<(usize, usize)> = Vec::new();
    for v in 0..cols {
        let ops_v = &vert_ops[v];
        if ops_v.is_empty() {
            vert_sd.push(Vec::new());
            continue;
        }
        ranges_buf.clear();
        for &op_idx in ops_v {
            let op = &prepared[op_idx];
            ranges_buf.push((op.j_lo, op.j_hi));
        }
        merge_closed_ranges(&mut ranges_buf);
        let cap: usize = ranges_buf.iter().map(|&(lo, hi)| hi - lo + 1).sum();
        let mut entries = Vec::with_capacity(cap);
        let (sin_th, cos_th) = theta_sc[v];
        for &(lo, hi) in &ranges_buf {
            for j in lo..=hi {
                let z = z_lines[j];
                let r_mid = r_in_z[j];
                let mut min_sd = f32::INFINITY;
                for &op_idx in ops_v {
                    let op = &prepared[op_idx];
                    if j < op.j_lo || j > op.j_hi {
                        continue;
                    }
                    let sd = op.eval_sd(sin_th, cos_th, r_mid, z);
                    if sd < min_sd {
                        min_sd = sd;
                    }
                }
                entries.push((j, min_sd));
            }
        }
        vert_sd.push(entries);
    }

    let field = SparseSdField {
        theta_sc,
        z_lines,
        r_in_z,
        prepared,
        vert_ops,
        vert_sd,
    };

    let mut col_non_full: Vec<Vec<NonFullCell>> = Vec::with_capacity(cols);
    let mut cand_rows: Vec<usize> = Vec::new();
    for c in 0..cols {
        let v0 = c;
        let v1 = (c + 1) % cols;
        let sd0 = &field.vert_sd[v0];
        let sd1 = &field.vert_sd[v1];
        if sd0.is_empty() && sd1.is_empty() {
            col_non_full.push(Vec::new());
            continue;
        }
        cand_rows.clear();
        for &(j, sd) in sd0 {
            if sd < 0.0 {
                if j > 0 {
                    cand_rows.push(j - 1);
                }
                if j < rows {
                    cand_rows.push(j);
                }
            }
        }
        for &(j, sd) in sd1 {
            if sd < 0.0 {
                if j > 0 {
                    cand_rows.push(j - 1);
                }
                if j < rows {
                    cand_rows.push(j);
                }
            }
        }
        if cand_rows.is_empty() {
            col_non_full.push(Vec::new());
            continue;
        }
        cand_rows.sort_unstable();
        cand_rows.dedup();
        let mut cells = Vec::with_capacity(cand_rows.len());
        for &j in &cand_rows {
            let sds = [
                field.lookup(v0, j),
                field.lookup(v1, j),
                field.lookup(v1, j + 1),
                field.lookup(v0, j + 1),
            ];
            if sds[0] < 0.0 || sds[1] < 0.0 || sds[2] < 0.0 || sds[3] < 0.0 {
                cells.push(NonFullCell { row: j, sds });
            }
        }
        col_non_full.push(cells);
    }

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

    let mut mesh = CadMesh::default();
    let mut perim_tz: Vec<(f32, f32)> = Vec::new();
    let mut outer_ring: Vec<(Vec3, Vec3)> = Vec::new();
    let mut inner_ring: Vec<(Vec3, Vec3)> = Vec::new();
    let z_lines = &field.z_lines;

    for i in 0..cols {
        let ta = theta_lines[i];
        let tb = theta_lines[i + 1];
        let left = (i + cols - 1) % cols;
        let right = (i + 1) % cols;
        let non_full = &col_non_full[i];
        let left_nf = &col_non_full[left];
        let right_nf = &col_non_full[right];

        let mut emit_full_run = |m: &mut CadMesh, j_start: usize, j_end: usize| {
            if j_start >= j_end {
                return;
            }
            let za = z_lines[j_start];
            let zb = z_lines[j_end];
            perim_tz.clear();
            perim_tz.push((ta, za));
            perim_tz.push((tb, za));
            let r_added = push_adj_extra_verts(
                right_nf,
                (j_start, j_end),
                z_lines,
                tb,
                false,
                &mut perim_tz,
            );
            perim_tz.push((tb, zb));
            perim_tz.push((ta, zb));
            let l_added =
                push_adj_extra_verts(left_nf, (j_start, j_end), z_lines, ta, true, &mut perim_tz);

            if !(r_added || l_added) {
                let (o00, no00) = pt_out(ta, za);
                let (o01, no01) = pt_out(tb, za);
                let (o11, no11) = pt_out(tb, zb);
                let (o10, no10) = pt_out(ta, zb);
                push_quad(m, o00, o01, o11, o10, no00, no01, no11, no10);

                let (i00, ni00) = pt_in(ta, za);
                let (i01, ni01) = pt_in(tb, za);
                let (i11, ni11) = pt_in(tb, zb);
                let (i10, ni10) = pt_in(ta, zb);
                push_quad(m, i00, i10, i11, i01, ni00, ni10, ni11, ni01);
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
                let ring_len = outer_ring.len();
                for u in 0..ring_len {
                    let v = (u + 1) % ring_len;
                    let (oa, noa) = outer_ring[u];
                    let (ob, nob) = outer_ring[v];
                    push_tri(m, oc, oa, ob, noc, noa, nob);

                    let (ia, nia) = inner_ring[u];
                    let (ib, nib) = inner_ring[v];
                    push_tri(m, ic, ib, ia, nic, nib, nia);
                }
            }
        };

        let mut cursor = 0usize;
        for cell in non_full {
            if cursor < cell.row {
                emit_full_run(&mut mesh, cursor, cell.row);
            }
            cursor = cell.row + 1;

            let sds = cell.sds;
            if sds[0] < 0.0 && sds[1] < 0.0 && sds[2] < 0.0 && sds[3] < 0.0 {
                continue;
            }
            let za = z_lines[cell.row];
            let zb = z_lines[cell.row + 1];
            let corners = [(ta, za), (tb, za), (tb, zb), (ta, zb)];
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
                    let (o0, no0) = pt_out(p[0].0, p[0].1);
                    let (oa, noa) = pt_out(p[1].0, p[1].1);
                    let (ob, nob) = pt_out(p[2].0, p[2].1);
                    push_tri(m, o0, oa, ob, no0, noa, nob);
                    let (i0, ni0) = pt_in(p[0].0, p[0].1);
                    let (ia, nia) = pt_in(p[1].0, p[1].1);
                    let (ib, nib) = pt_in(p[2].0, p[2].1);
                    push_tri(m, i0, ib, ia, ni0, nib, nia);
                };
                let emit_bore = |m: &mut CadMesh, a: (f32, f32), b: (f32, f32)| {
                    let (a_out, _) = pt_out(a.0, a.1);
                    let (b_out, _) = pt_out(b.0, b.1);
                    let (a_in, _) = pt_in(a.0, a.1);
                    let (b_in, _) = pt_in(b.0, b.1);
                    let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                    push_quad(m, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore);
                    if with_edges {
                        m.edge_positions.extend_from_slice(&[
                            a_out.to_array(),
                            b_out.to_array(),
                            a_in.to_array(),
                            b_in.to_array(),
                        ]);
                    }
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
            let pair_count = exits.len().min(entries.len());
            for p_idx in 0..pair_count {
                let a = exits[p_idx];
                let b = entries[p_idx];
                let (a_out, _) = pt_out(a.0, a.1);
                let (b_out, _) = pt_out(b.0, b.1);
                let (a_in, _) = pt_in(a.0, a.1);
                let (b_in, _) = pt_in(b.0, b.1);
                let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                push_quad(
                    &mut mesh, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore,
                );
                if with_edges {
                    mesh.edge_positions.extend_from_slice(&[
                        a_out.to_array(),
                        b_out.to_array(),
                        a_in.to_array(),
                        b_in.to_array(),
                    ]);
                }
            }
        }
        if cursor < rows {
            emit_full_run(&mut mesh, cursor, rows);
        }
    }

    // 两端环面（与侧面 cut-cell 共享同一 SparseSdField 插值切点，确保边缘贴合开孔完全水密）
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
    let top_row = nz - 1;
    for i in 0..cols {
        let ta = theta_lines[i];
        let tb = theta_lines[i + 1];
        let v0 = i;
        let v1 = (i + 1) % cols;

        let sa_bot = field.lookup(v0, 0);
        let sb_bot = field.lookup(v1, 0);
        if let Some((t0, t1)) = clipped_span(ta, tb, sa_bot, sb_bot, true)
            && (t1 - t0).abs() > 1e-6
        {
            let (o0, _) = pt_out(t0, z0);
            let (o1, _) = pt_out(t1, z0);
            let (i0, _) = pt_in(t0, z0);
            let (i1, _) = pt_in(t1, z0);
            let nb = -Vec3::Z;
            push_quad(&mut mesh, i0, i1, o1, o0, nb, nb, nb, nb);
            if with_edges {
                mesh.edge_positions
                    .extend_from_slice(&[o0.to_array(), o1.to_array()]);
            }
        }

        let sa_top = field.lookup(v0, top_row);
        let sb_top = field.lookup(v1, top_row);
        if let Some((t0, t1)) = clipped_span(ta, tb, sa_top, sb_top, false)
            && (t1 - t0).abs() > 1e-6
        {
            let (o0, _) = pt_out(t0, z1);
            let (o1, _) = pt_out(t1, z1);
            let (i0, _) = pt_in(t0, z1);
            let (i1, _) = pt_in(t1, z1);
            let nt_n = Vec3::Z;
            push_quad(&mut mesh, o0, o1, i1, i0, nt_n, nt_n, nt_n, nt_n);
            if with_edges {
                mesh.edge_positions
                    .extend_from_slice(&[o0.to_array(), o1.to_array()]);
            }
        }
    }

    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_frustum_openings_matches_watertight_and_bounds_across_extremes() {
        let openings = [
            ShellOpening {
                axial_z: 800.0,
                angle_rad: 0.0,
                hole_r: 80.0,
                eccentricity: 0.0,
                tilt_rad: 0.0,
            },
            ShellOpening {
                axial_z: 1800.0,
                angle_rad: TAU - 0.03,
                hole_r: 220.0,
                eccentricity: 0.0,
                tilt_rad: 0.0,
            },
            ShellOpening {
                axial_z: 2800.0,
                angle_rad: 1.7,
                hole_r: 120.0,
                eccentricity: 140.0,
                tilt_rad: 18.0_f32.to_radians(),
            },
            ShellOpening {
                axial_z: 40.0,
                angle_rad: std::f32::consts::PI,
                hole_r: 70.0,
                eccentricity: 0.0,
                tilt_rad: 0.0,
            },
            ShellOpening {
                axial_z: 800.0,
                angle_rad: 0.28,
                hole_r: 65.0,
                eccentricity: 0.0,
                tilt_rad: 0.0,
            },
        ];

        let mesh = make_hollow_frustum_with_openings_sparse(HollowFrustumOpeningsSpec {
            r1_in: 600.0,
            r1_out: 612.0,
            r2_in: 600.0,
            r2_out: 612.0,
            z0: 0.0,
            z1: 3600.0,
            segs: 48,
            with_edges: true,
            openings: &openings,
        });
        assert!(!mesh.indices.is_empty());
        assert!(
            mesh.is_watertight_closed(),
            "稀疏加速开孔壳体必须保持 100% 闭合水密"
        );
        let aabb = mesh.compute_aabb();
        assert!((aabb.min[2] - 0.0).abs() < 1e-3);
        assert!((aabb.max[2] - 3600.0).abs() < 1e-3);
        assert!((aabb.max[0] - 612.0).abs() < 2.0);
    }

    #[test]
    fn sparse_frustum_100_openings_stays_watertight() {
        let openings: Vec<ShellOpening> = (0..100)
            .map(|i| ShellOpening {
                axial_z: 9500.0 * (i as f32 + 1.0) / 101.0,
                angle_rad: ((i as f32 * 137.5) % 360.0).to_radians(),
                hole_r: 25.0,
                eccentricity: 0.0,
                tilt_rad: 0.0,
            })
            .collect();
        let mesh = make_hollow_frustum_with_openings_sparse(HollowFrustumOpeningsSpec {
            r1_in: 1250.0,
            r1_out: 1262.0,
            r2_in: 1250.0,
            r2_out: 1262.0,
            z0: 0.0,
            z1: 9500.0,
            segs: 48,
            with_edges: true,
            openings: &openings,
        });
        assert!(!mesh.indices.is_empty());
        assert!(
            mesh.is_watertight_closed(),
            "100 孔塔器筒体必须保持 100% 闭合水密"
        );
    }
}
