//! 附属件工程示意图绘制（接管、鞍座、支腿、吊耳、视镜、塔内件、通用摘要图）

use super::{
    DIM_DARK, STEEL_BLUE, WALL_FILL, draw_canvas, draw_centerline, draw_dim_h, draw_dim_v,
};
use crate::theme;
use egui::{Align2, Color32, FontId, Painter, Rect, Shape, Stroke, pos2};

/// 绘制工艺接管 / 法兰人孔工程剖面图（壳体弧 + 接管颈 + 法兰 + 可选补强圈 + DN/H/方位角）
#[allow(clippy::too_many_arguments)]
pub fn draw_nozzle_diagram(
    painter: &Painter,
    rect: Rect,
    name: &str,
    dn_mm: f64,
    proj_mm: f64,
    angle_deg: f64,
    has_repad: bool,
    is_manhole: bool,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x - 8.0;
    let shell_top_y = rect.bottom() - 40.0;
    let flg_y = rect.top() + 34.0;
    let noz_half_w = if is_manhole { 24.0_f32 } else { 15.0_f32 };
    let flg_half_w = noz_half_w + 14.0;
    let flg_h = 8.0_f32;
    let wall = 3.5_f32;

    let teal_st = Stroke::new(2.0, theme::GH_TEAL);
    let blue_st = Stroke::new(1.3, theme::ACCENT_BLUE);

    // 底部容器壳体弧段（双层壁）
    let arc_w = (rect.width() * 0.40).min(78.0);
    for (idx, dy) in [0.0_f32, 6.0_f32].into_iter().enumerate() {
        let mut pts = Vec::with_capacity(25);
        for i in 0..=24 {
            let u = -1.0 + 2.0 * (i as f32 / 24.0);
            let x = cx + u * arc_w;
            let y = shell_top_y + dy + u * u * 16.0;
            pts.push(pos2(x, y));
        }
        painter.add(Shape::line(pts, if idx == 0 { teal_st } else { blue_st }));
    }

    // 补强圈（如启用）
    if has_repad {
        let rp_w = noz_half_w + 15.0;
        let rp_rect = Rect::from_min_max(
            pos2(cx - rp_w, shell_top_y - 5.0),
            pos2(cx + rp_w, shell_top_y + 1.5),
        );
        painter.rect_filled(
            rp_rect,
            1.0,
            Color32::from_rgba_premultiplied(58, 110, 165, 55),
        );
        painter.rect_stroke(
            rp_rect,
            1.0,
            Stroke::new(1.4, STEEL_BLUE),
            egui::StrokeKind::Inside,
        );
    }

    // 接管直管段（壁厚填充 + 内外轮廓）
    let neck_r = Rect::from_min_max(
        pos2(cx - noz_half_w, flg_y + flg_h),
        pos2(cx + noz_half_w, shell_top_y + 2.0),
    );
    painter.rect_filled(neck_r, 0.0, WALL_FILL);
    painter.rect_filled(
        Rect::from_min_max(
            pos2(cx - noz_half_w + wall, flg_y + flg_h),
            pos2(cx + noz_half_w - wall, shell_top_y + 2.0),
        ),
        0.0,
        Color32::WHITE,
    );
    painter.line_segment(
        [
            pos2(cx - noz_half_w, flg_y + flg_h),
            pos2(cx - noz_half_w, shell_top_y + 2.0),
        ],
        teal_st,
    );
    painter.line_segment(
        [
            pos2(cx + noz_half_w, flg_y + flg_h),
            pos2(cx + noz_half_w, shell_top_y + 2.0),
        ],
        teal_st,
    );
    painter.line_segment(
        [
            pos2(cx - noz_half_w + wall, flg_y + flg_h),
            pos2(cx - noz_half_w + wall, shell_top_y + 2.0),
        ],
        blue_st,
    );
    painter.line_segment(
        [
            pos2(cx + noz_half_w - wall, flg_y + flg_h),
            pos2(cx + noz_half_w - wall, shell_top_y + 2.0),
        ],
        blue_st,
    );

    // 顶部接管法兰（人孔额外绘制盲盖）
    let flg_rect = Rect::from_min_max(
        pos2(cx - flg_half_w, flg_y),
        pos2(cx + flg_half_w, flg_y + flg_h),
    );
    painter.rect_filled(flg_rect, 1.0, WALL_FILL);
    painter.rect_stroke(flg_rect, 1.0, teal_st, egui::StrokeKind::Inside);
    if is_manhole {
        let cap_rect = Rect::from_min_max(
            pos2(cx - flg_half_w, flg_y - 6.0),
            pos2(cx + flg_half_w, flg_y),
        );
        painter.rect_filled(
            cap_rect,
            1.0,
            Color32::from_rgba_premultiplied(58, 110, 165, 42),
        );
        painter.rect_stroke(
            cap_rect,
            1.0,
            Stroke::new(1.5, STEEL_BLUE),
            egui::StrokeKind::Inside,
        );
    }

    // 接管中心轴线
    draw_centerline(
        painter,
        pos2(cx, flg_y - 12.0),
        pos2(cx, shell_top_y + 22.0),
    );

    // DN 宽度标注
    let dn_y = flg_y - if is_manhole { 14.0 } else { 9.0 };
    draw_dim_h(painter, cx - noz_half_w, cx + noz_half_w, dn_y);
    painter.text(
        pos2(cx, dn_y - 9.0),
        Align2::CENTER_CENTER,
        format!("DN{dn_mm:.0}"),
        FontId::proportional(11.0),
        theme::ACCENT_DARK,
    );

    // 右侧外伸高度 H 尺寸
    let dim_x = cx + flg_half_w + 10.0;
    draw_dim_v(painter, dim_x, flg_y, shell_top_y + 12.0);
    painter.text(
        pos2(dim_x + 4.0, (flg_y + shell_top_y) * 0.5),
        Align2::LEFT_CENTER,
        format!("H={proj_mm:.0}"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );

    // 左上角位号与方位角
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("{name}  {angle_deg:.0}°"),
        FontId::proportional(11.0),
        theme::ACCENT_DARK,
    );
    if has_repad {
        painter.text(
            pos2(rect.left() + 8.0, rect.bottom() - 12.0),
            Align2::LEFT_CENTER,
            "含补强圈",
            FontId::proportional(10.0),
            STEEL_BLUE,
        );
    }
}

/// 绘制卧式容器鞍座工程剖面图（筒体圆 + 包角 θ + 腹板/筋板/底板 + 中心高 H / 底板宽 b）
pub fn draw_saddle_diagram(
    painter: &Painter,
    rect: Rect,
    parent_di_mm: f64,
    center_h_mm: f64,
    wrap_angle_deg: f64,
    width_mm: f64,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x - 10.0;
    let r = (rect.height() * 0.25).clamp(28.0, 42.0);
    let cy = rect.top() + 20.0 + r;
    let base_y = rect.bottom() - 28.0;

    let teal_st = Stroke::new(2.0, theme::GH_TEAL);
    let blue_st = Stroke::new(1.3, theme::ACCENT_BLUE);
    let steel_st = Stroke::new(1.6, STEEL_BLUE);

    // 筒体双圆截面
    painter.circle_stroke(pos2(cx, cy), r, teal_st);
    painter.circle_stroke(pos2(cx, cy), r - 4.0, blue_st);

    // 包角 θ 弧段与鞍座腹板/底板
    let half_ang = (wrap_angle_deg.clamp(90.0, 165.0) * 0.5).to_radians() as f32;
    let x_l = cx - r * half_ang.sin();
    let x_r = cx + r * half_ang.sin();
    let y_arc = cy + r * half_ang.cos();
    let base_half = (r * 0.92).max(x_r - cx);

    // 鞍座腹板剖面斜线填充与轮廓
    let web_poly = vec![
        pos2(x_l, y_arc),
        pos2(x_r, y_arc),
        pos2(cx + base_half, base_y - 5.0),
        pos2(cx - base_half, base_y - 5.0),
    ];
    let pal = super::DiagramPalette::current();
    super::primitives::draw_section_hatch_polygon(painter, &web_poly, 6.0, false, &pal);
    painter.line_segment(
        [pos2(x_l, y_arc), pos2(cx - base_half + 4.0, base_y - 5.0)],
        steel_st,
    );
    painter.line_segment(
        [pos2(x_r, y_arc), pos2(cx + base_half - 4.0, base_y - 5.0)],
        steel_st,
    );
    super::primitives::draw_weld_fillet(painter, pos2(x_l, y_arc), -4.0, 4.0, &pal);
    super::primitives::draw_weld_fillet(painter, pos2(x_r, y_arc), 4.0, 4.0, &pal);

    // 筋板竖线
    for fx in [-0.45_f32, 0.0, 0.45] {
        let rx_p = cx + base_half * fx;
        let top_rib = cy + (r * r - (rx_p - cx) * (rx_p - cx)).max(0.0).sqrt();
        painter.line_segment(
            [pos2(rx_p, top_rib), pos2(rx_p, base_y - 5.0)],
            Stroke::new(1.0, STEEL_BLUE),
        );
    }

    // 底板
    let base_rect = Rect::from_min_max(
        pos2(cx - base_half, base_y - 5.0),
        pos2(cx + base_half, base_y),
    );
    painter.rect_filled(
        base_rect,
        0.5,
        Color32::from_rgba_premultiplied(58, 110, 165, 60),
    );
    painter.rect_stroke(base_rect, 0.5, steel_st, egui::StrokeKind::Inside);

    // 包角半径指示线 + 中心轴线
    let ang_st = Stroke::new(0.9, DIM_DARK);
    painter.line_segment([pos2(cx, cy), pos2(x_l, y_arc)], ang_st);
    painter.line_segment([pos2(cx, cy), pos2(x_r, y_arc)], ang_st);
    draw_centerline(painter, pos2(cx, cy - r - 8.0), pos2(cx, base_y + 8.0));
    draw_centerline(painter, pos2(cx - r - 10.0, cy), pos2(cx + r + 18.0, cy));

    // 包角文字
    painter.text(
        pos2(cx, cy + r * 0.48),
        Align2::CENTER_CENTER,
        format!("θ={wrap_angle_deg:.0}°"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );

    // 右侧中心高 H 尺寸线
    let dim_x = cx + r + 14.0;
    painter.line_segment(
        [pos2(cx + base_half, base_y), pos2(dim_x + 4.0, base_y)],
        ang_st,
    );
    draw_dim_v(painter, dim_x, cy, base_y);
    painter.text(
        pos2(dim_x + 4.0, (cy + base_y) * 0.5),
        Align2::LEFT_CENTER,
        format!("H={center_h_mm:.0}"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );

    // 底部底板宽与筒体内径标注
    painter.text(
        pos2(cx, base_y + 14.0),
        Align2::CENTER_CENTER,
        format!("Di={parent_di_mm:.0}  底板宽={width_mm:.0} mm"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );
}

/// 绘制立式腿式支座工程剖面图（筒体下段 + 下封头 + 对称支腿/补强垫板/地脚底板 + H 标注）
pub fn draw_support_leg_diagram(
    painter: &Painter,
    rect: Rect,
    leg_type_label: &str,
    count: u32,
    leg_height_mm: f64,
    section_size_mm: f64,
    has_repad: bool,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x - 10.0;
    let top_y = rect.top() + 24.0;
    let tl_y = top_y + 34.0;
    let head_ry = 22.0_f32;
    let shell_rx = (rect.width() * 0.27).clamp(40.0, 56.0);
    let base_y = rect.bottom() - 28.0;
    let leg_top_y = top_y + 16.0;
    let leg_w = 10.0_f32;

    let teal_st = Stroke::new(2.0, theme::GH_TEAL);
    let blue_st = Stroke::new(1.2, theme::ACCENT_BLUE);
    let steel_st = Stroke::new(1.5, STEEL_BLUE);

    // 筒体下段 + 底部椭圆封头轮廓
    let segs = 24;
    for (idx, off) in [0.0_f32, 4.0_f32].into_iter().enumerate() {
        let mut pts = Vec::with_capacity(segs + 3);
        pts.push(pos2(cx - shell_rx + off, top_y));
        pts.push(pos2(cx - shell_rx + off, tl_y));
        for i in 0..=segs {
            let a = std::f32::consts::PI * (1.0 - i as f32 / segs as f32);
            pts.push(pos2(
                cx + (shell_rx - off) * a.cos(),
                tl_y + (head_ry - off * 0.65) * a.sin(),
            ));
        }
        pts.push(pos2(cx + shell_rx - off, top_y));
        painter.add(Shape::line(pts, if idx == 0 { teal_st } else { blue_st }));
    }

    // 左右对称支腿立柱 + 补强垫板 + 底板
    for side in [-1.0_f32, 1.0_f32] {
        let wall_x = cx + side * shell_rx;
        if has_repad {
            let rp_x0 = if side < 0.0 { wall_x - 3.5 } else { wall_x };
            let rp_x1 = if side < 0.0 { wall_x } else { wall_x + 3.5 };
            let rp = Rect::from_min_max(pos2(rp_x0, leg_top_y - 4.0), pos2(rp_x1, tl_y + 4.0));
            painter.rect_filled(rp, 0.5, Color32::from_rgba_premultiplied(58, 110, 165, 70));
            painter.rect_stroke(rp, 0.5, steel_st, egui::StrokeKind::Inside);
        }
        let leg_x0 = if side < 0.0 {
            wall_x - leg_w - 2.0
        } else {
            wall_x + 2.0
        };
        let leg_x1 = leg_x0 + leg_w;
        let leg_r = Rect::from_min_max(pos2(leg_x0, leg_top_y), pos2(leg_x1, base_y - 5.0));
        painter.rect_filled(leg_r, 0.5, WALL_FILL);
        painter.rect_stroke(leg_r, 0.5, steel_st, egui::StrokeKind::Inside);

        // 支腿底板
        let foot_r =
            Rect::from_min_max(pos2(leg_x0 - 4.0, base_y - 5.0), pos2(leg_x1 + 4.0, base_y));
        painter.rect_filled(
            foot_r,
            0.5,
            Color32::from_rgba_premultiplied(58, 110, 165, 65),
        );
        painter.rect_stroke(foot_r, 0.5, steel_st, egui::StrokeKind::Inside);
    }

    // 地面线与中心轴线
    painter.line_segment(
        [
            pos2(cx - shell_rx - 22.0, base_y),
            pos2(cx + shell_rx + 24.0, base_y),
        ],
        Stroke::new(1.0, DIM_DARK),
    );
    draw_centerline(painter, pos2(cx, top_y - 8.0), pos2(cx, base_y + 8.0));

    // 右侧支腿高度 H 尺寸线
    let dim_x = cx + shell_rx + leg_w + 15.0;
    painter.line_segment(
        [
            pos2(cx + shell_rx + leg_w + 2.0, leg_top_y),
            pos2(dim_x + 4.0, leg_top_y),
        ],
        Stroke::new(0.8, DIM_DARK),
    );
    draw_dim_v(painter, dim_x, leg_top_y, base_y);
    painter.text(
        pos2(dim_x + 4.0, (leg_top_y + base_y) * 0.5),
        Align2::LEFT_CENTER,
        format!("H={leg_height_mm:.0}"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );

    // 底部与顶部规格摘要
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        if has_repad {
            "含壳体补强垫板"
        } else {
            "无补强垫板"
        },
        FontId::proportional(10.0),
        STEEL_BLUE,
    );
    painter.text(
        pos2(rect.center().x, base_y + 14.0),
        Align2::CENTER_CENTER,
        format!("{leg_type_label} ×{count}  型材 {section_size_mm:.0}"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );
}

/// 绘制吊耳 / 轴耳 / 顶板吊耳工程剖面图（SP 侧吊耳 / AX 轴耳 / TP 顶板吊耳）
pub fn draw_lifting_lug_diagram(
    painter: &Painter,
    rect: Rect,
    lug_code: &str,
    count: u32,
    rated_load_ton: f64,
    projection_mm: f64,
    start_angle_deg: f64,
) {
    draw_canvas(painter, rect);

    let teal_st = Stroke::new(2.0, theme::GH_TEAL);
    let blue_st = Stroke::new(1.2, theme::ACCENT_BLUE);
    let steel_st = Stroke::new(1.6, STEEL_BLUE);

    match lug_code {
        "TP" => {
            // 顶板吊耳：底部弧形封头 + 顶部带销孔圆头耳板
            let cx = rect.center().x - 6.0;
            let arc_y = rect.bottom() - 40.0;
            let arc_w = (rect.width() * 0.36).min(70.0);
            for (idx, dy) in [0.0_f32, 5.0_f32].into_iter().enumerate() {
                let mut pts = Vec::with_capacity(21);
                for i in 0..=20 {
                    let u = -1.0 + 2.0 * (i as f32 / 20.0);
                    pts.push(pos2(cx + u * arc_w, arc_y + dy + u * u * 14.0));
                }
                painter.add(Shape::line(pts, if idx == 0 { teal_st } else { blue_st }));
            }
            let ear_w = 22.0_f32;
            let ear_top = rect.top() + 36.0;
            let ear_r =
                Rect::from_min_max(pos2(cx - ear_w, ear_top), pos2(cx + ear_w, arc_y + 2.0));
            painter.rect_filled(ear_r, 12.0, WALL_FILL);
            painter.rect_stroke(ear_r, 12.0, steel_st, egui::StrokeKind::Inside);
            painter.circle_filled(pos2(cx, ear_top + 16.0), 7.0, Color32::WHITE);
            painter.circle_stroke(pos2(cx, ear_top + 16.0), 7.0, steel_st);
            draw_centerline(painter, pos2(cx, ear_top - 10.0), pos2(cx, arc_y + 20.0));
            draw_dim_v(painter, cx + ear_w + 14.0, ear_top, arc_y);
            painter.text(
                pos2(cx + ear_w + 18.0, (ear_top + arc_y) * 0.5),
                Align2::LEFT_CENTER,
                format!("L={projection_mm:.0}"),
                FontId::proportional(10.5),
                theme::TEXT_PRIMARY,
            );
        }
        "AX" => {
            // 轴耳：左侧竖直壳体壁 + 垫板 + 水平圆柱轴耳 + 端部挡板
            let wall_x = rect.left() + 52.0;
            let cy = rect.center().y;
            let top_y = rect.top() + 28.0;
            let bot_y = rect.bottom() - 34.0;
            painter.line_segment([pos2(wall_x, top_y), pos2(wall_x, bot_y)], teal_st);
            painter.line_segment(
                [pos2(wall_x - 5.0, top_y), pos2(wall_x - 5.0, bot_y)],
                blue_st,
            );

            let pad = Rect::from_min_max(pos2(wall_x, cy - 28.0), pos2(wall_x + 5.0, cy + 28.0));
            painter.rect_filled(pad, 0.5, Color32::from_rgba_premultiplied(58, 110, 165, 65));
            painter.rect_stroke(pad, 0.5, steel_st, egui::StrokeKind::Inside);

            let shaft_x1 = rect.right() - 36.0;
            let shaft =
                Rect::from_min_max(pos2(wall_x + 5.0, cy - 13.0), pos2(shaft_x1, cy + 13.0));
            painter.rect_filled(shaft, 1.0, WALL_FILL);
            painter.rect_stroke(shaft, 1.0, steel_st, egui::StrokeKind::Inside);

            // 端部挡板环
            let stop =
                Rect::from_min_max(pos2(shaft_x1, cy - 19.0), pos2(shaft_x1 + 6.0, cy + 19.0));
            painter.rect_filled(
                stop,
                1.0,
                Color32::from_rgba_premultiplied(58, 110, 165, 55),
            );
            painter.rect_stroke(stop, 1.0, steel_st, egui::StrokeKind::Inside);

            draw_centerline(painter, pos2(wall_x - 14.0, cy), pos2(shaft_x1 + 14.0, cy));
            draw_dim_h(painter, wall_x, shaft_x1 + 6.0, cy + 32.0);
            painter.text(
                pos2((wall_x + shaft_x1) * 0.5, cy + 43.0),
                Align2::CENTER_CENTER,
                format!("外伸 L = {projection_mm:.0} mm"),
                FontId::proportional(10.5),
                theme::ACCENT_DARK,
            );
        }
        _ => {
            // SP 侧壁板式吊耳（HG/T 21574-2018 图 6.0.1）：骑跨上封头切线 + 切向竖板 + 水平托板与中央立筋
            let wall_x = rect.left() + 44.0;
            let tang_y = rect.center().y + 12.0;
            let bot_y = rect.bottom() - 28.0;

            // 上封头弧 + 切线下筒体壁
            let mut shell_pts = Vec::with_capacity(14);
            shell_pts.push(pos2(wall_x, bot_y));
            shell_pts.push(pos2(wall_x, tang_y));
            for i in 1..=10 {
                let u = i as f32 / 10.0;
                let px = wall_x - u * u * 18.0;
                let py = tang_y - (u * 38.0);
                shell_pts.push(pos2(px, py));
            }
            painter.add(Shape::line(shell_pts, teal_st));
            draw_centerline(
                painter,
                pos2(wall_x - 24.0, tang_y),
                pos2(wall_x + 86.0, tang_y),
            );

            // 跨焊缝长垫板（上缘过切线，下贴筒壁）
            let pad = Rect::from_min_max(
                pos2(wall_x, tang_y - 24.0),
                pos2(wall_x + 5.0, tang_y + 26.0),
            );
            painter.rect_filled(pad, 0.5, Color32::from_rgba_premultiplied(58, 110, 165, 65));
            painter.rect_stroke(pad, 0.5, steel_st, egui::StrokeKind::Inside);

            // 切向竖立吊耳主板（贴切面投影成竖立厚度框 + 上方大圆孔虚影；下方加水平撑板与中央立筋）
            let main_x1 = wall_x + 28.0;
            let main_box = Rect::from_min_max(
                pos2(wall_x + 5.0, tang_y - 34.0),
                pos2(main_x1, tang_y + 12.0),
            );
            painter.rect_filled(main_box, 2.0, WALL_FILL);
            painter.rect_stroke(main_box, 2.0, steel_st, egui::StrokeKind::Inside);
            // 加强环Boss剖面（切向双凸台）
            let boss = Rect::from_min_max(
                pos2(wall_x + 9.0, tang_y - 25.0),
                pos2(main_x1 - 4.0, tang_y - 10.0),
            );
            painter.rect_stroke(boss, 1.0, blue_st, egui::StrokeKind::Inside);
            // 水平支撑托板 + 封头贴合中央斜立筋
            let hbrace = Rect::from_min_max(
                pos2(wall_x + 5.0, tang_y + 12.0),
                pos2(main_x1 - 2.0, tang_y + 17.0),
            );
            painter.rect_filled(hbrace, 0.0, WALL_FILL);
            painter.rect_stroke(hbrace, 0.0, steel_st, egui::StrokeKind::Inside);

            // 右侧切向正视图（示主吊耳板正圆头、焊环与Φd径向穿孔）
            let front_cx = rect.right() - 42.0;
            let front_cy = rect.center().y - 2.0;
            let plate = vec![
                pos2(front_cx - 17.0, front_cy + 26.0),
                pos2(front_cx - 14.0, front_cy - 10.0),
                pos2(front_cx, front_cy - 22.0),
                pos2(front_cx + 14.0, front_cy - 10.0),
                pos2(front_cx + 17.0, front_cy + 26.0),
            ];
            painter.add(Shape::convex_polygon(
                plate.clone(),
                WALL_FILL,
                Stroke::NONE,
            ));
            let mut outline = plate;
            outline.push(pos2(front_cx - 17.0, front_cy + 26.0));
            painter.add(Shape::line(outline, steel_st));
            let pin_c = pos2(front_cx, front_cy - 4.0);
            painter.circle_stroke(pin_c, 10.0, blue_st);
            painter.circle_filled(pin_c, 6.0, Color32::WHITE);
            painter.circle_stroke(pin_c, 6.0, steel_st);

            draw_dim_h(painter, wall_x, main_x1, bot_y - 4.0);
            painter.text(
                pos2(rect.center().x, bot_y + 10.0),
                Align2::CENTER_CENTER,
                format!("骑跨切线焊缝 · 外伸 L={projection_mm:.0}mm · 切向主板径向孔"),
                FontId::proportional(9.8),
                theme::ACCENT_DARK,
            );
        }
    }

    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("{lug_code} ×{count}  Q={rated_load_ton:.0}t  {start_angle_deg:.0}°"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );
}

/// 绘制压力容器视镜工程示意图（左侧剖面 + 右侧圆形/长圆形视窗正视图）
#[allow(clippy::too_many_arguments)]
pub fn draw_sight_glass_diagram(
    painter: &Painter,
    rect: Rect,
    is_oblong: bool,
    dn_mm: f64,
    slot_length_mm: f64,
    projection_mm: f64,
    angle_deg: f64,
    pn_mpa: f64,
) {
    draw_canvas(painter, rect);

    let teal_st = Stroke::new(1.8, theme::GH_TEAL);
    let blue_st = Stroke::new(1.2, theme::ACCENT_BLUE);
    let steel_st = Stroke::new(1.4, STEEL_BLUE);
    let glass_fill = Color32::from_rgba_premultiplied(92, 206, 232, 70);

    // 左侧：壳体接管视镜剖面示意
    let lx = rect.left() + rect.width() * 0.27;
    let shell_y = rect.bottom() - 36.0;
    let flg_y = rect.top() + 36.0;
    let neck_w = 13.0_f32;
    let flg_w = 24.0_f32;
    painter.line_segment(
        [pos2(lx - 32.0, shell_y), pos2(lx + 32.0, shell_y)],
        teal_st,
    );
    painter.line_segment(
        [
            pos2(lx - 32.0, shell_y + 4.5),
            pos2(lx + 32.0, shell_y + 4.5),
        ],
        blue_st,
    );
    let neck_r = Rect::from_min_max(pos2(lx - neck_w, flg_y + 8.0), pos2(lx + neck_w, shell_y));
    painter.rect_filled(neck_r, 0.0, WALL_FILL);
    painter.rect_stroke(neck_r, 0.0, teal_st, egui::StrokeKind::Inside);
    let flg_r = Rect::from_min_max(pos2(lx - flg_w, flg_y), pos2(lx + flg_w, flg_y + 8.0));
    painter.rect_filled(flg_r, 1.0, WALL_FILL);
    painter.rect_stroke(flg_r, 1.0, steel_st, egui::StrokeKind::Inside);
    // 视镜玻璃片
    let lens_r = Rect::from_min_max(
        pos2(lx - neck_w + 1.0, flg_y - 3.5),
        pos2(lx + neck_w - 1.0, flg_y),
    );
    painter.rect_filled(lens_r, 0.5, glass_fill);
    painter.rect_stroke(lens_r, 0.5, blue_st, egui::StrokeKind::Inside);
    draw_centerline(painter, pos2(lx, flg_y - 10.0), pos2(lx, shell_y + 12.0));
    painter.text(
        pos2(lx, shell_y + 18.0),
        Align2::CENTER_CENTER,
        format!("H={projection_mm:.0}"),
        FontId::proportional(10.0),
        theme::TEXT_PRIMARY,
    );

    // 右侧：视窗正视图（圆形 / 长圆形）
    let rx = rect.left() + rect.width() * 0.72;
    let cy = rect.center().y + 2.0;
    if is_oblong {
        let outer = Rect::from_center_size(pos2(rx, cy), egui::vec2(42.0, 82.0));
        let inner = outer.shrink(9.0);
        painter.rect_filled(outer, 21.0, WALL_FILL);
        painter.rect_stroke(outer, 21.0, teal_st, egui::StrokeKind::Inside);
        painter.rect_filled(inner, 12.0, glass_fill);
        painter.rect_stroke(inner, 12.0, blue_st, egui::StrokeKind::Inside);
        // 周边螺栓点
        for (bx, by) in [
            (-15.0, -24.0),
            (15.0, -24.0),
            (-15.0, 0.0),
            (15.0, 0.0),
            (-15.0, 24.0),
            (15.0, 24.0),
        ] {
            painter.circle_filled(pos2(rx + bx, cy + by), 2.0, STEEL_BLUE);
        }
        draw_centerline(
            painter,
            pos2(rx, outer.top() - 8.0),
            pos2(rx, outer.bottom() + 8.0),
        );
        draw_centerline(
            painter,
            pos2(outer.left() - 8.0, cy),
            pos2(outer.right() + 8.0, cy),
        );
        painter.text(
            pos2(rx, outer.bottom() + 14.0),
            Align2::CENTER_CENTER,
            format!("槽长 {slot_length_mm:.0}"),
            FontId::proportional(10.0),
            theme::ACCENT_DARK,
        );
    } else {
        let r_out = 30.0_f32;
        let r_in = 19.0_f32;
        painter.circle_filled(pos2(rx, cy), r_out, WALL_FILL);
        painter.circle_stroke(pos2(rx, cy), r_out, teal_st);
        painter.circle_filled(pos2(rx, cy), r_in, glass_fill);
        painter.circle_stroke(pos2(rx, cy), r_in, blue_st);
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::TAU / 8.0;
            painter.circle_filled(
                pos2(rx + 24.5 * a.cos(), cy + 24.5 * a.sin()),
                2.0,
                STEEL_BLUE,
            );
        }
        draw_centerline(
            painter,
            pos2(rx - r_out - 8.0, cy),
            pos2(rx + r_out + 8.0, cy),
        );
        draw_centerline(
            painter,
            pos2(rx, cy - r_out - 8.0),
            pos2(rx, cy + r_out + 8.0),
        );
        painter.text(
            pos2(rx, cy + r_out + 14.0),
            Align2::CENTER_CENTER,
            format!("圆形 DN{dn_mm:.0}"),
            FontId::proportional(10.0),
            theme::ACCENT_DARK,
        );
    }

    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("DN{dn_mm:.0} PN{pn_mpa:.1}  方位 {angle_deg:.0}°"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );
}

/// 绘制塔内件工程剖面图（TRAY 筛板塔盘 / PACK 规整填料床层 / DEMISTER 丝网除沫器）
pub fn draw_tower_internal_diagram(
    painter: &Painter,
    rect: Rect,
    kind_code: &str,
    layer_count: u32,
    tray_spacing_mm: f64,
    layer_thickness_mm: f64,
    diameter_mm: f64,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x - 10.0;
    let top_y = rect.top() + 26.0;
    let bot_y = rect.bottom() - 32.0;
    let half_w = (rect.width() * 0.28).clamp(40.0, 58.0);
    let wall = 4.0_f32;

    let teal_st = Stroke::new(2.0, theme::GH_TEAL);
    let blue_st = Stroke::new(1.2, theme::ACCENT_BLUE);
    let steel_st = Stroke::new(1.5, STEEL_BLUE);

    // 塔体双壁竖向剖面
    painter.line_segment(
        [pos2(cx - half_w, top_y), pos2(cx - half_w, bot_y)],
        teal_st,
    );
    painter.line_segment(
        [pos2(cx + half_w, top_y), pos2(cx + half_w, bot_y)],
        teal_st,
    );
    painter.line_segment(
        [
            pos2(cx - half_w + wall, top_y),
            pos2(cx - half_w + wall, bot_y),
        ],
        blue_st,
    );
    painter.line_segment(
        [
            pos2(cx + half_w - wall, top_y),
            pos2(cx + half_w - wall, bot_y),
        ],
        blue_st,
    );
    draw_centerline(painter, pos2(cx, top_y - 8.0), pos2(cx, bot_y + 8.0));

    let inner_l = cx - half_w + wall + 1.0;
    let inner_r = cx + half_w - wall - 1.0;

    match kind_code {
        "PACK" => {
            // 规整填料床层（斜交叉波纹网格）
            let beds = layer_count.clamp(1, 3) as usize;
            let avail_h = (bot_y - top_y - 14.0).max(40.0);
            let step = avail_h / beds as f32;
            let bed_h = (step * 0.62).clamp(18.0, 42.0);
            for i in 0..beds {
                let y0 = top_y + 8.0 + i as f32 * step;
                let y1 = y0 + bed_h;
                let br = Rect::from_min_max(pos2(inner_l, y0), pos2(inner_r, y1));
                painter.rect_filled(br, 0.0, WALL_FILL);
                painter.rect_stroke(br, 0.0, steel_st, egui::StrokeKind::Inside);
                // 交叉斜纹
                let n_diag = 5;
                for k in 0..n_diag {
                    let x = inner_l + (inner_r - inner_l) * (k as f32 / n_diag as f32);
                    let x_next = inner_l + (inner_r - inner_l) * ((k + 1) as f32 / n_diag as f32);
                    painter.line_segment(
                        [pos2(x, y0), pos2(x_next, y1)],
                        Stroke::new(0.8, STEEL_BLUE),
                    );
                    painter.line_segment(
                        [pos2(x_next, y0), pos2(x, y1)],
                        Stroke::new(0.8, STEEL_BLUE),
                    );
                }
            }
            let dim_x = cx + half_w + 10.0;
            draw_dim_v(painter, dim_x, top_y + 8.0, top_y + 8.0 + bed_h);
            painter.text(
                pos2(dim_x + 4.0, top_y + 8.0 + bed_h * 0.5),
                Align2::LEFT_CENTER,
                format!("h={layer_thickness_mm:.0}"),
                FontId::proportional(10.0),
                theme::TEXT_PRIMARY,
            );
        }
        "DEMISTER" => {
            // 丝网除沫器（细密金属丝网垫 + 上下格栅）
            let cy = (top_y + bot_y) * 0.5;
            let pad_h = 24.0_f32;
            let pr = Rect::from_min_max(
                pos2(inner_l, cy - pad_h * 0.5),
                pos2(inner_r, cy + pad_h * 0.5),
            );
            painter.rect_filled(pr, 0.0, Color32::from_rgba_premultiplied(16, 146, 168, 45));
            painter.rect_stroke(pr, 0.0, steel_st, egui::StrokeKind::Inside);
            for k in 1..10 {
                let x = inner_l + (inner_r - inner_l) * (k as f32 / 10.0);
                painter.line_segment(
                    [pos2(x, pr.top()), pos2(x, pr.bottom())],
                    Stroke::new(0.7, STEEL_BLUE),
                );
            }
            for row in 1..4 {
                let y = pr.top() + pad_h * (row as f32 / 4.0);
                painter.line_segment(
                    [pos2(inner_l, y), pos2(inner_r, y)],
                    Stroke::new(0.7, STEEL_BLUE),
                );
            }
            let dim_x = cx + half_w + 10.0;
            draw_dim_v(painter, dim_x, pr.top(), pr.bottom());
            painter.text(
                pos2(dim_x + 4.0, cy),
                Align2::LEFT_CENTER,
                format!("h={layer_thickness_mm:.0}"),
                FontId::proportional(10.0),
                theme::TEXT_PRIMARY,
            );
        }
        _ => {
            // 筛板/浮阀塔盘组（交替降液管 + 塔板间距标注）
            let vis = layer_count.clamp(2, 5) as usize;
            let avail_h = (bot_y - top_y - 20.0).max(40.0);
            let step = avail_h / (vis as f32);
            for i in 0..vis {
                let y = top_y + 14.0 + i as f32 * step;
                let left_dc = i % 2 == 0;
                let deck_l = if left_dc { inner_l + 12.0 } else { inner_l };
                let deck_r = if left_dc { inner_r } else { inner_r - 12.0 };
                painter.line_segment(
                    [pos2(deck_l, y), pos2(deck_r, y)],
                    Stroke::new(2.0, STEEL_BLUE),
                );
                // 降液管挡板
                let dc_x = if left_dc {
                    inner_l + 12.0
                } else {
                    inner_r - 12.0
                };
                painter.line_segment(
                    [pos2(dc_x, y - 4.0), pos2(dc_x, y + step * 0.65)],
                    Stroke::new(1.2, STEEL_BLUE),
                );
            }
            if vis >= 2 {
                let y0 = top_y + 14.0;
                let y1 = y0 + step;
                let dim_x = cx + half_w + 10.0;
                draw_dim_v(painter, dim_x, y0, y1);
                painter.text(
                    pos2(dim_x + 4.0, (y0 + y1) * 0.5),
                    Align2::LEFT_CENTER,
                    format!("Ht={tray_spacing_mm:.0}"),
                    FontId::proportional(10.0),
                    theme::TEXT_PRIMARY,
                );
            }
        }
    }

    // 底部直径标注 + 顶部层数
    draw_dim_h(painter, cx - half_w, cx + half_w, bot_y + 9.0);
    painter.text(
        pos2(cx, bot_y + 20.0),
        Align2::CENTER_CENTER,
        format!("Φ{diameter_mm:.0} mm"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("共 {layer_count} 层"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );
}
