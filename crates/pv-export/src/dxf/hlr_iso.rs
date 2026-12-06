//! 基于 SolidCore `solidcore_ops::hlr` 的真三维 B-Rep 精确消隐等轴测图 / 任意视图投影 DXF 导出
//!
//! 全面对标参考底模`hlr.rs`：
//! - 直接对真三维 B-Rep 实体与装配刚体位姿计算切向轮廓线（Silhouette）与空间遮挡分段；
//! - 区分可见实线（`PV_OUTLINE`）与遮挡虚线（`PV_HIDDEN`），保留精确直线与圆弧，二次有理/三次样条高精度采样；
//! - 使用多线程并发求解并在 GB/T 14689 标准图幅与图框内自动居中排版写出 AC1009 DXF。

use crate::dto::{ExportReport, ExportStats};
use crate::dxf::r12_writer::write_r12_dxf;
use crate::dxf::sheet::DrawingSheet;
#[cfg(feature = "solidcore-brep")]
use crate::dxf::sheet::TextAlign;
use crate::dxf::{DxfTextEncoding, PaperSize};
use crate::error::ExportError;
use pv_model::PvDocument;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 真三维 HLR 消隐投影视角预设
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub enum HlrViewPreset {
    /// 经典前右上方等轴测（默认）
    #[default]
    IsoFrontRight,
    /// 前左上方等轴测
    IsoFrontLeft,
    /// 正视图
    Front,
    /// 俯视图
    Top,
    /// 右视图
    Right,
    /// 自定义观察方向与屏幕上方向量
    Custom { dir: [f64; 3], up: [f64; 3] },
}

/// HLR 消隐投影导出配置
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HlrDxfOptions {
    /// 投影视角预设
    pub view: HlrViewPreset,
    /// 是否输出被遮挡虚线（`PV_HIDDEN` 图层）
    pub show_hidden_lines: bool,
    /// 指定图幅（`None` 时自动选 A2）
    pub paper_size: Option<PaperSize>,
    /// 文本编码模式
    pub encoding: DxfTextEncoding,
}

impl Default for HlrDxfOptions {
    fn default() -> Self {
        Self {
            view: HlrViewPreset::IsoFrontRight,
            show_hidden_lines: true,
            paper_size: Some(PaperSize::A2),
            encoding: DxfTextEncoding::AutoCadUnicode,
        }
    }
}

/// 构建 B-Rep 真三维精确消隐投影 `DrawingSheet`
pub fn build_hlr_projection_sheet(
    doc: &PvDocument,
    options: &HlrDxfOptions,
) -> Result<DrawingSheet, ExportError> {
    #[cfg(not(feature = "solidcore-brep"))]
    {
        let _ = (doc, options);
        Err(ExportError::EmptyScene(
            "真三维 B-Rep 消隐出图需要开启 solidcore-brep 编译特性".to_string(),
        ))
    }

    #[cfg(feature = "solidcore-brep")]
    {
        build_hlr_projection_sheet_impl(doc, options)
    }
}

#[cfg(feature = "solidcore-brep")]
fn build_hlr_projection_sheet_impl(
    doc: &PvDocument,
    options: &HlrDxfOptions,
) -> Result<DrawingSheet, ExportError> {
    use glam::{Mat4, Vec3 as GlamVec3};
    use pv_kernel::brep::{
        assembly_frame_quat_brep, build_main_component_body, build_nozzle_bodies,
        build_other_attachment_body, cut_nozzles_on_main_body_for_document,
        ensure_solidcore_session,
    };
    use solidcore_ops::hlr::{
        Options as HlrOptions, Placement, Prepared, View, Visibility, Workers, hidden_lines_on,
        prepare,
    };
    use solidcore_record::{Seg2, Vec2 as RVec2, Vec3 as RVec3};
    use std::f64::consts::{PI, TAU};

    ensure_solidcore_session();
    if doc.assemblies.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档无任何装配点，无法生成 HLR 消隐投影图".to_string(),
        ));
    }

    struct HlrThreads;
    impl Workers for HlrThreads {
        fn run(&self, count: usize, work: &(dyn Fn() + Sync)) -> bool {
            let workers = count.clamp(1, 8);
            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(workers);
                for i in 0..workers {
                    if let Ok(h) = std::thread::Builder::new()
                        .name(format!("pv-hlr-{i}"))
                        .spawn_scoped(scope, work)
                    {
                        handles.push(h);
                    }
                }
                let any = !handles.is_empty();
                for h in handles {
                    let _ = h.join();
                }
                any
            })
        }
    }

    let hlr_opts = HlrOptions::default();
    let mut defs: Vec<Prepared> = Vec::new();
    let mut placements: Vec<Placement> = Vec::new();
    let mut dummy_warnings = Vec::new();

    let push_body = |body: solidcore_ops::Body,
                     xf: Mat4,
                     defs: &mut Vec<Prepared>,
                     placements: &mut Vec<Placement>| {
        if let Ok((record, _)) = body.to_record()
            && let Ok(prep) = prepare(&record, &hlr_opts)
        {
            let body_idx = defs.len();
            defs.push(prep);
            let x = xf.x_axis;
            let y = xf.y_axis;
            let z = xf.z_axis;
            let t = xf.w_axis;
            placements.push(Placement {
                body: body_idx,
                rotation: [
                    RVec3::new(f64::from(x.x), f64::from(x.y), f64::from(x.z)),
                    RVec3::new(f64::from(y.x), f64::from(y.y), f64::from(y.z)),
                    RVec3::new(f64::from(z.x), f64::from(z.y), f64::from(z.z)),
                ],
                translation: RVec3::new(f64::from(t.x), f64::from(t.y), f64::from(t.z)),
            });
        }
    };

    for ap in &doc.assemblies {
        let base_rot = assembly_frame_quat_brep(ap);
        let origin = GlamVec3::new(
            ap.origin_mm[0] as f32,
            ap.origin_mm[1] as f32,
            ap.origin_mm[2] as f32,
        );
        let axis_dir = base_rot * GlamVec3::Z;
        let mut cursor_mm = 0.0_f64;

        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let prev_mc = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev_mc, mc);
            let advance = mc.kind.axial_advance_mm();
            let placement = doc.get_main_placement(mc.id);
            let seg_cursor_mm = if nested_in_skirt {
                cursor_mm - advance
            } else {
                cursor_mm + placement.axial_gap_mm
            };
            let x_axis = base_rot * GlamVec3::X;
            let y_axis = base_rot * GlamVec3::Y;
            let seg_origin = origin
                + x_axis * (placement.radial_offset_mm[0] as f32)
                + y_axis * (placement.radial_offset_mm[1] as f32)
                + axis_dir * (seg_cursor_mm as f32);
            let local_to_world = Mat4::from_translation(seg_origin) * Mat4::from_quat(base_rot);
            if !nested_in_skirt {
                cursor_mm += advance + placement.axial_gap_mm;
            }

            if let Ok(raw_body) = build_main_component_body(mc) {
                let (cut_body, _) =
                    cut_nozzles_on_main_body_for_document(doc, mc, raw_body, &mut dummy_warnings);
                push_body(cut_body, local_to_world, &mut defs, &mut placements);
            }

            for att in &mc.attachments {
                match &att.kind {
                    pv_model::AttachmentKind::Nozzle { .. } => {
                        for (_, _, b) in build_nozzle_bodies(mc, att, &mut dummy_warnings) {
                            push_body(b, local_to_world, &mut defs, &mut placements);
                        }
                    }
                    _ => {
                        if let Some(b) = build_other_attachment_body(mc, att, &mut dummy_warnings) {
                            push_body(b, local_to_world, &mut defs, &mut placements);
                        }
                    }
                }
            }
        }
    }

    if defs.is_empty() {
        return Err(ExportError::EmptyScene(
            "未构造出任何可用于 HLR 消隐投影的 B-Rep 实体".to_string(),
        ));
    }

    let (dir, up) = match options.view {
        HlrViewPreset::IsoFrontRight => (RVec3::new(-1.0, 1.0, -0.75), RVec3::new(0.0, 0.0, 1.0)),
        HlrViewPreset::IsoFrontLeft => (RVec3::new(1.0, 1.0, -0.75), RVec3::new(0.0, 0.0, 1.0)),
        HlrViewPreset::Front => (RVec3::new(0.0, 1.0, 0.0), RVec3::new(0.0, 0.0, 1.0)),
        HlrViewPreset::Top => (RVec3::new(0.0, 0.0, -1.0), RVec3::new(0.0, 1.0, 0.0)),
        HlrViewPreset::Right => (RVec3::new(-1.0, 0.0, 0.0), RVec3::new(0.0, 0.0, 1.0)),
        HlrViewPreset::Custom { dir, up } => (
            RVec3::new(dir[0], dir[1], dir[2]),
            RVec3::new(up[0], up[1], up[2]),
        ),
    };
    let view = View::new(dir, up)
        .map_err(|e| ExportError::Io(format!("构造 HLR 正交观察矩阵失败: {e}")))?;
    let drawing = hidden_lines_on(&defs, &placements, &view, &hlr_opts, &|| false, &HlrThreads)
        .map_err(|e| ExportError::Io(format!("SolidCore HLR 消隐计算失败: {e}")))?;

    // 先收集投影图元到临时列表以统计外框与匹配标准图幅比例
    enum RawPrim {
        Line(&'static str, f64, f64, f64, f64),
        Circle(&'static str, f64, f64, f64),
        Arc(&'static str, f64, f64, f64, f64, f64),
        Poly(&'static str, Vec<(f64, f64)>),
    }

    let mut prims = Vec::with_capacity(drawing.lines.len() * 2);
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut expand_pt = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };

    let sample_cubic = |p0: RVec2, p1: RVec2, p2: RVec2, p3: RVec2| -> Vec<(f64, f64)> {
        (0..=12)
            .map(|i| {
                let t = i as f64 / 12.0;
                let u = 1.0 - t;
                let w0 = u * u * u;
                let w1 = 3.0 * u * u * t;
                let w2 = 3.0 * u * t * t;
                let w3 = t * t * t;
                (
                    w0 * p0.x + w1 * p1.x + w2 * p2.x + w3 * p3.x,
                    w0 * p0.y + w1 * p1.y + w2 * p2.y + w3 * p3.y,
                )
            })
            .collect()
    };

    let sample_conic = |a: RVec2, apex: RVec2, b: RVec2, w: f64| -> Vec<(f64, f64)> {
        (0..=12)
            .map(|i| {
                let t = i as f64 / 12.0;
                let u = 1.0 - t;
                let wu = u * u;
                let wm = 2.0 * u * t * w;
                let wt = t * t;
                let denom = (wu + wm + wt).max(1e-12);
                (
                    (wu * a.x + wm * apex.x + wt * b.x) / denom,
                    (wu * a.y + wm * apex.y + wt * b.y) / denom,
                )
            })
            .collect()
    };

    let sample_bezier = |n: u8, pts: &[RVec2]| -> Vec<(f64, f64)> {
        let deg = usize::from(n).min(pts.len().saturating_sub(1));
        (0..=14)
            .map(|step| {
                let t = step as f64 / 14.0;
                let mut tmp: Vec<(f64, f64)> = pts[..=deg].iter().map(|v| (v.x, v.y)).collect();
                for r in 1..=deg {
                    for i in 0..=(deg - r) {
                        tmp[i] = (
                            (1.0 - t) * tmp[i].0 + t * tmp[i + 1].0,
                            (1.0 - t) * tmp[i].1 + t * tmp[i + 1].1,
                        );
                    }
                }
                tmp[0]
            })
            .collect()
    };

    for line in &drawing.lines {
        for piece in &line.pieces {
            if piece.covered {
                continue;
            }
            let layer = match piece.visibility {
                Visibility::Visible => "PV_OUTLINE",
                Visibility::Hidden | Visibility::Uncertain => {
                    if !options.show_hidden_lines {
                        continue;
                    }
                    "PV_HIDDEN"
                }
            };
            for seg in &piece.geometry {
                match *seg {
                    Seg2::Line { a, b } => {
                        if a.x.is_finite()
                            && a.y.is_finite()
                            && b.x.is_finite()
                            && b.y.is_finite()
                            && ((b.x - a.x).hypot(b.y - a.y) > 1e-3)
                        {
                            expand_pt(a.x, a.y);
                            expand_pt(b.x, b.y);
                            prims.push(RawPrim::Line(layer, a.x, a.y, b.x, b.y));
                        }
                    }
                    Seg2::Arc {
                        center,
                        radius,
                        start,
                        sweep,
                    } => {
                        if !radius.is_finite() || radius <= 1e-3 {
                            continue;
                        }
                        if sweep.abs() >= TAU - 1e-3 {
                            expand_pt(center.x - radius, center.y - radius);
                            expand_pt(center.x + radius, center.y + radius);
                            prims.push(RawPrim::Circle(layer, center.x, center.y, radius));
                        } else {
                            let (a0, a1) = if sweep >= 0.0 {
                                (start, start + sweep)
                            } else {
                                (start + sweep, start)
                            };
                            expand_pt(center.x - radius, center.y - radius);
                            expand_pt(center.x + radius, center.y + radius);
                            prims.push(RawPrim::Arc(
                                layer,
                                center.x,
                                center.y,
                                radius,
                                a0 * 180.0 / PI,
                                a1 * 180.0 / PI,
                            ));
                        }
                    }
                    Seg2::Cubic { p0, p1, p2, p3 } => {
                        let pts = sample_cubic(p0, p1, p2, p3);
                        for &(px, py) in &pts {
                            expand_pt(px, py);
                        }
                        prims.push(RawPrim::Poly(layer, pts));
                    }
                    Seg2::Conic { a, apex, b, w } => {
                        let pts = sample_conic(a, apex, b, w);
                        for &(px, py) in &pts {
                            expand_pt(px, py);
                        }
                        prims.push(RawPrim::Poly(layer, pts));
                    }
                    Seg2::Bezier { n, p } => {
                        let pts = sample_bezier(n, &p);
                        for &(px, py) in &pts {
                            expand_pt(px, py);
                        }
                        prims.push(RawPrim::Poly(layer, pts));
                    }
                }
            }
        }
    }

    if prims.is_empty() || !min_x.is_finite() || !max_x.is_finite() {
        return Err(ExportError::EmptyScene(
            "HLR 消隐投影未产生有效几何图元".to_string(),
        ));
    }

    let span_w = (max_x - min_x).max(100.0);
    let span_h = (max_y - min_y).max(100.0);
    let paper = options.paper_size.unwrap_or(PaperSize::A2);
    let (pw, ph) = paper.dimensions_mm();
    let avail_w = (pw - 50.0).max(100.0);
    let avail_h = (ph - 45.0).max(100.0);
    let need_scale = (span_w / avail_w).max(span_h / avail_h);
    let standard_scales = [
        1.0, 2.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 75.0, 100.0,
    ];
    let scale = standard_scales
        .iter()
        .copied()
        .find(|&s| s >= need_scale)
        .unwrap_or_else(|| need_scale.ceil());

    let mut sheet = DrawingSheet::new(pw, ph, scale);
    let frame_w = pw * scale;
    let frame_h = ph * scale;
    let ix0 = 25.0 * scale;
    let iy0 = 10.0 * scale;
    let ix1 = frame_w - 10.0 * scale;
    let iy1 = frame_h - 10.0 * scale;
    sheet.add_rect("PV_FRAME", 0.0, 0.0, frame_w, frame_h);
    sheet.add_rect("PV_FRAME", ix0, iy0, ix1 - ix0, iy1 - iy0);

    let cx = (ix0 + ix1) * 0.5;
    let cy = (iy0 + iy1) * 0.5;
    let dx = cx - (min_x + max_x) * 0.5;
    let dy = cy - (min_y + max_y) * 0.5;

    for prim in prims {
        match prim {
            RawPrim::Line(layer, x1, y1, x2, y2) => {
                sheet.add_line(layer, x1 + dx, y1 + dy, x2 + dx, y2 + dy);
            }
            RawPrim::Circle(layer, x, y, r) => {
                sheet.add_circle(layer, x + dx, y + dy, r);
            }
            RawPrim::Arc(layer, x, y, r, a0, a1) => {
                sheet.add_arc(layer, x + dx, y + dy, r, a0, a1);
            }
            RawPrim::Poly(layer, pts) => {
                let shifted: Vec<(f64, f64)> =
                    pts.into_iter().map(|(x, y)| (x + dx, y + dy)).collect();
                sheet.add_polyline(layer, shifted, false);
            }
        }
    }

    let text_h = 4.0 * scale;
    sheet.add_text(
        "PV_TEXT",
        ix0 + 12.0 * scale,
        iy1 - 14.0 * scale,
        text_h,
        0.0,
        TextAlign::Left,
        format!(
            "{} {} — SolidCore 真三维消隐等轴测图 (比例 1:{scale:.0})",
            doc.meta.equipment_tag, doc.meta.equipment_name
        ),
    );
    Ok(sheet)
}

/// 内存导出 SolidCore B-Rep 精确消隐等轴测图 AC1009 DXF
pub fn export_hlr_projection_dxf_to_string(
    doc: &PvDocument,
    options: &HlrDxfOptions,
) -> Result<(String, ExportReport), ExportError> {
    let sheet = build_hlr_projection_sheet(doc, options)?;
    let entity_count = sheet.entities.len();
    let (content, warnings) = write_r12_dxf(&sheet, options.encoding);
    let report = ExportReport {
        format: "DXF AC1009 (SolidCore 真三维消隐等轴测图)".to_string(),
        output_path: None,
        stats: ExportStats {
            byte_len: content.len(),
            entity_count,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
        warnings,
    };
    Ok((content, report))
}

/// 导出 SolidCore B-Rep 精确消隐等轴测图至 DXF 文件
pub fn export_hlr_projection_dxf_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    options: &HlrDxfOptions,
) -> Result<ExportReport, ExportError> {
    let (content, mut report) = export_hlr_projection_dxf_to_string(doc, options)?;
    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建 HLR DXF 导出目录失败: {e}")))?;
    }
    let tmp = path_ref.with_extension("hlr.tmp");
    std::fs::write(&tmp, content.as_bytes())
        .map_err(|e| ExportError::Io(format!("写入 HLR DXF 临时文件失败: {e}")))?;
    if let Err(e) = std::fs::rename(&tmp, path_ref) {
        let _ = std::fs::remove_file(&tmp);
        return Err(ExportError::Io(format!("原子替换 HLR DXF 文件失败: {e}")));
    }
    report.output_path = Some(path_ref.display().to_string());
    Ok(report)
}

#[cfg(all(test, feature = "solidcore-brep"))]
mod tests {
    use super::*;
    use pv_model::presets::preset_v1101_vertical_ptfe_tank;

    #[test]
    fn hlr_isometric_projection_generates_valid_dxf_entities()
    -> Result<(), Box<dyn std::error::Error>> {
        let doc = preset_v1101_vertical_ptfe_tank();
        let (dxf, rep) = export_hlr_projection_dxf_to_string(&doc, &HlrDxfOptions::default())?;
        assert!(rep.stats.entity_count > 10);
        assert!(dxf.contains("PV_OUTLINE"));
        assert!(dxf.contains("EOF"));
        Ok(())
    }
}
