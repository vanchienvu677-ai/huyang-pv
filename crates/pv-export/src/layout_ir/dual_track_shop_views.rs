//! B 轨辅助车间生产图（6 大工序分册）矢量视图渲染器
//!
//! 从 `dual_track_views.rs` 拆出，专注在 `MainViews` 安全保护区内绘制 6 大车间工序同源矢量图形：
//! ① 展开排板、② 接管净长与马鞍相贯、③ 焊缝编号与 NDT、④ 铆焊放线、
//! ⑤ 机加与支座单件（管板全孔阵/折流板/鞍座 F/S）、⑥ 湖阳内衬分条/错缝/翻边。

use crate::dxf::fabrication::sheet_metal_unfold::unfold_eccentric_saddle_branch;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::layout_ir::dual_track::{CrossRefKind, CrossRefTarget, ResolvedModelSnapshot};
use crate::layout_ir::paper::Rect2D;
use std::f64::consts::PI;

/// B-01 筒节/锥壳/封头展开排板视图
pub(crate) fn draw_shop_plate_unfold_view(
    sheet: &mut DrawingSheet,
    inner: Rect2D,
    snap: &ResolvedModelSnapshot,
) {
    let items_cnt = snap.unfold_plates.len().clamp(1, 4);
    let slot_h = (inner.h - 10.0) / items_cnt as f64;
    for (idx, plate) in snap.unfold_plates.iter().take(4).enumerate() {
        let y0 = inner.y + inner.h - (idx + 1) as f64 * slot_h + 4.0;
        let box_h = (slot_h - 10.0).max(12.0);
        let box_w = (inner.w - 12.0).max(30.0);
        sheet.add_rect("PV_OUTLINE", inner.x + 6.0, y0, box_w, box_h);
        let inset = 2.0_f64.min(box_h * 0.15);
        sheet.add_rect(
            "PV_HIDDEN",
            inner.x + 6.0 + inset,
            y0 + inset,
            (box_w - 2.0 * inset).max(4.0),
            (box_h - 2.0 * inset).max(4.0),
        );
        sheet.add_line(
            "PV_CENTER",
            inner.x + 6.0,
            y0 + box_h * 0.5,
            inner.x + 6.0 + box_w,
            y0 + box_h * 0.5,
        );
        sheet.add_text(
            "PV_TEXT",
            inner.x + 8.0,
            y0 + box_h * 0.5 + 1.5,
            2.6,
            0.0,
            TextAlign::Left,
            format!(
                "{} | 净 {:.0}×{:.0} | 下料 {:.0}×{:.0} mm",
                plate.name,
                plate.net_width_mm,
                plate.net_length_mm,
                plate.cut_width_mm,
                plate.cut_length_mm
            ),
        );
    }
}

/// B-02 接管净长 Lnet / 马鞍相贯展开与补强圈毛坯视图
pub(crate) fn draw_shop_nozzle_saddle_view(
    sheet: &mut DrawingSheet,
    inner: Rect2D,
    snap: &ResolvedModelSnapshot,
    page_index: usize,
    cross_refs: &mut Vec<CrossRefTarget>,
) {
    let top_h = inner.h * 0.54;
    let curve_box = Rect2D::new(
        inner.x + 6.0,
        inner.y + inner.h - top_h,
        inner.w - 12.0,
        top_h - 6.0,
    );
    let rep = snap.nozzles.first();
    let main_r = (snap.max_diameter_mm * 0.5).max(150.0);
    let branch_r = rep.map_or(54.0, |n| (n.pipe_od_mm * 0.5).max(20.0));
    let ecc = rep.map_or(0.0, |n| n.eccentricity_mm);
    let pts = unfold_eccentric_saddle_branch(main_r, branch_r, ecc, 36);
    if pts.len() >= 2 {
        let max_x = pts.iter().map(|p| p.x_mm).fold(1.0_f64, f64::max);
        let min_y = pts.iter().map(|p| p.y_mm).fold(f64::INFINITY, f64::min);
        let max_y = pts.iter().map(|p| p.y_mm).fold(f64::NEG_INFINITY, f64::max);
        let span_y = (max_y - min_y).max(10.0);
        let mut poly = Vec::with_capacity(pts.len() + 2);
        for p in &pts {
            let px = curve_box.x + (p.x_mm / max_x) * curve_box.w;
            let py = curve_box.y + 8.0 + ((p.y_mm - min_y) / span_y) * (curve_box.h - 18.0);
            poly.push((px, py));
        }
        sheet.add_polyline("PV_OUTLINE", poly, false);
        sheet.add_line(
            "PV_OUTLINE",
            curve_box.x,
            curve_box.y + 4.0,
            curve_box.x + curve_box.w,
            curve_box.y + 4.0,
        );
        let title = rep.map_or_else(
            || "马鞍支管相贯展开曲线（标准示例）".to_string(),
            |n| {
                format!(
                    "{} 马鞍相贯展开 | Lnet={:.1} mm | 管外径 Φ{:.1}",
                    n.tag, n.net_length_mm, n.pipe_od_mm
                )
            },
        );
        sheet.add_text(
            "PV_TEXT",
            curve_box.x + 2.0,
            curve_box.y + curve_box.h - 4.0,
            2.8,
            0.0,
            TextAlign::Left,
            title,
        );
        if let Some(n) = rep {
            cross_refs.push(CrossRefTarget {
                item_id: n.tag.clone(),
                label: format!("{} Lnet={:.1}mm", n.tag, n.net_length_mm),
                kind: CrossRefKind::Nozzle,
                page_index,
                highlight_rect: curve_box,
            });
        }
    }

    let ring_cy = inner.y + inner.h * 0.22;
    let ring_cx = inner.x + inner.w * 0.35;
    let r_out = (inner.h * 0.16).clamp(10.0, 32.0);
    let r_in = r_out * 0.56;
    sheet.add_circle("PV_OUTLINE", ring_cx, ring_cy, r_out);
    sheet.add_circle("PV_OUTLINE", ring_cx, ring_cy, r_in);
    sheet.add_line(
        "PV_CENTER",
        ring_cx - r_out - 4.0,
        ring_cy,
        ring_cx + r_out + 4.0,
        ring_cy,
    );
    sheet.add_line(
        "PV_CENTER",
        ring_cx,
        ring_cy - r_out - 4.0,
        ring_cx,
        ring_cy + r_out + 4.0,
    );
    sheet.add_text(
        "PV_TEXT",
        ring_cx + r_out + 6.0,
        ring_cy,
        2.6,
        0.0,
        TextAlign::Left,
        format!(
            "补强圈毛坯件共 {} 件（含 M10 信号孔）",
            snap.nozzles.iter().filter(|n| n.has_repad).count()
        ),
    );
}

/// B-03 焊缝编号（A/B/C/D）与 NDT 探伤区段视图
pub(crate) fn draw_shop_weld_ndt_view(
    sheet: &mut DrawingSheet,
    inner: Rect2D,
    snap: &ResolvedModelSnapshot,
    page_index: usize,
    cross_refs: &mut Vec<CrossRefTarget>,
) {
    let box_x = inner.x + 10.0;
    let box_y = inner.y + 14.0;
    let box_w = (inner.w - 20.0).max(40.0);
    let box_h = (inner.h - 28.0).max(30.0);
    sheet.add_rect("PV_OUTLINE", box_x, box_y, box_w, box_h);

    let count = snap.welds.len().clamp(1, 10);
    for (i, w) in snap.welds.iter().take(10).enumerate() {
        let ratio = (i as f64 + 1.0) / (count as f64 + 1.0);
        if w.weld_class.starts_with('A') {
            let x = box_x + box_w * ratio;
            sheet.add_line("PV_WELD", x, box_y, x, box_y + box_h);
            sheet.add_text(
                "PV_WELD",
                x + 1.5,
                box_y + box_h - 6.0,
                2.6,
                0.0,
                TextAlign::Left,
                w.code.clone(),
            );
            cross_refs.push(CrossRefTarget {
                item_id: w.code.clone(),
                label: format!("{} {} ({})", w.code, w.weld_class, w.ndt_spec),
                kind: CrossRefKind::WeldSeam,
                page_index,
                highlight_rect: Rect2D::new(x - 3.0, box_y, 6.0, box_h),
            });
        } else {
            let y = box_y + box_h * ratio;
            sheet.add_line("PV_WELD", box_x, y, box_x + box_w, y);
            sheet.add_text(
                "PV_WELD",
                box_x + 3.0,
                y + 1.2,
                2.6,
                0.0,
                TextAlign::Left,
                format!("{} {} {}", w.code, w.weld_class, w.ndt_spec),
            );
            cross_refs.push(CrossRefTarget {
                item_id: w.code.clone(),
                label: format!("{} {} ({})", w.code, w.weld_class, w.ndt_spec),
                kind: CrossRefKind::WeldSeam,
                page_index,
                highlight_rect: Rect2D::new(box_x, y - 3.0, box_w, 6.0),
            });
        }
    }
    sheet.add_text(
        "PV_TEXT",
        box_x,
        inner.y + 4.0,
        2.6,
        0.0,
        TextAlign::Left,
        format!(
            "焊缝总计 {} 条（A/B/C/D 全类别统一编号与 NDT 比例绑定）",
            snap.welds.len()
        ),
    );
}

/// B-04 铆焊组装放线视图（统一 0° 零方位、顺时针基准与弧长坐标）
pub(crate) fn draw_shop_fitup_layout_view(
    sheet: &mut DrawingSheet,
    inner: Rect2D,
    snap: &ResolvedModelSnapshot,
    page_index: usize,
    cross_refs: &mut Vec<CrossRefTarget>,
) {
    let gx = inner.x + 12.0;
    let gy = inner.y + 16.0;
    let gw = (inner.w - 24.0).max(40.0);
    let gh = (inner.h - 28.0).max(30.0);
    sheet.add_rect("PV_OUTLINE", gx, gy, gw, gh);
    for deg in [0.0, 90.0, 180.0, 270.0, 360.0] {
        let x = gx + gw * (deg / 360.0);
        sheet.add_line("PV_CENTER", x, gy, x, gy + gh);
        sheet.add_text(
            "PV_TEXT",
            x - 3.0,
            gy - 5.0,
            2.5,
            0.0,
            TextAlign::Left,
            format!("{deg:.0}°"),
        );
    }
    let max_el = snap.total_length_mm.max(100.0);
    for noz in snap.nozzles.iter().take(16) {
        let x = gx + gw * (noz.angle_deg.rem_euclid(360.0) / 360.0);
        let y = gy + gh * (noz.global_el_mm / max_el).clamp(0.05, 0.95);
        sheet.add_circle("PV_NOZZLE_TAG", x, y, 2.5);
        sheet.add_text(
            "PV_NOZZLE_TAG",
            x + 3.0,
            y,
            2.4,
            0.0,
            TextAlign::Left,
            noz.tag.clone(),
        );
        cross_refs.push(CrossRefTarget {
            item_id: noz.tag.clone(),
            label: format!(
                "放线 {} EL={:.0} {:.0}°",
                noz.tag, noz.global_el_mm, noz.angle_deg
            ),
            kind: CrossRefKind::Nozzle,
            page_index,
            highlight_rect: Rect2D::new(x - 4.0, y - 4.0, 12.0, 8.0),
        });
    }
    sheet.add_text(
        "PV_TEXT",
        gx,
        gy + gh + 2.5,
        2.6,
        0.0,
        TextAlign::Left,
        "统一基准：0° 基准母线顺时针展平 | 轴向以设备底/左切线 EL=0 起算".to_string(),
    );
}

/// B-05 机加与支座单件视图（管板同源全孔阵 + 折流板同源裁孔 / 鞍座分 F/S 单件）
pub(crate) fn draw_shop_machining_support_view(
    sheet: &mut DrawingSheet,
    inner: Rect2D,
    snap: &ResolvedModelSnapshot,
    page_index: usize,
    cross_refs: &mut Vec<CrossRefTarget>,
) {
    if let Some(ts) = &snap.tubesheet_layout {
        let left_cx = inner.x + inner.w * 0.28;
        let right_cx = inner.x + inner.w * 0.74;
        let cy = inner.y + inner.h * 0.54;
        let radius = (inner.w * 0.21).min(inner.h * 0.36).clamp(14.0, 62.0);
        let scale = radius / (ts.outer_dia_mm * 0.5).max(10.0);

        sheet.add_circle("PV_OUTLINE", left_cx, cy, radius);
        sheet.add_circle("PV_CENTER", left_cx, cy, ts.limit_dia_mm * 0.5 * scale);
        let hole_r = (ts.tube_od_mm * 0.5 * scale).clamp(0.45, 2.2);
        for &(hx, hy) in &ts.all_holes_xy_mm {
            sheet.add_circle("PV_OUTLINE", left_cx + hx * scale, cy + hy * scale, hole_r);
        }
        sheet.add_text(
            "PV_TEXT",
            left_cx - radius,
            inner.y + 4.0,
            2.6,
            0.0,
            TextAlign::Left,
            format!(
                "管板同源孔阵：{} 孔（Φ{:.1}×{:.0}）",
                ts.all_holes_xy_mm.len(),
                ts.outer_dia_mm,
                ts.thickness_mm
            ),
        );

        let baffle_r = radius * 0.94;
        sheet.add_circle("PV_OUTLINE", right_cx, cy, baffle_r);
        let cut_y_mm = (ts.baffle_od_mm * 0.5) * (1.0 - 2.0 * ts.baffle_cut_ratio);
        let cut_y_paper = cy + cut_y_mm * scale;
        let half_chord = (baffle_r * baffle_r - (cut_y_paper - cy).powi(2))
            .max(0.0)
            .sqrt();
        sheet.add_line(
            "PV_OUTLINE",
            right_cx - half_chord,
            cut_y_paper,
            right_cx + half_chord,
            cut_y_paper,
        );
        for &(hx, hy) in &ts.baffle_holes_xy_mm {
            sheet.add_circle("PV_OUTLINE", right_cx + hx * scale, cy + hy * scale, hole_r);
        }
        sheet.add_text(
            "PV_TEXT",
            right_cx - baffle_r,
            inner.y + 4.0,
            2.6,
            0.0,
            TextAlign::Left,
            format!(
                "折流板同源裁孔：{} 孔（Φ{:.1}×{:.0}）",
                ts.baffle_holes_xy_mm.len(),
                ts.baffle_od_mm,
                ts.baffle_thickness_mm
            ),
        );
        return;
    }

    if !snap.foundation.saddles.is_empty() {
        let col_w = inner.w * 0.46;
        for (idx, s) in snap.foundation.saddles.iter().take(2).enumerate() {
            let ox = inner.x + 6.0 + idx as f64 * (col_w + 8.0);
            let oy = inner.y + 16.0;
            let h = (inner.h - 26.0).max(24.0);
            sheet.add_rect("PV_OUTLINE", ox, oy, col_w - 6.0, h * 0.35);
            sheet.add_arc(
                "PV_OUTLINE",
                ox + (col_w - 6.0) * 0.5,
                oy + h * 0.78,
                (col_w * 0.32).min(h * 0.35),
                210.0,
                330.0,
            );
            let tag = if s.is_sliding {
                "滑动端单件 S（长圆孔）"
            } else {
                "固定端单件 F（圆孔）"
            };
            sheet.add_text(
                "PV_TEXT",
                ox + 2.0,
                inner.y + 4.0,
                2.6,
                0.0,
                TextAlign::Left,
                format!("{} 底板 {:.0}×{:.0}", tag, s.width_mm, s.base_length_mm),
            );
            cross_refs.push(CrossRefTarget {
                item_id: format!("S{}", idx + 1),
                label: tag.to_string(),
                kind: CrossRefKind::Support,
                page_index,
                highlight_rect: Rect2D::new(ox, oy, col_w - 6.0, h),
            });
        }
        return;
    }

    let cx = inner.x + inner.w * 0.5;
    let cy = inner.y + inner.h * 0.52;
    let r = (inner.w.min(inner.h) * 0.32).clamp(14.0, 56.0);
    sheet.add_circle("PV_OUTLINE", cx, cy, r);
    sheet.add_circle("PV_CENTER", cx, cy, r * 0.82);
    sheet.add_circle("PV_OUTLINE", cx, cy, r * 0.62);
    for i in 0..8 {
        let a = (22.5 + i as f64 * 45.0) * PI / 180.0;
        sheet.add_circle(
            "PV_OUTLINE",
            cx + r * 0.82 * a.cos(),
            cy + r * 0.82 * a.sin(),
            1.8,
        );
    }
    sheet.add_text(
        "PV_TEXT",
        inner.x + 6.0,
        inner.y + 4.0,
        2.6,
        0.0,
        TextAlign::Left,
        "标准法兰/机加单件同源图".to_string(),
    );
}

/// B-06 湖阳内衬防腐分条 / 错缝 / 翻边施工展开视图
pub(crate) fn draw_shop_lining_unfold_view(
    sheet: &mut DrawingSheet,
    inner: Rect2D,
    snap: &ResolvedModelSnapshot,
) {
    let gx = inner.x + 10.0;
    let gy = inner.y + 14.0;
    let gw = (inner.w - 20.0).max(40.0);
    let gh = (inner.h - 26.0).max(30.0);
    sheet.add_rect("PV_OUTLINE", gx, gy, gw, gh);

    if snap.lining_strips.is_empty() {
        sheet.add_text(
            "PV_TEXT",
            gx + 8.0,
            gy + gh * 0.5,
            3.2,
            0.0,
            TextAlign::Left,
            "本设备未启用内衬防腐工序（无内衬分条/翻边下料项）".to_string(),
        );
        return;
    }

    let n = snap.lining_strips.len().clamp(1, 12);
    let sw = gw / n as f64;
    for (idx, strip) in snap.lining_strips.iter().take(12).enumerate() {
        let x = gx + idx as f64 * sw;
        sheet.add_line("PV_LINING", x, gy, x, gy + gh);
        sheet.add_line("PV_HIDDEN", x + sw * 0.5, gy, x + sw * 0.5, gy + gh);
        sheet.add_text(
            "PV_TEXT",
            x + 1.5,
            gy + gh - 6.0,
            2.3,
            0.0,
            TextAlign::Left,
            strip.strip_id.clone(),
        );
    }
    sheet.add_text(
        "PV_TEXT",
        gx,
        inner.y + 4.0,
        2.6,
        0.0,
        TextAlign::Left,
        format!(
            "内衬体系：{} | 共 {} 条分块 | 翻边毛坯 {} 件",
            snap.lining_summary,
            snap.lining_strips.len(),
            snap.lining_flares.len()
        ),
    );
}
