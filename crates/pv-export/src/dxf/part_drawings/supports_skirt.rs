//! 支座与裙座部件图：卧式鞍座（NB/T 47065.1）、立式支腿/耳座（NB/T 47065.2~3）、塔器裙座（NB/T 47041）
//!
//! 由原 `part_drawings.rs` 机械拆分而来（提交1 纯重构，零行为变化）。

use std::f64::consts::PI;

use super::PartDrawOverrides;
use super::common::{draw_part_notes, setup_part_sheet_frame};
use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::PvDocument;

/// 2A. 卧式鞍式支座部件图（A2：主视图 + 侧视图 + 底板螺栓孔投影）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_saddle_support_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    vessel_od_mm: f64,
    center_height_mm: f64,
    width_mm: f64,
    saddle_angle_deg: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let span = vessel_od_mm.max(center_height_mm * 1.4).max(800.0);
    let auto_scale = (span / 180.0).clamp(2.0, 25.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A2);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} (鞍式支座部件图)"),
        material,
        quantity,
        "NB/T 47065.1-2018",
        over.lang,
    );
    let th = 3.2 * scale;
    let r = vessel_od_mm * 0.5;
    let base_w = vessel_od_mm * 0.85;
    let base_y = iy0 + (iy1 - iy0) * 0.42;

    // 左上：鞍座主视图（弧形托座 + 腹板 + 底板 + 筋板）
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let cy_shell = base_y + center_height_mm;
    let half_ang = (saddle_angle_deg.clamp(120.0, 150.0)) * 0.5;
    sheet.add_arc(
        "PV_OUTLINE",
        cx,
        cy_shell,
        r,
        270.0 - half_ang,
        270.0 + half_ang,
    );
    sheet.add_arc(
        "PV_OUTLINE",
        cx,
        cy_shell,
        r + 12.0,
        270.0 - half_ang,
        270.0 + half_ang,
    );
    let leg_top_y = cy_shell - r * half_ang.to_radians().cos();
    sheet.add_rect("PV_OUTLINE", cx - base_w * 0.5, base_y, base_w, 20.0);
    sheet.add_line(
        "PV_OUTLINE",
        cx - base_w * 0.46,
        base_y + 20.0,
        cx - base_w * 0.46,
        leg_top_y,
    );
    sheet.add_line(
        "PV_OUTLINE",
        cx + base_w * 0.46,
        base_y + 20.0,
        cx + base_w * 0.46,
        leg_top_y,
    );
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 20.0 * scale,
        cx,
        cy_shell + 10.0 * scale,
    );
    sheet.add_horizontal_dim(
        cx - base_w * 0.5,
        cx + base_w * 0.5,
        base_y,
        base_y - 14.0 * scale,
        th,
        format!("B={base_w:.0}"),
    );
    sheet.add_vertical_dim(
        base_y,
        cy_shell,
        cx - base_w * 0.5,
        cx - base_w * 0.5 - 16.0 * scale,
        th,
        format!("H={center_height_mm:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        "鞍座主视图",
    );

    // 右上：鞍座侧视图（宽 W + 腹板 + 垫板）
    let sx = ix0 + (ix1 - ix0) * 0.72;
    let w_eff = width_mm.max(180.0);
    let h_side = (center_height_mm - r).max(160.0);
    sheet.add_rect("PV_OUTLINE", sx - w_eff * 0.5, base_y, w_eff, 20.0);
    sheet.add_rect(
        "PV_OUTLINE",
        sx - w_eff * 0.42,
        base_y + 20.0,
        w_eff * 0.84,
        h_side,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        sx - w_eff * 0.55,
        base_y + 20.0 + h_side,
        w_eff * 1.1,
        12.0,
    );
    sheet.add_horizontal_dim(
        sx - w_eff * 0.5,
        sx + w_eff * 0.5,
        base_y,
        base_y - 14.0 * scale,
        th,
        format!("W={w_eff:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        sx,
        base_y - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        "鞍座侧视图",
    );

    // 左下：底板地脚螺栓孔投影（左固定圆孔 + 右滑动长圆孔）
    let py = iy0 + 48.0 * scale;
    let ph = w_eff.min(base_w * 0.32);
    sheet.add_rect("PV_OUTLINE", cx - base_w * 0.5, py, base_w, ph);
    let mid_py = py + ph * 0.5;
    sheet.add_line(
        "PV_CENTER",
        cx - base_w * 0.55,
        mid_py,
        cx + base_w * 0.55,
        mid_py,
    );
    let bolt_r = (ph * 0.14).clamp(14.0, 26.0);
    // 固定端圆孔
    sheet.add_circle("PV_OUTLINE", cx - base_w * 0.36, mid_py, bolt_r);
    // 滑动端长圆孔
    let slx = cx + base_w * 0.36;
    let slot_half = bolt_r * 1.5;
    sheet.add_arc("PV_OUTLINE", slx - slot_half, mid_py, bolt_r, 90.0, 270.0);
    sheet.add_arc("PV_OUTLINE", slx + slot_half, mid_py, bolt_r, 270.0, 90.0);
    sheet.add_line(
        "PV_OUTLINE",
        slx - slot_half,
        mid_py + bolt_r,
        slx + slot_half,
        mid_py + bolt_r,
    );
    sheet.add_line(
        "PV_OUTLINE",
        slx - slot_half,
        mid_py - bolt_r,
        slx + slot_half,
        mid_py - bolt_r,
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        py - 8.0 * scale,
        th * 0.95,
        0.0,
        TextAlign::Center,
        "底板仰视图（左固定圆孔 / 右滑动长圆孔）",
    );

    let notes = vec![
        format!(
            "鞍座包角 {saddle_angle_deg:.0}°，弧形垫板与筒体贴合间隙 ≤2mm，周边连续角焊 K=0.7δp。"
        ),
        "弧形垫板最低处开 M10×1 检漏信号孔，水压试验合格后以耐候腻子封堵。".to_string(),
        "一端为固定支座（圆孔），另一端为滑动支座（长圆孔），安装时滑动端地脚螺母留 2~3mm 间隙。"
            .to_string(),
        "垫板与筒体焊缝 100% MT/PT 检测，按 NB/T 47013.4/.5-2023 I级合格。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 34.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 2B. 立式支腿/耳座部件图（A3）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_vertical_support_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    std_label: &str,
    height_mm: f64,
    width_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let span = height_mm.max(width_mm * 2.0).max(400.0);
    let auto_scale = (span / 160.0).clamp(2.0, 15.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} (支座部件图)"),
        material,
        quantity,
        std_label,
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let base_y = iy0 + (iy1 - iy0) * 0.36;
    let w = width_mm.max(100.0);
    let h = height_mm.max(220.0);

    // 主视图（支腿/耳座本体 + 底板 + 补强垫板）
    sheet.add_rect("PV_OUTLINE", cx - w * 0.5, base_y + 18.0, w, h - 18.0);
    sheet.add_rect("PV_OUTLINE", cx - w * 0.8, base_y, w * 1.6, 18.0);
    sheet.add_rect(
        "PV_HIDDEN",
        cx - w * 0.7,
        base_y + h * 0.55,
        w * 1.4,
        h * 0.45,
    );
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 12.0 * scale,
        cx,
        base_y + h + 12.0 * scale,
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + h,
        cx - w * 0.8,
        cx - w * 0.8 - 14.0 * scale,
        th,
        format!("H={h:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - w * 0.8,
        cx + w * 0.8,
        base_y,
        base_y - 12.0 * scale,
        th,
        format!("B={:.0}", w * 1.6),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 22.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        "支座主视图",
    );

    // 右侧：底板俯视图 + 螺栓孔
    let rx = ix0 + (ix1 - ix0) * 0.68;
    let ry = base_y + h * 0.25;
    let bp_w = w * 1.6;
    let bp_h = w * 1.2;
    sheet.add_rect("PV_OUTLINE", rx - bp_w * 0.5, ry, bp_w, bp_h);
    sheet.add_circle(
        "PV_OUTLINE",
        rx,
        ry + bp_h * 0.5,
        (w * 0.14).clamp(12.0, 22.0),
    );
    sheet.add_line(
        "PV_CENTER",
        rx - bp_w * 0.6,
        ry + bp_h * 0.5,
        rx + bp_w * 0.6,
        ry + bp_h * 0.5,
    );
    sheet.add_line(
        "PV_CENTER",
        rx,
        ry - 10.0 * scale,
        rx,
        ry + bp_h + 10.0 * scale,
    );
    sheet.add_text(
        "PV_TEXT",
        rx,
        ry - 14.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        "底板螺栓孔视图",
    );

    let notes = vec![
        format!("共 {quantity} 件均布安装，底板水平度偏差 ≤2mm，安装高度偏差 ±3mm。"),
        "补强垫板与壳体连续角焊 K=0.7δp，垫板下部开 M10×1 试漏孔。".to_string(),
        "支座与壳体角焊缝 100% MT/PT 检测，按 NB/T 47013 I级合格。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 2C. 塔器裙座部件图（A2：立面结构图 + 基础环地脚螺栓孔俯视图，NB/T 47041-2014）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_skirt_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    top_dia_mm: f64,
    bot_dia_mm: f64,
    thickness_mm: f64,
    height_mm: f64,
    base_ring_od_mm: f64,
    base_ring_thk_mm: f64,
    anchor_bolt_count: u32,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let br_od = base_ring_od_mm.max(bot_dia_mm + 2.0 * thickness_mm + 260.0);
    let span = br_od.max(height_mm).max(1200.0);
    let auto_scale = (span / 210.0).clamp(5.0, 40.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A2);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} (塔器裙座部件图)"),
        material,
        quantity,
        "NB/T 47041-2014",
        over.lang,
    );
    let th = 3.2 * scale;
    let r_top = top_dia_mm * 0.5 + thickness_mm;
    let r_bot = bot_dia_mm * 0.5 + thickness_mm;
    let r_br = br_od * 0.5;
    let br_t = base_ring_thk_mm.max(24.0);

    // 左侧：裙座立面图（筒体 + 基础环 + 检查孔示意）
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let base_y = iy0 + (iy1 - iy0) * 0.30;
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (cx - r_bot, base_y + br_t),
            (cx - r_top, base_y + height_mm),
            (cx + r_top, base_y + height_mm),
            (cx + r_bot, base_y + br_t),
        ],
        false,
    );
    sheet.add_rect("PV_OUTLINE", cx - r_br, base_y, br_od, br_t);
    let access_r = (height_mm * 0.14).clamp(180.0, 260.0);
    let access_y = base_y + (height_mm * 0.45).max(access_r + br_t + 120.0);
    sheet.add_circle("PV_OUTLINE", cx, access_y, access_r);
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 16.0 * scale,
        cx,
        base_y + height_mm + 16.0 * scale,
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + height_mm,
        cx - r_br,
        cx - r_br - 18.0 * scale,
        th,
        format!("H={height_mm:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - r_br,
        cx + r_br,
        base_y,
        base_y - 14.0 * scale,
        th,
        format!("基础环外径 Φ{br_od:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        "裙座主视图",
    );

    // 右侧：基础环地脚螺栓孔俯视图
    let rx = ix0 + (ix1 - ix0) * 0.72;
    let ry = iy0 + (iy1 - iy0) * 0.56;
    let r_in_br = (bot_dia_mm * 0.5 - 80.0).max(r_br * 0.65);
    let r_bcd = (r_bot + r_br) * 0.52;
    let n_bolts = anchor_bolt_count.clamp(8, 36);
    let bolt_r = ((r_br - r_bot) * 0.16).clamp(16.0, 28.0);
    sheet.add_circle("PV_OUTLINE", rx, ry, r_br);
    sheet.add_circle("PV_OUTLINE", rx, ry, r_bot);
    sheet.add_circle("PV_HIDDEN", rx, ry, r_in_br);
    sheet.add_circle("PV_CENTER", rx, ry, r_bcd);
    sheet.add_line("PV_CENTER", rx - r_br * 1.12, ry, rx + r_br * 1.12, ry);
    sheet.add_line("PV_CENTER", rx, ry - r_br * 1.12, rx, ry + r_br * 1.12);
    for k in 0..n_bolts {
        let ang = ((k as f64) + 0.5) * (2.0 * PI / (n_bolts as f64));
        sheet.add_circle(
            "PV_OUTLINE",
            rx + r_bcd * ang.cos(),
            ry + r_bcd * ang.sin(),
            bolt_r,
        );
    }
    sheet.add_horizontal_dim(
        rx - r_bcd,
        rx + r_bcd,
        ry - r_br,
        ry - r_br - 14.0 * scale,
        th * 0.92,
        format!("螺栓中心圆 BCD=Φ{:.0} ({n_bolts}孔)", r_bcd * 2.0),
    );
    sheet.add_text(
        "PV_TEXT",
        rx,
        ry - r_br - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        "基础环螺栓孔俯视图",
    );

    let notes = vec![
        format!(
            "裙座壁厚 δ={thickness_mm:.0}mm，基础环厚 {br_t:.0}mm，地脚螺栓孔 {n_bolts} 处均布跨主轴中心线。"
        ),
        "裙座与下封头搭接焊缝圆滑过渡连续角焊，100% MT/PT 检测按 NB/T 47013 I级合格。".to_string(),
        "基础环底面平面度偏差 ≤3mm，地脚螺栓孔中心圆直径偏差 ±3mm，相邻孔弦距偏差 ±2mm。"
            .to_string(),
        "裙座上部按方位图开设排气孔（≥Φ50），检查孔与引出管开孔按图补强。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}
