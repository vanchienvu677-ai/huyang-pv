//! 特种构件与储罐工程示意图绘制（球壳、罐底、罐顶、裙座、垫片、管板、平盖、耳座、加强圈）

use super::{
    CENTER_RED, DIM_DARK, STEEL_BLUE, WALL_FILL, draw_canvas, draw_centerline, draw_dim_h,
    draw_dim_v,
};
use crate::theme;
use egui::{Align2, Color32, FontId, Painter, Rect, Shape, Stroke, pos2};

/// 绘制 GB/T 12337 球罐球壳板工程剖面图（Di / δn / 瓜瓣分带线）
pub fn draw_sphere_shell_diagram(
    painter: &Painter,
    rect: Rect,
    di_mm: f64,
    thk_mm: f64,
    petal_bands: u32,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x;
    let cy = rect.center().y - 4.0;
    let r_out = (rect.width().min(rect.height()) * 0.36).clamp(38.0, 68.0);
    let r_in = (r_out - 5.5).max(24.0);

    painter.circle_filled(pos2(cx, cy), r_out, WALL_FILL);
    painter.circle_filled(pos2(cx, cy), r_in, Color32::WHITE);
    painter.circle_stroke(pos2(cx, cy), r_out, Stroke::new(2.0, theme::GH_TEAL));
    painter.circle_stroke(pos2(cx, cy), r_in, Stroke::new(1.3, theme::ACCENT_BLUE));

    // 根据瓜瓣分带数绘制经纬分带参考线
    let bands = petal_bands.clamp(3, 9);
    let seam_st = Stroke::new(0.85, STEEL_BLUE);
    for b in 1..bands {
        let frac = (b as f32 / bands as f32) * 2.0 - 1.0;
        let y_lat = cy + r_in * frac * 0.85;
        let dx = (r_in * r_in - (y_lat - cy).powi(2)).max(0.0).sqrt();
        painter.line_segment([pos2(cx - dx, y_lat), pos2(cx + dx, y_lat)], seam_st);
    }
    // 经向两道示意瓜瓣弧线
    for sign in [-0.45_f32, 0.45_f32] {
        let mut pts = Vec::with_capacity(17);
        for i in 0..=16 {
            let theta = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / 16.0);
            pts.push(pos2(
                cx + sign * r_in * theta.cos(),
                cy + r_in * theta.sin(),
            ));
        }
        painter.add(Shape::line(pts, seam_st));
    }

    draw_centerline(
        painter,
        pos2(cx - r_out - 12.0, cy),
        pos2(cx + r_out + 12.0, cy),
    );
    draw_centerline(
        painter,
        pos2(cx, cy - r_out - 10.0),
        pos2(cx, cy + r_out + 10.0),
    );

    draw_dim_h(painter, cx - r_in, cx + r_in, cy + r_out + 12.0);
    painter.text(
        pos2(cx, cy + r_out + 23.0),
        Align2::CENTER_CENTER,
        format!("ΦDi = {di_mm:.0} mm"),
        FontId::proportional(11.0),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("δn={thk_mm:.0}mm · {petal_bands}带"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );
}

/// 绘制 GB 50341 常压储罐罐底板工程剖面图（中幅板 + 加厚边缘板 + 中心坡度）
pub fn draw_tank_bottom_diagram(
    painter: &Painter,
    rect: Rect,
    diameter_mm: f64,
    plate_thk_mm: f64,
    annular_thk_mm: f64,
    slope_ratio: f64,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x;
    let bot_y = rect.bottom() - 34.0;
    let half_w = (rect.width() * 0.39).clamp(52.0, 92.0);
    let wall_h = 34.0_f32;
    let annular_w = (half_w * 0.28).clamp(14.0, 26.0);
    let rise_px = ((slope_ratio as f32) * 320.0).clamp(0.0, 14.0);
    let thk_mid = 4.0_f32;
    let thk_edge = 6.5_f32;

    // 底部基础基线
    painter.line_segment(
        [
            pos2(cx - half_w - 14.0, bot_y + 1.0),
            pos2(cx + half_w + 14.0, bot_y + 1.0),
        ],
        Stroke::new(0.8, Color32::from_gray(170)),
    );

    // 中心中幅板微坡屋脊折线（左右对称）
    let mid_l = cx - half_w + annular_w;
    let mid_r = cx + half_w - annular_w;
    let mid_pts = vec![
        pos2(mid_l, bot_y),
        pos2(cx, bot_y - rise_px),
        pos2(mid_r, bot_y),
        pos2(mid_r, bot_y - thk_mid),
        pos2(cx, bot_y - rise_px - thk_mid),
        pos2(mid_l, bot_y - thk_mid),
    ];
    painter.add(Shape::convex_polygon(
        mid_pts.clone(),
        WALL_FILL,
        Stroke::NONE,
    ));
    painter.add(Shape::closed_line(
        mid_pts,
        Stroke::new(1.5, theme::ACCENT_BLUE),
    ));

    // 左右环形边缘板（较厚外伸）
    let edge_l = Rect::from_min_max(
        pos2(cx - half_w - 6.0, bot_y - thk_edge),
        pos2(mid_l, bot_y),
    );
    let edge_r = Rect::from_min_max(
        pos2(mid_r, bot_y - thk_edge),
        pos2(cx + half_w + 6.0, bot_y),
    );
    for er in [edge_l, edge_r] {
        painter.rect_filled(er, 0.0, WALL_FILL);
        painter.rect_stroke(
            er,
            0.0,
            Stroke::new(1.8, theme::GH_TEAL),
            egui::StrokeKind::Inside,
        );
    }

    // 左右储罐底圈壁板示意
    for sign in [-1.0_f32, 1.0_f32] {
        let wx = cx + sign * (half_w - 2.0);
        painter.line_segment(
            [
                pos2(wx, bot_y - thk_edge),
                pos2(wx, bot_y - thk_edge - wall_h),
            ],
            Stroke::new(2.2, theme::GH_TEAL),
        );
    }

    draw_centerline(
        painter,
        pos2(cx, bot_y - rise_px - wall_h - 4.0),
        pos2(cx, bot_y + 8.0),
    );

    draw_dim_h(painter, cx - half_w, cx + half_w, bot_y + 12.0);
    painter.text(
        pos2(cx, bot_y + 23.0),
        Align2::CENTER_CENTER,
        format!("ΦD = {diameter_mm:.0} mm"),
        FontId::proportional(11.0),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("中幅={plate_thk_mm:.0} / 边缘={annular_thk_mm:.0}mm"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );
    painter.text(
        pos2(cx, bot_y - rise_px - 15.0),
        Align2::CENTER_CENTER,
        format!("坡度 {:.1}%", slope_ratio * 100.0),
        FontId::proportional(10.0),
        STEEL_BLUE,
    );
}

/// 绘制 GB 50341 常压储罐顶盖剖面图（自支撑拱顶 / 锥顶）
pub fn draw_tank_roof_diagram(
    painter: &Painter,
    rect: Rect,
    diameter_mm: f64,
    thk_mm: f64,
    is_cone: bool,
    rise_height_mm: f64,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x - 8.0;
    let half_w = (rect.width() * 0.35).clamp(48.0, 82.0);
    let eave_y = rect.center().y + 10.0;
    let rise_px = ((rise_height_mm / diameter_mm.max(1.0)) as f32 * half_w * 2.1).clamp(18.0, 52.0);
    let wall_h = 28.0_f32;
    let thick = 4.5_f32;

    // 顶圈罐壁与包边角钢节点
    let teal = Stroke::new(2.0, theme::GH_TEAL);
    let inner_st = Stroke::new(1.3, theme::ACCENT_BLUE);
    for sign in [-1.0_f32, 1.0_f32] {
        let wx = cx + sign * half_w;
        painter.line_segment([pos2(wx, eave_y), pos2(wx, eave_y + wall_h)], teal);
        painter.rect_filled(
            Rect::from_center_size(pos2(wx, eave_y), egui::vec2(7.0, 7.0)),
            0.0,
            WALL_FILL,
        );
        painter.rect_stroke(
            Rect::from_center_size(pos2(wx, eave_y), egui::vec2(7.0, 7.0)),
            0.0,
            Stroke::new(1.2, STEEL_BLUE),
            egui::StrokeKind::Inside,
        );
    }

    // 拱顶或锥顶轮廓
    let segs = if is_cone { 2 } else { 28 };
    let mut top_pts = Vec::with_capacity(segs + 1);
    let mut bot_pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let x = cx - half_w + 2.0 * half_w * t;
        let y_off = if is_cone {
            rise_px * (1.0 - (2.0 * t - 1.0).abs())
        } else {
            // 球面拱抛物近似：顶点为 eave_y - rise_px
            let u = 2.0 * t - 1.0;
            rise_px * (1.0 - u * u)
        };
        top_pts.push(pos2(x, eave_y - y_off));
        bot_pts.push(pos2(x, eave_y - y_off + thick));
    }
    painter.add(Shape::line(top_pts, teal));
    painter.add(Shape::line(bot_pts, inner_st));

    draw_centerline(
        painter,
        pos2(cx, eave_y - rise_px - 10.0),
        pos2(cx, eave_y + wall_h + 6.0),
    );

    // 右侧矢高/锥高标注 H
    let dim_x = cx + half_w + 16.0;
    painter.line_segment(
        [
            pos2(cx, eave_y - rise_px),
            pos2(dim_x + 4.0, eave_y - rise_px),
        ],
        Stroke::new(0.8, DIM_DARK),
    );
    painter.line_segment(
        [pos2(cx + half_w, eave_y), pos2(dim_x + 4.0, eave_y)],
        Stroke::new(0.8, DIM_DARK),
    );
    draw_dim_v(painter, dim_x, eave_y - rise_px, eave_y);
    painter.text(
        pos2(dim_x + 3.0, eave_y - rise_px * 0.5),
        Align2::LEFT_CENTER,
        format!("H={rise_height_mm:.0}"),
        FontId::proportional(10.0),
        theme::TEXT_PRIMARY,
    );

    draw_dim_h(painter, cx - half_w, cx + half_w, eave_y + wall_h + 10.0);
    painter.text(
        pos2(cx, eave_y + wall_h + 21.0),
        Align2::CENTER_CENTER,
        format!("ΦD = {diameter_mm:.0} mm"),
        FontId::proportional(11.0),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "{} · δ={thk_mm:.1}mm",
            if is_cone {
                "自支撑锥顶"
            } else {
                "自支撑拱顶"
            }
        ),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );
}

/// 绘制 NB/T 47041 裙座支座工程剖面图（圆筒/圆锥形 + 基础环 + BCD）
#[allow(clippy::too_many_arguments)]
pub fn draw_skirt_diagram(
    painter: &Painter,
    rect: Rect,
    top_d_mm: f64,
    bot_d_mm: f64,
    thk_mm: f64,
    height_mm: f64,
    bcd_mm: f64,
    bolt_count: u32,
    bolt_size: &str,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x - 10.0;
    let top_y = rect.top() + 34.0;
    let bot_y = rect.bottom() - 42.0;
    let max_half = (rect.width() * 0.27).clamp(36.0, 62.0);
    let d_max = top_d_mm.max(bot_d_mm).max(1.0);
    let r_top = ((top_d_mm / d_max) as f32).clamp(0.55, 1.0) * max_half;
    let r_bot = ((bot_d_mm / d_max) as f32).clamp(0.55, 1.0) * max_half;
    let wall = 4.5_f32;

    // 顶部对接筒体短段示意
    let sh_st = Stroke::new(1.2, STEEL_BLUE);
    painter.line_segment(
        [pos2(cx - r_top, top_y - 16.0), pos2(cx - r_top, top_y)],
        sh_st,
    );
    painter.line_segment(
        [pos2(cx + r_top, top_y - 16.0), pos2(cx + r_top, top_y)],
        sh_st,
    );

    // 裙座壁剖面斜线填充与焊缝坡口
    let pal = super::DiagramPalette::current();
    let teal = Stroke::new(2.0, pal.primary_line);
    let blue_in = Stroke::new(1.2, pal.secondary_line);
    let left_wall = vec![
        pos2(cx - r_top, top_y),
        pos2(cx - r_top + wall, top_y),
        pos2(cx - r_bot + wall, bot_y),
        pos2(cx - r_bot, bot_y),
    ];
    let right_wall = vec![
        pos2(cx + r_top - wall, top_y),
        pos2(cx + r_top, top_y),
        pos2(cx + r_bot, bot_y),
        pos2(cx + r_bot - wall, bot_y),
    ];
    super::primitives::draw_section_hatch_polygon(painter, &left_wall, 5.0, false, &pal);
    super::primitives::draw_section_hatch_polygon(painter, &right_wall, 5.0, false, &pal);
    painter.add(Shape::closed_line(left_wall, teal));
    painter.add(Shape::closed_line(right_wall, teal));
    painter.line_segment(
        [
            pos2(cx - r_top + wall, top_y),
            pos2(cx + r_top - wall, top_y),
        ],
        blue_in,
    );

    // 底部基础环及地脚螺栓座板 + 筋板与角焊缝（对标 skirt_1.png）
    let ring_r = Rect::from_min_max(
        pos2(cx - r_bot - 12.0, bot_y),
        pos2(cx + r_bot + 12.0, bot_y + 7.0),
    );
    super::primitives::draw_section_hatch_rect(painter, ring_r, 4.5, true, &pal);
    painter.rect_stroke(ring_r, 0.0, teal, egui::StrokeKind::Inside);
    for sign in [-1.0_f32, 1.0_f32] {
        let bx = cx + sign * (r_bot + 6.5);
        painter.line_segment(
            [pos2(bx, bot_y - 10.0), pos2(bx, bot_y + 11.0)],
            Stroke::new(1.2, CENTER_RED),
        );
        super::primitives::draw_weld_fillet(
            painter,
            pos2(cx + sign * r_bot, bot_y),
            sign * 4.5,
            -4.5,
            &pal,
        );
    }

    draw_centerline(painter, pos2(cx, top_y - 18.0), pos2(cx, bot_y + 16.0));

    // 右侧裙座高 H
    let dim_x = cx + r_bot.max(r_top) + 18.0;
    painter.line_segment(
        [pos2(cx + r_top, top_y), pos2(dim_x + 4.0, top_y)],
        Stroke::new(0.8, DIM_DARK),
    );
    painter.line_segment(
        [
            pos2(cx + r_bot + 12.0, bot_y + 7.0),
            pos2(dim_x + 4.0, bot_y + 7.0),
        ],
        Stroke::new(0.8, DIM_DARK),
    );
    draw_dim_v(painter, dim_x, top_y, bot_y + 7.0);
    painter.text(
        pos2(dim_x + 3.0, (top_y + bot_y) * 0.5),
        Align2::LEFT_CENTER,
        format!("H={height_mm:.0}"),
        FontId::proportional(10.0),
        theme::TEXT_PRIMARY,
    );

    // 底部 BCD 与螺栓标注
    draw_dim_h(painter, cx - r_bot - 6.5, cx + r_bot + 6.5, bot_y + 20.0);
    painter.text(
        pos2(cx, bot_y + 31.0),
        Align2::CENTER_CENTER,
        format!("BCD={bcd_mm:.0} ({bolt_count}-{bolt_size})"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("顶Φ{top_d_mm:.0}/底Φ{bot_d_mm:.0} δ={thk_mm:.0}"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );
}

/// 绘制密封垫片工程双视图（正面环形 + 截面厚度）
pub fn draw_gasket_diagram(
    painter: &Painter,
    rect: Rect,
    inner_d_mm: f64,
    outer_d_mm: f64,
    thk_mm: f64,
    material: &str,
) {
    draw_canvas(painter, rect);

    let cy = rect.center().y - 6.0;
    let cx = rect.left() + rect.width() * 0.36;
    let r_out = (rect.width().min(rect.height()) * 0.28).clamp(28.0, 50.0);
    let ratio = (inner_d_mm / outer_d_mm.max(1.0)).clamp(0.42, 0.88) as f32;
    let r_in = r_out * ratio;

    painter.circle_filled(pos2(cx, cy), r_out, WALL_FILL);
    painter.circle_filled(pos2(cx, cy), r_in, Color32::WHITE);
    painter.circle_stroke(pos2(cx, cy), r_out, Stroke::new(2.0, theme::GH_TEAL));
    painter.circle_stroke(pos2(cx, cy), r_in, Stroke::new(1.4, theme::ACCENT_BLUE));
    draw_centerline(
        painter,
        pos2(cx - r_out - 8.0, cy),
        pos2(cx + r_out + 8.0, cy),
    );
    draw_centerline(
        painter,
        pos2(cx, cy - r_out - 8.0),
        pos2(cx, cy + r_out + 8.0),
    );

    // 右侧纵剖截面示意
    let sx = rect.right() - 44.0;
    let sw = 10.0_f32;
    let top_seg = Rect::from_min_max(pos2(sx, cy - r_out), pos2(sx + sw, cy - r_in));
    let bot_seg = Rect::from_min_max(pos2(sx, cy + r_in), pos2(sx + sw, cy + r_out));
    for seg in [top_seg, bot_seg] {
        painter.rect_filled(seg, 0.0, WALL_FILL);
        painter.rect_stroke(
            seg,
            0.0,
            Stroke::new(1.6, theme::GH_TEAL),
            egui::StrokeKind::Inside,
        );
    }
    painter.text(
        pos2(sx + sw * 0.5, cy),
        Align2::CENTER_CENTER,
        format!("δ={thk_mm:.1}"),
        FontId::proportional(10.0),
        theme::TEXT_PRIMARY,
    );

    draw_dim_h(painter, cx - r_out, cx + r_out, cy + r_out + 14.0);
    painter.text(
        pos2(rect.center().x, cy + r_out + 26.0),
        Align2::CENTER_CENTER,
        format!("ID {inner_d_mm:.0} / OD {outer_d_mm:.0} mm"),
        FontId::proportional(10.8),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("垫片：{material}"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );
}

/// 绘制 GB/T 151 固定管板工程双视图（布管圆孔阵 + 管板剖面）
pub fn draw_tubesheet_diagram(
    painter: &Painter,
    rect: Rect,
    outer_d_mm: f64,
    thk_mm: f64,
    tube_od_mm: f64,
    pitch_mm: f64,
    hole_count: u32,
) {
    draw_canvas(painter, rect);

    let cy = rect.center().y - 6.0;
    let cx = rect.left() + rect.width() * 0.34;
    let r = (rect.width().min(rect.height()) * 0.28).clamp(30.0, 52.0);

    painter.circle_filled(pos2(cx, cy), r, WALL_FILL);
    painter.circle_stroke(pos2(cx, cy), r, Stroke::new(2.0, theme::GH_TEAL));
    draw_centerline(painter, pos2(cx - r - 8.0, cy), pos2(cx + r + 8.0, cy));
    draw_centerline(painter, pos2(cx, cy - r - 8.0), pos2(cx, cy + r + 8.0));

    // 正三角形阵列小管孔
    let step = (r * 0.25).max(8.5);
    for row in -2_i32..=2 {
        let x_shift = if row.rem_euclid(2) != 0 {
            step * 0.5
        } else {
            0.0
        };
        for col in -2_i32..=2 {
            let hx = cx + col as f32 * step + x_shift;
            let hy = cy + row as f32 * step * 0.866;
            if (hx - cx).hypot(hy - cy) < r * 0.72 {
                painter.circle_stroke(pos2(hx, hy), 2.5, Stroke::new(1.0, theme::ACCENT_BLUE));
            }
        }
    }

    // 右侧管板厚板剖面 + 穿插换热管
    let px = rect.right() - 56.0;
    let pw = 16.0_f32;
    let ts_rect = Rect::from_min_max(pos2(px, cy - r), pos2(px + pw, cy + r));
    painter.rect_filled(ts_rect, 0.0, WALL_FILL);
    painter.rect_stroke(
        ts_rect,
        0.0,
        Stroke::new(2.0, theme::GH_TEAL),
        egui::StrokeKind::Inside,
    );
    for dy in [-r * 0.52, 0.0, r * 0.52] {
        painter.line_segment(
            [pos2(px - 12.0, cy + dy), pos2(px + pw + 18.0, cy + dy)],
            Stroke::new(1.5, STEEL_BLUE),
        );
    }

    draw_dim_h(painter, px, px + pw, cy - r - 10.0);
    painter.text(
        pos2(px + pw * 0.5, cy - r - 19.0),
        Align2::CENTER_CENTER,
        format!("δ={thk_mm:.0}"),
        FontId::proportional(10.0),
        theme::TEXT_PRIMARY,
    );

    painter.text(
        pos2(rect.center().x, cy + r + 18.0),
        Align2::CENTER_CENTER,
        format!("ΦDo={outer_d_mm:.0} · {hole_count}孔 (Φ{tube_od_mm:.0}/P{pitch_mm:.0})"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );
}

/// 绘制 GB/T 150.3 平盖封头工程剖面图
pub fn draw_flat_cover_diagram(
    painter: &Painter,
    rect: Rect,
    outer_d_mm: f64,
    thk_mm: f64,
    ref_weld_t_mm: f64,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x;
    let cy = rect.center().y - 4.0;
    let half_h = (rect.height() * 0.31).clamp(32.0, 52.0);
    let plate_w = (thk_mm as f32 * 0.35).clamp(14.0, 26.0);
    let stub_l = 38.0_f32;

    // 左侧连接圆筒体短段
    let teal = Stroke::new(2.0, theme::GH_TEAL);
    let inner_st = Stroke::new(1.3, theme::ACCENT_BLUE);
    let x_weld = cx + 10.0;
    painter.line_segment(
        [
            pos2(x_weld - stub_l, cy - half_h),
            pos2(x_weld, cy - half_h),
        ],
        teal,
    );
    painter.line_segment(
        [
            pos2(x_weld - stub_l, cy + half_h),
            pos2(x_weld, cy + half_h),
        ],
        teal,
    );
    painter.line_segment(
        [
            pos2(x_weld - stub_l, cy - half_h + 6.0),
            pos2(x_weld, cy - half_h + 6.0),
        ],
        inner_st,
    );
    painter.line_segment(
        [
            pos2(x_weld - stub_l, cy + half_h - 6.0),
            pos2(x_weld, cy + half_h - 6.0),
        ],
        inner_st,
    );

    // 右侧焊接平盖厚板
    let plate_r = Rect::from_min_max(
        pos2(x_weld, cy - half_h - 3.0),
        pos2(x_weld + plate_w, cy + half_h + 3.0),
    );
    painter.rect_filled(plate_r, 0.0, WALL_FILL);
    painter.rect_stroke(plate_r, 0.0, teal, egui::StrokeKind::Inside);

    draw_centerline(
        painter,
        pos2(x_weld - stub_l - 10.0, cy),
        pos2(x_weld + plate_w + 14.0, cy),
    );

    draw_dim_h(painter, x_weld, x_weld + plate_w, cy - half_h - 14.0);
    painter.text(
        pos2(x_weld + plate_w * 0.5, cy - half_h - 24.0),
        Align2::CENTER_CENTER,
        format!("δn={thk_mm:.0}"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );

    let dim_x = x_weld + plate_w + 16.0;
    draw_dim_v(painter, dim_x, cy - half_h - 3.0, cy + half_h + 3.0);
    painter.text(
        pos2(dim_x + 4.0, cy),
        Align2::LEFT_CENTER,
        format!("Do\n{outer_d_mm:.0}"),
        FontId::proportional(10.0),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() - 14.0),
        Align2::CENTER_CENTER,
        format!("焊接计厚 ≥ {ref_weld_t_mm:.1} mm"),
        FontId::proportional(10.5),
        STEEL_BLUE,
    );
}

/// 绘制 NB/T 47065.3 立式耳式支座侧视（A/B/C 分型）与底板避孔俯视双视图
#[allow(clippy::too_many_arguments)]
pub fn draw_lug_support_diagram(
    painter: &Painter,
    rect: Rect,
    count: u32,
    start_angle_deg: f64,
    slotted_hole: bool,
    model_code: &str,
    max_load_kn: f64,
) {
    draw_canvas(painter, rect);

    let is_type_b = model_code.starts_with('B') || model_code.contains("B型");
    let has_cap = model_code.contains('6')
        || model_code.contains('7')
        || model_code.contains('8')
        || is_type_b;
    let cy = rect.center().y;
    let wall_x = rect.left() + 34.0;
    let teal = Stroke::new(1.9, theme::GH_TEAL);
    let blue_st = Stroke::new(1.2, theme::ACCENT_BLUE);
    let steel_st = Stroke::new(1.4, STEEL_BLUE);

    // 左侧筒壁与弧形补强垫板（L3×B3×δ3）
    painter.line_segment([pos2(wall_x, cy - 52.0), pos2(wall_x, cy + 52.0)], teal);
    let pad = Rect::from_min_max(pos2(wall_x, cy - 38.0), pos2(wall_x + 5.0, cy + 38.0));
    painter.rect_filled(pad, 0.0, WALL_FILL);
    painter.rect_stroke(pad, 0.0, blue_st, egui::StrokeKind::Inside);

    // B 型保温退让指示（壳壁外 15~22px 虚线标识保温包络）
    let ins_gap = if is_type_b { 16.0_f32 } else { 0.0_f32 };
    if is_type_b {
        draw_centerline(
            painter,
            pos2(wall_x + 5.0 + ins_gap, cy - 48.0),
            pos2(wall_x + 5.0 + ins_gap, cy + 48.0),
        );
    }

    // 斜切梯形双立筋 + 水平底板 + 全宽横盖板
    let base_y = cy + 22.0;
    let rib_top_y = cy - 28.0;
    let base_x0 = wall_x + 5.0 + ins_gap;
    let base_w = if is_type_b { 34.0_f32 } else { 42.0_f32 };
    let base_x1 = base_x0 + base_w;
    let rib_pts = vec![
        pos2(wall_x + 5.0, rib_top_y),
        pos2(wall_x + 5.0 + ins_gap + 10.0, rib_top_y),
        pos2(base_x1 - 3.0, base_y),
        pos2(wall_x + 5.0, base_y),
    ];
    painter.add(Shape::convex_polygon(
        rib_pts.clone(),
        WALL_FILL,
        Stroke::NONE,
    ));
    painter.add(Shape::closed_line(rib_pts, teal));

    let base_r = Rect::from_min_max(pos2(base_x0, base_y), pos2(base_x1, base_y + 7.0));
    painter.rect_filled(base_r, 0.0, WALL_FILL);
    painter.rect_stroke(base_r, 0.0, teal, egui::StrokeKind::Inside);

    if has_cap {
        let cap_r = Rect::from_min_max(
            pos2(wall_x + 5.0, rib_top_y - 4.0),
            pos2(wall_x + 5.0 + ins_gap + 12.0, rib_top_y),
        );
        painter.rect_filled(
            cap_r,
            0.0,
            Color32::from_rgba_premultiplied(58, 110, 165, 65),
        );
        painter.rect_stroke(cap_r, 0.0, steel_st, egui::StrokeKind::Inside);
    }

    // 右侧俯视：底板 + 两对称立筋(±e/2) + 中间留空地脚孔（圆/长圆）
    let top_cx = rect.right() - 46.0;
    let top_r = Rect::from_center_size(pos2(top_cx, cy - 2.0), egui::vec2(52.0, 44.0));
    painter.rect_filled(top_r, 2.0, WALL_FILL);
    painter.rect_stroke(top_r, 2.0, teal, egui::StrokeKind::Inside);
    for dy in [-13.0_f32, 13.0_f32] {
        let rib_proj = Rect::from_min_max(
            pos2(top_r.left() + 2.0, top_r.center().y + dy - 2.5),
            pos2(top_r.right() - 6.0, top_r.center().y + dy + 2.5),
        );
        painter.rect_filled(
            rib_proj,
            0.0,
            Color32::from_rgba_premultiplied(58, 110, 165, 85),
        );
        painter.rect_stroke(rib_proj, 0.0, steel_st, egui::StrokeKind::Inside);
    }
    draw_centerline(
        painter,
        pos2(top_r.left() - 6.0, top_r.center().y),
        pos2(top_r.right() + 6.0, top_r.center().y),
    );
    if slotted_hole {
        let slot = Rect::from_center_size(top_r.center(), egui::vec2(19.0, 9.0));
        painter.rect_stroke(slot, 4.5, blue_st, egui::StrokeKind::Inside);
    } else {
        painter.circle_stroke(top_r.center(), 5.5, blue_st);
    }

    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("{model_code} · ×{count} ({max_load_kn:.0}kN)"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() - 14.0),
        Align2::CENTER_CENTER,
        format!(
            "起始{start_angle_deg:.0}° · {} · {}",
            if is_type_b {
                "B型保温退让"
            } else {
                "标准斜切双筋"
            },
            if slotted_hole {
                "长圆孔"
            } else {
                "圆孔避筋"
            },
        ),
        FontId::proportional(9.8),
        STEEL_BLUE,
    );
}

/// 绘制 GB/T 150.3 外压加强圈截面工程图（扁钢 / 角钢 / 槽钢 / 工字钢，内外侧自适应）
#[allow(clippy::too_many_arguments)]
pub fn draw_stiffener_ring_diagram(
    painter: &Painter,
    rect: Rect,
    profile_kind: &str,
    section_model: &str,
    height_mm: f64,
    thk_mm: f64,
    outer_d_mm: f64,
    on_inside: bool,
    inertia_cm4: f64,
) {
    draw_canvas(painter, rect);

    let cy = rect.center().y + 2.0;
    let wall_cx = if on_inside {
        rect.center().x + 28.0
    } else {
        rect.center().x - 28.0
    };
    let wall_r = Rect::from_center_size(pos2(wall_cx, cy), egui::vec2(10.0, 96.0));
    let teal = Stroke::new(2.0, theme::GH_TEAL);
    painter.rect_filled(wall_r, 0.0, WALL_FILL);
    painter.rect_stroke(wall_r, 0.0, teal, egui::StrokeKind::Inside);

    let dir = if on_inside { -1.0_f32 } else { 1.0_f32 };
    let base_x = if on_inside {
        wall_r.left()
    } else {
        wall_r.right()
    };
    let web_len = 52.0_f32;
    let web_t = 7.0_f32;
    let flg_h = 26.0_f32;
    let x_tip = base_x + dir * web_len;
    let (xa, xb) = if base_x <= x_tip {
        (base_x, x_tip)
    } else {
        (x_tip, base_x)
    };

    // 按型钢类型绘制剖面
    let fill = Color32::from_rgba_premultiplied(58, 110, 165, 42);
    if profile_kind == "扁钢" || profile_kind.trim().is_empty() {
        let r = Rect::from_min_max(pos2(xa, cy - web_t * 0.5), pos2(xb, cy + web_t * 0.5));
        painter.rect_filled(r, 0.0, fill);
        painter.rect_stroke(
            r,
            0.0,
            Stroke::new(1.8, theme::ACCENT_BLUE),
            egui::StrokeKind::Inside,
        );
    } else if profile_kind == "等边角钢" || profile_kind == "槽钢" {
        let web = Rect::from_min_max(pos2(xa, cy - web_t * 0.5), pos2(xb, cy + web_t * 0.5));
        let flg_x0 = if dir > 0.0 { xb - web_t } else { xa };
        let flg_x1 = if dir > 0.0 { xb } else { xa + web_t };
        let flg = Rect::from_min_max(
            pos2(flg_x0, cy - flg_h * 0.65),
            pos2(flg_x1, cy + web_t * 0.5),
        );
        painter.rect_filled(web, 0.0, fill);
        painter.rect_filled(flg, 0.0, fill);
        painter.rect_stroke(
            web,
            0.0,
            Stroke::new(1.6, theme::ACCENT_BLUE),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            flg,
            0.0,
            Stroke::new(1.6, theme::ACCENT_BLUE),
            egui::StrokeKind::Inside,
        );
    } else {
        // 工字钢截面
        let web = Rect::from_min_max(pos2(xa, cy - web_t * 0.5), pos2(xb, cy + web_t * 0.5));
        let flg_x0 = if dir > 0.0 { xb - web_t } else { xa };
        let flg_x1 = if dir > 0.0 { xb } else { xa + web_t };
        let flg = Rect::from_min_max(
            pos2(flg_x0, cy - flg_h * 0.5),
            pos2(flg_x1, cy + flg_h * 0.5),
        );
        painter.rect_filled(web, 0.0, fill);
        painter.rect_filled(flg, 0.0, fill);
        painter.rect_stroke(
            web,
            0.0,
            Stroke::new(1.6, theme::ACCENT_BLUE),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            flg,
            0.0,
            Stroke::new(1.6, theme::ACCENT_BLUE),
            egui::StrokeKind::Inside,
        );
    }

    draw_centerline(
        painter,
        pos2(rect.left() + 12.0, cy),
        pos2(rect.right() - 12.0, cy),
    );
    draw_dim_h(painter, xa, xb, cy + 28.0);
    painter.text(
        pos2((xa + xb) * 0.5, cy + 39.0),
        Align2::CENTER_CENTER,
        format!("h={height_mm:.0} × δ={thk_mm:.1}"),
        FontId::proportional(10.2),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "{profile_kind} {section_model} ({})",
            if on_inside { "内侧" } else { "外侧" }
        ),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() - 12.0),
        Align2::CENTER_CENTER,
        format!("Ix = {inertia_cm4:.1} cm⁴ · D外 = {outer_d_mm:.0}"),
        FontId::proportional(10.2),
        STEEL_BLUE,
    );
}
