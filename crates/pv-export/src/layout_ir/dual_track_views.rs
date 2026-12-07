//! 双轨 2D 单一矢量 IR 视图几何填充器（通用框线/标题栏 + A 轨工程图视图）
//!
//! B 轨 6 大工序视图见同级 [`crate::layout_ir::dual_track_shop_views`]。

use crate::dxf::foundation::{FoundationLoadSummary, FoundationSupportKind};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::layout_ir::bridge::project_page_to_drawing_sheet;
use crate::layout_ir::dual_track::{
    CrossRefKind, CrossRefTarget, DualTrackSheetKind, ResolvedModelSnapshot,
};
use crate::layout_ir::dual_track_shop_views::{
    draw_shop_fitup_layout_view, draw_shop_lining_unfold_view, draw_shop_machining_support_view,
    draw_shop_nozzle_saddle_view, draw_shop_plate_unfold_view, draw_shop_weld_ndt_view,
};
use crate::layout_ir::paper::{PlacedBlock, PlannedPage, Rect2D, ZoneKind};
use crate::layout_ir::paper_gaps::{
    CENTERLINE_OVERSHOOT_MM, apply_paper_gap_relief, extend_centerline_overshoot,
};

/// 主视图保护区内安全留白（mm），防止任何矢量图元碰触或越出区块边界
const VIEW_INNER_PAD_MM: f64 = 10.0;

/// 将单页 `PlannedPage` 渲染为完整工程 `DrawingSheet`，并收集页内可点击高亮锚点
#[must_use]
pub(crate) fn render_planned_page_sheet(
    page: &PlannedPage,
    kind: DualTrackSheetKind,
    snap: &ResolvedModelSnapshot,
    sheet_id: &str,
    sheet_title: &str,
    cross_refs: &mut Vec<CrossRefTarget>,
) -> DrawingSheet {
    let mut sheet = project_page_to_drawing_sheet(page);

    for block in &page.blocks {
        match block.zone {
            ZoneKind::TitleBlock => {
                draw_title_block_details(
                    &mut sheet,
                    block,
                    snap,
                    sheet_id,
                    sheet_title,
                    page.index,
                );
            }
            ZoneKind::MainViews => {
                draw_main_views_content(&mut sheet, block, kind, snap, page.index, cross_refs);
            }
            ZoneKind::DesignDataTable
            | ZoneKind::NozzleTable
            | ZoneKind::BomTable
            | ZoneKind::BomContinuation
            | ZoneKind::RevisionTable => {
                draw_table_grid_lines(&mut sheet, block);
                collect_table_cross_refs(block, page.index, cross_refs);
            }
            ZoneKind::TechNotes | ZoneKind::DetailViews => {}
        }
    }

    // 纸面避让打断收口：中心线/剖切线穿过标注文字框与交叉尺寸线处自动断开留白，
    // 预览、DXF、矢量 PDF 与 PNG 四端消费同一份断开后的图元（消除穿字压线）。
    apply_paper_gap_relief(&mut sheet);

    sheet
}

/// 为表格区块补齐水平行线，保证预览、DXF、PDF 均呈现规范工程表框
fn draw_table_grid_lines(sheet: &mut DrawingSheet, block: &PlacedBlock) {
    let mut row_ys: Vec<f64> = Vec::new();
    for tb in &block.text_boxes {
        let y_line = tb.rect.y;
        if row_ys
            .iter()
            .all(|&existing| (existing - y_line).abs() > 2.5)
        {
            row_ys.push(y_line);
        }
    }
    row_ys.sort_by(|a, b| a.total_cmp(b));
    let x1 = block.rect.x;
    let x2 = block.rect.x + block.rect.w;
    for y in row_ys {
        if y > block.rect.y + 1.0 && y < block.rect.y + block.rect.h - 1.0 {
            sheet.add_line("PV_TABLE", x1, y, x2, y);
        }
    }
}

/// 从已排版表格中提取件号 / 管口 / 焊缝跨页跳转锚点
fn collect_table_cross_refs(
    block: &PlacedBlock,
    page_index: usize,
    cross_refs: &mut Vec<CrossRefTarget>,
) {
    for tb in &block.text_boxes {
        let text = tb.text.trim();
        if text.is_empty() {
            continue;
        }
        let kind_opt = if text.starts_with("ITEM-") {
            Some(CrossRefKind::PartBalloon)
        } else if (text.starts_with('N') || text.starts_with('M'))
            && text.len() <= 8
            && text.chars().skip(1).any(|c| c.is_ascii_digit())
        {
            Some(CrossRefKind::Nozzle)
        } else if (text.starts_with('A')
            || text.starts_with('B')
            || text.starts_with('C')
            || text.starts_with('D'))
            && text.len() <= 6
            && text.chars().skip(1).all(|c| c.is_ascii_digit())
            && text.len() >= 2
        {
            Some(CrossRefKind::WeldSeam)
        } else {
            None
        };
        if let Some(ref_kind) = kind_opt {
            cross_refs.push(CrossRefTarget {
                item_id: text.to_string(),
                label: format!("{} ({})", text, block.name),
                kind: ref_kind,
                page_index,
                highlight_rect: tb.rect,
            });
        }
    }
}

/// 在标题栏区块内绘制分格线与设备/图号/轨道信息（全部严格位于 `block.rect` 内）
fn draw_title_block_details(
    sheet: &mut DrawingSheet,
    block: &PlacedBlock,
    snap: &ResolvedModelSnapshot,
    sheet_id: &str,
    sheet_title: &str,
    page_index: usize,
) {
    let r = block.rect;
    if r.w < 60.0 || r.h < 24.0 {
        return;
    }
    let row_h = r.h / 4.0;
    for i in 1..4 {
        let y = r.y + row_h * i as f64;
        sheet.add_line("PV_FRAME", r.x, y, r.x + r.w, y);
    }
    let col1 = r.x + r.w * 0.32;
    let col2 = r.x + r.w * 0.72;
    sheet.add_line("PV_FRAME", col1, r.y, col1, r.y + r.h);
    sheet.add_line("PV_FRAME", col2, r.y, col2, r.y + r.h);

    let th = (row_h * 0.38).clamp(2.4, 3.8);
    let pad = 2.0;
    // 三列宽度（180mm 标题栏 → 57.6/72/50.4mm），文本按列宽折行防右溢压格
    let col0_w = col1 - r.x;
    let col1_w = col2 - col1;
    let col2_w = r.x + r.w - col2;
    put_title_cell(
        sheet,
        r.x + pad,
        r.y + row_h * 2.0,
        row_h,
        col0_w,
        th,
        "PVStudio 压力容器数字化出图",
    );
    put_title_cell(
        sheet,
        r.x + pad,
        r.y + row_h,
        row_h,
        col0_w,
        th,
        &format!(
            "设计压力 {:.2} MPa / {:.0} ℃",
            snap.design_pressure_mpa, snap.design_temp_c
        ),
    );
    put_title_cell(
        sheet,
        r.x + pad,
        r.y,
        row_h,
        col0_w,
        th,
        &format!(
            "净重 {:.0} kg | 充水 {:.0} kg",
            snap.dry_weight_kg, snap.hydro_weight_kg
        ),
    );
    put_title_cell(
        sheet,
        col1 + pad,
        r.y + row_h * 2.0,
        row_h,
        col1_w,
        th + 0.5,
        &format!("{} {}", snap.equipment_tag, snap.equipment_name),
    );
    put_title_cell(
        sheet,
        col1 + pad,
        r.y + row_h,
        row_h,
        col1_w,
        th,
        sheet_title,
    );
    put_title_cell(
        sheet,
        col1 + pad,
        r.y,
        row_h,
        col1_w,
        th,
        &format!("标准：{}", snap.design_code),
    );
    put_title_cell(
        sheet,
        col2 + pad,
        r.y + row_h * 2.0,
        row_h,
        col2_w,
        th,
        &format!("图号：{sheet_id}"),
    );
    put_title_cell(
        sheet,
        col2 + pad,
        r.y + row_h,
        row_h,
        col2_w,
        th,
        &format!("第 {} 页 | Rev 0", page_index + 1),
    );
    put_title_cell(sheet, col2 + pad, r.y, row_h, col2_w, th, "单位：mm");
}

/// 标题栏单元格文本：按列宽折行并自行顶自上而下排布，严格落在所在行内
fn put_title_cell(
    sheet: &mut DrawingSheet,
    x: f64,
    row_y: f64,
    row_h: f64,
    col_w: f64,
    th: f64,
    text: &str,
) {
    let pad = 2.0;
    let max_w = (col_w - 2.0 * pad).max(8.0);
    let step = th * 1.35;
    for (li, line) in crate::layout_ir::text_metrics::wrap_text_to_width(text, max_w, th)
        .into_iter()
        .enumerate()
    {
        let baseline = row_y + row_h - pad - th - li as f64 * step;
        sheet.add_text("PV_TEXT", x, baseline, th, 0.0, TextAlign::Left, line);
    }
}

/// 在 `MainViews` 保护区内按图册品类分派绘制同源矢量图元
fn draw_main_views_content(
    sheet: &mut DrawingSheet,
    block: &PlacedBlock,
    kind: DualTrackSheetKind,
    snap: &ResolvedModelSnapshot,
    page_index: usize,
    cross_refs: &mut Vec<CrossRefTarget>,
) {
    let inner = Rect2D::new(
        block.rect.x + VIEW_INNER_PAD_MM,
        block.rect.y + VIEW_INNER_PAD_MM,
        (block.rect.w - 2.0 * VIEW_INNER_PAD_MM).max(10.0),
        (block.rect.h - 2.0 * VIEW_INNER_PAD_MM - 6.0).max(10.0),
    );
    match kind {
        DualTrackSheetKind::AssemblyGeneral => {
            draw_assembly_views(sheet, inner, snap, page_index, cross_refs);
        }
        DualTrackSheetKind::FoundationPlan => {
            draw_foundation_plan_view(sheet, inner, &snap.foundation, page_index, cross_refs);
        }
        DualTrackSheetKind::Shop01PlateUnfold => draw_shop_plate_unfold_view(sheet, inner, snap),
        DualTrackSheetKind::Shop02NozzleSaddle => {
            draw_shop_nozzle_saddle_view(sheet, inner, snap, page_index, cross_refs);
        }
        DualTrackSheetKind::Shop03WeldNdt => {
            draw_shop_weld_ndt_view(sheet, inner, snap, page_index, cross_refs);
        }
        DualTrackSheetKind::Shop04FitupLayout => {
            draw_shop_fitup_layout_view(sheet, inner, snap, page_index, cross_refs);
        }
        DualTrackSheetKind::Shop05MachiningSupport => {
            draw_shop_machining_support_view(sheet, inner, snap, page_index, cross_refs);
        }
        DualTrackSheetKind::Shop06LiningUnfold => draw_shop_lining_unfold_view(sheet, inner, snap),
    }
}

/// A-01 总装工程图：主视图（立式/卧式自适应） + 俯视图管口方位圆 + 左视图轮廓
fn draw_assembly_views(
    sheet: &mut DrawingSheet,
    inner: Rect2D,
    snap: &ResolvedModelSnapshot,
    page_index: usize,
    cross_refs: &mut Vec<CrossRefTarget>,
) {
    let left_w = inner.w * 0.64;
    let right_x = inner.x + left_w + 6.0;
    let right_w = (inner.w - left_w - 6.0).max(20.0);
    let main_box = Rect2D::new(inner.x, inner.y + 8.0, left_w, (inner.h - 14.0).max(20.0));
    let total_len = snap.total_length_mm.max(100.0);
    let max_dia = snap.max_diameter_mm.max(100.0);

    let (scale, cx, cy) = if snap.is_horizontal {
        let sx = (main_box.w * 0.78) / total_len;
        let sy = (main_box.h * 0.48) / max_dia;
        (
            sx.min(sy),
            main_box.x + main_box.w * 0.5,
            main_box.y + main_box.h * 0.55,
        )
    } else {
        let sx = (main_box.w * 0.45) / max_dia;
        let sy = (main_box.h * 0.78) / total_len;
        (
            sx.min(sy),
            main_box.x + main_box.w * 0.5,
            main_box.y + main_box.h * 0.5,
        )
    };

    // 中心线延出规范：GB/T 4458.4 中心线伸出轮廓，统一取 CENTERLINE_OVERSHOOT_MM
    let half_l = total_len * 0.5 * scale;
    let (cl_x1, cl_y1, cl_x2, cl_y2) = if snap.is_horizontal {
        extend_centerline_overshoot(cx - half_l, cy, cx + half_l, cy, CENTERLINE_OVERSHOOT_MM)
    } else {
        extend_centerline_overshoot(cx, cy - half_l, cx, cy + half_l, CENTERLINE_OVERSHOOT_MM)
    };
    sheet.add_line("PV_CENTER", cl_x1, cl_y1, cl_x2, cl_y2);

    for seg in &snap.main_segments {
        let half_d = (seg.outer_diameter_mm * 0.5 * scale).max(2.0);
        let z0 = (seg.axial_start_mm - total_len * 0.5) * scale;
        let z1 = (seg.axial_end_mm - total_len * 0.5) * scale;
        if snap.is_horizontal {
            let (x0, x1) = (cx + z0, cx + z1);
            if seg.is_head {
                let (mid_x, tip_x) = if seg.axial_start_mm < total_len * 0.5 {
                    (x1, x0)
                } else {
                    (x0, x1)
                };
                sheet.add_polyline(
                    "PV_OUTLINE",
                    vec![(mid_x, cy - half_d), (tip_x, cy), (mid_x, cy + half_d)],
                    false,
                );
                sheet.add_line("PV_OUTLINE", mid_x, cy - half_d, mid_x, cy + half_d);
            } else {
                sheet.add_rect(
                    "PV_OUTLINE",
                    x0.min(x1),
                    cy - half_d,
                    (x1 - x0).abs().max(1.5),
                    half_d * 2.0,
                );
            }
        } else {
            let (y0, y1) = (cy + z0, cy + z1);
            if seg.is_head {
                let (base_y, tip_y) = if seg.axial_start_mm < total_len * 0.5 {
                    (y1, y0)
                } else {
                    (y0, y1)
                };
                sheet.add_polyline(
                    "PV_OUTLINE",
                    vec![(cx - half_d, base_y), (cx, tip_y), (cx + half_d, base_y)],
                    false,
                );
                sheet.add_line("PV_OUTLINE", cx - half_d, base_y, cx + half_d, base_y);
            } else {
                sheet.add_rect(
                    "PV_OUTLINE",
                    cx - half_d,
                    y0.min(y1),
                    half_d * 2.0,
                    (y1 - y0).abs().max(1.5),
                );
            }
        }
    }

    if snap.is_horizontal {
        let shell_r = max_dia * 0.5 * scale;
        for saddle in &snap.foundation.saddles {
            let sx = cx + (saddle.axial_x_mm - total_len * 0.5) * scale;
            let sw = (saddle.base_length_mm.max(180.0) * scale).clamp(4.0, 18.0);
            let sh = (shell_r * 0.55).clamp(6.0, 22.0);
            sheet.add_rect("PV_OUTLINE", sx - sw * 0.5, cy - shell_r - sh, sw, sh);
            let (sc_x1, sc_y1, sc_x2, sc_y2) = extend_centerline_overshoot(
                sx,
                cy - shell_r - sh,
                sx,
                cy + shell_r,
                CENTERLINE_OVERSHOOT_MM,
            );
            sheet.add_line("PV_CENTER", sc_x1, sc_y1, sc_x2, sc_y2);
        }
    }

    for (idx, noz) in snap.nozzles.iter().take(12).enumerate() {
        let z_pos = (noz.global_el_mm - total_len * 0.5) * scale;
        let shell_r = max_dia * 0.5 * scale;
        let side = if idx % 2 == 0 { 1.0 } else { -1.0 };
        let stub = (noz.projection_mm * scale * 0.45).clamp(5.0, 14.0);
        let (x1, y1, x2, y2) = if snap.is_horizontal {
            let nx = (cx + z_pos).clamp(main_box.x + 8.0, main_box.x + main_box.w - 8.0);
            (nx, cy + side * shell_r, nx, cy + side * (shell_r + stub))
        } else {
            let ny = (cy + z_pos).clamp(main_box.y + 8.0, main_box.y + main_box.h - 8.0);
            (cx + side * shell_r, ny, cx + side * (shell_r + stub), ny)
        };
        sheet.add_line("PV_OUTLINE", x1, y1, x2, y2);
        sheet.add_text(
            "PV_NOZZLE_TAG",
            x2 + 1.0,
            y2 + 1.0,
            2.8,
            0.0,
            TextAlign::Left,
            noz.tag.clone(),
        );
        cross_refs.push(CrossRefTarget {
            item_id: noz.tag.clone(),
            label: format!("{} DN{:.0} ({:.0}°)", noz.tag, noz.dn_mm, noz.angle_deg),
            kind: CrossRefKind::Nozzle,
            page_index,
            highlight_rect: Rect2D::new(x2 - 4.0, y2 - 4.0, 14.0, 10.0),
        });
    }

    let dim_y = main_box.y + 2.0;
    let half_span = (total_len * 0.5 * scale).min(main_box.w * 0.42);
    sheet.add_horizontal_dim(
        cx - half_span,
        cx + half_span,
        dim_y + 4.0,
        dim_y,
        2.8,
        format!("总长 L={:.0} / 最大径 Φ{:.0}", total_len, max_dia),
    );

    // 右上：俯视管口方位圆；右下：左视图轮廓
    let top_h = inner.h * 0.48;
    let orient_cx = right_x + right_w * 0.5;
    let orient_cy = inner.y + inner.h - top_h * 0.5;
    let orient_r = (right_w.min(top_h) * 0.34).clamp(10.0, 38.0);
    sheet.add_circle("PV_OUTLINE", orient_cx, orient_cy, orient_r);
    let (ox_x1, ox_y1, ox_x2, ox_y2) = extend_centerline_overshoot(
        orient_cx - orient_r,
        orient_cy,
        orient_cx + orient_r,
        orient_cy,
        CENTERLINE_OVERSHOOT_MM,
    );
    sheet.add_line("PV_CENTER", ox_x1, ox_y1, ox_x2, ox_y2);
    let (oy_x1, oy_y1, oy_x2, oy_y2) = extend_centerline_overshoot(
        orient_cx,
        orient_cy - orient_r,
        orient_cx,
        orient_cy + orient_r,
        CENTERLINE_OVERSHOOT_MM,
    );
    sheet.add_line("PV_CENTER", oy_x1, oy_y1, oy_x2, oy_y2);
    sheet.add_text(
        "PV_TEXT",
        orient_cx - 10.0,
        orient_cy + orient_r + 2.5,
        2.8,
        0.0,
        TextAlign::Left,
        "0° 管口方位图".to_string(),
    );
    for noz in snap.nozzles.iter().take(12) {
        let rad = (90.0 - noz.angle_deg).to_radians();
        let px = orient_cx + (orient_r + 4.0) * rad.cos();
        let py = orient_cy + (orient_r + 4.0) * rad.sin();
        sheet.add_line(
            "PV_NOZZLE_TAG",
            orient_cx + orient_r * rad.cos(),
            orient_cy + orient_r * rad.sin(),
            px,
            py,
        );
        sheet.add_text(
            "PV_NOZZLE_TAG",
            px,
            py,
            2.4,
            0.0,
            TextAlign::Left,
            noz.tag.clone(),
        );
    }

    let bot_cy = inner.y + inner.h * 0.24;
    let side_r = orient_r * 0.82;
    sheet.add_circle("PV_OUTLINE", orient_cx, bot_cy, side_r);
    sheet.add_circle("PV_HIDDEN", orient_cx, bot_cy, (side_r * 0.92).max(2.0));
    let (sv_x1, sv_y1, sv_x2, sv_y2) = extend_centerline_overshoot(
        orient_cx - side_r,
        bot_cy,
        orient_cx + side_r,
        bot_cy,
        CENTERLINE_OVERSHOOT_MM,
    );
    sheet.add_line("PV_CENTER", sv_x1, sv_y1, sv_x2, sv_y2);
    let (sh_x1, sh_y1, sh_x2, sh_y2) = extend_centerline_overshoot(
        orient_cx,
        bot_cy - side_r,
        orient_cx,
        bot_cy + side_r,
        CENTERLINE_OVERSHOOT_MM,
    );
    sheet.add_line("PV_CENTER", sh_x1, sh_y1, sh_x2, sh_y2);
    sheet.add_text(
        "PV_TEXT",
        orient_cx - 12.0,
        bot_cy - side_r - 5.5,
        2.8,
        0.0,
        TextAlign::Left,
        "左视图轮廓".to_string(),
    );
}

/// A-02 独立基础提资图：俯视地脚螺栓孔平面图（严格区分固定端圆孔与滑动端长圆孔）
fn draw_foundation_plan_view(
    sheet: &mut DrawingSheet,
    inner: Rect2D,
    fnd: &FoundationLoadSummary,
    page_index: usize,
    cross_refs: &mut Vec<CrossRefTarget>,
) {
    let cx = inner.x + inner.w * 0.5;
    let cy = inner.y + inner.h * 0.52;
    if matches!(fnd.support_kind, FoundationSupportKind::Saddle) && !fnd.saddles.is_empty() {
        let min_x = fnd
            .saddles
            .iter()
            .map(|s| s.axial_x_mm)
            .fold(f64::INFINITY, f64::min);
        let max_x = fnd
            .saddles
            .iter()
            .map(|s| s.axial_x_mm)
            .fold(f64::NEG_INFINITY, f64::max);
        let span_x = (max_x - min_x).max(800.0);
        let max_w = fnd
            .saddles
            .iter()
            .map(|s| s.width_mm.max(600.0))
            .fold(600.0, f64::max);
        let scale = ((inner.w * 0.68) / span_x).min((inner.h * 0.55) / max_w);
        let mid_x = 0.5 * (min_x + max_x);

        sheet.add_line("PV_CENTER", inner.x + 8.0, cy, inner.x + inner.w - 8.0, cy);
        for (idx, s) in fnd.saddles.iter().enumerate() {
            let sx = cx + (s.axial_x_mm - mid_x) * scale;
            let bw = (s.base_length_mm.max(200.0) * scale).clamp(10.0, 32.0);
            let bh = (s.width_mm.max(500.0) * scale).clamp(24.0, inner.h * 0.52);
            sheet.add_rect("PV_OUTLINE", sx - bw * 0.5, cy - bh * 0.5, bw, bh);
            let (bc_x1, bc_y1, bc_x2, bc_y2) = extend_centerline_overshoot(
                sx,
                cy - bh * 0.5,
                sx,
                cy + bh * 0.5,
                CENTERLINE_OVERSHOOT_MM,
            );
            sheet.add_line("PV_CENTER", bc_x1, bc_y1, bc_x2, bc_y2);
            let bolt_half = bh * 0.36;
            for sign in [-1.0_f64, 1.0] {
                let by = cy + sign * bolt_half;
                if s.is_sliding {
                    let (r, half_slot) = (2.0, 3.5);
                    sheet.add_line("PV_OUTLINE", sx - half_slot, by + r, sx + half_slot, by + r);
                    sheet.add_line("PV_OUTLINE", sx - half_slot, by - r, sx + half_slot, by - r);
                    sheet.add_arc("PV_OUTLINE", sx + half_slot, by, r, -90.0, 90.0);
                    sheet.add_arc("PV_OUTLINE", sx - half_slot, by, r, 90.0, 270.0);
                } else {
                    sheet.add_circle("PV_OUTLINE", sx, by, 2.2);
                }
            }
            let role_tag = if s.is_sliding {
                "滑动端(S)"
            } else {
                "固定端(F)"
            };
            let label = format!("S{}-{}", idx + 1, role_tag);
            sheet.add_text(
                "PV_TEXT",
                sx - 12.0,
                cy + bh * 0.5 + 3.0,
                2.8,
                0.0,
                TextAlign::Left,
                label.clone(),
            );
            cross_refs.push(CrossRefTarget {
                item_id: format!("S{}", idx + 1),
                label,
                kind: CrossRefKind::Support,
                page_index,
                highlight_rect: Rect2D::new(sx - bw * 0.5, cy - bh * 0.5, bw, bh),
            });
        }
        if fnd.saddles.len() >= 2 {
            let x1 = cx + (fnd.saddles[0].axial_x_mm - mid_x) * scale;
            let x2 = cx + (fnd.saddles[fnd.saddles.len() - 1].axial_x_mm - mid_x) * scale;
            sheet.add_horizontal_dim(
                x1,
                x2,
                cy - 28.0,
                inner.y + 8.0,
                2.8,
                format!("中心距 {:.0} mm", max_x - min_x),
            );
        }
        return;
    }

    let r_outer = (inner.w.min(inner.h) * 0.36).clamp(16.0, 75.0);
    let r_bcd = r_outer * 0.84;
    let r_inner = r_outer * 0.68;
    sheet.add_circle("PV_OUTLINE", cx, cy, r_outer);
    sheet.add_circle("PV_CENTER", cx, cy, r_bcd);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_inner);
    let (fc_x1, fc_y1, fc_x2, fc_y2) =
        extend_centerline_overshoot(cx - r_outer, cy, cx + r_outer, cy, CENTERLINE_OVERSHOOT_MM);
    sheet.add_line("PV_CENTER", fc_x1, fc_y1, fc_x2, fc_y2);
    let (fr_x1, fr_y1, fr_x2, fr_y2) =
        extend_centerline_overshoot(cx, cy - r_outer, cx, cy + r_outer, CENTERLINE_OVERSHOOT_MM);
    sheet.add_line("PV_CENTER", fr_x1, fr_y1, fr_x2, fr_y2);
    let n = fnd.anchor_bolt_count.clamp(4, 48);
    let start_deg = 180.0 / f64::from(n);
    for i in 0..n {
        let ang = (start_deg + f64::from(i) * 360.0 / f64::from(n)).to_radians();
        sheet.add_circle(
            "PV_OUTLINE",
            cx + r_bcd * ang.cos(),
            cy + r_bcd * ang.sin(),
            2.0,
        );
    }
    sheet.add_text(
        "PV_TEXT",
        inner.x + 4.0,
        inner.y + 4.0,
        2.8,
        0.0,
        TextAlign::Left,
        format!(
            "{} | BCD Φ{:.0} | {}×{}",
            fnd.support_kind.label(),
            fnd.bcd_mm,
            n,
            fnd.anchor_bolt_size
        ),
    );
}
