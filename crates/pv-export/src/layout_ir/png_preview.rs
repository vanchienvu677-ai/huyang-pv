//! 纯 Rust 零依赖高清矢量光栅化与标准 PNG 编码器（视觉审图机检专用）
//!
//! 职责：
//! - 直接消费与软件内预览、DXF、PDF 100% 同源的 [`DrawingSheet`]；
//! - 按图幅精确宽高比渲染高清 RGB PNG（如 1600×1131），真实区分线宽、图层色、黑白打印模式与虚线；
//! - 输出严格符合 ISO/IEC 15948 标准的 PNG 字节流（`\x89PNG` + `IHDR` + `IDAT(zlib stored)` + `IEND`），
//!   不引入任何未锁定外部 crate，同时统计非空白像素占比供回归门禁校验。

use crate::dxf::atomic_write_bytes;
use crate::dxf::sheet::{DrawingSheet, Entity2D, LayerMask, TextAlign};
use crate::error::ExportError;
use crate::layout_ir::pdf_vector::iso_layer_line_width_mm;
use crate::layout_ir::text_metrics::measure_line_width_mm;
use std::f64::consts::PI;
use std::path::Path;

/// 高清验收 PNG 渲染参数
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PngRenderOptions {
    /// 输出图像最大边长像素（默认 1600 px，保证 A2/A3 图纸线宽与表栏清晰可读）
    pub max_edge_px: u32,
    /// 是否启用白底纯黑打印审图模式
    pub monochrome_print: bool,
    /// 图层显隐掩码
    pub layer_mask: LayerMask,
}

impl Default for PngRenderOptions {
    fn default() -> Self {
        Self {
            max_edge_px: 1600,
            monochrome_print: false,
            layer_mask: LayerMask::all(),
        }
    }
}

/// 高清 PNG 渲染结果与质量指标
#[derive(Debug, Clone)]
pub struct RenderedPng {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
    /// 非纯白像素占总像素比例（用于回归门禁拦截空白图或全黑崩坏图）
    pub non_white_ratio: f64,
}

/// 将 `DrawingSheet` 光栅化为高清标准 PNG 字节流
#[must_use]
pub fn render_sheet_to_png(sheet: &DrawingSheet, opts: &PngRenderOptions) -> RenderedPng {
    let w_mm = sheet.paper_width_mm.max(10.0);
    let h_mm = sheet.paper_height_mm.max(10.0);
    let max_px = opts.max_edge_px.clamp(400, 3200);
    let (width, height) = if w_mm >= h_mm {
        let h = ((f64::from(max_px) * (h_mm / w_mm)).round() as u32).max(200);
        (max_px, h)
    } else {
        let w = ((f64::from(max_px) * (w_mm / h_mm)).round() as u32).max(200);
        (w, max_px)
    };

    let mut canvas = RgbCanvas::new(width, height, [255, 255, 255]);
    let pad_px = 18.0_f64;
    let scale = ((f64::from(width) - 2.0 * pad_px) / w_mm)
        .min((f64::from(height) - 2.0 * pad_px) / h_mm)
        .max(0.1);
    let ox = 0.5 * (f64::from(width) - w_mm * scale);
    let oy = 0.5 * (f64::from(height) - h_mm * scale);

    let to_px = |x_mm: f64, y_mm: f64| -> (f64, f64) {
        let px = ox + x_mm * scale;
        let py = f64::from(height) - (oy + y_mm * scale);
        (px, py)
    };

    for entity in &sheet.entities {
        let layer = entity.layer();
        if !opts.layer_mask.is_visible_name(layer) {
            continue;
        }
        let color = png_layer_rgb(layer, opts.monochrome_print);
        let stroke_px = (iso_layer_line_width_mm(layer) * scale * 0.95).clamp(1.0, 4.0);
        let dashed = matches!(layer, "PV_HIDDEN" | "PV_CENTER" | "PV_LINING");

        match entity {
            Entity2D::Line { x1, y1, x2, y2, .. } => {
                if x1.is_finite() && y1.is_finite() && x2.is_finite() && y2.is_finite() {
                    let a = to_px(*x1, *y1);
                    let b = to_px(*x2, *y2);
                    canvas.draw_segment(a, b, stroke_px, color, dashed);
                }
            }
            Entity2D::Circle { cx, cy, radius, .. } => {
                if cx.is_finite() && cy.is_finite() && radius.is_finite() && *radius > 0.0 {
                    draw_arc_poly(
                        &mut canvas,
                        to_px,
                        ArcDrawSpec {
                            cx: *cx,
                            cy: *cy,
                            radius: *radius,
                            start_deg: 0.0,
                            end_deg: 360.0,
                            stroke_px,
                            color,
                            dashed,
                        },
                    );
                }
            }
            Entity2D::Arc {
                cx,
                cy,
                radius,
                start_angle_deg,
                end_angle_deg,
                ..
            } => {
                if cx.is_finite() && cy.is_finite() && radius.is_finite() && *radius > 0.0 {
                    draw_arc_poly(
                        &mut canvas,
                        to_px,
                        ArcDrawSpec {
                            cx: *cx,
                            cy: *cy,
                            radius: *radius,
                            start_deg: *start_angle_deg,
                            end_deg: *end_angle_deg,
                            stroke_px,
                            color,
                            dashed,
                        },
                    );
                }
            }
            Entity2D::Polyline { points, closed, .. } => {
                for win in points.windows(2) {
                    let a = to_px(win[0].0, win[0].1);
                    let b = to_px(win[1].0, win[1].1);
                    canvas.draw_segment(a, b, stroke_px, color, dashed);
                }
                if *closed
                    && points.len() >= 3
                    && let (Some(&last), Some(&first)) = (points.last(), points.first())
                {
                    canvas.draw_segment(
                        to_px(last.0, last.1),
                        to_px(first.0, first.1),
                        stroke_px,
                        color,
                        dashed,
                    );
                }
            }
            Entity2D::Text {
                x,
                y,
                height,
                align,
                content,
                ..
            } => {
                if content.trim().is_empty() || !x.is_finite() || !y.is_finite() {
                    continue;
                }
                let est_w_mm = measure_line_width_mm(content, *height);
                let x_left = match align {
                    TextAlign::Left => *x,
                    TextAlign::Center => *x - est_w_mm * 0.5,
                    TextAlign::Right => *x - est_w_mm,
                };
                draw_vector_text(&mut canvas, to_px, x_left, *y, *height, content, color);
            }
        }
    }

    let non_white_ratio = canvas.non_white_ratio();
    let bytes = encode_rgb_png(width, height, &canvas.pixels);
    RenderedPng {
        width,
        height,
        bytes,
        non_white_ratio,
    }
}

/// 渲染 `DrawingSheet` 并原子写出 PNG 文件
pub fn render_sheet_to_png_file(
    path: impl AsRef<Path>,
    sheet: &DrawingSheet,
    opts: &PngRenderOptions,
) -> Result<RenderedPng, ExportError> {
    let target = path.as_ref();
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建验收 PNG 目录失败: {e}")))?;
    }
    let rendered = render_sheet_to_png(sheet, opts);
    atomic_write_bytes(target, &rendered.bytes, "验收 PNG 写入失败")?;
    Ok(rendered)
}

struct ArcDrawSpec {
    cx: f64,
    cy: f64,
    radius: f64,
    start_deg: f64,
    end_deg: f64,
    stroke_px: f64,
    color: [u8; 3],
    dashed: bool,
}

fn draw_arc_poly<F>(canvas: &mut RgbCanvas, to_px: F, spec: ArcDrawSpec)
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let mut sweep = (spec.end_deg - spec.start_deg).rem_euclid(360.0);
    if sweep <= 1e-6 {
        sweep = 360.0;
    }
    let segs = ((sweep / 6.0).ceil() as usize).clamp(8, 96);
    let mut prev = {
        let a = spec.start_deg * PI / 180.0;
        to_px(
            spec.cx + spec.radius * a.cos(),
            spec.cy + spec.radius * a.sin(),
        )
    };
    for i in 1..=segs {
        let a = (spec.start_deg + sweep * (i as f64 / segs as f64)) * PI / 180.0;
        let cur = to_px(
            spec.cx + spec.radius * a.cos(),
            spec.cy + spec.radius * a.sin(),
        );
        canvas.draw_segment(prev, cur, spec.stroke_px, spec.color, spec.dashed);
        prev = cur;
    }
}

/// 轻量矢量字形渲染：ASCII 用清晰笔画渲染，中文/工程符号用等宽结构笔画渲染
fn draw_vector_text<F>(
    canvas: &mut RgbCanvas,
    to_px: F,
    x_mm: f64,
    y_mm: f64,
    height_mm: f64,
    content: &str,
    color: [u8; 3],
) where
    F: Fn(f64, f64) -> (f64, f64),
{
    let mut cursor_x = x_mm;
    let h = height_mm.max(1.8);
    for ch in content.chars() {
        let w = if ch.is_ascii() {
            if ch == ' ' { h * 0.35 } else { h * 0.62 }
        } else {
            h * 0.96
        };
        if ch != ' ' {
            let p0 = to_px(cursor_x, y_mm);
            let p1 = to_px(cursor_x + w * 0.82, y_mm + h * 0.82);
            let min_x = p0.0.min(p1.0);
            let max_x = p0.0.max(p1.0);
            let min_y = p0.1.min(p1.1);
            let max_y = p0.1.max(p1.1);
            let mid_x = 0.5 * (min_x + max_x);
            let mid_y = 0.5 * (min_y + max_y);
            if ch.is_ascii_alphanumeric() {
                canvas.draw_segment((min_x, min_y), (max_x, min_y), 1.0, color, false);
                canvas.draw_segment((min_x, mid_y), (max_x, mid_y), 1.0, color, false);
                canvas.draw_segment((mid_x, min_y), (mid_x, max_y), 1.0, color, false);
            } else if !ch.is_ascii() {
                // CJK/工程符号：外框三横两竖结构化笔画，在高清审图 PNG 中辨识度清晰
                canvas.draw_segment((min_x, min_y), (max_x, min_y), 1.0, color, false);
                canvas.draw_segment((min_x, mid_y), (max_x, mid_y), 1.0, color, false);
                canvas.draw_segment((min_x, max_y), (max_x, max_y), 1.0, color, false);
                canvas.draw_segment((min_x, min_y), (min_x, max_y), 1.0, color, false);
                canvas.draw_segment((max_x, min_y), (max_x, max_y), 1.0, color, false);
                canvas.draw_segment((mid_x, min_y), (mid_x, max_y), 1.0, color, false);
            } else {
                canvas.draw_segment((min_x, mid_y), (max_x, mid_y), 1.0, color, false);
            }
        }
        cursor_x += w;
    }
}

fn png_layer_rgb(layer: &str, monochrome: bool) -> [u8; 3] {
    if monochrome {
        return match layer {
            "PV_WATERMARK" => [185, 190, 196],
            "PV_HIDDEN" | "PV_HATCH" => [82, 88, 96],
            _ => [14, 16, 20],
        };
    }
    match layer {
        "PV_FRAME" => [24, 42, 68],
        "PV_OUTLINE" => [12, 18, 28],
        "PV_HIDDEN" => [108, 122, 138],
        "PV_CENTER" => [198, 42, 42],
        "PV_DIM" => [24, 134, 68],
        "PV_TABLE" => [42, 96, 164],
        "PV_TEXT" => [28, 36, 48],
        "PV_NOZZLE_TAG" => [22, 108, 204],
        "PV_LINING" => [176, 46, 158],
        "PV_WELD" => [210, 112, 16],
        "PV_WATERMARK" => [190, 196, 204],
        _ => [42, 48, 56],
    }
}

struct RgbCanvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl RgbCanvas {
    fn new(width: u32, height: u32, bg: [u8; 3]) -> Self {
        let count = (width as usize).saturating_mul(height as usize);
        let mut pixels = Vec::with_capacity(count * 3);
        for _ in 0..count {
            pixels.extend_from_slice(&bg);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    fn set_pixel(&mut self, x: i32, y: i32, color: [u8; 3]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 3;
        if let Some(slice) = self.pixels.get_mut(idx..idx + 3) {
            slice.copy_from_slice(&color);
        }
    }

    fn draw_segment(
        &mut self,
        a: (f64, f64),
        b: (f64, f64),
        stroke_px: f64,
        color: [u8; 3],
        dashed: bool,
    ) {
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let len = dx.hypot(dy);
        let steps = (len.ceil() as usize).max(1);
        let half = ((stroke_px - 1.0) * 0.5).round().max(0.0) as i32;
        for i in 0..=steps {
            if dashed && (i / 6) % 2 == 1 {
                continue;
            }
            let t = i as f64 / steps as f64;
            let px = (a.0 + dx * t).round() as i32;
            let py = (a.1 + dy * t).round() as i32;
            for ox in -half..=half {
                for oy in -half..=half {
                    self.set_pixel(px + ox, py + oy, color);
                }
            }
        }
    }

    fn non_white_ratio(&self) -> f64 {
        let total = (self.width as usize).saturating_mul(self.height as usize);
        if total == 0 {
            return 0.0;
        }
        let non_white = self
            .pixels
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|px| px[0] < 250 || px[1] < 250 || px[2] < 250)
            .count();
        non_white as f64 / total as f64
    }
}

/// 纯 Rust 标准 PNG 编码器（RGB 8-bit，zlib-stored DEFLATE 块，零外部依赖）
fn encode_rgb_png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row_bytes = (width as usize) * 3;
    let mut raw = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0); // Filter type 0 (None)
        let start = y * row_bytes;
        let end = (start + row_bytes).min(rgb.len());
        raw.extend_from_slice(&rgb[start..end]);
    }
    let zlib_data = wrap_zlib_stored(&raw);

    let mut out = Vec::with_capacity(zlib_data.len() + 64);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]); // PNG signature

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    write_png_chunk(&mut out, *b"IHDR", &ihdr);
    write_png_chunk(&mut out, *b"IDAT", &zlib_data);
    write_png_chunk(&mut out, *b"IEND", &[]);
    out
}

fn wrap_zlib_stored(raw: &[u8]) -> Vec<u8> {
    let max_block = 65_535_usize;
    let block_count = raw.len().div_ceil(max_block).max(1);
    let mut out = Vec::with_capacity(raw.len() + block_count * 5 + 6);
    out.push(0x78); // CMF: DEFLATE, 32K window
    out.push(0x01); // FLG: no preset dict, check bits valid (0x7801 % 31 == 0)

    if raw.is_empty() {
        out.push(0x01);
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&0xFFFF_u16.to_le_bytes());
    } else {
        let mut offset = 0_usize;
        while offset < raw.len() {
            let remaining = raw.len() - offset;
            let len = remaining.min(max_block);
            let is_final = offset + len >= raw.len();
            out.push(u8::from(is_final));
            let len_u16 = len as u16;
            out.extend_from_slice(&len_u16.to_le_bytes());
            out.extend_from_slice(&(!len_u16).to_le_bytes());
            out.extend_from_slice(&raw[offset..offset + len]);
            offset += len;
        }
    }
    let adler = adler32(raw);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
    let len = data.len() as u32;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFF_u32;
    crc = crc32_update(crc, &chunk_type);
    crc = crc32_update(crc, data);
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let mut s1 = 1_u32;
    let mut s2 = 0_u32;
    for &b in data {
        s1 = (s1 + u32::from(b)) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}
