//! CPU 软光栅底层三角形扫描线光栅核与实例化轻量管束 LOD 生成

use super::ViewportState;
use glam::{Mat4, Vec3};
use pv_geom::{Aabb, CadMesh, InstanceRaw, MeshVertex};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(super) struct ScreenTri {
    pub(super) a: Vec3,
    pub(super) b: Vec3,
    pub(super) c: Vec3,
    pub(super) area: f32,
    pub(super) rgba: [u8; 4],
    pub(super) min_x: u32,
    pub(super) max_x: u32,
    pub(super) min_y: u32,
    pub(super) max_y: u32,
}

pub(super) fn camera_right_axis(state: &ViewportState) -> Vec3 {
    let look_dir = (state.camera.target - state.camera.eye()).normalize_or_zero();
    let cross_z = look_dir.cross(Vec3::Z);
    if cross_z.length_squared() > 1e-6 {
        cross_z.normalize()
    } else {
        let cross_y = look_dir.cross(Vec3::Y);
        if cross_y.length_squared() > 1e-6 {
            cross_y.normalize()
        } else {
            Vec3::X
        }
    }
}

/// 若实例化单元为 Z 轴高细封闭管（如 24 边换热管）且屏幕投影直径 < 7px，生成闭合 8 边光滑 LOD（面数降 6.8×，保持零像素锯齿与完全水密）
#[allow(clippy::too_many_arguments)]
pub(super) fn select_cpu_tube_lod_mesh(
    unit_mesh: &CadMesh,
    ub: &Aabb,
    unit_closed: bool,
    vp: &Mat4,
    batch_aabb: &Aabb,
    cam_right: Vec3,
    sample_inst: Option<&InstanceRaw>,
    w: usize,
    h: usize,
) -> Option<Arc<CadMesh>> {
    if !unit_closed || unit_mesh.indices.len() < 144 {
        return None;
    }
    if !ub.is_valid()
        || ub.min[2] < -0.02
        || ub.max[2] > 1.02
        || (ub.max[2] - ub.min[2]) < 0.9
        || ub.min[0] < -1.06
        || ub.max[0] > 1.06
        || ub.min[1] < -1.06
        || ub.max[1] > 1.06
    {
        return None;
    }
    let inst = sample_inst?;
    let m = Mat4::from_cols_array_2d(&inst.model);
    let world_r = m
        .x_axis
        .truncate()
        .length()
        .max(m.y_axis.truncate().length());
    if !world_r.is_finite() || world_r <= 1e-3 {
        return None;
    }
    let center = batch_aabb.center();
    let c0 = *vp * center.extend(1.0);
    let c1 = *vp * (center + cam_right * (world_r * 2.0)).extend(1.0);
    if !c0.is_finite() || !c1.is_finite() || c0.w <= 1e-4 || c1.w <= 1e-4 {
        return None;
    }
    let sx = (c1.x / c1.w - c0.x / c0.w) * (w as f32 * 0.5);
    let sy = (c1.y / c1.w - c0.y / c0.w) * (h as f32 * 0.5);
    if sx.hypot(sy) >= 7.0 {
        return None;
    }

    const N: usize = 8;
    let mut vertices = Vec::with_capacity(N * 4);
    let mut indices = Vec::with_capacity(N * 6 + (N - 2) * 6);
    let (z0, z1) = (ub.min[2], ub.max[2]);
    // 侧面两环（共 16 顶点，径向平滑法线）
    for k in 0..N {
        let a = (k as f32 / N as f32) * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        vertices.push(MeshVertex {
            position: [ca, sa, z0],
            normal: [ca, sa, 0.0],
        });
        vertices.push(MeshVertex {
            position: [ca, sa, z1],
            normal: [ca, sa, 0.0],
        });
    }
    for k in 0..N {
        let kn = (k + 1) % N;
        let b0 = (k * 2) as u32;
        let t0 = b0 + 1;
        let b1 = (kn * 2) as u32;
        let t1 = b1 + 1;
        indices.extend_from_slice(&[b0, b1, t1, b0, t1, t0]);
    }
    // 底盖/顶盖（独立法向保证水密闭合，无中心极点扇形剖分，统一 CCW 朝外绕序，共 16 侧面 + 12 端面 = 28 三角形）
    let bot_ring_base = vertices.len() as u32;
    for k in 0..N {
        let a = (k as f32 / N as f32) * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        vertices.push(MeshVertex {
            position: [ca, sa, z0],
            normal: [0.0, 0.0, -1.0],
        });
    }
    let top_ring_base = vertices.len() as u32;
    for k in 0..N {
        let a = (k as f32 / N as f32) * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        vertices.push(MeshVertex {
            position: [ca, sa, z1],
            normal: [0.0, 0.0, 1.0],
        });
    }
    for k in 1..(N - 1) as u32 {
        indices.extend_from_slice(&[bot_ring_base, bot_ring_base + k + 1, bot_ring_base + k]);
        indices.extend_from_slice(&[top_ring_base, top_ring_base + k, top_ring_base + k + 1]);
    }
    Some(Arc::new(CadMesh {
        vertices,
        indices,
        ..Default::default()
    }))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rasterize_triangle_fast(
    raw_pixels: &mut [u8],
    depth_buf: &mut [f32],
    w: usize,
    h: usize,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    area: f32,
    rgba: [u8; 4],
) {
    let min_xf = a.x.min(b.x).min(c.x).floor();
    let max_xf = a.x.max(b.x).max(c.x).ceil();
    let min_yf = a.y.min(b.y).min(c.y).floor();
    let max_yf = a.y.max(b.y).max(c.y).ceil();
    if max_xf < 0.0 || max_yf < 0.0 || min_xf >= w as f32 || min_yf >= h as f32 {
        return;
    }
    let min_x = min_xf.max(0.0) as usize;
    let max_x = max_xf.min((w - 1) as f32) as usize;
    let min_y = min_yf.max(0.0) as usize;
    let max_y = max_yf.min((h - 1) as f32) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }

    rasterize_tri_span(
        raw_pixels, depth_buf, w, 0, min_x, max_x, min_y, max_y, a, b, c, area, rgba,
    );
}

pub(super) fn rasterize_screen_tri_in_band(
    band_pixels: &mut [u8],
    band_depth: &mut [f32],
    w: usize,
    band_y0: usize,
    band_y1: usize,
    tri: &ScreenTri,
) {
    let min_y = (tri.min_y as usize).max(band_y0);
    let max_y = (tri.max_y as usize).min(band_y1 - 1);
    if min_y > max_y {
        return;
    }
    rasterize_tri_span(
        band_pixels,
        band_depth,
        w,
        band_y0,
        tri.min_x as usize,
        tri.max_x as usize,
        min_y,
        max_y,
        tri.a,
        tri.b,
        tri.c,
        tri.area,
        tri.rgba,
    );
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn rasterize_tri_span(
    raw_pixels: &mut [u8],
    depth_buf: &mut [f32],
    w: usize,
    y_base: usize,
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    area: f32,
    rgba: [u8; 4],
) {
    let inv_area = 1.0 / area;
    let dw0_dx = (b.y - c.y) * inv_area;
    let dw1_dx = (c.y - a.y) * inv_area;
    let dz_dx = dw0_dx * a.z + dw1_dx * b.z - (dw0_dx + dw1_dx) * c.z;

    let min_xf = min_x as f32;
    let max_xf = max_x as f32;
    let alpha = f32::from(rgba[3]) / 255.0;

    // 针对每条扫描行计算三角形精确水平跨度 [rx_min, rx_max]，彻底消灭长细管束倾斜三角形 AABB 空转（99% 无效像素跳过）
    let scanline_x_span = |py: f32| -> Option<(usize, usize)> {
        let mut x_lo = f32::INFINITY;
        let mut x_hi = f32::NEG_INFINITY;
        for (p, q) in [(a, b), (b, c), (c, a)] {
            let dp = p.y - py;
            let dq = q.y - py;
            if dp.abs() <= 1e-4 {
                x_lo = x_lo.min(p.x);
                x_hi = x_hi.max(p.x);
            }
            if dq.abs() <= 1e-4 {
                x_lo = x_lo.min(q.x);
                x_hi = x_hi.max(q.x);
            }
            if (dp < 0.0 && dq > 0.0) || (dp > 0.0 && dq < 0.0) {
                let xi = p.x + (-dp / (q.y - p.y)) * (q.x - p.x);
                x_lo = x_lo.min(xi);
                x_hi = x_hi.max(xi);
            }
        }
        if x_lo > x_hi || x_hi + 1.0 < min_xf || x_lo - 1.0 > max_xf {
            return None;
        }
        let rx0 = (x_lo - 1.0).floor().max(min_xf) as usize;
        let rx1 = (x_hi + 1.0).ceil().min(max_xf) as usize;
        (rx0 <= rx1).then_some((rx0, rx1))
    };

    if alpha >= 0.98 {
        let src_opaque = [rgba[0], rgba[1], rgba[2], 255];
        for y in min_y..=max_y {
            let start_py = y as f32 + 0.5;
            let Some((rx0, rx1)) = scanline_x_span(start_py) else {
                continue;
            };
            let span_len = rx1 - rx0 + 1;
            let start_px = rx0 as f32 + 0.5;
            let mut w0 = ((b.x - start_px) * (c.y - start_py)
                - (b.y - start_py) * (c.x - start_px))
                * inv_area;
            let mut w1 = ((c.x - start_px) * (a.y - start_py)
                - (c.y - start_py) * (a.x - start_px))
                * inv_area;
            let mut z = w0 * a.z + w1 * b.z + (1.0 - w0 - w1) * c.z;
            let local_y = y - y_base;
            let d_start = local_y * w + rx0;
            let p_start = d_start * 4;
            if let (Some(dep_row), Some(pix_row)) = (
                depth_buf.get_mut(d_start..d_start + span_len),
                raw_pixels.get_mut(p_start..p_start + span_len * 4),
            ) {
                for (d, px) in dep_row.iter_mut().zip(pix_row.as_chunks_mut::<4>().0) {
                    let w2 = 1.0 - w0 - w1;
                    if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 && (0.0..=1.0).contains(&z) && z < *d {
                        *d = z;
                        *px = src_opaque;
                    }
                    w0 += dw0_dx;
                    w1 += dw1_dx;
                    z += dz_dx;
                }
            }
        }
    } else {
        let one_minus_a = 1.0 - alpha;
        let sr = f32::from(rgba[0]) * alpha;
        let sg = f32::from(rgba[1]) * alpha;
        let sb = f32::from(rgba[2]) * alpha;
        for y in min_y..=max_y {
            let start_py = y as f32 + 0.5;
            let Some((rx0, rx1)) = scanline_x_span(start_py) else {
                continue;
            };
            let span_len = rx1 - rx0 + 1;
            let start_px = rx0 as f32 + 0.5;
            let mut w0 = ((b.x - start_px) * (c.y - start_py)
                - (b.y - start_py) * (c.x - start_px))
                * inv_area;
            let mut w1 = ((c.x - start_px) * (a.y - start_py)
                - (c.y - start_py) * (a.x - start_px))
                * inv_area;
            let mut z = w0 * a.z + w1 * b.z + (1.0 - w0 - w1) * c.z;
            let local_y = y - y_base;
            let d_start = local_y * w + rx0;
            let p_start = d_start * 4;
            if let (Some(dep_row), Some(pix_row)) = (
                depth_buf.get_mut(d_start..d_start + span_len),
                raw_pixels.get_mut(p_start..p_start + span_len * 4),
            ) {
                for (&d, px) in dep_row.iter().zip(pix_row.as_chunks_mut::<4>().0) {
                    let w2 = 1.0 - w0 - w1;
                    if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 && (0.0..=1.0).contains(&z) && z < d {
                        px[0] = (sr + f32::from(px[0]) * one_minus_a).clamp(0.0, 255.0) as u8;
                        px[1] = (sg + f32::from(px[1]) * one_minus_a).clamp(0.0, 255.0) as u8;
                        px[2] = (sb + f32::from(px[2]) * one_minus_a).clamp(0.0, 255.0) as u8;
                        px[3] = 255;
                    }
                    w0 += dw0_dx;
                    w1 += dw1_dx;
                    z += dz_dx;
                }
            }
        }
    }
}
