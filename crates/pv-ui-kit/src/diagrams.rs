//! 三段式参数对话框右侧高惠标志性蓝色工程示意图绘制器（1:1 复刻手册第 9 页）

use crate::theme;
use egui::{Align2, Color32, FontId, Painter, Rect, Stroke, pos2};

/// 绘制标准 2:1 椭圆封头工程剖面图（带 `δn / T.L. / h / Di` 精确引出标注）
pub fn draw_elliptical_head_diagram(
    painter: &Painter,
    rect: Rect,
    di_mm: f64,
    thk_mm: f64,
    h_mm: f64,
) {
    painter.rect_filled(rect, 3.0, Color32::WHITE);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, theme::BORDER_LIGHT), egui::StrokeKind::Inside);

    let cx = rect.center().x;
    let base_y = rect.bottom() - 48.0;
    let rx = (rect.width() * 0.36).min(115.0);
    let ry = rx * 0.5;
    let straight = 18.0_f32;
    let tl_y = base_y - straight;

    let blue_thick = Stroke::new(2.0, theme::GH_TEAL);
    let dim_stroke = Stroke::new(1.0, Color32::from_rgb(55, 65, 81));

    // 绘制椭圆弧轮廓（内外两层）
    let segs = 32;
    for offset in [0.0_f32, 6.0_f32] {
        let mut pts = Vec::with_capacity(segs + 3);
        pts.push(pos2(cx - rx + offset, base_y));
        pts.push(pos2(cx - rx + offset, tl_y));
        for i in 0..=segs {
            let a = std::f32::consts::PI * (1.0 - i as f32 / segs as f32);
            pts.push(pos2(
                cx + (rx - offset) * a.cos(),
                tl_y - (ry - offset * 0.7) * a.sin(),
            ));
        }
        pts.push(pos2(cx + rx - offset, base_y));
        painter.add(egui::Shape::line(pts, blue_thick));
    }

    // T.L. 切线与底边
    painter.line_segment([pos2(cx - rx - 14.0, tl_y), pos2(cx + rx + 26.0, tl_y)], dim_stroke);
    painter.line_segment([pos2(cx - rx, base_y), pos2(cx + rx + 26.0, base_y)], dim_stroke);
    painter.text(
        pos2(cx + rx * 0.55, tl_y - 10.0),
        Align2::CENTER_CENTER,
        "T.L.",
        FontId::proportional(13.0),
        theme::TEXT_PRIMARY,
    );

    // 中心线
    painter.line_segment(
        [pos2(cx, tl_y - ry - 12.0), pos2(cx, base_y + 24.0)],
        Stroke::new(0.9, Color32::from_rgb(180, 72, 72)),
    );

    // Di 尺寸线
    let dim_y = base_y + 18.0;
    painter.line_segment([pos2(cx - rx, dim_y), pos2(cx + rx, dim_y)], dim_stroke);
    painter.text(
        pos2(cx, dim_y + 12.0),
        Align2::CENTER_CENTER,
        format!("Di = {di_mm:.0} mm"),
        FontId::proportional(12.0),
        theme::ACCENT_DARK,
    );

    // h 直边高度标注
    painter.text(
        pos2(cx + rx + 24.0, (tl_y + base_y) * 0.5),
        Align2::LEFT_CENTER,
        format!("h={h_mm:.0}"),
        FontId::proportional(11.0),
        theme::TEXT_PRIMARY,
    );

    // δn 壁厚标注
    painter.text(
        pos2(cx - rx + 12.0, tl_y - ry * 0.72),
        Align2::LEFT_CENTER,
        format!("δn={thk_mm:.1}"),
        FontId::proportional(12.0),
        theme::TEXT_PRIMARY,
    );
}

/// 绘制标准圆筒体工程剖面图（Di / δn / L）
pub fn draw_cylinder_diagram(painter: &Painter, rect: Rect, di_mm: f64, thk_mm: f64, l_mm: f64) {
    painter.rect_filled(rect, 3.0, Color32::WHITE);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, theme::BORDER_LIGHT), egui::StrokeKind::Inside);

    let box_r = Rect::from_center_size(
        pos2(rect.center().x, rect.center().y - 6.0),
        egui::vec2((rect.width() * 0.56).min(155.0), (rect.height() * 0.44).min(86.0)),
    );
    let wall = Stroke::new(2.0, theme::GH_TEAL);
    painter.rect_stroke(box_r, 0.0, wall, egui::StrokeKind::Inside);
    painter.rect_stroke(box_r.shrink(5.0), 0.0, Stroke::new(1.3, theme::ACCENT_BLUE), egui::StrokeKind::Inside);

    // 中心轴线
    painter.line_segment(
        [pos2(box_r.left() - 16.0, box_r.center().y), pos2(box_r.right() + 16.0, box_r.center().y)],
        Stroke::new(0.9, Color32::from_rgb(180, 72, 72)),
    );

    painter.text(
        pos2(box_r.center().x, box_r.bottom() + 16.0),
        Align2::CENTER_CENTER,
        format!("L = {l_mm:.0} mm"),
        FontId::proportional(12.0),
        theme::ACCENT_DARK,
    );
    painter.text(
        pos2(box_r.right() + 14.0, box_r.center().y),
        Align2::LEFT_CENTER,
        format!("Di\n{di_mm:.0}"),
        FontId::proportional(11.0),
        theme::TEXT_PRIMARY,
    );
    painter.text(
        pos2(box_r.center().x, box_r.top() - 14.0),
        Align2::CENTER_CENTER,
        format!("壁厚 δn = {thk_mm:.1} mm"),
        FontId::proportional(11.5),
        theme::TEXT_PRIMARY,
    );
}

/// 绘制通用接管/锥壳/法兰工程示意图
pub fn draw_generic_part_diagram(painter: &Painter, rect: Rect, title: &str, lines: &[String]) {
    painter.rect_filled(rect, 3.0, Color32::WHITE);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, theme::BORDER_LIGHT), egui::StrokeKind::Inside);

    let cx = rect.center().x;
    let cy = rect.center().y - 12.0;
    let r = (rect.width().min(rect.height()) * 0.28).min(56.0);
    painter.circle_stroke(pos2(cx, cy), r, Stroke::new(2.0, theme::GH_TEAL));
    painter.circle_stroke(pos2(cx, cy), r * 0.65, Stroke::new(1.4, theme::ACCENT_BLUE));
    painter.line_segment(
        [pos2(cx - r - 14.0, cy), pos2(cx + r + 14.0, cy)],
        Stroke::new(0.9, Color32::from_rgb(180, 72, 72)),
    );
    painter.line_segment(
        [pos2(cx, cy - r - 14.0), pos2(cx, cy + r + 14.0)],
        Stroke::new(0.9, Color32::from_rgb(180, 72, 72)),
    );
    painter.text(
        pos2(rect.left() + 10.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.0),
        theme::ACCENT_DARK,
    );
    for (i, line) in lines.iter().enumerate() {
        painter.text(
            pos2(cx, rect.bottom() - 34.0 + i as f32 * 14.0),
            Align2::CENTER_CENTER,
            line,
            FontId::proportional(11.0),
            theme::TEXT_SECONDARY,
        );
    }
}
