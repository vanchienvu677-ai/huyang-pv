//! 化工压力容器标准焊接节点与通用附件详图绘制器（不按比例）
//!
//! 对标高惠 GHPV V2.0 焊接节点系统及 HG/T 20583-2020 / GB/T 985.1-2008 工程详图习惯：
//! - A/B 类对接焊缝坡口详图（60°±5° V 型坡口、钝边、间隙）
//! - C/D 类接管与壳体全焊透焊接详图（自动适配是否带补强圈与 M10 信号孔）
//! - 静电接地极（接地板）安装详图（HG/T 20675 / SH/T 3097）

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::{AttachmentKind, PvDocument};

/// 在图纸指定矩形基点 `(origin_x, origin_y)` 处横向排布标准焊接节点与接地板详图区
///
/// 返回详图区占用的总宽度（模型空间 mm）。
pub fn draw_standard_welding_details(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    origin_x: f64,
    origin_y: f64,
    scale: f64,
    text_h: f64,
) -> f64 {
    let has_repad = doc.assemblies.iter().any(|ap| {
        ap.main_chain.iter().any(|mc| {
            mc.attachments.iter().any(|att| {
                matches!(
                    att.kind,
                    AttachmentKind::Nozzle { has_repad: true, .. }
                        | AttachmentKind::SupportLeg { has_repad: true, .. }
                )
            })
        })
    });

    let card_w = 52.0 * scale;
    let card_h = 34.0 * scale;
    let gap = 6.0 * scale;

    // 详图 1：A/B 类对接焊缝坡口详图
    draw_ab_butt_weld_detail(sheet, origin_x, origin_y, card_w, card_h, scale, text_h);

    // 详图 2：C/D 类接管与壳体焊接详图（自动区分带/不带补强圈）
    let x2 = origin_x + card_w + gap;
    draw_nozzle_weld_detail(sheet, x2, origin_y, card_w, card_h, has_repad, scale, text_h);

    // 详图 3：静电接地极安装详图
    let x3 = x2 + card_w + gap;
    draw_grounding_lug_detail(sheet, x3, origin_y, card_w, card_h, scale, text_h);

    card_w * 3.0 + gap * 2.0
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
    sheet.add_arc("PV_WELD", cx, plate_y0 + 1.0 * scale, root_gap + 1.8 * scale, 210.0, 330.0);

    // 中心线与 45° 截面剖面线
    sheet.add_line("PV_CENTER", cx, plate_y0 - 3.5 * scale, cx, plate_y1 + 5.0 * scale);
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
    sheet.add_rect("PV_OUTLINE", cx - pipe_r, shell_y0, pipe_t, pipe_top - shell_y0);
    sheet.add_rect("PV_OUTLINE", cx + pipe_r - pipe_t, shell_y0, pipe_t, pipe_top - shell_y0);
    // 接管中心线
    sheet.add_line("PV_CENTER", cx, shell_y0 - 3.0 * scale, cx, pipe_top + 2.5 * scale);

    // 内外角焊缝三角坡口示意
    let leg = 2.8 * scale;
    for side in [-1.0_f64, 1.0_f64] {
        let px = cx + side * pipe_r;
        sheet.add_polyline(
            "PV_WELD",
            vec![(px, shell_y1), (px + side * leg, shell_y1), (px, shell_y1 + leg)],
            true,
        );
        sheet.add_polyline(
            "PV_WELD",
            vec![(px, shell_y0), (px + side * leg, shell_y0), (px, shell_y0 - leg * 0.7)],
            true,
        );
    }

    if has_repad {
        let pad_w = 7.0 * scale;
        let pad_t = 3.2 * scale;
        sheet.add_rect("PV_OUTLINE", cx - pipe_r - pad_w, shell_y1, pad_w, pad_t);
        sheet.add_rect("PV_OUTLINE", cx + pipe_r, shell_y1, pad_w, pad_t);
        // 补强圈外边缘角焊缝 + M10 信号孔提示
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
    sheet.add_text("PV_TEXT", cx, y + 3.8 * scale, text_h * 0.76, 0.0, TextAlign::Center, title);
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
    sheet.add_line("PV_CENTER", hole_x - 3.8 * scale, hole_y, hole_x + 3.8 * scale, hole_y);
    sheet.add_line("PV_CENTER", hole_x, hole_y - 3.8 * scale, hole_x, hole_y + 3.8 * scale);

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
