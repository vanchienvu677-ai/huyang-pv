//! 三段式参数对话框右侧高惠标志性蓝色工程示意图绘制器（1:1 复刻手册第 9 页）

use crate::theme;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2};

const CENTER_RED: Color32 = Color32::from_rgb(184, 72, 72);
const DIM_DARK: Color32 = Color32::from_rgb(55, 65, 81);
const WALL_FILL: Color32 = Color32::from_rgba_premultiplied(16, 146, 168, 28);
const STEEL_BLUE: Color32 = Color32::from_rgb(58, 110, 165);

fn draw_canvas(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, 3.0, Color32::WHITE);
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );
}

/// 绘制工程红色点划线中心轴（— · — · —）
fn draw_centerline(painter: &Painter, a: Pos2, b: Pos2) {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = dx.hypot(dy);
    if len < 1.0 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let stroke = Stroke::new(0.9, CENTER_RED);
    let mut t = 0.0_f32;
    let mut is_dash = true;
    while t < len {
        let seg = if is_dash { 9.0 } else { 2.0 };
        let t1 = (t + seg).min(len);
        painter.line_segment(
            [pos2(a.x + ux * t, a.y + uy * t), pos2(a.x + ux * t1, a.y + uy * t1)],
            stroke,
        );
        t = t1 + 3.0;
        is_dash = !is_dash;
    }
}

/// 绘制带工程箭头的水平尺寸线
fn draw_dim_h(painter: &Painter, x0: f32, x1: f32, y: f32) {
    let (xa, xb) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
    let st = Stroke::new(1.0, DIM_DARK);
    painter.line_segment([pos2(xa, y), pos2(xb, y)], st);
    let aw = 4.5_f32;
    let ah = 2.2_f32;
    if xb - xa > 10.0 {
        painter.line_segment([pos2(xa, y), pos2(xa + aw, y - ah)], st);
        painter.line_segment([pos2(xa, y), pos2(xa + aw, y + ah)], st);
        painter.line_segment([pos2(xb, y), pos2(xb - aw, y - ah)], st);
        painter.line_segment([pos2(xb, y), pos2(xb - aw, y + ah)], st);
    }
}

/// 绘制带工程箭头的竖直尺寸线
fn draw_dim_v(painter: &Painter, x: f32, y0: f32, y1: f32) {
    let (ya, yb) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    let st = Stroke::new(1.0, DIM_DARK);
    painter.line_segment([pos2(x, ya), pos2(x, yb)], st);
    let aw = 2.2_f32;
    let ah = 4.5_f32;
    if yb - ya > 10.0 {
        painter.line_segment([pos2(x, ya), pos2(x - aw, ya + ah)], st);
        painter.line_segment([pos2(x, ya), pos2(x + aw, ya + ah)], st);
        painter.line_segment([pos2(x, yb), pos2(x - aw, yb - ah)], st);
        painter.line_segment([pos2(x, yb), pos2(x + aw, yb - ah)], st);
    }
}

/// 绘制标准 2:1 椭圆封头工程剖面图（带 `δn / T.L. / h / Di` 精确引出标注）
pub fn draw_elliptical_head_diagram(
    painter: &Painter,
    rect: Rect,
    di_mm: f64,
    thk_mm: f64,
    h_mm: f64,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x;
    let base_y = rect.bottom() - 48.0;
    let rx = (rect.width() * 0.36).min(115.0);
    let ry = rx * 0.5;
    let straight = 18.0_f32;
    let tl_y = base_y - straight;

    let blue_thick = Stroke::new(2.0, theme::GH_TEAL);
    let dim_stroke = Stroke::new(1.0, DIM_DARK);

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
        painter.add(Shape::line(pts, blue_thick));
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
    draw_centerline(painter, pos2(cx, tl_y - ry - 12.0), pos2(cx, base_y + 24.0));

    // Di 尺寸线
    let dim_y = base_y + 18.0;
    draw_dim_h(painter, cx - rx, cx + rx, dim_y);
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
    draw_canvas(painter, rect);

    let box_r = Rect::from_center_size(
        pos2(rect.center().x, rect.center().y - 6.0),
        egui::vec2((rect.width() * 0.56).min(155.0), (rect.height() * 0.44).min(86.0)),
    );
    let wall = Stroke::new(2.0, theme::GH_TEAL);
    painter.rect_filled(box_r, 0.0, WALL_FILL);
    painter.rect_filled(box_r.shrink(5.0), 0.0, Color32::WHITE);
    painter.rect_stroke(box_r, 0.0, wall, egui::StrokeKind::Inside);
    painter.rect_stroke(
        box_r.shrink(5.0),
        0.0,
        Stroke::new(1.3, theme::ACCENT_BLUE),
        egui::StrokeKind::Inside,
    );

    // 中心轴线
    draw_centerline(
        painter,
        pos2(box_r.left() - 16.0, box_r.center().y),
        pos2(box_r.right() + 16.0, box_r.center().y),
    );

    draw_dim_h(painter, box_r.left(), box_r.right(), box_r.bottom() + 10.0);
    painter.text(
        pos2(box_r.center().x, box_r.bottom() + 22.0),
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

/// 绘制锥壳变径段工程剖面图（D1 / D2 / L / δn / 半顶角 α）
pub fn draw_cone_diagram(
    painter: &Painter,
    rect: Rect,
    d1_mm: f64,
    d2_mm: f64,
    thk_mm: f64,
    l_mm: f64,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x - 10.0;
    let top_y = rect.top() + 30.0;
    let bot_y = rect.bottom() - 36.0;
    let max_half = (rect.width() * 0.30).min(64.0);
    let d_max = d1_mm.max(d2_mm).max(1.0);
    let r_bot = ((d1_mm / d_max) as f32).clamp(0.32, 1.0) * max_half;
    let r_top = ((d2_mm / d_max) as f32).clamp(0.32, 1.0) * max_half;
    let wall = 4.5_f32;

    let outer_pts = vec![
        pos2(cx - r_bot, bot_y),
        pos2(cx - r_top, top_y),
        pos2(cx + r_top, top_y),
        pos2(cx + r_bot, bot_y),
    ];
    let inner_pts = vec![
        pos2(cx - (r_bot - wall).max(6.0), bot_y),
        pos2(cx - (r_top - wall).max(6.0), top_y),
        pos2(cx + (r_top - wall).max(6.0), top_y),
        pos2(cx + (r_bot - wall).max(6.0), bot_y),
    ];

    // 淡青色壁厚填充 + 内腔白底
    painter.add(Shape::convex_polygon(
        outer_pts.clone(),
        WALL_FILL,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        inner_pts.clone(),
        Color32::WHITE,
        Stroke::NONE,
    ));

    // 双层壁轮廓线
    let outer_st = Stroke::new(2.0, theme::GH_TEAL);
    let inner_st = Stroke::new(1.3, theme::ACCENT_BLUE);
    painter.line_segment([outer_pts[0], outer_pts[1]], outer_st);
    painter.line_segment([outer_pts[2], outer_pts[3]], outer_st);
    painter.line_segment([outer_pts[1], outer_pts[2]], outer_st);
    painter.line_segment([outer_pts[0], outer_pts[3]], outer_st);
    painter.line_segment([inner_pts[0], inner_pts[1]], inner_st);
    painter.line_segment([inner_pts[2], inner_pts[3]], inner_st);

    // 中心轴线
    draw_centerline(painter, pos2(cx, top_y - 12.0), pos2(cx, bot_y + 14.0));

    // D2 顶部尺寸线
    let dim_top = top_y - 11.0;
    draw_dim_h(painter, cx - r_top, cx + r_top, dim_top);
    painter.text(
        pos2(cx, dim_top - 9.0),
        Align2::CENTER_CENTER,
        format!("D2 = {d2_mm:.0}"),
        FontId::proportional(11.0),
        theme::ACCENT_DARK,
    );

    // D1 底部尺寸线
    let dim_bot = bot_y + 12.0;
    draw_dim_h(painter, cx - r_bot, cx + r_bot, dim_bot);
    painter.text(
        pos2(cx, dim_bot + 11.0),
        Align2::CENTER_CENTER,
        format!("D1 = {d1_mm:.0} mm"),
        FontId::proportional(11.5),
        theme::ACCENT_DARK,
    );

    // 右侧轴向高 L 尺寸线
    let dim_x = cx + r_bot.max(r_top) + 14.0;
    let ext = Stroke::new(0.8, DIM_DARK);
    painter.line_segment([pos2(cx + r_top, top_y), pos2(dim_x + 4.0, top_y)], ext);
    painter.line_segment([pos2(cx + r_bot, bot_y), pos2(dim_x + 4.0, bot_y)], ext);
    draw_dim_v(painter, dim_x, top_y, bot_y);
    painter.text(
        pos2(dim_x + 5.0, (top_y + bot_y) * 0.5),
        Align2::LEFT_CENTER,
        format!("L={l_mm:.0}"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );

    // 半顶角 α 与壁厚 δn 标注
    let half_apex_deg = ((d1_mm - d2_mm).abs() * 0.5 / l_mm.max(1.0))
        .atan()
        .to_degrees();
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("α={half_apex_deg:.1}°  δn={thk_mm:.1}"),
        FontId::proportional(10.5),
        theme::TEXT_SECONDARY,
    );
}

/// 绘制设备法兰与配对螺柱工程剖面图（Di / Do / H / 螺栓规格）
#[allow(clippy::too_many_arguments)]
pub fn draw_flange_diagram(
    painter: &Painter,
    rect: Rect,
    di_mm: f64,
    do_mm: f64,
    h_mm: f64,
    bolt_count: u32,
    bolt_dia_mm: f64,
    bolt_len_mm: f64,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x - 6.0;
    let base_y = rect.bottom() - 42.0;
    let top_y = rect.top() + 30.0;
    let total_h = (base_y - top_y).max(52.0);
    let ring_h = (total_h * 0.34).clamp(16.0, 28.0);
    let rf_h = 4.0_f32;
    let ring_top_y = base_y - rf_h - ring_h;

    let half_do = (rect.width() * 0.37).min(76.0);
    let ratio = (di_mm / do_mm.max(1.0)).clamp(0.38, 0.78) as f32;
    let half_di = half_do * ratio;
    let neck_outer = (half_di + (half_do - half_di) * 0.36).min(half_do - 14.0);
    let rf_outer = (half_di + (half_do - half_di) * 0.56).min(half_do - 10.0);

    let flg_stroke = Stroke::new(1.8, theme::GH_TEAL);
    let inner_stroke = Stroke::new(1.2, STEEL_BLUE);

    // 绘制左右对称高颈法兰剖面
    for side in [-1.0_f32, 1.0_f32] {
        let sx = |r: f32| cx + side * r;
        let pts = vec![
            pos2(sx(half_di), top_y),
            pos2(sx(neck_outer), top_y),
            pos2(sx(neck_outer + 3.0), ring_top_y),
            pos2(sx(half_do), ring_top_y),
            pos2(sx(half_do), base_y - rf_h),
            pos2(sx(rf_outer), base_y - rf_h),
            pos2(sx(rf_outer), base_y),
            pos2(sx(half_di), base_y),
        ];
        painter.add(Shape::convex_polygon(
            vec![
                pos2(sx(half_di), ring_top_y),
                pos2(sx(half_do), ring_top_y),
                pos2(sx(half_do), base_y - rf_h),
                pos2(sx(half_di), base_y - rf_h),
            ],
            WALL_FILL,
            Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(
            vec![
                pos2(sx(half_di), top_y),
                pos2(sx(neck_outer), top_y),
                pos2(sx(neck_outer + 3.0), ring_top_y),
                pos2(sx(half_di), ring_top_y),
            ],
            WALL_FILL,
            Stroke::NONE,
        ));
        let mut closed = pts;
        closed.push(pos2(sx(half_di), top_y));
        painter.add(Shape::line(closed, flg_stroke));

        // 螺栓孔与双头螺柱示意
        let bolt_x = sx((neck_outer + half_do) * 0.54);
        draw_centerline(painter, pos2(bolt_x, ring_top_y - 12.0), pos2(bolt_x, base_y + 10.0));
        painter.rect_stroke(
            Rect::from_center_size(
                pos2(bolt_x, ring_top_y - 3.5),
                egui::vec2(8.0, 5.0),
            ),
            1.0,
            inner_stroke,
            egui::StrokeKind::Inside,
        );
    }

    // 中央筒口连接线 + 中心轴线
    painter.line_segment(
        [pos2(cx - half_di, top_y), pos2(cx + half_di, top_y)],
        Stroke::new(1.0, theme::ACCENT_BLUE),
    );
    painter.line_segment(
        [pos2(cx - half_di, base_y), pos2(cx + half_di, base_y)],
        Stroke::new(1.0, theme::ACCENT_BLUE),
    );
    draw_centerline(painter, pos2(cx, top_y - 12.0), pos2(cx, base_y + 14.0));

    // Di 顶部尺寸
    draw_dim_h(painter, cx - half_di, cx + half_di, top_y - 10.0);
    painter.text(
        pos2(cx, top_y - 19.0),
        Align2::CENTER_CENTER,
        format!("Di = {di_mm:.0}"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );

    // Do 底部尺寸
    draw_dim_h(painter, cx - half_do, cx + half_do, base_y + 12.0);
    painter.text(
        pos2(cx, base_y + 23.0),
        Align2::CENTER_CENTER,
        format!("Do={do_mm:.0} | {bolt_count}×M{bolt_dia_mm:.0}×{bolt_len_mm:.0}"),
        FontId::proportional(10.5),
        theme::ACCENT_DARK,
    );

    // 右侧总高 H 尺寸
    let dim_x = cx + half_do + 10.0;
    draw_dim_v(painter, dim_x, top_y, base_y);
    painter.text(
        pos2(dim_x + 4.0, (top_y + base_y) * 0.5),
        Align2::LEFT_CENTER,
        format!("H={h_mm:.0}"),
        FontId::proportional(10.5),
        theme::TEXT_PRIMARY,
    );
}

/// 绘制球形 / 碟形 / 球冠形封头工程剖面图（Di / Ri / r / h / δn / T.L.）
#[allow(clippy::too_many_arguments)]
pub fn draw_spherical_dished_head_diagram(
    painter: &Painter,
    rect: Rect,
    code: &str,
    di_mm: f64,
    thk_mm: f64,
    crown_r_mm: f64,
    knuckle_r_mm: f64,
    dome_h_mm: f64,
    straight_h_mm: f64,
) {
    draw_canvas(painter, rect);

    let cx = rect.center().x - 4.0;
    let base_y = rect.bottom() - 40.0;
    let rx = (rect.width() * 0.35).min(80.0);
    let aspect = (dome_h_mm / di_mm.max(1.0)).clamp(0.16, 0.52) as f32;
    let ry = (rx * 2.0 * aspect).min(rect.height() * 0.44);
    let straight = if straight_h_mm > 0.5 { 15.0_f32 } else { 0.0 };
    let tl_y = base_y - straight;

    let wall = 5.0_f32;
    let blue_thick = Stroke::new(2.0, theme::GH_TEAL);
    let inner_st = Stroke::new(1.3, theme::ACCENT_BLUE);
    let segs = 32;

    for (idx, offset) in [0.0_f32, wall].into_iter().enumerate() {
        let mut pts = Vec::with_capacity(segs + 3);
        if straight > 0.0 {
            pts.push(pos2(cx - rx + offset, base_y));
        }
        pts.push(pos2(cx - rx + offset, tl_y));
        for i in 0..=segs {
            let a = std::f32::consts::PI * (1.0 - i as f32 / segs as f32);
            // 球冠/碟形使用略扁平滑弧，半球使用标准半圆弧
            let x = cx + (rx - offset) * a.cos();
            let y = tl_y - (ry - offset * 0.75).max(4.0) * a.sin();
            pts.push(pos2(x, y));
        }
        if straight > 0.0 {
            pts.push(pos2(cx + rx - offset, base_y));
        }
        painter.add(Shape::line(pts, if idx == 0 { blue_thick } else { inner_st }));
    }

    // 切线 T.L. 与中心轴线
    let dim_st = Stroke::new(0.9, DIM_DARK);
    if straight > 0.0 {
        painter.line_segment([pos2(cx - rx - 10.0, tl_y), pos2(cx + rx + 18.0, tl_y)], dim_st);
        painter.text(
            pos2(cx + rx + 4.0, tl_y - 8.0),
            Align2::LEFT_CENTER,
            "T.L.",
            FontId::proportional(10.5),
            theme::TEXT_PRIMARY,
        );
    }
    painter.line_segment([pos2(cx - rx, base_y), pos2(cx + rx, base_y)], dim_st);
    draw_centerline(painter, pos2(cx, tl_y - ry - 12.0), pos2(cx, base_y + 18.0));

    // Ri 半径指示箭头
    let arc_pt = pos2(cx + rx * 0.58, tl_y - ry * 0.81);
    painter.line_segment([pos2(cx, tl_y + 2.0), arc_pt], Stroke::new(1.0, STEEL_BLUE));
    painter.text(
        pos2(arc_pt.x + 4.0, arc_pt.y - 4.0),
        Align2::LEFT_CENTER,
        format!("Ri={crown_r_mm:.0}"),
        FontId::proportional(10.5),
        STEEL_BLUE,
    );

    // Di 底部尺寸
    draw_dim_h(painter, cx - rx, cx + rx, base_y + 13.0);
    painter.text(
        pos2(cx, base_y + 25.0),
        Align2::CENTER_CENTER,
        format!("{code}  Di = {di_mm:.0} mm"),
        FontId::proportional(11.5),
        theme::ACCENT_DARK,
    );

    // 左上角参数摘要
    let detail = if knuckle_r_mm > 0.5 {
        format!("δn={thk_mm:.1}  r={knuckle_r_mm:.0}  h={straight_h_mm:.0}")
    } else {
        format!("δn={thk_mm:.1}  H={dome_h_mm:.0}")
    };
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        detail,
        FontId::proportional(10.5),
        theme::TEXT_SECONDARY,
    );
}

/// 绘制金属波纹管膨胀节工程剖面图（Di / L / 波数 / 波高 / 波距 / 层数）
#[allow(clippy::too_many_arguments)]
pub fn draw_expansion_joint_diagram(
    painter: &Painter,
    rect: Rect,
    di_mm: f64,
    l_mm: f64,
    wave_count: u32,
    wave_h_mm: f64,
    wave_pitch_mm: f64,
    ply_count: u32,
) {
    draw_canvas(painter, rect);

    let cy = rect.center().y + 2.0;
    let left_x = rect.left() + 22.0;
    let right_x = rect.right() - 38.0;
    let total_w = (right_x - left_x).max(80.0);
    let stub_w = (total_w * 0.16).clamp(14.0, 24.0);
    let wave_x0 = left_x + stub_w;
    let wave_x1 = right_x - stub_w;
    let base_r = (rect.height() * 0.21).clamp(18.0, 30.0);
    let wave_amp = (rect.height() * 0.14).clamp(10.0, 20.0);
    let vis_waves = wave_count.clamp(2, 7) as usize;
    let samples = vis_waves * 18;

    let wall_st = Stroke::new(2.0, theme::GH_TEAL);
    let ply_st = Stroke::new(1.1, theme::ACCENT_BLUE);

    for side in [-1.0_f32, 1.0_f32] {
        // 左右端接管
        let y_stub = cy + side * base_r;
        painter.line_segment([pos2(left_x, y_stub), pos2(wave_x0, y_stub)], wall_st);
        painter.line_segment([pos2(wave_x1, y_stub), pos2(right_x, y_stub)], wall_st);

        // U 形波纹波形曲线（多层波纹绘制双轮廓线）
        let plies: &[f32] = if ply_count >= 2 { &[0.0, 2.8] } else { &[0.0] };
        for (p_idx, offset) in plies.iter().enumerate() {
            let mut pts = Vec::with_capacity(samples + 1);
            for i in 0..=samples {
                let u = i as f32 / samples as f32;
                let x = wave_x0 + u * (wave_x1 - wave_x0);
                // 0.5*(1 - cos(2*pi*n*u)) 形成经典波纹管外凸波峰
                let wave = 0.5 * (1.0 - (std::f32::consts::TAU * vis_waves as f32 * u).cos());
                let y = cy + side * (base_r + wave * wave_amp + *offset);
                pts.push(pos2(x, y));
            }
            painter.add(Shape::line(pts, if p_idx == 0 { wall_st } else { ply_st }));
        }
    }

    // 端面竖线
    painter.line_segment(
        [pos2(left_x, cy - base_r), pos2(left_x, cy + base_r)],
        Stroke::new(1.4, STEEL_BLUE),
    );
    painter.line_segment(
        [pos2(right_x, cy - base_r), pos2(right_x, cy + base_r)],
        Stroke::new(1.4, STEEL_BLUE),
    );

    // 中心轴线
    draw_centerline(painter, pos2(left_x - 10.0, cy), pos2(right_x + 12.0, cy));

    // 顶部波纹参数标注
    painter.text(
        pos2(rect.center().x, rect.top() + 13.0),
        Align2::CENTER_CENTER,
        format!("{wave_count}波×{ply_count}层  h={wave_h_mm:.0}  q={wave_pitch_mm:.0}"),
        FontId::proportional(10.5),
        theme::TEXT_SECONDARY,
    );

    // 底部总长 L 尺寸
    let dim_y = cy + base_r + wave_amp + 13.0;
    draw_dim_h(painter, left_x, right_x, dim_y);
    painter.text(
        pos2((left_x + right_x) * 0.5, dim_y + 11.0),
        Align2::CENTER_CENTER,
        format!("L = {l_mm:.0} mm"),
        FontId::proportional(11.0),
        theme::ACCENT_DARK,
    );

    // 右侧内径 Di 尺寸
    let dim_x = right_x + 11.0;
    draw_dim_v(painter, dim_x, cy - base_r, cy + base_r);
    painter.text(
        pos2(dim_x + 4.0, cy),
        Align2::LEFT_CENTER,
        format!("Di\n{di_mm:.0}"),
        FontId::proportional(10.0),
        theme::TEXT_PRIMARY,
    );
}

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
        painter.rect_filled(rp_rect, 1.0, Color32::from_rgba_premultiplied(58, 110, 165, 55));
        painter.rect_stroke(rp_rect, 1.0, Stroke::new(1.4, STEEL_BLUE), egui::StrokeKind::Inside);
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
    painter.line_segment([pos2(cx - noz_half_w, flg_y + flg_h), pos2(cx - noz_half_w, shell_top_y + 2.0)], teal_st);
    painter.line_segment([pos2(cx + noz_half_w, flg_y + flg_h), pos2(cx + noz_half_w, shell_top_y + 2.0)], teal_st);
    painter.line_segment([pos2(cx - noz_half_w + wall, flg_y + flg_h), pos2(cx - noz_half_w + wall, shell_top_y + 2.0)], blue_st);
    painter.line_segment([pos2(cx + noz_half_w - wall, flg_y + flg_h), pos2(cx + noz_half_w - wall, shell_top_y + 2.0)], blue_st);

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
        painter.rect_filled(cap_rect, 1.0, Color32::from_rgba_premultiplied(58, 110, 165, 42));
        painter.rect_stroke(cap_rect, 1.0, Stroke::new(1.5, STEEL_BLUE), egui::StrokeKind::Inside);
    }

    // 接管中心轴线
    draw_centerline(painter, pos2(cx, flg_y - 12.0), pos2(cx, shell_top_y + 22.0));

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

    // 鞍座腹板填充与轮廓
    let web_poly = vec![
        pos2(x_l, y_arc),
        pos2(x_r, y_arc),
        pos2(cx + base_half, base_y - 5.0),
        pos2(cx - base_half, base_y - 5.0),
    ];
    painter.add(Shape::convex_polygon(web_poly, WALL_FILL, Stroke::NONE));
    painter.line_segment([pos2(x_l, y_arc), pos2(cx - base_half + 4.0, base_y - 5.0)], steel_st);
    painter.line_segment([pos2(x_r, y_arc), pos2(cx + base_half - 4.0, base_y - 5.0)], steel_st);

    // 筋板竖线
    for fx in [-0.45_f32, 0.0, 0.45] {
        let rx_p = cx + base_half * fx;
        let top_rib = cy + (r * r - (rx_p - cx) * (rx_p - cx)).max(0.0).sqrt();
        painter.line_segment([pos2(rx_p, top_rib), pos2(rx_p, base_y - 5.0)], Stroke::new(1.0, STEEL_BLUE));
    }

    // 底板
    let base_rect = Rect::from_min_max(
        pos2(cx - base_half, base_y - 5.0),
        pos2(cx + base_half, base_y),
    );
    painter.rect_filled(base_rect, 0.5, Color32::from_rgba_premultiplied(58, 110, 165, 60));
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
    painter.line_segment([pos2(cx + base_half, base_y), pos2(dim_x + 4.0, base_y)], ang_st);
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

/// 绘制通用接管/锥壳/法兰工程示意图（备用兜底）
pub fn draw_generic_part_diagram(painter: &Painter, rect: Rect, title: &str, lines: &[String]) {
    draw_canvas(painter, rect);

    let cx = rect.center().x;
    let cy = rect.center().y - 12.0;
    let r = (rect.width().min(rect.height()) * 0.28).min(56.0);
    painter.circle_stroke(pos2(cx, cy), r, Stroke::new(2.0, theme::GH_TEAL));
    painter.circle_stroke(pos2(cx, cy), r * 0.65, Stroke::new(1.4, theme::ACCENT_BLUE));
    draw_centerline(painter, pos2(cx - r - 14.0, cy), pos2(cx + r + 14.0, cy));
    draw_centerline(painter, pos2(cx, cy - r - 14.0), pos2(cx, cy + r + 14.0));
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
