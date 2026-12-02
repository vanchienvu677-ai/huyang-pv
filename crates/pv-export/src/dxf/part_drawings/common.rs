//! 独立部件图共享绘图基元：GB/T 14689 图框与零件标题栏、技术要求文字、邻接法兰螺栓参数提取
//!
//! 由原 `part_drawings.rs` 机械拆分而来（提交1 纯重构，零行为变化）。

use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::{MainComponentKind, PvDocument};

/// 绘制独立零件图标准 GB/T 14689 图框 + 零件图专用标题栏（返回内部可用绘图区 `(x0, y0, x1, y1)`）
#[allow(clippy::too_many_arguments)]
pub(super) fn setup_part_sheet_frame(
    paper: PaperSize,
    scale: f64,
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    standard_ref: &str,
) -> (DrawingSheet, (f64, f64, f64, f64)) {
    let (pw, ph) = paper.dimensions_mm();
    let mut sheet = DrawingSheet::new(pw, ph, scale);
    let w = pw * scale;
    let h = ph * scale;

    // 外裁切框 + 内图框（左装订边 25mm，其余三边 10mm）
    sheet.add_rect("PV_FRAME", 0.0, 0.0, w, h);
    let ix0 = 25.0 * scale;
    let iy0 = 10.0 * scale;
    let ix1 = w - 10.0 * scale;
    let iy1 = h - 10.0 * scale;
    sheet.add_rect("PV_FRAME", ix0, iy0, ix1 - ix0, iy1 - iy0);

    // 零件图右下角标准标题栏（140mm × 42mm）
    let tb_w = 140.0 * scale;
    let tb_h = 42.0 * scale;
    let tx0 = ix1 - tb_w;
    let ty0 = iy0;
    let th = 3.2 * scale;
    sheet.add_rect("PV_TABLE", tx0, ty0, tb_w, tb_h);
    for r in 1..4 {
        let ry = ty0 + (r as f64) * (tb_h / 4.0);
        sheet.add_line("PV_TABLE", tx0, ry, ix1, ry);
    }
    sheet.add_line(
        "PV_TABLE",
        tx0 + 75.0 * scale,
        ty0,
        tx0 + 75.0 * scale,
        ty0 + tb_h,
    );

    let row_h = tb_h / 4.0;
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 3.3,
        th * 1.05,
        0.0,
        TextAlign::Left,
        part_name,
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 3.3,
        th,
        0.0,
        TextAlign::Left,
        format!("图号: {part_no}"),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 2.3,
        th * 0.9,
        0.0,
        TextAlign::Left,
        format!("材料: {material}"),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 2.3,
        th * 0.9,
        0.0,
        TextAlign::Left,
        format!("数量: {quantity} 件  比例 1:{scale:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 1.3,
        th * 0.85,
        0.0,
        TextAlign::Left,
        format!(
            "所属设备: {} {}",
            doc.meta.equipment_tag, doc.meta.equipment_name
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 1.3,
        th * 0.85,
        0.0,
        TextAlign::Left,
        format!("标准: {standard_ref}"),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 0.3,
        th * 0.82,
        0.0,
        TextAlign::Left,
        "未注公差按 GB/T 1804-m  未注粗糙度 Ra12.5",
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 0.3,
        th * 0.82,
        0.0,
        TextAlign::Left,
        format!("图幅: {paper:?}"),
    );

    (sheet, (ix0, iy0, ix1, iy1))
}

pub(super) fn draw_part_notes(
    sheet: &mut DrawingSheet,
    x: f64,
    y_top: f64,
    scale: f64,
    notes: &[String],
) {
    let th = 3.0 * scale;
    let line_gap = 5.4 * scale;
    sheet.add_text(
        "PV_TEXT",
        x,
        y_top,
        th * 1.15,
        0.0,
        TextAlign::Left,
        "技术要求:",
    );
    for (idx, line) in notes.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            x,
            y_top - ((idx + 1) as f64) * line_gap,
            th * 0.9,
            0.0,
            TextAlign::Left,
            format!("{}. {line}", idx + 1),
        );
    }
}

/// 查找与管板相邻（直接或隔 1 片垫片）的配对设备法兰螺栓孔参数 `(bolt_count, bcd_mm, hole_dia_mm)`
pub(super) fn find_adjacent_tubesheet_flange_bolts(
    doc: &PvDocument,
    ap: &pv_model::AssemblyPoint,
    mc_idx: usize,
    ts_od_mm: f64,
) -> Option<(u32, f64, f64)> {
    let lo = mc_idx.saturating_sub(2);
    let hi = (mc_idx + 2).min(ap.main_chain.len().saturating_sub(1));
    for idx in lo..=hi {
        if idx == mc_idx {
            continue;
        }
        let Some(nbr) = ap.main_chain.get(idx) else {
            continue;
        };
        if let MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            bolt_count,
            ..
        } = &nbr.kind
        {
            let meta = doc.get_main_extra_meta(nbr.id);
            let bcd_mm = if meta.flange_bcd_mm > 0.0 {
                meta.flange_bcd_mm
            } else {
                inner_diameter_mm + (outer_diameter_mm - inner_diameter_mm) * 0.54
            };
            let hole_dia_mm = meta
                .flange_bolt_dia_mm
                .filter(|v| *v > 0.0)
                .map(|d| d + 3.0)
                .unwrap_or(((outer_diameter_mm - bcd_mm) * 0.42).clamp(18.0, 42.0));
            if *bolt_count >= 4 && ts_od_mm >= bcd_mm + hole_dia_mm + 3.0 {
                return Some((*bolt_count, bcd_mm, hole_dia_mm));
            }
        }
    }
    None
}
