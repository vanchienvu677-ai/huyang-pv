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
    draw_elliptical_head_diagram_clad(painter, rect, di_mm, thk_mm, h_mm, 0.0);
}

/// 绘制标准 2:1 椭圆封头工程剖面图（支持粉色内复层 δc 示意，对齐高惠 PV 复层弹窗）
pub fn draw_elliptical_head_diagram_clad(
    painter: &Painter,
    rect: Rect,
    di_mm: f64,
    thk_mm: f64,
    h_mm: f64,
    clad_thk_mm: f64,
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

    // 若启用复合板/堆焊复层，内壁叠加洋红色复层弧与 δc 标注
    if clad_thk_mm > 0.05 {
        let clad_off = 9.0_f32;
        let mut cpts = Vec::with_capacity(segs + 3);
        cpts.push(pos2(cx - rx + clad_off, base_y));
        cpts.push(pos2(cx - rx + clad_off, tl_y));
        for i in 0..=segs {
            let a = std::f32::consts::PI * (1.0 - i as f32 / segs as f32);
            cpts.push(pos2(
                cx + (rx - clad_off) * a.cos(),
                tl_y - (ry - clad_off * 0.7) * a.sin(),
            ));
        }
        cpts.push(pos2(cx + rx - clad_off, base_y));
        painter.add(Shape::line(cpts, Stroke::new(2.2, Color32::from_rgb(206, 56, 152))));
        painter.text(
            pos2(cx - rx + 16.0, tl_y - ry * 0.45),
            Align2::LEFT_CENTER,
            format!("δc={clad_thk_mm:.1}"),
            FontId::proportional(11.0),
            Color32::from_rgb(186, 36, 132),
        );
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

/// 绘制 HG/T 21543 圆形塔平台黑底 CAD 实时平面布置图（0°/90°/180°/270°、ain/aend 与槽钢托架）
#[allow(clippy::too_many_arguments)]
pub fn draw_platform_plan_preview(
    painter: &Painter,
    rect: Rect,
    elevation_mm: f64,
    shell_r_mm: f64,
    plat_inner_r_mm: f64,
    width_mm: f64,
    start_deg: f64,
    sweep_deg: f64,
    bracket_angles: &str,
) {
    // 黑底 CAD 画布（对齐高惠 HG/T 21543 平台弹窗右侧实时图）
    painter.rect_filled(rect, 3.0, Color32::from_rgb(10, 12, 16));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, Color32::from_rgb(56, 68, 82)),
        egui::StrokeKind::Inside,
    );

    let cx = rect.center().x;
    let cy = rect.center().y - 6.0;
    let max_px = (rect.width().min(rect.height()) * 0.40).max(40.0);
    let r_out_mm = (plat_inner_r_mm + width_mm.max(400.0)).max(shell_r_mm + 500.0);
    let scale = max_px / (r_out_mm as f32).max(1.0);
    let r_shell = (shell_r_mm as f32 * scale).clamp(16.0, max_px * 0.55);
    let r_in = (plat_inner_r_mm as f32 * scale).clamp(r_shell + 4.0, max_px * 0.72);
    let r_out = (r_out_mm as f32 * scale).min(max_px);

    // 红色 0°/90°/180°/270° 十字中心线
    let axis_r = max_px + 14.0;
    let red_st = Stroke::new(0.9, Color32::from_rgb(220, 62, 62));
    painter.line_segment([pos2(cx, cy - axis_r), pos2(cx, cy + axis_r)], red_st);
    painter.line_segment([pos2(cx - axis_r, cy), pos2(cx + axis_r, cy)], red_st);
    let cyan_txt = Color32::from_rgb(64, 224, 224);
    painter.text(pos2(cx, cy - axis_r - 7.0), Align2::CENTER_CENTER, "0°", FontId::proportional(10.5), cyan_txt);
    painter.text(pos2(cx + axis_r + 12.0, cy), Align2::CENTER_CENTER, "90°", FontId::proportional(10.5), cyan_txt);
    painter.text(pos2(cx, cy + axis_r + 8.0), Align2::CENTER_CENTER, "180°", FontId::proportional(10.5), cyan_txt);
    painter.text(pos2(cx - axis_r - 14.0, cy), Align2::CENTER_CENTER, "270°", FontId::proportional(10.5), cyan_txt);

    // 黄色设备外圆
    painter.circle_stroke(pos2(cx, cy), r_shell, Stroke::new(1.5, Color32::from_rgb(236, 224, 58)));

    // 方位角映射：0° 朝上 (-Y)，顺时针递增
    let polar = |r: f32, deg: f64| -> Pos2 {
        let rad = (deg as f32).to_radians();
        pos2(cx + r * rad.sin(), cy - r * rad.cos())
    };

    // 绿色平台内外弧 + 端封线
    let green_st = Stroke::new(1.6, Color32::from_rgb(56, 228, 96));
    let blue_st = Stroke::new(1.1, Color32::from_rgb(76, 152, 248));
    let segs = 36_usize;
    let mut in_pts = Vec::with_capacity(segs + 1);
    let mut out_pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let d = start_deg + sweep_deg * (i as f64 / segs as f64);
        in_pts.push(polar(r_in, d));
        out_pts.push(polar(r_out, d));
    }
    painter.add(Shape::line(in_pts, green_st));
    painter.add(Shape::line(out_pts, green_st));
    painter.line_segment([polar(r_in, start_deg), polar(r_out, start_deg)], green_st);
    painter.line_segment([polar(r_in, start_deg + sweep_deg), polar(r_out, start_deg + sweep_deg)], green_st);

    // 托架径向槽钢与方位线
    for tok in bracket_angles.split('*') {
        if let Ok(deg) = tok.trim().parse::<f64>() {
            painter.line_segment([polar(r_shell, deg), polar(r_out, deg)], blue_st);
            // 简化的槽钢截面标记
            let p_mid = polar(0.5 * (r_in + r_out), deg);
            painter.circle_filled(p_mid, 2.2, cyan_txt);
        }
    }

    // ain / aend 紫色引出标注
    let magenta = Color32::from_rgb(228, 74, 212);
    let p_in_lbl = polar(r_out + 12.0, start_deg);
    let p_end_lbl = polar(r_out + 12.0, start_deg + sweep_deg);
    painter.text(p_in_lbl, Align2::CENTER_CENTER, "ain", FontId::proportional(10.0), magenta);
    painter.text(p_end_lbl, Align2::CENTER_CENTER, "aend", FontId::proportional(10.0), magenta);

    // 底部青色工程图名
    painter.text(
        pos2(cx, rect.bottom() - 10.0),
        Align2::CENTER_CENTER,
        format!("EL +{elevation_mm:.0} 平台平面布置图"),
        FontId::proportional(10.5),
        cyan_txt,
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
        let leg_x0 = if side < 0.0 { wall_x - leg_w - 2.0 } else { wall_x + 2.0 };
        let leg_x1 = leg_x0 + leg_w;
        let leg_r = Rect::from_min_max(pos2(leg_x0, leg_top_y), pos2(leg_x1, base_y - 5.0));
        painter.rect_filled(leg_r, 0.5, WALL_FILL);
        painter.rect_stroke(leg_r, 0.5, steel_st, egui::StrokeKind::Inside);

        // 支腿底板
        let foot_r = Rect::from_min_max(
            pos2(leg_x0 - 4.0, base_y - 5.0),
            pos2(leg_x1 + 4.0, base_y),
        );
        painter.rect_filled(foot_r, 0.5, Color32::from_rgba_premultiplied(58, 110, 165, 65));
        painter.rect_stroke(foot_r, 0.5, steel_st, egui::StrokeKind::Inside);
    }

    // 地面线与中心轴线
    painter.line_segment(
        [pos2(cx - shell_rx - 22.0, base_y), pos2(cx + shell_rx + 24.0, base_y)],
        Stroke::new(1.0, DIM_DARK),
    );
    draw_centerline(painter, pos2(cx, top_y - 8.0), pos2(cx, base_y + 8.0));

    // 右侧支腿高度 H 尺寸线
    let dim_x = cx + shell_rx + leg_w + 15.0;
    painter.line_segment(
        [pos2(cx + shell_rx + leg_w + 2.0, leg_top_y), pos2(dim_x + 4.0, leg_top_y)],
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
        if has_repad { "含壳体补强垫板" } else { "无补强垫板" },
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
            let ear_r = Rect::from_min_max(pos2(cx - ear_w, ear_top), pos2(cx + ear_w, arc_y + 2.0));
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
            painter.line_segment([pos2(wall_x - 5.0, top_y), pos2(wall_x - 5.0, bot_y)], blue_st);

            let pad = Rect::from_min_max(pos2(wall_x, cy - 28.0), pos2(wall_x + 5.0, cy + 28.0));
            painter.rect_filled(pad, 0.5, Color32::from_rgba_premultiplied(58, 110, 165, 65));
            painter.rect_stroke(pad, 0.5, steel_st, egui::StrokeKind::Inside);

            let shaft_x1 = rect.right() - 36.0;
            let shaft = Rect::from_min_max(pos2(wall_x + 5.0, cy - 13.0), pos2(shaft_x1, cy + 13.0));
            painter.rect_filled(shaft, 1.0, WALL_FILL);
            painter.rect_stroke(shaft, 1.0, steel_st, egui::StrokeKind::Inside);

            // 端部挡板环
            let stop = Rect::from_min_max(pos2(shaft_x1, cy - 19.0), pos2(shaft_x1 + 6.0, cy + 19.0));
            painter.rect_filled(stop, 1.0, Color32::from_rgba_premultiplied(58, 110, 165, 55));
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
            // SP 侧板吊耳：左侧竖直壳体壁 + 垫板 + 带圆角销孔侧吊耳板
            let wall_x = rect.left() + 52.0;
            let cy = rect.center().y;
            let top_y = rect.top() + 28.0;
            let bot_y = rect.bottom() - 34.0;
            painter.line_segment([pos2(wall_x, top_y), pos2(wall_x, bot_y)], teal_st);
            painter.line_segment([pos2(wall_x - 5.0, top_y), pos2(wall_x - 5.0, bot_y)], blue_st);

            let pad = Rect::from_min_max(pos2(wall_x, cy - 30.0), pos2(wall_x + 5.0, cy + 30.0));
            painter.rect_filled(pad, 0.5, Color32::from_rgba_premultiplied(58, 110, 165, 65));
            painter.rect_stroke(pad, 0.5, steel_st, egui::StrokeKind::Inside);

            let tip_x = rect.right() - 38.0;
            let plate = vec![
                pos2(wall_x + 5.0, cy - 22.0),
                pos2(tip_x - 10.0, cy - 14.0),
                pos2(tip_x, cy),
                pos2(tip_x - 10.0, cy + 14.0),
                pos2(wall_x + 5.0, cy + 22.0),
            ];
            painter.add(Shape::convex_polygon(plate.clone(), WALL_FILL, Stroke::NONE));
            let mut outline = plate;
            outline.push(pos2(wall_x + 5.0, cy - 22.0));
            painter.add(Shape::line(outline, steel_st));

            // 吊装销孔
            let pin_c = pos2(tip_x - 16.0, cy);
            painter.circle_filled(pin_c, 7.0, Color32::WHITE);
            painter.circle_stroke(pin_c, 7.0, steel_st);
            draw_centerline(painter, pos2(wall_x - 12.0, cy), pos2(tip_x + 12.0, cy));
            draw_centerline(painter, pos2(pin_c.x, cy - 14.0), pos2(pin_c.x, cy + 14.0));

            draw_dim_h(painter, wall_x, tip_x, cy + 32.0);
            painter.text(
                pos2((wall_x + tip_x) * 0.5, cy + 43.0),
                Align2::CENTER_CENTER,
                format!("外伸 L = {projection_mm:.0} mm"),
                FontId::proportional(10.5),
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
    painter.line_segment([pos2(lx - 32.0, shell_y), pos2(lx + 32.0, shell_y)], teal_st);
    painter.line_segment([pos2(lx - 32.0, shell_y + 4.5), pos2(lx + 32.0, shell_y + 4.5)], blue_st);
    let neck_r = Rect::from_min_max(pos2(lx - neck_w, flg_y + 8.0), pos2(lx + neck_w, shell_y));
    painter.rect_filled(neck_r, 0.0, WALL_FILL);
    painter.rect_stroke(neck_r, 0.0, teal_st, egui::StrokeKind::Inside);
    let flg_r = Rect::from_min_max(pos2(lx - flg_w, flg_y), pos2(lx + flg_w, flg_y + 8.0));
    painter.rect_filled(flg_r, 1.0, WALL_FILL);
    painter.rect_stroke(flg_r, 1.0, steel_st, egui::StrokeKind::Inside);
    // 视镜玻璃片
    let lens_r = Rect::from_min_max(pos2(lx - neck_w + 1.0, flg_y - 3.5), pos2(lx + neck_w - 1.0, flg_y));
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
            (-15.0, -24.0), (15.0, -24.0),
            (-15.0, 0.0), (15.0, 0.0),
            (-15.0, 24.0), (15.0, 24.0),
        ] {
            painter.circle_filled(pos2(rx + bx, cy + by), 2.0, STEEL_BLUE);
        }
        draw_centerline(painter, pos2(rx, outer.top() - 8.0), pos2(rx, outer.bottom() + 8.0));
        draw_centerline(painter, pos2(outer.left() - 8.0, cy), pos2(outer.right() + 8.0, cy));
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
            painter.circle_filled(pos2(rx + 24.5 * a.cos(), cy + 24.5 * a.sin()), 2.0, STEEL_BLUE);
        }
        draw_centerline(painter, pos2(rx - r_out - 8.0, cy), pos2(rx + r_out + 8.0, cy));
        draw_centerline(painter, pos2(rx, cy - r_out - 8.0), pos2(rx, cy + r_out + 8.0));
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
    painter.line_segment([pos2(cx - half_w, top_y), pos2(cx - half_w, bot_y)], teal_st);
    painter.line_segment([pos2(cx + half_w, top_y), pos2(cx + half_w, bot_y)], teal_st);
    painter.line_segment([pos2(cx - half_w + wall, top_y), pos2(cx - half_w + wall, bot_y)], blue_st);
    painter.line_segment([pos2(cx + half_w - wall, top_y), pos2(cx + half_w - wall, bot_y)], blue_st);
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
                    painter.line_segment([pos2(x, y0), pos2(x_next, y1)], Stroke::new(0.8, STEEL_BLUE));
                    painter.line_segment([pos2(x_next, y0), pos2(x, y1)], Stroke::new(0.8, STEEL_BLUE));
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
            let pr = Rect::from_min_max(pos2(inner_l, cy - pad_h * 0.5), pos2(inner_r, cy + pad_h * 0.5));
            painter.rect_filled(pr, 0.0, Color32::from_rgba_premultiplied(16, 146, 168, 45));
            painter.rect_stroke(pr, 0.0, steel_st, egui::StrokeKind::Inside);
            for k in 1..10 {
                let x = inner_l + (inner_r - inner_l) * (k as f32 / 10.0);
                painter.line_segment([pos2(x, pr.top()), pos2(x, pr.bottom())], Stroke::new(0.7, STEEL_BLUE));
            }
            for row in 1..4 {
                let y = pr.top() + pad_h * (row as f32 / 4.0);
                painter.line_segment([pos2(inner_l, y), pos2(inner_r, y)], Stroke::new(0.7, STEEL_BLUE));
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
                painter.line_segment([pos2(deck_l, y), pos2(deck_r, y)], Stroke::new(2.0, STEEL_BLUE));
                // 降液管挡板
                let dc_x = if left_dc { inner_l + 12.0 } else { inner_r - 12.0 };
                painter.line_segment([pos2(dc_x, y - 4.0), pos2(dc_x, y + step * 0.65)], Stroke::new(1.2, STEEL_BLUE));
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
            let theta = -std::f32::consts::FRAC_PI_2
                + std::f32::consts::PI * (i as f32 / 16.0);
            pts.push(pos2(
                cx + sign * r_in * theta.cos(),
                cy + r_in * theta.sin(),
            ));
        }
        painter.add(Shape::line(pts, seam_st));
    }

    draw_centerline(painter, pos2(cx - r_out - 12.0, cy), pos2(cx + r_out + 12.0, cy));
    draw_centerline(painter, pos2(cx, cy - r_out - 10.0), pos2(cx, cy + r_out + 10.0));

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
        [pos2(cx - half_w - 14.0, bot_y + 1.0), pos2(cx + half_w + 14.0, bot_y + 1.0)],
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
    painter.add(Shape::convex_polygon(mid_pts.clone(), WALL_FILL, Stroke::NONE));
    painter.add(Shape::closed_line(mid_pts, Stroke::new(1.5, theme::ACCENT_BLUE)));

    // 左右环形边缘板（较厚外伸）
    let edge_l = Rect::from_min_max(pos2(cx - half_w - 6.0, bot_y - thk_edge), pos2(mid_l, bot_y));
    let edge_r = Rect::from_min_max(pos2(mid_r, bot_y - thk_edge), pos2(cx + half_w + 6.0, bot_y));
    for er in [edge_l, edge_r] {
        painter.rect_filled(er, 0.0, WALL_FILL);
        painter.rect_stroke(er, 0.0, Stroke::new(1.8, theme::GH_TEAL), egui::StrokeKind::Inside);
    }

    // 左右储罐底圈壁板示意
    for sign in [-1.0_f32, 1.0_f32] {
        let wx = cx + sign * (half_w - 2.0);
        painter.line_segment(
            [pos2(wx, bot_y - thk_edge), pos2(wx, bot_y - thk_edge - wall_h)],
            Stroke::new(2.2, theme::GH_TEAL),
        );
    }

    draw_centerline(painter, pos2(cx, bot_y - rise_px - wall_h - 4.0), pos2(cx, bot_y + 8.0));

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

    draw_centerline(painter, pos2(cx, eave_y - rise_px - 10.0), pos2(cx, eave_y + wall_h + 6.0));

    // 右侧矢高/锥高标注 H
    let dim_x = cx + half_w + 16.0;
    painter.line_segment([pos2(cx, eave_y - rise_px), pos2(dim_x + 4.0, eave_y - rise_px)], Stroke::new(0.8, DIM_DARK));
    painter.line_segment([pos2(cx + half_w, eave_y), pos2(dim_x + 4.0, eave_y)], Stroke::new(0.8, DIM_DARK));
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
        format!("{} · δ={thk_mm:.1}mm", if is_cone { "自支撑锥顶" } else { "自支撑拱顶" }),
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
    painter.line_segment([pos2(cx - r_top, top_y - 16.0), pos2(cx - r_top, top_y)], sh_st);
    painter.line_segment([pos2(cx + r_top, top_y - 16.0), pos2(cx + r_top, top_y)], sh_st);

    // 裙座壁剖面
    let outer = vec![
        pos2(cx - r_top, top_y),
        pos2(cx + r_top, top_y),
        pos2(cx + r_bot, bot_y),
        pos2(cx - r_bot, bot_y),
    ];
    let inner = vec![
        pos2(cx - r_top + wall, top_y),
        pos2(cx + r_top - wall, top_y),
        pos2(cx + r_bot - wall, bot_y),
        pos2(cx - r_bot + wall, bot_y),
    ];
    painter.add(Shape::convex_polygon(outer.clone(), WALL_FILL, Stroke::NONE));
    painter.add(Shape::convex_polygon(inner.clone(), Color32::WHITE, Stroke::NONE));
    let teal = Stroke::new(2.0, theme::GH_TEAL);
    let blue_in = Stroke::new(1.2, theme::ACCENT_BLUE);
    painter.line_segment([outer[0], outer[3]], teal);
    painter.line_segment([outer[1], outer[2]], teal);
    painter.line_segment([outer[0], outer[1]], teal);
    painter.line_segment([inner[0], inner[3]], blue_in);
    painter.line_segment([inner[1], inner[2]], blue_in);

    // 底部基础环及地脚螺栓座板
    let ring_r = Rect::from_min_max(
        pos2(cx - r_bot - 12.0, bot_y),
        pos2(cx + r_bot + 12.0, bot_y + 7.0),
    );
    painter.rect_filled(ring_r, 0.0, WALL_FILL);
    painter.rect_stroke(ring_r, 0.0, teal, egui::StrokeKind::Inside);
    for sign in [-1.0_f32, 1.0_f32] {
        let bx = cx + sign * (r_bot + 6.5);
        painter.line_segment([pos2(bx, bot_y - 10.0), pos2(bx, bot_y + 11.0)], Stroke::new(1.2, CENTER_RED));
    }

    draw_centerline(painter, pos2(cx, top_y - 18.0), pos2(cx, bot_y + 16.0));

    // 右侧裙座高 H
    let dim_x = cx + r_bot.max(r_top) + 18.0;
    painter.line_segment([pos2(cx + r_top, top_y), pos2(dim_x + 4.0, top_y)], Stroke::new(0.8, DIM_DARK));
    painter.line_segment([pos2(cx + r_bot + 12.0, bot_y + 7.0), pos2(dim_x + 4.0, bot_y + 7.0)], Stroke::new(0.8, DIM_DARK));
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
    draw_centerline(painter, pos2(cx - r_out - 8.0, cy), pos2(cx + r_out + 8.0, cy));
    draw_centerline(painter, pos2(cx, cy - r_out - 8.0), pos2(cx, cy + r_out + 8.0));

    // 右侧纵剖截面示意
    let sx = rect.right() - 44.0;
    let sw = 10.0_f32;
    let top_seg = Rect::from_min_max(pos2(sx, cy - r_out), pos2(sx + sw, cy - r_in));
    let bot_seg = Rect::from_min_max(pos2(sx, cy + r_in), pos2(sx + sw, cy + r_out));
    for seg in [top_seg, bot_seg] {
        painter.rect_filled(seg, 0.0, WALL_FILL);
        painter.rect_stroke(seg, 0.0, Stroke::new(1.6, theme::GH_TEAL), egui::StrokeKind::Inside);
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
        let x_shift = if row.rem_euclid(2) != 0 { step * 0.5 } else { 0.0 };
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
    painter.rect_stroke(ts_rect, 0.0, Stroke::new(2.0, theme::GH_TEAL), egui::StrokeKind::Inside);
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
    painter.line_segment([pos2(x_weld - stub_l, cy - half_h), pos2(x_weld, cy - half_h)], teal);
    painter.line_segment([pos2(x_weld - stub_l, cy + half_h), pos2(x_weld, cy + half_h)], teal);
    painter.line_segment([pos2(x_weld - stub_l, cy - half_h + 6.0), pos2(x_weld, cy - half_h + 6.0)], inner_st);
    painter.line_segment([pos2(x_weld - stub_l, cy + half_h - 6.0), pos2(x_weld, cy + half_h - 6.0)], inner_st);

    // 右侧焊接平盖厚板
    let plate_r = Rect::from_min_max(pos2(x_weld, cy - half_h - 3.0), pos2(x_weld + plate_w, cy + half_h + 3.0));
    painter.rect_filled(plate_r, 0.0, WALL_FILL);
    painter.rect_stroke(plate_r, 0.0, teal, egui::StrokeKind::Inside);

    draw_centerline(painter, pos2(x_weld - stub_l - 10.0, cy), pos2(x_weld + plate_w + 14.0, cy));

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

/// 绘制 NB/T 47065.3 立式耳式支座侧视与底板俯视双视图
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

    let cy = rect.center().y;
    let wall_x = rect.left() + 46.0;
    let teal = Stroke::new(2.0, theme::GH_TEAL);
    let blue_st = Stroke::new(1.3, theme::ACCENT_BLUE);

    // 左侧筒壁与补强垫板
    painter.line_segment([pos2(wall_x, cy - 52.0), pos2(wall_x, cy + 52.0)], teal);
    let pad = Rect::from_min_max(pos2(wall_x, cy - 36.0), pos2(wall_x + 5.0, cy + 36.0));
    painter.rect_filled(pad, 0.0, WALL_FILL);
    painter.rect_stroke(pad, 0.0, blue_st, egui::StrokeKind::Inside);

    // 耳座三角筋板 + 水平底板
    let base_y = cy + 20.0;
    let lug_w = 46.0_f32;
    let rib_pts = vec![
        pos2(wall_x + 5.0, cy - 28.0),
        pos2(wall_x + lug_w - 4.0, base_y),
        pos2(wall_x + 5.0, base_y),
    ];
    painter.add(Shape::convex_polygon(rib_pts.clone(), WALL_FILL, Stroke::NONE));
    painter.add(Shape::closed_line(rib_pts, teal));
    let base_r = Rect::from_min_max(pos2(wall_x + 5.0, base_y), pos2(wall_x + lug_w, base_y + 7.0));
    painter.rect_filled(base_r, 0.0, WALL_FILL);
    painter.rect_stroke(base_r, 0.0, teal, egui::StrokeKind::Inside);

    // 右侧底板孔型俯视（圆孔 vs 长圆孔）
    let top_cx = rect.right() - 48.0;
    let top_r = Rect::from_center_size(pos2(top_cx, cy - 2.0), egui::vec2(54.0, 42.0));
    painter.rect_filled(top_r, 2.0, WALL_FILL);
    painter.rect_stroke(top_r, 2.0, teal, egui::StrokeKind::Inside);
    draw_centerline(painter, pos2(top_r.left() - 6.0, top_r.center().y), pos2(top_r.right() + 6.0, top_r.center().y));
    if slotted_hole {
        let slot = Rect::from_center_size(top_r.center(), egui::vec2(22.0, 10.0));
        painter.rect_stroke(slot, 5.0, blue_st, egui::StrokeKind::Inside);
    } else {
        painter.circle_stroke(top_r.center(), 6.0, blue_st);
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
        format!("起始角 {start_angle_deg:.0}° · {}", if slotted_hole { "长圆孔防热胀" } else { "标准圆孔" }),
        FontId::proportional(10.2),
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
    let wall_cx = if on_inside { rect.center().x + 28.0 } else { rect.center().x - 28.0 };
    let wall_r = Rect::from_center_size(pos2(wall_cx, cy), egui::vec2(10.0, 96.0));
    let teal = Stroke::new(2.0, theme::GH_TEAL);
    painter.rect_filled(wall_r, 0.0, WALL_FILL);
    painter.rect_stroke(wall_r, 0.0, teal, egui::StrokeKind::Inside);

    let dir = if on_inside { -1.0_f32 } else { 1.0_f32 };
    let base_x = if on_inside { wall_r.left() } else { wall_r.right() };
    let web_len = 52.0_f32;
    let web_t = 7.0_f32;
    let flg_h = 26.0_f32;
    let x_tip = base_x + dir * web_len;
    let (xa, xb) = if base_x <= x_tip { (base_x, x_tip) } else { (x_tip, base_x) };

    // 按型钢类型绘制剖面
    let fill = Color32::from_rgba_premultiplied(58, 110, 165, 42);
    if profile_kind == "扁钢" || profile_kind.trim().is_empty() {
        let r = Rect::from_min_max(pos2(xa, cy - web_t * 0.5), pos2(xb, cy + web_t * 0.5));
        painter.rect_filled(r, 0.0, fill);
        painter.rect_stroke(r, 0.0, Stroke::new(1.8, theme::ACCENT_BLUE), egui::StrokeKind::Inside);
    } else if profile_kind == "等边角钢" || profile_kind == "槽钢" {
        let web = Rect::from_min_max(pos2(xa, cy - web_t * 0.5), pos2(xb, cy + web_t * 0.5));
        let flg_x0 = if dir > 0.0 { xb - web_t } else { xa };
        let flg_x1 = if dir > 0.0 { xb } else { xa + web_t };
        let flg = Rect::from_min_max(pos2(flg_x0, cy - flg_h * 0.65), pos2(flg_x1, cy + web_t * 0.5));
        painter.rect_filled(web, 0.0, fill);
        painter.rect_filled(flg, 0.0, fill);
        painter.rect_stroke(web, 0.0, Stroke::new(1.6, theme::ACCENT_BLUE), egui::StrokeKind::Inside);
        painter.rect_stroke(flg, 0.0, Stroke::new(1.6, theme::ACCENT_BLUE), egui::StrokeKind::Inside);
    } else {
        // 工字钢截面
        let web = Rect::from_min_max(pos2(xa, cy - web_t * 0.5), pos2(xb, cy + web_t * 0.5));
        let flg_x0 = if dir > 0.0 { xb - web_t } else { xa };
        let flg_x1 = if dir > 0.0 { xb } else { xa + web_t };
        let flg = Rect::from_min_max(pos2(flg_x0, cy - flg_h * 0.5), pos2(flg_x1, cy + flg_h * 0.5));
        painter.rect_filled(web, 0.0, fill);
        painter.rect_filled(flg, 0.0, fill);
        painter.rect_stroke(web, 0.0, Stroke::new(1.6, theme::ACCENT_BLUE), egui::StrokeKind::Inside);
        painter.rect_stroke(flg, 0.0, Stroke::new(1.6, theme::ACCENT_BLUE), egui::StrokeKind::Inside);
    }

    draw_centerline(painter, pos2(rect.left() + 12.0, cy), pos2(rect.right() - 12.0, cy));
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
        format!("{profile_kind} {section_model} ({})", if on_inside { "内侧" } else { "外侧" }),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specialized_engineering_diagrams_render_shapes_without_panic() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(240.0, 200.0));
        ctx.begin_pass(egui::RawInput::default());
        let painter = ctx.debug_painter();

        draw_sphere_shell_diagram(&painter, rect, 9200.0, 34.0, 5);
        draw_tank_bottom_diagram(&painter, rect, 12000.0, 8.0, 10.0, 0.015);
        draw_tank_roof_diagram(&painter, rect, 12000.0, 6.0, false, 1500.0);
        draw_tank_roof_diagram(&painter, rect, 12000.0, 6.0, true, 1200.0);
        draw_skirt_diagram(&painter, rect, 1600.0, 1800.0, 14.0, 3200.0, 1920.0, 16, "M30");
        draw_gasket_diagram(&painter, rect, 800.0, 860.0, 4.5, "PTFE包覆垫片");
        draw_tubesheet_diagram(&painter, rect, 1040.0, 65.0, 25.0, 32.0, 420);
        draw_flat_cover_diagram(&painter, rect, 820.0, 48.0, 34.5);
        draw_lug_support_diagram(&painter, rect, 4, 45.0, true, "AN-3", 80.0);
        draw_stiffener_ring_diagram(&painter, rect, "等边角钢", "∠100×10", 100.0, 10.0, 1400.0, false, 177.0);
        // 边界零值输入防呆
        draw_sphere_shell_diagram(&painter, rect, 0.0, 0.0, 0);
        draw_skirt_diagram(&painter, rect, 0.0, 0.0, 0.0, 0.0, 0.0, 0, "M20");

        let mut output = ctx.end_pass();
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}
