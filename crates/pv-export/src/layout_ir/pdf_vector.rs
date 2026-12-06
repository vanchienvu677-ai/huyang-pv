//! 纯 Rust 零依赖规范矢量 PDF 1.4 导出器（A0–A4 精确毫米坐标 + ISO 线宽 + 中文支持）
//!
//! 职责：
//! - 直接消费与软件内预览及 DXF 完全同源的 `(&PlannedPage, &DrawingSheet)` 快照；
//! - 精确映射 GB/T 14689 图幅（A0–A4，横/竖放）至 PDF 点坐标（`1 mm = 72 / 25.4 pt`）；
//! - 按 ISO 128 / GB/T 4457.4 规范输出真实线宽（`0.18 / 0.25 / 0.35 / 0.50 / 0.70 mm`）与线型；
//! - 支持图层彩色模式与工程黑白打印校对模式切换、图层显隐掩码过滤；
//! - 完整支持直线、圆、圆弧、多段线、矢量表底填充与 Type0 (`UniGB-UTF16-H`) 规范中文/工程符号；
//! - 输出严格符合 PDF 1.4 规范的 `%PDF-1.4 ... xref ... %%EOF` 字节流，不引入任何新 crate。

use crate::dxf::atomic_write_bytes;
use crate::dxf::sheet::{DrawingSheet, Entity2D, LayerMask, TextAlign};
use crate::error::ExportError;
use crate::layout_ir::dual_track::{DualTrackBundle, DualTrackSheet};
use crate::layout_ir::paper::{DrawingTrack, PlannedPage, ZoneKind};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::path::Path;

/// 1 毫米对应 PDF 磅值（pt）
pub const MM_TO_PT: f64 = 72.0 / 25.4;

/// 4 段三次贝塞尔拟合标准圆的控制点系数 `4*(sqrt(2)-1)/3`
const BEZIER_CIRCLE_KAPPA: f64 = 0.552_284_749_830_793_6;

/// 矢量 PDF 导出选项
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfExportOptions {
    /// true = 黑白工程打印模式（纯黑线 + ISO 线宽分级）；false = 图层彩色审图模式
    pub monochrome_print: bool,
    /// 图层显隐过滤（与软件内预览共用同一 `LayerMask`，所见即所得）
    pub layer_mask: LayerMask,
    /// 是否绘制标题栏/表头浅底矢量填充
    pub fill_table_headers: bool,
    /// PDF 元数据标题
    pub title: String,
    /// PDF 元数据作者
    pub author: String,
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            monochrome_print: true,
            layer_mask: LayerMask::all(),
            fill_table_headers: true,
            title: "PVStudio 双轨 2D 工程图纸".to_string(),
            author: "PVStudio".to_string(),
        }
    }
}

/// 按 ISO 128 / GB/T 4457.4 返回图层规范线宽（mm：0.70 / 0.50 / 0.35 / 0.25 / 0.18）
#[must_use]
pub const fn iso_layer_line_width_mm(layer: &str) -> f64 {
    match layer.as_bytes() {
        b"PV_FRAME" => 0.70,
        b"PV_OUTLINE" => 0.50,
        b"PV_WELD" | b"PV_NOZZLE_TAG" => 0.35,
        b"PV_TABLE" | b"PV_TEXT" | b"PV_LINING" => 0.25,
        _ => 0.18,
    }
}

/// 返回图层 PDF RGB 颜色（0.0..=1.0）
fn layer_rgb(layer: &str, monochrome: bool) -> (f64, f64, f64) {
    if monochrome {
        return match layer {
            "PV_WATERMARK" => (0.72, 0.74, 0.76),
            "PV_HIDDEN" | "PV_HATCH" => (0.28, 0.30, 0.32),
            _ => (0.04, 0.04, 0.05),
        };
    }
    match layer {
        "PV_FRAME" => (0.12, 0.18, 0.26),
        "PV_OUTLINE" => (0.05, 0.08, 0.12),
        "PV_HIDDEN" => (0.42, 0.48, 0.54),
        "PV_CENTER" => (0.78, 0.16, 0.16),
        "PV_DIM" => (0.10, 0.52, 0.26),
        "PV_TABLE" => (0.16, 0.36, 0.62),
        "PV_TEXT" => (0.10, 0.14, 0.20),
        "PV_NOZZLE_TAG" => (0.08, 0.42, 0.78),
        "PV_HATCH" => (0.48, 0.52, 0.56),
        "PV_LINING" => (0.68, 0.18, 0.62),
        "PV_WELD" => (0.82, 0.44, 0.06),
        "PV_WATERMARK" => (0.75, 0.78, 0.82),
        _ => (0.15, 0.18, 0.22),
    }
}

/// 返回图层 PDF 虚线/点划线模式（空字符串表示实线 `[] 0 d`）
fn layer_dash_pattern(layer: &str) -> &'static str {
    match layer {
        "PV_HIDDEN" => "[4 2] 0 d\n",
        "PV_CENTER" => "[8 2 1.5 2] 0 d\n",
        "PV_LINING" => "[8 2 1.5 2 1.5 2] 0 d\n",
        _ => "[] 0 d\n",
    }
}

/// 将 UTF-8 文本编码为 PDF UTF-16BE 十六进制字符串 `<XXXX...>`（适配 UniGB-UTF16-H）
fn encode_utf16be_hex(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 4 + 2);
    out.push('<');
    for unit in text.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out.push('>');
    out
}

/// 导出单张 `DualTrackSheet`（含全部自动续表页）为规范矢量 PDF 字节流
#[must_use]
pub fn export_dual_track_sheet_to_pdf_bytes(
    sheet: &DualTrackSheet,
    opts: &PdfExportOptions,
) -> Vec<u8> {
    let pairs: Vec<(&PlannedPage, &DrawingSheet)> = sheet
        .planned
        .pages
        .iter()
        .zip(sheet.page_drawings.iter())
        .collect();
    export_planned_pages_to_pdf_bytes(&pairs, opts)
}

/// 导出整套 `DualTrackBundle`（单轨或双轨全集）为多页规范矢量 PDF 字节流
#[must_use]
pub fn export_dual_track_bundle_to_pdf_bytes(
    bundle: &DualTrackBundle,
    track: Option<DrawingTrack>,
    opts: &PdfExportOptions,
) -> Vec<u8> {
    let mut pairs: Vec<(&PlannedPage, &DrawingSheet)> = Vec::new();
    let collect_sheets: Vec<&DualTrackSheet> = match track {
        Some(t) => bundle.sheets_for_track(t).iter().collect(),
        None => bundle
            .engineering_sheets
            .iter()
            .chain(bundle.shop_sheets.iter())
            .collect(),
    };
    for s in collect_sheets {
        for (p, d) in s.planned.pages.iter().zip(s.page_drawings.iter()) {
            pairs.push((p, d));
        }
    }
    export_planned_pages_to_pdf_bytes(&pairs, opts)
}

/// 将单张 `DualTrackSheet` 原子写入磁盘 PDF 文件，返回写入字节数
pub fn export_dual_track_sheet_to_pdf_file(
    path: impl AsRef<Path>,
    sheet: &DualTrackSheet,
    opts: &PdfExportOptions,
) -> Result<usize, ExportError> {
    let target = path.as_ref();
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建矢量 PDF 目录失败: {e}")))?;
    }
    let bytes = export_dual_track_sheet_to_pdf_bytes(sheet, opts);
    let len = bytes.len();
    atomic_write_bytes(target, &bytes, "矢量 PDF 写入失败")?;
    Ok(len)
}

/// 将整套 `DualTrackBundle`（单轨或全集）原子写入磁盘 PDF 文件，返回写入字节数
pub fn export_dual_track_bundle_to_pdf_file(
    path: impl AsRef<Path>,
    bundle: &DualTrackBundle,
    track: Option<DrawingTrack>,
    opts: &PdfExportOptions,
) -> Result<usize, ExportError> {
    let target = path.as_ref();
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建矢量 PDF 目录失败: {e}")))?;
    }
    let bytes = export_dual_track_bundle_to_pdf_bytes(bundle, track, opts);
    let len = bytes.len();
    atomic_write_bytes(target, &bytes, "矢量 PDF 图册写入失败")?;
    Ok(len)
}

/// 核心编码器：把任意多页 `(&PlannedPage, &DrawingSheet)` 编译为合法 PDF 1.4 字节流
#[must_use]
pub fn export_planned_pages_to_pdf_bytes(
    pages: &[(&PlannedPage, &DrawingSheet)],
    opts: &PdfExportOptions,
) -> Vec<u8> {
    // 为每页先生成内容流与精确 MediaBox 尺寸（pt）
    let mut rendered_pages: Vec<(f64, f64, Vec<u8>)> = Vec::with_capacity(pages.len());
    for &(planned_page, drawing) in pages {
        let (w_mm, h_mm) = planned_page.paper.total_size_mm(planned_page.orientation);
        let stream = build_page_content_stream(planned_page, drawing, opts);
        rendered_pages.push((w_mm * MM_TO_PT, h_mm * MM_TO_PT, stream.into_bytes()));
    }

    // 固定前 6 个基础对象（1:Catalog, 2:Pages, 3:Type0 Font, 4:CIDFont, 5:FontDescriptor, 6:Info）
    // 第 k 页占用对象号 7 + 2*k (Page) 与 8 + 2*k (Content Stream)
    let page_count = rendered_pages.len();
    let total_objects = 6 + page_count * 2;
    let mut pdf: Vec<u8> = Vec::with_capacity(page_count * 16_384 + 4096);
    let mut offsets: Vec<usize> = vec![0; total_objects + 1];

    // PDF 1.4 文件头（含 4 字节二进制标识）
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    // 1: Catalog
    write_obj(
        &mut pdf,
        &mut offsets,
        1,
        b"<< /Type /Catalog /Pages 2 0 R >>",
    );

    // 2: Pages
    let mut kids = String::new();
    for k in 0..page_count {
        let page_obj = 7 + k * 2;
        let _ = write!(kids, "{page_obj} 0 R ");
    }
    let pages_dict = format!("<< /Type /Pages /Count {page_count} /Kids [ {kids}] >>");
    write_obj(&mut pdf, &mut offsets, 2, pages_dict.as_bytes());

    // 3: Type0 简体中文 + 工程符号字体（UniGB-UTF16-H）
    write_obj(
        &mut pdf,
        &mut offsets,
        3,
        b"<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UTF16-H /DescendantFonts [4 0 R] >>",
    );

    // 4: CIDFontType0 后代字体
    write_obj(
        &mut pdf,
        &mut offsets,
        4,
        b"<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 4 >> /FontDescriptor 5 0 R /DW 1000 >>",
    );

    // 5: 字体描述符
    write_obj(
        &mut pdf,
        &mut offsets,
        5,
        b"<< /Type /FontDescriptor /FontName /STSong-Light /Flags 4 /FontBBox [-250 -250 1000 1000] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 800 /StemV 80 >>",
    );

    // 6: 文档信息字典
    let info_dict = format!(
        "<< /Producer (PVStudio Vector PDF 1.4 Engine) /Title {} /Author {} >>",
        encode_utf16be_hex(&opts.title),
        encode_utf16be_hex(&opts.author),
    );
    write_obj(&mut pdf, &mut offsets, 6, info_dict.as_bytes());

    // 7.. : 逐页写出 Page 字典与 Content Stream
    for (k, (w_pt, h_pt, stream_bytes)) in rendered_pages.iter().enumerate() {
        let page_id = 7 + k * 2;
        let stream_id = page_id + 1;
        let page_dict = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w_pt:.2} {h_pt:.2}] /Resources << /Font << /F1 3 0 R >> >> /Contents {stream_id} 0 R >>"
        );
        write_obj(&mut pdf, &mut offsets, page_id, page_dict.as_bytes());
        write_stream_obj(&mut pdf, &mut offsets, stream_id, stream_bytes);
    }

    // xref 交叉引用表
    let xref_offset = pdf.len();
    let _ = writeln!(pdf_fmt_buf(&mut pdf), "xref");
    let _ = writeln!(pdf_fmt_buf(&mut pdf), "0 {}", total_objects + 1);
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        let line = format!("{offset:010} 00000 n \n");
        pdf.extend_from_slice(line.as_bytes());
    }

    // trailer + startxref + %%EOF
    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R /Info 6 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        total_objects + 1
    );
    pdf.extend_from_slice(trailer.as_bytes());
    pdf
}

/// 辅助包装：向 `Vec<u8>` 写入格式化文本（零分配开销）
struct ByteWriter<'a>(&'a mut Vec<u8>);

impl std::fmt::Write for ByteWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

fn pdf_fmt_buf(buf: &mut Vec<u8>) -> ByteWriter<'_> {
    ByteWriter(buf)
}

fn write_obj(pdf: &mut Vec<u8>, offsets: &mut [usize], obj_id: usize, body: &[u8]) {
    if let Some(slot) = offsets.get_mut(obj_id) {
        *slot = pdf.len();
    }
    let header = format!("{obj_id} 0 obj\n");
    pdf.extend_from_slice(header.as_bytes());
    pdf.extend_from_slice(body);
    pdf.extend_from_slice(b"\nendobj\n");
}

fn write_stream_obj(pdf: &mut Vec<u8>, offsets: &mut [usize], obj_id: usize, stream: &[u8]) {
    if let Some(slot) = offsets.get_mut(obj_id) {
        *slot = pdf.len();
    }
    let header = format!("{obj_id} 0 obj\n<< /Length {} >>\nstream\n", stream.len());
    pdf.extend_from_slice(header.as_bytes());
    pdf.extend_from_slice(stream);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
}

/// 将单页 `PlannedPage` + `DrawingSheet` 转为 PDF 内容流（精确毫米→pt 坐标）
fn build_page_content_stream(
    planned_page: &PlannedPage,
    drawing: &DrawingSheet,
    opts: &PdfExportOptions,
) -> String {
    let mut s = String::with_capacity(drawing.entities.len() * 64 + 1024);
    // 线端圆帽 + 折角斜接，符合机械制图矢量化质量
    s.push_str("1 J 1 j\n");

    // 1. 可选表头/标题栏浅底矢量填充（置于底层，不遮盖文字与轮廓）
    if opts.fill_table_headers {
        let (r, g, b) = if opts.monochrome_print {
            (0.95, 0.95, 0.95)
        } else {
            (0.93, 0.96, 0.99)
        };
        let _ = writeln!(s, "{r:.3} {g:.3} {b:.3} rg");
        for block in &planned_page.blocks {
            if matches!(
                block.zone,
                ZoneKind::TitleBlock
                    | ZoneKind::DesignDataTable
                    | ZoneKind::NozzleTable
                    | ZoneKind::BomTable
                    | ZoneKind::BomContinuation
            ) {
                let band_h = (block.rect.h.min(7.0)) * MM_TO_PT;
                let bx = block.rect.x * MM_TO_PT;
                let by = (block.rect.y + block.rect.h) * MM_TO_PT - band_h;
                let bw = block.rect.w * MM_TO_PT;
                let _ = writeln!(s, "{bx:.2} {by:.2} {bw:.2} {band_h:.2} re f");
            }
        }
    }

    // 2. 逐图元绘制（按图层切换 ISO 线宽、颜色与线型）
    let mut current_layer: &str = "";
    for entity in &drawing.entities {
        let layer = entity.layer();
        if !opts.layer_mask.is_visible_name(layer) {
            continue;
        }
        if layer != current_layer {
            let lw_pt = iso_layer_line_width_mm(layer) * MM_TO_PT;
            let (r, g, b) = layer_rgb(layer, opts.monochrome_print);
            let _ = writeln!(
                s,
                "{lw_pt:.3} w {r:.3} {g:.3} {b:.3} RG {r:.3} {g:.3} {b:.3} rg"
            );
            s.push_str(layer_dash_pattern(layer));
            current_layer = layer;
        }

        match entity {
            Entity2D::Line { x1, y1, x2, y2, .. } => {
                if x1.is_finite() && y1.is_finite() && x2.is_finite() && y2.is_finite() {
                    let _ = writeln!(
                        s,
                        "{:.2} {:.2} m {:.2} {:.2} l S",
                        x1 * MM_TO_PT,
                        y1 * MM_TO_PT,
                        x2 * MM_TO_PT,
                        y2 * MM_TO_PT
                    );
                }
            }
            Entity2D::Circle { cx, cy, radius, .. } => {
                if cx.is_finite() && cy.is_finite() && radius.is_finite() && *radius > 0.0 {
                    emit_pdf_circle(&mut s, cx * MM_TO_PT, cy * MM_TO_PT, radius * MM_TO_PT);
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
                    emit_pdf_arc(
                        &mut s,
                        cx * MM_TO_PT,
                        cy * MM_TO_PT,
                        radius * MM_TO_PT,
                        *start_angle_deg,
                        *end_angle_deg,
                    );
                }
            }
            Entity2D::Polyline { points, closed, .. } => {
                if let Some((first_x, first_y)) = points.first()
                    && first_x.is_finite()
                    && first_y.is_finite()
                {
                    let _ = write!(s, "{:.2} {:.2} m", first_x * MM_TO_PT, first_y * MM_TO_PT);
                    for (px, py) in points.iter().skip(1) {
                        if px.is_finite() && py.is_finite() {
                            let _ = write!(s, " {:.2} {:.2} l", px * MM_TO_PT, py * MM_TO_PT);
                        }
                    }
                    if *closed {
                        s.push_str(" h S\n");
                    } else {
                        s.push_str(" S\n");
                    }
                }
            }
            Entity2D::Text {
                x,
                y,
                height,
                rotation_deg,
                align,
                content,
                ..
            } => {
                if content.trim().is_empty() || !x.is_finite() || !y.is_finite() {
                    continue;
                }
                let font_pt = (height * MM_TO_PT).clamp(4.0, 72.0);
                // 按对齐方式估算水平偏移，保持居中/右对齐标注位置准确
                let est_w_mm =
                    crate::layout_ir::text_metrics::measure_line_width_mm(content, *height);
                let dx_mm = match align {
                    TextAlign::Left => 0.0,
                    TextAlign::Center => -est_w_mm * 0.5,
                    TextAlign::Right => -est_w_mm,
                };
                let rad = rotation_deg.to_radians();
                let (sin_a, cos_a) = rad.sin_cos();
                let px_pt = (x + dx_mm * cos_a) * MM_TO_PT;
                let py_pt = (y + dx_mm * sin_a) * MM_TO_PT;
                let hex = encode_utf16be_hex(content);
                let _ = writeln!(
                    s,
                    "BT /F1 {font_pt:.2} Tf {cos_a:.4} {sin_a:.4} {:.4} {cos_a:.4} {px_pt:.2} {py_pt:.2} Tm {hex} Tj ET",
                    -sin_a
                );
            }
        }
    }
    s
}

/// 使用 4 段精确三次贝塞尔曲线输出矢量圆
fn emit_pdf_circle(s: &mut String, cx: f64, cy: f64, r: f64) {
    let k = r * BEZIER_CIRCLE_KAPPA;
    let _ = writeln!(
        s,
        "{:.2} {:.2} m {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c h S",
        cx + r,
        cy,
        cx + r,
        cy + k,
        cx + k,
        cy + r,
        cx,
        cy + r,
        cx - k,
        cy + r,
        cx - r,
        cy + k,
        cx - r,
        cy,
        cx - r,
        cy - k,
        cx - k,
        cy - r,
        cx,
        cy - r,
        cx + k,
        cy - r,
        cx + r,
        cy - k,
        cx + r,
        cy,
    );
}

/// 使用分段三次贝塞尔曲线输出任意圆弧（每段 ≤ 45°）
fn emit_pdf_arc(s: &mut String, cx: f64, cy: f64, r: f64, start_deg: f64, end_deg: f64) {
    let mut sweep = (end_deg - start_deg).rem_euclid(360.0);
    if sweep <= 1e-6 {
        sweep = 360.0;
    }
    let segs = (sweep / 45.0).ceil().clamp(1.0, 16.0) as usize;
    let step_rad = (sweep / segs as f64) * PI / 180.0;
    let mut a0 = start_deg * PI / 180.0;
    let x0 = cx + r * a0.cos();
    let y0 = cy + r * a0.sin();
    let _ = write!(s, "{x0:.2} {y0:.2} m");
    for _ in 0..segs {
        let a1 = a0 + step_rad;
        let alpha = (4.0 / 3.0) * (step_rad * 0.25).tan();
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let p1x = cx + r * (c0 - alpha * s0);
        let p1y = cy + r * (s0 + alpha * c0);
        let p2x = cx + r * (c1 + alpha * s1);
        let p2y = cy + r * (s1 - alpha * c1);
        let p3x = cx + r * c1;
        let p3y = cy + r * s1;
        let _ = write!(
            s,
            " {p1x:.2} {p1y:.2} {p2x:.2} {p2y:.2} {p3x:.2} {p3y:.2} c"
        );
        a0 = a1;
    }
    s.push_str(" S\n");
}
