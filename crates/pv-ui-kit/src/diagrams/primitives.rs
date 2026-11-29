//! VCAD 风格工程矢量图共享基元库（45° 剖面斜线填充、焊缝坡口、点划线轴线、字母代号标尺、密封面轮廓）

use crate::theme;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2};
use std::sync::atomic::{AtomicBool, Ordering};

/// 全局工程预览图黑底 CAD 模式开关（false=亮色蓝图白底，true=经典 CAD 暗黑底色）
static DARK_CAD_DIAGRAM_MODE: AtomicBool = AtomicBool::new(false);

/// 设置工程示意图暗黑 CAD 模式
pub fn set_dark_cad_diagram_mode(enabled: bool) {
    DARK_CAD_DIAGRAM_MODE.store(enabled, Ordering::Relaxed);
}

/// 查询当前工程示意图是否为经典暗黑 CAD 模式
#[must_use]
pub fn is_dark_cad_diagram_mode() -> bool {
    DARK_CAD_DIAGRAM_MODE.load(Ordering::Relaxed)
}

/// 工程矢量图统一调色板（兼容亮色工程蓝图与 VCAD 经典暗黑 CAD 视图）
#[derive(Debug, Clone, Copy)]
pub struct DiagramPalette {
    pub bg: Color32,
    pub border: Color32,
    pub primary_line: Color32,
    pub secondary_line: Color32,
    pub centerline: Color32,
    pub dim_line: Color32,
    pub text_main: Color32,
    pub text_accent: Color32,
    pub text_muted: Color32,
    pub hatch_line: Color32,
    pub section_fill: Color32,
    pub weld_fill: Color32,
    pub highlight_line: Color32,
}

impl DiagramPalette {
    /// 获取当前全局主题对应的工程图调色板
    #[must_use]
    pub fn current() -> Self {
        if is_dark_cad_diagram_mode() {
            Self::dark_cad()
        } else {
            Self::light_blueprint()
        }
    }

    /// 亮色蓝图白底（与桌面亮色 CAD UI 一体）
    #[must_use]
    pub fn light_blueprint() -> Self {
        Self {
            bg: Color32::WHITE,
            border: theme::BORDER_LIGHT,
            primary_line: theme::GH_TEAL,
            secondary_line: Color32::from_rgb(37, 99, 235),
            centerline: Color32::from_rgb(196, 56, 56),
            dim_line: Color32::from_rgb(65, 76, 92),
            text_main: Color32::from_rgb(31, 41, 55),
            text_accent: Color32::from_rgb(20, 83, 145),
            text_muted: Color32::from_rgb(95, 108, 124),
            hatch_line: Color32::from_rgba_premultiplied(45, 98, 155, 130),
            section_fill: Color32::from_rgba_premultiplied(219, 234, 254, 110),
            weld_fill: Color32::from_rgb(220, 68, 68),
            highlight_line: Color32::from_rgb(202, 54, 142),
        }
    }

    /// 经典暗黑 CAD 预览模式（对标 VCAD `.sld` 青/黄/白/绿图层）
    #[must_use]
    pub fn dark_cad() -> Self {
        Self {
            bg: Color32::from_rgb(14, 18, 24),
            border: Color32::from_rgb(60, 74, 92),
            primary_line: Color32::from_rgb(230, 236, 242),
            secondary_line: Color32::from_rgb(66, 224, 224),
            centerline: Color32::from_rgb(235, 82, 82),
            dim_line: Color32::from_rgb(185, 200, 214),
            text_main: Color32::from_rgb(238, 242, 248),
            text_accent: Color32::from_rgb(110, 232, 232),
            text_muted: Color32::from_rgb(148, 163, 184),
            hatch_line: Color32::from_rgba_premultiplied(92, 198, 228, 125),
            section_fill: Color32::from_rgba_premultiplied(28, 56, 82, 95),
            weld_fill: Color32::from_rgb(245, 245, 245),
            highlight_line: Color32::from_rgb(250, 204, 21),
        }
    }
}

/// 填充统一预览画布底色与外框
pub fn draw_cad_canvas(painter: &Painter, rect: Rect) -> DiagramPalette {
    let pal = DiagramPalette::current();
    painter.rect_filled(rect, 2.0, pal.bg);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, pal.border),
        egui::StrokeKind::Inside,
    );
    pal
}

/// 弹窗示意图自适应高度上限（px）：右栏再宽也不让示意图无限长高
const DIAGRAM_MAX_HEIGHT: f32 = 420.0;

/// 弹窗示意图自适应尺寸（纯函数）：宽随右栏可用宽度自适应——下限为原固定宽、上限为其 2 倍；
/// 高按原宽高比换算并受 [`DIAGRAM_MAX_HEIGHT`] 钳位，钳位后反推宽度，保证示意图永不变形。
///
/// 取代弹窗里写死的 `allocate_exact_size(230×H)` 尺寸死锁：右栏变宽时示意图随之放大
/// （消除宽屏留白），右栏窄于原固定宽时保持原尺寸。宽高比锁死，绘制函数无需改动。
#[must_use]
pub fn adaptive_diagram_size(available_w: f32, fixed_w: f32, fixed_h: f32) -> egui::Vec2 {
    // 退化输入（非有限值 / 非正数）兜底为 1px，保证除法与钳位有意义
    let fixed_w = if fixed_w.is_finite() && fixed_w > 0.0 {
        fixed_w
    } else {
        1.0
    };
    let fixed_h = if fixed_h.is_finite() && fixed_h > 0.0 {
        fixed_h
    } else {
        1.0
    };
    // 可用宽未知（无界布局）时回落原固定宽，绝不放大到失控
    let w = if available_w.is_finite() {
        available_w
    } else {
        fixed_w
    }
    .clamp(fixed_w, fixed_w * 2.0);
    let h = (w * fixed_h / fixed_w).min(DIAGRAM_MAX_HEIGHT.max(fixed_h));
    egui::vec2(h * fixed_w / fixed_h, h)
}

/// 弹窗示意图自适应矩形：按 [`adaptive_diagram_size`] 以右栏可用宽度分配示意图画布
/// （hover 响应），替代写死 `allocate_exact_size(230×H)` 的固定分配点
pub fn adaptive_diagram_rect(
    ui: &mut egui::Ui,
    fixed_w: f32,
    fixed_h: f32,
) -> (Rect, egui::Response) {
    let size = adaptive_diagram_size(ui.available_width(), fixed_w, fixed_h);
    ui.allocate_exact_size(size, egui::Sense::hover())
}

/// 绘制标准工程点划线中心轴（— · — · —）
pub fn draw_axis_centerline(painter: &Painter, a: Pos2, b: Pos2, color: Color32) {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = dx.hypot(dy);
    if len < 1.0 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let stroke = Stroke::new(0.9, color);
    let mut t = 0.0_f32;
    let mut is_dash = true;
    while t < len {
        let seg = if is_dash { 9.0 } else { 2.0 };
        let t1 = (t + seg).min(len);
        painter.line_segment(
            [
                pos2(a.x + ux * t, a.y + uy * t),
                pos2(a.x + ux * t1, a.y + uy * t1),
            ],
            stroke,
        );
        t = t1 + 3.0;
        is_dash = !is_dash;
    }
}

/// 在多边形区域内绘制 45° 金属剖面斜线填充（线段-多边形精确求交裁剪，零多余溢出）
pub fn draw_section_hatch_polygon(
    painter: &Painter,
    poly: &[Pos2],
    spacing: f32,
    reverse_45: bool,
    pal: &DiagramPalette,
) {
    if poly.len() < 3 {
        return;
    }
    painter.add(Shape::convex_polygon(
        poly.to_vec(),
        pal.section_fill,
        Stroke::NONE,
    ));
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in poly {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    if !min_x.is_finite() || (max_x - min_x) < 1.5 || (max_y - min_y) < 1.5 {
        return;
    }

    let step = spacing.max(4.0);
    let slope = if reverse_45 { -1.0_f32 } else { 1.0_f32 };
    // 对直线 y - slope * x = c 与多边形所有边求交并两两配对画线
    let c_vals = [
        min_y - slope * min_x,
        min_y - slope * max_x,
        max_y - slope * min_x,
        max_y - slope * max_x,
    ];
    let c_min = c_vals.into_iter().fold(f32::INFINITY, f32::min);
    let c_max = c_vals.into_iter().fold(f32::NEG_INFINITY, f32::max);
    let stroke = Stroke::new(0.75, pal.hatch_line);
    let mut c = c_min + step * 0.5;
    let mut iter_guard = 0_u32;
    while c <= c_max && iter_guard < 140 {
        iter_guard += 1;
        let mut xs: Vec<f32> = Vec::with_capacity(8);
        for i in 0..poly.len() {
            let p1 = poly[i];
            let p2 = poly[(i + 1) % poly.len()];
            let f1 = (p1.y - slope * p1.x) - c;
            let f2 = (p2.y - slope * p2.x) - c;
            if (f1 <= 0.0 && f2 > 0.0) || (f2 <= 0.0 && f1 > 0.0) {
                let t = f1 / (f1 - f2);
                xs.push(p1.x + t * (p2.x - p1.x));
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        for pair in xs.as_chunks::<2>().0 {
            if (pair[1] - pair[0]).abs() > 0.8 {
                let a = pos2(pair[0], slope * pair[0] + c);
                let b = pos2(pair[1], slope * pair[1] + c);
                painter.line_segment([a, b], stroke);
            }
        }
        c += step;
    }
}

/// 在矩形内绘制 45° 金属剖面斜线
pub fn draw_section_hatch_rect(
    painter: &Painter,
    rect: Rect,
    spacing: f32,
    reverse_45: bool,
    pal: &DiagramPalette,
) {
    let pts = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    draw_section_hatch_polygon(painter, &pts, spacing, reverse_45, pal);
}

/// 绘制实心三角角焊缝（常用于平焊法兰、补强圈、支座连接角）
pub fn draw_weld_fillet(painter: &Painter, corner: Pos2, dx: f32, dy: f32, pal: &DiagramPalette) {
    let pts = vec![
        corner,
        pos2(corner.x + dx, corner.y),
        pos2(corner.x, corner.y + dy),
    ];
    painter.add(Shape::convex_polygon(
        pts,
        pal.weld_fill,
        Stroke::new(0.8, pal.primary_line),
    ));
}

/// 绘制带延伸界限线的水平尺寸标注与代号文本
#[allow(clippy::too_many_arguments)]
pub fn draw_dim_h_labeled(
    painter: &Painter,
    x0: f32,
    x1: f32,
    ext_y0: f32,
    ext_y1: f32,
    dim_y: f32,
    label: &str,
    label_above: bool,
    pal: &DiagramPalette,
) {
    let (xa, xb) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
    let ext_st = Stroke::new(0.7, pal.dim_line);
    let dim_st = Stroke::new(0.95, pal.dim_line);
    let over = if dim_y < ext_y0 { -3.5 } else { 3.5 };
    painter.line_segment([pos2(xa, ext_y0), pos2(xa, dim_y + over)], ext_st);
    painter.line_segment([pos2(xb, ext_y1), pos2(xb, dim_y + over)], ext_st);
    painter.line_segment([pos2(xa, dim_y), pos2(xb, dim_y)], dim_st);
    if xb - xa > 10.0 {
        let aw = 4.2_f32;
        let ah = 2.0_f32;
        painter.line_segment([pos2(xa, dim_y), pos2(xa + aw, dim_y - ah)], dim_st);
        painter.line_segment([pos2(xa, dim_y), pos2(xa + aw, dim_y + ah)], dim_st);
        painter.line_segment([pos2(xb, dim_y), pos2(xb - aw, dim_y - ah)], dim_st);
        painter.line_segment([pos2(xb, dim_y), pos2(xb - aw, dim_y + ah)], dim_st);
    }
    if !label.is_empty() {
        let ty = if label_above {
            dim_y - 7.5
        } else {
            dim_y + 8.5
        };
        painter.text(
            pos2((xa + xb) * 0.5, ty),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(10.0),
            pal.text_accent,
        );
    }
}

/// 绘制带延伸界限线的竖直尺寸标注与代号文本
#[allow(clippy::too_many_arguments)]
pub fn draw_dim_v_labeled(
    painter: &Painter,
    y0: f32,
    y1: f32,
    ext_x0: f32,
    ext_x1: f32,
    dim_x: f32,
    label: &str,
    label_right: bool,
    pal: &DiagramPalette,
) {
    let (ya, yb) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    let ext_st = Stroke::new(0.7, pal.dim_line);
    let dim_st = Stroke::new(0.95, pal.dim_line);
    let over = if dim_x < ext_x0 { -3.5 } else { 3.5 };
    painter.line_segment([pos2(ext_x0, ya), pos2(dim_x + over, ya)], ext_st);
    painter.line_segment([pos2(ext_x1, yb), pos2(dim_x + over, yb)], ext_st);
    painter.line_segment([pos2(dim_x, ya), pos2(dim_x, yb)], dim_st);
    if yb - ya > 10.0 {
        let aw = 2.0_f32;
        let ah = 4.2_f32;
        painter.line_segment([pos2(dim_x, ya), pos2(dim_x - aw, ya + ah)], dim_st);
        painter.line_segment([pos2(dim_x, ya), pos2(dim_x + aw, ya + ah)], dim_st);
        painter.line_segment([pos2(dim_x, yb), pos2(dim_x - aw, yb - ah)], dim_st);
        painter.line_segment([pos2(dim_x, yb), pos2(dim_x + aw, yb - ah)], dim_st);
    }
    if !label.is_empty() {
        let (tx, align) = if label_right {
            (dim_x + 4.0, Align2::LEFT_CENTER)
        } else {
            (dim_x - 4.0, Align2::RIGHT_CENTER)
        };
        painter.text(
            pos2(tx, (ya + yb) * 0.5),
            align,
            label,
            FontId::proportional(10.0),
            pal.text_main,
        );
    }
}

/// 绘制工程引出折线标注意象（如 `3×45°` 坡口、`R` 圆角、`15°`）
pub fn draw_leader_note(
    painter: &Painter,
    target: Pos2,
    elbow: Pos2,
    tail_dx: f32,
    label: &str,
    pal: &DiagramPalette,
) {
    let st = Stroke::new(0.85, pal.dim_line);
    let tail = pos2(elbow.x + tail_dx, elbow.y);
    painter.line_segment([target, elbow], st);
    painter.line_segment([elbow, tail], st);
    painter.circle_filled(target, 1.6, pal.dim_line);
    let align = if tail_dx >= 0.0 {
        Align2::LEFT_CENTER
    } else {
        Align2::RIGHT_CENTER
    };
    painter.text(
        pos2(tail.x + if tail_dx >= 0.0 { 2.5 } else { -2.5 }, tail.y),
        align,
        label,
        FontId::proportional(9.5),
        pal.text_accent,
    );
}

#[cfg(test)]
mod adaptive_diagram_tests {
    use super::{DIAGRAM_MAX_HEIGHT, Rect, adaptive_diagram_rect, adaptive_diagram_size, pos2};

    fn assert_close(actual: f32, expected: f32, what: &str) {
        assert!(
            (actual - expected).abs() < 1e-2,
            "{what}: {actual} 应约为 {expected}"
        );
    }

    #[test]
    fn adaptive_diagram_size_follows_available_width_within_fixed_and_double() {
        // 右栏可用宽不足原固定宽：保持原尺寸，不再更小
        let narrow = adaptive_diagram_size(120.0, 230.0, 200.0);
        assert_close(narrow.x, 230.0, "窄栏宽度应保持原固定宽");
        assert_close(narrow.y, 200.0, "窄栏高度应保持原固定高");
        // 右栏可用宽未知（无界布局）：同样回落原固定尺寸
        let unbounded = adaptive_diagram_size(f32::INFINITY, 230.0, 200.0);
        assert_close(unbounded.x, 230.0, "无界可用宽不应放大示意图");
        // 右栏略宽：吃到剩余宽度
        let slightly_wider = adaptive_diagram_size(239.0, 235.0, 190.0);
        assert_close(slightly_wider.x, 239.0, "示意图应吃满右栏剩余宽度");
        // 右栏很宽：最多放大到 2 倍
        let wide = adaptive_diagram_size(900.0, 230.0, 200.0);
        assert_close(wide.x, 460.0, "示意图宽度上限为原固定宽 2 倍");
        assert_close(wide.y, 400.0, "示意图高度按原宽高比换算");
    }

    #[test]
    fn adaptive_diagram_size_preserves_aspect_ratio_including_height_clamp() {
        // 弹窗现有全部固定分配尺寸（含最高的液位计 230×235 与平台平面图 295×395）
        let fixed_sizes = [
            (255.0_f32, 235.0_f32),
            (252.0, 205.0),
            (245.0, 200.0),
            (240.0, 195.0),
            (235.0, 215.0),
            (235.0, 210.0),
            (235.0, 205.0),
            (235.0, 200.0),
            (235.0, 195.0),
            (235.0, 190.0),
            (235.0, 185.0),
            (235.0, 178.0),
            (235.0, 175.0),
            (230.0, 235.0),
            (230.0, 210.0),
            (230.0, 205.0),
            (230.0, 200.0),
            (230.0, 175.0),
            (230.0, 170.0),
            (230.0, 168.0),
            (225.0, 225.0),
            (295.0, 395.0),
        ];
        for (fixed_w, fixed_h) in fixed_sizes {
            for available_w in [0.0, 100.0, fixed_w, fixed_w * 1.3, fixed_w * 1.9, 900.0] {
                let size = adaptive_diagram_size(available_w, fixed_w, fixed_h);
                let case = format!("({fixed_w}×{fixed_h}, 可用宽 {available_w}) → {size:?}");
                assert!(
                    size.x.is_finite() && size.y.is_finite(),
                    "尺寸必须有限: {case}"
                );
                assert!(
                    size.x >= fixed_w - 1e-2 && size.y >= fixed_h - 1e-2,
                    "不得小于原固定尺寸: {case}"
                );
                assert!(
                    size.x <= fixed_w * 2.0 + 1e-2
                        && size.y <= DIAGRAM_MAX_HEIGHT.max(fixed_h) + 1e-2,
                    "不得超过宽度 2 倍与高度上限: {case}"
                );
                assert!(
                    ((size.x / size.y) - (fixed_w / fixed_h)).abs() < 1e-3,
                    "宽高比必须保持，示意图不得变形: {case}"
                );
                if available_w > fixed_w {
                    assert!(size.x > fixed_w, "右栏更宽时示意图应放大: {case}");
                }
            }
        }
        // 高图触顶：高度钳到上限后反推宽度，而不是把示意图压扁
        let tall = adaptive_diagram_size(900.0, 230.0, 235.0);
        assert_close(tall.y, DIAGRAM_MAX_HEIGHT, "高示意图高度应钳到上限");
        assert_close(
            tall.x,
            DIAGRAM_MAX_HEIGHT * 230.0 / 235.0,
            "钳位后宽度应按宽高比反推",
        );
    }

    #[test]
    fn adaptive_diagram_size_guards_degenerate_inputs() {
        let degenerate = [
            (f32::NAN, 230.0_f32, 200.0_f32),
            (f32::NAN, f32::NAN, f32::NAN),
            (300.0, 0.0, 200.0),
            (300.0, -5.0, 200.0),
            (300.0, 230.0, 0.0),
            (300.0, 230.0, f32::NAN),
            (f32::INFINITY, f32::INFINITY, 200.0),
        ];
        for (available_w, fixed_w, fixed_h) in degenerate {
            let size = adaptive_diagram_size(available_w, fixed_w, fixed_h);
            assert!(
                size.x.is_finite() && size.y.is_finite() && size.x > 0.0 && size.y > 0.0,
                "退化输入 ({available_w}, {fixed_w}, {fixed_h}) 不得产生 NaN / 零 / 负尺寸: {size:?}"
            );
        }
    }

    #[test]
    fn adaptive_diagram_rect_allocates_within_available_width_and_advances_cursor() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(600.0, 600.0));
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut allocated = Rect::NOTHING;
        let mut cursor_after = f32::NAN;
        let mut non_interactive = false;
        let mut out = ctx.run_ui(raw, |ui| {
            ui.set_max_width(300.0); // 模拟弹窗右栏可用宽
            let (rect, response) = adaptive_diagram_rect(ui, 230.0, 200.0);
            allocated = rect;
            non_interactive = !response.sense.senses_click() && !response.sense.senses_drag();
            cursor_after = ui.cursor().top();
        });
        out.textures_delta.clear();

        assert!(non_interactive, "示意图画布应保持纯 hover 响应");
        assert_close(allocated.width(), 300.0, "示意图应吃满右栏可用宽");
        assert_close(
            allocated.height(),
            300.0 * 200.0 / 230.0,
            "示意图高度应按原宽高比换算",
        );
        assert!(
            allocated.right() <= 300.0 + 0.5,
            "示意图不得超出右栏右缘: right={}",
            allocated.right()
        );
        assert!(
            cursor_after >= allocated.bottom(),
            "光标必须越过示意图高度: cursor={cursor_after} bottom={}",
            allocated.bottom()
        );
    }
}
