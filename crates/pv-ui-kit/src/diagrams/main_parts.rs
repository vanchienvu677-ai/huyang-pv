//! 主构件工程示意图绘制（封头、筒体、锥壳、法兰、膨胀节、平台平面图）

use super::{
    DIM_DARK, DiagramPalette, STEEL_BLUE, WALL_FILL, draw_canvas, draw_centerline, draw_dim_h,
    draw_dim_v,
};
use crate::theme;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2};

/// HG/T 21543 圆形塔平台平面布置图专用黑底 CAD 配色。
///
/// 该图刻意对标高惠平台弹窗右侧「黑底 CAD 实时平面图」，在亮色界面里也保持黑底高对比，
/// 故不走随亮 / 暗主题切换的 [`DiagramPalette`]，仅在模块内集中命名，避免散落的字面量色值。
const PLATFORM_PLAN_BG: Color32 = Color32::from_rgb(10, 12, 16);
const PLATFORM_PLAN_BORDER: Color32 = Color32::from_rgb(56, 68, 82);
/// 0°/90°/180°/270° 十字中心线
const PLATFORM_PLAN_AXIS: Color32 = Color32::from_rgb(220, 62, 62);
/// 方位角文字与托架截面标记
const PLATFORM_PLAN_LABEL: Color32 = Color32::from_rgb(64, 224, 224);
/// 设备外圆
const PLATFORM_PLAN_SHELL: Color32 = Color32::from_rgb(236, 224, 58);
/// 平台内外弧与端封线
const PLATFORM_PLAN_PLATFORM: Color32 = Color32::from_rgb(56, 228, 96);
/// 托架径向槽钢与方位线
const PLATFORM_PLAN_BRACKET: Color32 = Color32::from_rgb(76, 152, 248);
/// ain / aend 引出标注
const PLATFORM_PLAN_ANGLE_TAG: Color32 = Color32::from_rgb(228, 74, 212);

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

    // 若启用复合板/堆焊复层，内壁叠加高亮色复层弧与 δc 标注（语义色取调色板 highlight_line）
    if clad_thk_mm > 0.05 {
        let clad_off = 9.0_f32;
        let clad_line = DiagramPalette::current().highlight_line;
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
        painter.add(Shape::line(cpts, Stroke::new(2.2, clad_line)));
        painter.text(
            pos2(cx - rx + 16.0, tl_y - ry * 0.45),
            Align2::LEFT_CENTER,
            format!("δc={clad_thk_mm:.1}"),
            FontId::proportional(11.0),
            clad_line,
        );
    }

    // T.L. 切线与底边
    painter.line_segment(
        [pos2(cx - rx - 14.0, tl_y), pos2(cx + rx + 26.0, tl_y)],
        dim_stroke,
    );
    painter.line_segment(
        [pos2(cx - rx, base_y), pos2(cx + rx + 26.0, base_y)],
        dim_stroke,
    );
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
    painter.rect_filled(rect, 3.0, PLATFORM_PLAN_BG);
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, PLATFORM_PLAN_BORDER),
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
    let red_st = Stroke::new(0.9, PLATFORM_PLAN_AXIS);
    painter.line_segment([pos2(cx, cy - axis_r), pos2(cx, cy + axis_r)], red_st);
    painter.line_segment([pos2(cx - axis_r, cy), pos2(cx + axis_r, cy)], red_st);
    let cyan_txt = PLATFORM_PLAN_LABEL;
    painter.text(
        pos2(cx, cy - axis_r - 7.0),
        Align2::CENTER_CENTER,
        "0°",
        FontId::proportional(10.5),
        cyan_txt,
    );
    painter.text(
        pos2(cx + axis_r + 12.0, cy),
        Align2::CENTER_CENTER,
        "90°",
        FontId::proportional(10.5),
        cyan_txt,
    );
    painter.text(
        pos2(cx, cy + axis_r + 8.0),
        Align2::CENTER_CENTER,
        "180°",
        FontId::proportional(10.5),
        cyan_txt,
    );
    painter.text(
        pos2(cx - axis_r - 14.0, cy),
        Align2::CENTER_CENTER,
        "270°",
        FontId::proportional(10.5),
        cyan_txt,
    );

    // 黄色设备外圆
    painter.circle_stroke(pos2(cx, cy), r_shell, Stroke::new(1.5, PLATFORM_PLAN_SHELL));

    // 方位角映射：0° 朝上 (-Y)，顺时针递增
    let polar = |r: f32, deg: f64| -> Pos2 {
        let rad = (deg as f32).to_radians();
        pos2(cx + r * rad.sin(), cy - r * rad.cos())
    };

    // 绿色平台内外弧 + 端封线
    let green_st = Stroke::new(1.6, PLATFORM_PLAN_PLATFORM);
    let blue_st = Stroke::new(1.1, PLATFORM_PLAN_BRACKET);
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
    painter.line_segment(
        [
            polar(r_in, start_deg + sweep_deg),
            polar(r_out, start_deg + sweep_deg),
        ],
        green_st,
    );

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
    let magenta = PLATFORM_PLAN_ANGLE_TAG;
    let p_in_lbl = polar(r_out + 12.0, start_deg);
    let p_end_lbl = polar(r_out + 12.0, start_deg + sweep_deg);
    painter.text(
        p_in_lbl,
        Align2::CENTER_CENTER,
        "ain",
        FontId::proportional(10.0),
        magenta,
    );
    painter.text(
        p_end_lbl,
        Align2::CENTER_CENTER,
        "aend",
        FontId::proportional(10.0),
        magenta,
    );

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
        egui::vec2(
            (rect.width() * 0.56).min(155.0),
            (rect.height() * 0.44).min(86.0),
        ),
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
        draw_centerline(
            painter,
            pos2(bolt_x, ring_top_y - 12.0),
            pos2(bolt_x, base_y + 10.0),
        );
        painter.rect_stroke(
            Rect::from_center_size(pos2(bolt_x, ring_top_y - 3.5), egui::vec2(8.0, 5.0)),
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
        painter.add(Shape::line(
            pts,
            if idx == 0 { blue_thick } else { inner_st },
        ));
    }

    // 切线 T.L. 与中心轴线
    let dim_st = Stroke::new(0.9, DIM_DARK);
    if straight > 0.0 {
        painter.line_segment(
            [pos2(cx - rx - 10.0, tl_y), pos2(cx + rx + 18.0, tl_y)],
            dim_st,
        );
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagrams::set_dark_cad_diagram_mode;

    /// 复层封头（`clad_thk_mm > 0` 走调色板 `highlight_line` 分支）与 HG/T 21543 平台平面
    /// 布置图（模块内具名配色常量）必须可在无头画布上完整绘制，亮 / 暗两种示意图模式都覆盖
    #[test]
    fn clad_head_and_platform_plan_preview_render_without_panic() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(320.0, 400.0));
        for dark in [false, true] {
            set_dark_cad_diagram_mode(dark);
            ctx.begin_pass(egui::RawInput::default());
            let painter = ctx.debug_painter();
            draw_elliptical_head_diagram_clad(&painter, rect, 2000.0, 20.0, 40.0, 3.0);
            draw_platform_plan_preview(
                &painter, rect, 12_000.0, 1000.0, 1050.0, 800.0, 0.0, 180.0, "0*90*180",
            );
            // 边界输入：空托架串、零尺寸、零扫掠角
            draw_platform_plan_preview(&painter, rect, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, "");
            ctx.end_pass().drop_without_applying_deltas();
        }
        set_dark_cad_diagram_mode(false);
    }
}
