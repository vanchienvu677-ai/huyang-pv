//! 化工压力容器标准焊接节点与通用附件详图库（不按比例）
//!
//! 对标 GB/T 150.4 / GB/T 985.1-2008 / HG/T 20583-2020 / NB/T 47041-2014 / GB/T 151-2014 / HG/T 20678-2023：
//! - 基础必选详图（3 项）：
//!   1. A/B 类对接焊缝坡口详图（60°±5° V 型坡口、钝边、间隙）
//!   2. C/D 类接管与壳体全焊透焊接详图（自动适配是否带补强圈与 M10 信号孔）
//!   3. 静电接地极（接地板）安装详图（HG/T 20675 / SH/T 3097）
//! - 按设备模型自动挂接的专有焊接节点详图（4 项）：
//!   4. 裙座与下封头搭接焊缝节点（NB/T 47041-2014 / HG/T 20583-2020）
//!   5. 管板与壳体/换热管胀焊节点（GB/T 151-2014）
//!   6. 特种防腐衬里法兰翻边与信号孔节点（HG/T 20678-2023；玻璃鳞片自动标注严禁开孔红线）
//!   7. 外压加强圈双侧交错间断焊节点（GB/T 150.3-2024 / HG/T 20583-2020）

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, PvDocument};

/// 2D 总装施工图自动挂接的标准焊接节点详图类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeldingDetailKind {
    /// A/B 类对接焊缝坡口详图
    AbButtWeld,
    /// C/D 类接管与壳体全焊透焊接详图
    NozzleShellWeld { has_repad: bool },
    /// 静电接地极安装详图
    GroundingLug,
    /// 裙座与下封头搭接焊缝节点（NB/T 47041-2014）
    SkirtHeadLapWeld,
    /// 管板与壳体/换热管胀焊节点（GB/T 151-2014）
    TubesheetShellTubeWeld,
    /// 防腐衬里法兰翻边与信号孔节点（HG/T 20678-2023）
    LiningFlangeFlare { glass_flake_no_vent: bool },
    /// 外压加强圈双侧交错间断焊节点（HG/T 20583-2020）
    StiffeningRingIntermittentWeld,
}

/// 根据设备三维文档自动筛选应挂接的焊接节点详图清单
#[must_use]
pub fn select_welding_details_for_doc(doc: &PvDocument) -> Vec<WeldingDetailKind> {
    let mut has_repad = false;
    let mut has_skirt = false;
    let mut has_tubesheet = false;
    let mut has_stiffening_ring = false;

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            match mc.kind {
                MainComponentKind::Skirt { .. } => has_skirt = true,
                MainComponentKind::Tubesheet { .. } => has_tubesheet = true,
                _ => {}
            }
            for att in &mc.attachments {
                match att.kind {
                    AttachmentKind::Nozzle { has_repad: true, .. }
                    | AttachmentKind::SupportLeg { has_repad: true, .. } => {
                        has_repad = true;
                    }
                    AttachmentKind::TubeBundle { .. } => has_tubesheet = true,
                    AttachmentKind::StiffeningRing { .. } => has_stiffening_ring = true,
                    _ => {}
                }
            }
        }
    }

    let mut details = vec![
        WeldingDetailKind::AbButtWeld,
        WeldingDetailKind::NozzleShellWeld { has_repad },
        WeldingDetailKind::GroundingLug,
    ];
    if has_skirt {
        details.push(WeldingDetailKind::SkirtHeadLapWeld);
    }
    if has_tubesheet {
        details.push(WeldingDetailKind::TubesheetShellTubeWeld);
    }
    if doc.lining.kind != LiningKind::None {
        details.push(WeldingDetailKind::LiningFlangeFlare {
            glass_flake_no_vent: doc.lining.kind == LiningKind::GlassFlake,
        });
    }
    if has_stiffening_ring {
        details.push(WeldingDetailKind::StiffeningRingIntermittentWeld);
    }
    details
}

/// 在图纸指定矩形基点 `(origin_x, origin_y)` 处排布标准焊接节点与接地板详图区
///
/// 每行最多排 3 张详图卡，超过 3 张时自动向上生长第二行，保证水平总宽不溢出；
/// 返回详图区占用的水平总宽度（模型空间 mm）。
pub fn draw_standard_welding_details(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    origin_x: f64,
    origin_y: f64,
    scale: f64,
    text_h: f64,
) -> f64 {
    let details = select_welding_details_for_doc(doc);
    let card_w = 52.0 * scale;
    let card_h = 34.0 * scale;
    let gap_x = 6.0 * scale;
    let gap_y = 4.0 * scale;
    let max_cols = 3_usize;

    for (idx, kind) in details.iter().enumerate() {
        let col = idx % max_cols;
        let row = idx / max_cols;
        let x = origin_x + (col as f64) * (card_w + gap_x);
        let y = origin_y + (row as f64) * (card_h + gap_y);
        match *kind {
            WeldingDetailKind::AbButtWeld => {
                draw_ab_butt_weld_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::NozzleShellWeld { has_repad } => {
                draw_nozzle_weld_detail(sheet, x, y, card_w, card_h, has_repad, scale, text_h);
            }
            WeldingDetailKind::GroundingLug => {
                draw_grounding_lug_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::SkirtHeadLapWeld => {
                draw_skirt_head_lap_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::TubesheetShellTubeWeld => {
                draw_tubesheet_weld_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::LiningFlangeFlare {
                glass_flake_no_vent,
            } => {
                draw_lining_flare_detail(
                    sheet,
                    x,
                    y,
                    card_w,
                    card_h,
                    glass_flake_no_vent,
                    scale,
                    text_h,
                );
            }
            WeldingDetailKind::StiffeningRingIntermittentWeld => {
                draw_stiffening_ring_weld_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
        }
    }

    let used_cols = details.len().min(max_cols).max(1) as f64;
    card_w * used_cols + gap_x * (used_cols - 1.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_ab_butt_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let plate_y0 = y + 10.0 * scale;
    let plate_t = 9.0 * scale;
    let plate_y1 = plate_y0 + plate_t;
    let root_gap = 1.2 * scale;
    let root_face = 2.0 * scale;
    let bevel_w = 4.2 * scale;
    let half_span = 18.0 * scale;

    // 左侧钢板截面 + 坡口
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (cx - half_span, plate_y0),
            (cx - root_gap, plate_y0),
            (cx - root_gap, plate_y0 + root_face),
            (cx - root_gap - bevel_w, plate_y1),
            (cx - half_span, plate_y1),
            (cx - half_span, plate_y0),
        ],
        false,
    );
    // 右侧钢板截面 + 坡口
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (cx + half_span, plate_y0),
            (cx + root_gap, plate_y0),
            (cx + root_gap, plate_y0 + root_face),
            (cx + root_gap + bevel_w, plate_y1),
            (cx + half_span, plate_y1),
            (cx + half_span, plate_y0),
        ],
        false,
    );
    // 焊缝盖面与背面清根封底轮廓
    sheet.add_arc(
        "PV_WELD",
        cx,
        plate_y1 - 2.0 * scale,
        bevel_w + root_gap + 1.4 * scale,
        28.0,
        152.0,
    );
    sheet.add_arc(
        "PV_WELD",
        cx,
        plate_y0 + 1.0 * scale,
        root_gap + 1.8 * scale,
        210.0,
        330.0,
    );

    // 中心线与 45° 截面剖面线
    sheet.add_line(
        "PV_CENTER",
        cx,
        plate_y0 - 3.5 * scale,
        cx,
        plate_y1 + 5.0 * scale,
    );
    for step in 0..4 {
        let d = (step as f64) * 3.0 * scale;
        sheet.add_line(
            "PV_HATCH",
            cx - half_span + 1.5 * scale + d,
            plate_y0,
            cx - half_span + 1.5 * scale + d + 4.0 * scale,
            plate_y1,
        );
        sheet.add_line(
            "PV_HATCH",
            cx + root_gap + bevel_w + 1.0 * scale + d,
            plate_y0,
            cx + root_gap + bevel_w + 1.0 * scale + d + 4.0 * scale,
            plate_y1,
        );
    }

    sheet.add_text(
        "PV_TEXT",
        cx,
        plate_y1 + 6.2 * scale,
        text_h * 0.68,
        0.0,
        TextAlign::Center,
        "60°±5°  间隙2±1  钝边2±1",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.78,
        0.0,
        TextAlign::Center,
        "A、B类焊缝详图(不按比例)",
    );
    let _ = h;
}

#[allow(clippy::too_many_arguments)]
fn draw_nozzle_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    has_repad: bool,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let shell_y0 = y + 10.0 * scale;
    let shell_t = 7.0 * scale;
    let shell_y1 = shell_y0 + shell_t;
    let pipe_r = 5.5 * scale;
    let pipe_t = 2.6 * scale;
    let pipe_top = shell_y1 + 11.5 * scale;

    // 壳体左右截面
    let span = 20.0 * scale;
    sheet.add_rect("PV_OUTLINE", cx - span, shell_y0, span - pipe_r, shell_t);
    sheet.add_rect("PV_OUTLINE", cx + pipe_r, shell_y0, span - pipe_r, shell_t);
    // 接管管壁（插入全焊透）
    sheet.add_rect(
        "PV_OUTLINE",
        cx - pipe_r,
        shell_y0,
        pipe_t,
        pipe_top - shell_y0,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        cx + pipe_r - pipe_t,
        shell_y0,
        pipe_t,
        pipe_top - shell_y0,
    );
    // 接管中心线
    sheet.add_line(
        "PV_CENTER",
        cx,
        shell_y0 - 3.0 * scale,
        cx,
        pipe_top + 2.5 * scale,
    );

    // 内外角焊缝三角坡口示意
    let leg = 2.8 * scale;
    for side in [-1.0_f64, 1.0_f64] {
        let px = cx + side * pipe_r;
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (px, shell_y1),
                (px + side * leg, shell_y1),
                (px, shell_y1 + leg),
            ],
            true,
        );
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (px, shell_y0),
                (px + side * leg, shell_y0),
                (px, shell_y0 - leg * 0.7),
            ],
            true,
        );
    }

    if has_repad {
        let pad_w = 7.0 * scale;
        let pad_t = 3.2 * scale;
        sheet.add_rect("PV_OUTLINE", cx - pipe_r - pad_w, shell_y1, pad_w, pad_t);
        sheet.add_rect("PV_OUTLINE", cx + pipe_r, shell_y1, pad_w, pad_t);
        sheet.add_text(
            "PV_TEXT",
            cx + pipe_r + pad_w * 0.5,
            shell_y1 + pad_t + 2.2 * scale,
            text_h * 0.60,
            0.0,
            TextAlign::Center,
            "M10信号孔",
        );
    }

    let title = if has_repad {
        "带补强圈接管焊接详图(不按比例)"
    } else {
        "接管与壳体焊接详图(不按比例)"
    };
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.76,
        0.0,
        TextAlign::Center,
        title,
    );
    let _ = h;
}

#[allow(clippy::too_many_arguments)]
fn draw_grounding_lug_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let lug_w = 24.0 * scale;
    let lug_h = 11.0 * scale;
    let lx = cx - lug_w * 0.5;
    let ly = y + 12.0 * scale;

    sheet.add_rect("PV_OUTLINE", lx, ly, lug_w, lug_h);
    let hole_x = lx + lug_w * 0.72;
    let hole_y = ly + lug_h * 0.5;
    let hole_r = 2.0 * scale;
    sheet.add_circle("PV_OUTLINE", hole_x, hole_y, hole_r);
    sheet.add_line(
        "PV_CENTER",
        hole_x - 3.8 * scale,
        hole_y,
        hole_x + 3.8 * scale,
        hole_y,
    );
    sheet.add_line(
        "PV_CENTER",
        hole_x,
        hole_y - 3.8 * scale,
        hole_x,
        hole_y + 3.8 * scale,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        ly + lug_h + 2.5 * scale,
        text_h * 0.66,
        0.0,
        TextAlign::Center,
        "110×50 δ=10  孔Φ12 (S30408)",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.76,
        0.0,
        TextAlign::Center,
        "接地板尺寸示意图(不按比例)",
    );
    let _ = h;
}

/// 详图 4：裙座与下封头搭接焊缝节点（NB/T 47041-2014 / HG/T 20583-2020）
#[allow(clippy::too_many_arguments)]
fn draw_skirt_head_lap_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let base_y = y + 9.5 * scale;
    let skirt_x = cx - 4.0 * scale;
    let skirt_t = 3.6 * scale;
    let skirt_h = 15.0 * scale;

    // 裙座筒体截面（竖直向上至封头切线）
    sheet.add_rect("PV_OUTLINE", skirt_x, base_y, skirt_t, skirt_h);
    // 下封头外廓弧段 + 内廓弧段示意（向左上平滑过渡）
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (skirt_x - 10.0 * scale, base_y + 11.0 * scale),
            (skirt_x - 2.0 * scale, base_y + 14.5 * scale),
            (skirt_x, base_y + skirt_h + 3.5 * scale),
        ],
        false,
    );
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (skirt_x - 10.0 * scale, base_y + 7.5 * scale),
            (skirt_x - 2.5 * scale, base_y + 10.8 * scale),
            (skirt_x + skirt_t, base_y + skirt_h + 3.5 * scale),
        ],
        false,
    );
    // 搭接连续角焊缝（焊脚 K=δs，圆滑过渡）
    let weld_leg = 3.2 * scale;
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (skirt_x, base_y + skirt_h),
            (skirt_x - weld_leg, base_y + skirt_h - 1.2 * scale),
            (skirt_x, base_y + skirt_h + weld_leg),
        ],
        true,
    );
    sheet.add_text(
        "PV_TEXT",
        cx + 4.0 * scale,
        base_y + skirt_h + 1.5 * scale,
        text_h * 0.62,
        0.0,
        TextAlign::Left,
        "连续角焊圆滑过渡",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.74,
        0.0,
        TextAlign::Center,
        "裙座与下封头搭接焊缝(NB/T 47041)",
    );
    let _ = h;
}

/// 详图 5：管板与壳体/换热管胀焊节点（GB/T 151-2014）
#[allow(clippy::too_many_arguments)]
fn draw_tubesheet_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let ts_x = cx - 4.0 * scale;
    let ts_y = y + 9.5 * scale;
    let ts_w = 8.0 * scale;
    let ts_h = 18.0 * scale;

    // 管板截面（含一根换热管孔穿透）
    sheet.add_rect("PV_OUTLINE", ts_x, ts_y, ts_w, 6.0 * scale);
    sheet.add_rect("PV_OUTLINE", ts_x, ts_y + 10.5 * scale, ts_w, 7.5 * scale);
    // 换热管（向左伸出管板端面 3mm，向右进入壳程）
    let tube_y0 = ts_y + 6.0 * scale;
    let tube_h = 4.5 * scale;
    sheet.add_rect(
        "PV_OUTLINE",
        ts_x - 2.5 * scale,
        tube_y0,
        ts_w + 15.0 * scale,
        1.1 * scale,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        ts_x - 2.5 * scale,
        tube_y0 + tube_h - 1.1 * scale,
        ts_w + 15.0 * scale,
        1.1 * scale,
    );
    // 管头强度焊角焊缝示意
    let leg = 1.8 * scale;
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (ts_x, tube_y0),
            (ts_x - leg, tube_y0),
            (ts_x, tube_y0 - leg),
        ],
        true,
    );
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (ts_x, tube_y0 + tube_h),
            (ts_x - leg, tube_y0 + tube_h),
            (ts_x, tube_y0 + tube_h + leg),
        ],
        true,
    );
    // 壳体与管板顶部对接全焊透示意
    sheet.add_rect(
        "PV_OUTLINE",
        ts_x + ts_w,
        ts_y + ts_h - 3.0 * scale,
        12.5 * scale,
        3.0 * scale,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        ts_y + ts_h + 2.2 * scale,
        text_h * 0.62,
        0.0,
        TextAlign::Center,
        "管头伸出3mm 强度焊+贴胀",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.74,
        0.0,
        TextAlign::Center,
        "管板与换热管胀焊节点(GB/T 151)",
    );
    let _ = h;
}

/// 详图 6：特种防腐衬里法兰翻边与信号孔节点（HG/T 20678-2023）
#[allow(clippy::too_many_arguments)]
fn draw_lining_flare_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    glass_flake_no_vent: bool,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let flg_y = y + 19.0 * scale;
    let pipe_r = 6.0 * scale;
    let flg_r = 16.0 * scale;
    let flg_t = 4.2 * scale;
    let lining_t = 1.6 * scale;

    // 钢制法兰盘 + 接管段
    sheet.add_rect("PV_OUTLINE", cx - flg_r, flg_y, flg_r - pipe_r, flg_t);
    sheet.add_rect("PV_OUTLINE", cx + pipe_r, flg_y, flg_r - pipe_r, flg_t);
    sheet.add_rect("PV_OUTLINE", cx - pipe_r - 2.4 * scale, y + 10.0 * scale, 2.4 * scale, flg_y - (y + 10.0 * scale));
    sheet.add_rect("PV_OUTLINE", cx + pipe_r, y + 10.0 * scale, 2.4 * scale, flg_y - (y + 10.0 * scale));

    // 衬里层内壁 + 翻边压覆密封面（用 PV_WELD 图层高亮）
    for side in [-1.0_f64, 1.0_f64] {
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (cx + side * (pipe_r - lining_t), y + 10.0 * scale),
                (cx + side * (pipe_r - lining_t), flg_y + flg_t + lining_t),
                (cx + side * (flg_r - 3.0 * scale), flg_y + flg_t + lining_t),
                (cx + side * (flg_r - 3.0 * scale), flg_y + flg_t),
                (cx + side * pipe_r, flg_y + flg_t),
                (cx + side * pipe_r, y + 10.0 * scale),
            ],
            false,
        );
    }

    let note = if glass_flake_no_vent {
        "玻璃鳞片严禁开信号孔"
    } else {
        "翻边压覆RF面 + Φ6信号孔"
    };
    sheet.add_text(
        "PV_TEXT",
        cx,
        flg_y + flg_t + 3.6 * scale,
        text_h * 0.62,
        0.0,
        TextAlign::Center,
        note,
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.74,
        0.0,
        TextAlign::Center,
        "衬里法兰翻边节点(HG/T 20678)",
    );
    let _ = h;
}

/// 详图 7：外压加强圈双侧交错间断焊节点（GB/T 150.3-2024 / HG/T 20583-2020）
#[allow(clippy::too_many_arguments)]
fn draw_stiffening_ring_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let shell_y = y + 10.0 * scale;
    let shell_t = 5.0 * scale;
    let span = 18.0 * scale;

    // 壳体截面
    sheet.add_rect("PV_OUTLINE", cx - span, shell_y, span * 2.0, shell_t);
    // 扁钢/角钢加强圈截面
    let ring_w = 3.2 * scale;
    let ring_h = 11.5 * scale;
    sheet.add_rect("PV_OUTLINE", cx - ring_w * 0.5, shell_y + shell_t, ring_w, ring_h);
    // 双侧交错间断角焊缝
    let leg = 2.4 * scale;
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (cx - ring_w * 0.5, shell_y + shell_t),
            (cx - ring_w * 0.5 - leg, shell_y + shell_t),
            (cx - ring_w * 0.5, shell_y + shell_t + leg),
        ],
        true,
    );
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (cx + ring_w * 0.5, shell_y + shell_t),
            (cx + ring_w * 0.5 + leg, shell_y + shell_t),
            (cx + ring_w * 0.5, shell_y + shell_t + leg),
        ],
        true,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        shell_y + shell_t + ring_h + 2.2 * scale,
        text_h * 0.62,
        0.0,
        TextAlign::Center,
        "双侧交错间断焊 焊长≥50 间距≤8δ",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.74,
        0.0,
        TextAlign::Center,
        "加强圈间断焊节点(GB/T 150.3)",
    );
    let _ = h;
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    #[test]
    fn selects_context_specific_welding_details_for_hx_tower_and_lined_vessel() {
        let hx = presets::preset_3e_128_kettle_exchanger();
        let hx_details = select_welding_details_for_doc(&hx);
        assert!(hx_details.contains(&WeldingDetailKind::AbButtWeld));
        assert!(hx_details.contains(&WeldingDetailKind::TubesheetShellTubeWeld));

        let tower = presets::preset_y101_spray_tower();
        let tower_details = select_welding_details_for_doc(&tower);
        assert!(tower_details.contains(&WeldingDetailKind::SkirtHeadLapWeld));

        let ptfe = presets::preset_v1101_vertical_ptfe_tank();
        let ptfe_details = select_welding_details_for_doc(&ptfe);
        assert!(ptfe_details.contains(&WeldingDetailKind::LiningFlangeFlare {
            glass_flake_no_vent: false,
        }));

        let mut gf = ptfe.clone();
        gf.lining.kind = LiningKind::GlassFlake;
        let gf_details = select_welding_details_for_doc(&gf);
        assert!(gf_details.contains(&WeldingDetailKind::LiningFlangeFlare {
            glass_flake_no_vent: true,
        }));

        let mut sheet = DrawingSheet::new(841.0, 594.0, 20.0);
        let used_w = draw_standard_welding_details(&mut sheet, &gf, 0.0, 0.0, 20.0, 70.0);
        assert!(used_w > 0.0);
        assert!(!sheet.entities.is_empty());
    }
}
