//! 15 类工艺附属件与特种组件 VCAD 风格工程简图（100% 替代原通用同心圆占位图）

use super::primitives::{
    draw_axis_centerline, draw_cad_canvas, draw_dim_h_labeled, draw_dim_v_labeled,
    draw_section_hatch_polygon, draw_section_hatch_rect, draw_weld_fillet,
};
use egui::{Align2, FontId, Painter, Rect, Shape, Stroke, pos2};

/// 1. 球罐赤道支柱组 (GB/T 12337-2014：球壳 + 赤道切柱 + 双层交叉拉杆 + 地脚基础)
pub fn draw_equatorial_columns_diagram(
    painter: &Painter,
    rect: Rect,
    shell_di_mm: f64,
    count: u32,
    col_od_mm: f64,
    drop_h_mm: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x - 8.0;
    let cy = rect.top() + 68.0;
    let r = (rect.width() * 0.25).clamp(32.0, 46.0);
    let base_y = rect.bottom() - 28.0;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.2, pal.secondary_line);

    painter.circle_stroke(pos2(cx, cy), r, prim);
    painter.circle_stroke(pos2(cx, cy), r - 4.0, sec);
    draw_axis_centerline(
        painter,
        pos2(cx - r - 12.0, cy),
        pos2(cx + r + 12.0, cy),
        pal.centerline,
    );
    draw_axis_centerline(
        painter,
        pos2(cx, cy - r - 10.0),
        pos2(cx, base_y + 10.0),
        pal.centerline,
    );

    // 左右赤道切线立柱 + 底板
    let col_w = 7.5_f32;
    for side in [-1.0_f32, 1.0_f32] {
        let px = cx + side * r;
        let x0 = px - col_w * 0.5;
        let col_r = Rect::from_min_max(pos2(x0, cy - 16.0), pos2(x0 + col_w, base_y - 4.0));
        draw_section_hatch_rect(painter, col_r, 5.0, false, &pal);
        painter.rect_stroke(col_r, 0.0, prim, egui::StrokeKind::Inside);
        let foot = Rect::from_min_max(pos2(x0 - 4.0, base_y - 4.0), pos2(x0 + col_w + 4.0, base_y));
        painter.rect_stroke(foot, 0.0, sec, egui::StrokeKind::Inside);
    }
    // 交叉拉杆示意（X 形拉撑）
    let brace_y0 = cy + r * 0.55;
    let brace_y1 = base_y - 16.0;
    painter.line_segment([pos2(cx - r, brace_y0), pos2(cx + r, brace_y1)], sec);
    painter.line_segment([pos2(cx + r, brace_y0), pos2(cx - r, brace_y1)], sec);
    painter.line_segment(
        [pos2(cx - r - 18.0, base_y), pos2(cx + r + 18.0, base_y)],
        Stroke::new(1.0, pal.dim_line),
    );

    draw_dim_v_labeled(
        painter,
        cy,
        base_y,
        cx + r,
        cx + r,
        rect.right() - 36.0,
        &format!("H={drop_h_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("Di={shell_di_mm:.0} · {count}柱 Φ{col_od_mm:.0}"),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 2. 外壁预焊件组（左纬圈方位角度分布 + 右单件 W1×W2×δ 垫板详图）
pub fn draw_preweld_clip_diagram(
    painter: &Painter,
    rect: Rect,
    count: u32,
    lat_deg: f64,
    width_mm: f64,
    height_mm: f64,
    azimuths_preview: &[f64],
) {
    let pal = draw_cad_canvas(painter, rect);
    let cy = rect.center().y + 2.0;
    let lx = rect.left() + rect.width() * 0.30;
    let rx = rect.left() + rect.width() * 0.74;
    let r = (rect.width().min(rect.height()) * 0.23).clamp(24.0, 38.0);
    let prim = Stroke::new(1.6, pal.primary_line);
    let sec = Stroke::new(1.2, pal.secondary_line);

    painter.circle_stroke(pos2(lx, cy), r, prim);
    draw_axis_centerline(
        painter,
        pos2(lx - r - 8.0, cy),
        pos2(lx + r + 8.0, cy),
        pal.centerline,
    );
    draw_axis_centerline(
        painter,
        pos2(lx, cy - r - 8.0),
        pos2(lx, cy + r + 8.0),
        pal.centerline,
    );
    if azimuths_preview.is_empty() {
        let n = count.clamp(1, 24);
        for i in 0..n {
            let a = (i as f32) * std::f32::consts::TAU / n as f32;
            painter.circle_filled(
                pos2(lx + (r + 3.0) * a.cos(), cy - (r + 3.0) * a.sin()),
                2.4,
                pal.highlight_line,
            );
        }
    } else {
        for &deg in azimuths_preview.iter().take(36) {
            let a = (deg as f32).to_radians();
            painter.circle_filled(
                pos2(lx + (r + 3.0) * a.cos(), cy - (r + 3.0) * a.sin()),
                2.5,
                pal.highlight_line,
            );
        }
    }

    // 右侧单块预焊板详图
    let pw = 42.0_f32;
    let ph = ((height_mm / width_mm.max(1.0)) as f32 * pw).clamp(24.0, 56.0);
    let clip_r = Rect::from_center_size(pos2(rx, cy), egui::vec2(pw, ph));
    draw_section_hatch_rect(painter, clip_r, 6.0, false, &pal);
    painter.rect_stroke(clip_r, 3.0, prim, egui::StrokeKind::Inside);
    painter.rect_stroke(clip_r.shrink(3.5), 1.5, sec, egui::StrokeKind::Inside);
    draw_dim_h_labeled(
        painter,
        clip_r.left(),
        clip_r.right(),
        clip_r.bottom(),
        clip_r.bottom(),
        clip_r.bottom() + 10.0,
        &format!("W={width_mm:.0}"),
        false,
        &pal,
    );
    draw_dim_v_labeled(
        painter,
        clip_r.top(),
        clip_r.bottom(),
        clip_r.right(),
        clip_r.right(),
        clip_r.right() + 8.0,
        &format!("H={height_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("纬角 {lat_deg:.0}° · 共 {count} 处"),
        FontId::proportional(9.8),
        pal.text_accent,
    );
    painter.text(
        pos2(lx, cy + r + 16.0),
        Align2::CENTER_CENTER,
        "方位分布环",
        FontId::proportional(9.5),
        pal.text_muted,
    );
}

/// 3. 塔器螺旋破风板 (NB/T 47041：多头连续螺旋叶片投影与导程 P/宽 W)
pub fn draw_helical_strake_diagram(
    painter: &Painter,
    rect: Rect,
    starts: u32,
    height_mm: f64,
    pitch_mm: f64,
    width_mm: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x - 10.0;
    let top_y = rect.top() + 28.0;
    let bot_y = rect.bottom() - 28.0;
    let half_w = 28.0_f32;
    let fin_w = 10.0_f32;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.4, pal.secondary_line);

    painter.line_segment([pos2(cx - half_w, top_y), pos2(cx - half_w, bot_y)], prim);
    painter.line_segment([pos2(cx + half_w, top_y), pos2(cx + half_w, bot_y)], prim);
    draw_axis_centerline(
        painter,
        pos2(cx, top_y - 8.0),
        pos2(cx, bot_y + 8.0),
        pal.centerline,
    );

    // 正面连续螺旋导流带波浪投影
    let lanes = starts.clamp(1, 4) as usize;
    let segs = 36_usize;
    for l in 0..lanes {
        let phase = (l as f32) * std::f32::consts::TAU / lanes as f32;
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let theta = u * std::f32::consts::TAU * 1.4 + phase;
            let x = cx + (half_w + fin_w * 0.5) * theta.sin();
            let y = bot_y - u * (bot_y - top_y);
            pts.push(pos2(x, y));
        }
        painter.add(Shape::line(
            pts,
            if l == 0 {
                Stroke::new(1.8, pal.highlight_line)
            } else {
                sec
            },
        ));
    }
    draw_dim_v_labeled(
        painter,
        top_y,
        bot_y,
        cx + half_w,
        cx + half_w,
        cx + half_w + 18.0,
        &format!("H={height_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("{starts}头螺旋 · 宽{width_mm:.0} 导程P={pitch_mm:.0}"),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 4. 直梯 / 螺旋盘梯工程示意图 (GB 4053.1 / HG/T 21543：护笼立面 vs 螺旋绕壁盘梯)
#[allow(clippy::too_many_arguments)]
pub fn draw_ladder_diagram(
    painter: &Painter,
    rect: Rect,
    is_spiral: bool,
    start_el_mm: f64,
    end_el_mm: f64,
    width_mm: f64,
    has_cage: bool,
    has_fall_arrester: bool,
    intermediate_platform_count: usize,
) {
    let pal = draw_cad_canvas(painter, rect);
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.2, pal.secondary_line);
    let span = (end_el_mm - start_el_mm).abs();

    if is_spiral {
        let cx = rect.center().x - 10.0;
        let top_y = rect.top() + 28.0;
        let bot_y = rect.bottom() - 28.0;
        let r = 32.0_f32;
        painter.line_segment([pos2(cx - r, top_y), pos2(cx - r, bot_y)], prim);
        painter.line_segment([pos2(cx + r, top_y), pos2(cx + r, bot_y)], prim);
        draw_axis_centerline(
            painter,
            pos2(cx, top_y - 8.0),
            pos2(cx, bot_y + 8.0),
            pal.centerline,
        );
        let steps = 10_usize;
        for i in 0..=steps {
            let u = i as f32 / steps as f32;
            let y = bot_y - u * (bot_y - top_y);
            let x_a = cx - r + u * r * 1.4;
            let x_b = x_a + 18.0;
            painter.line_segment(
                [
                    pos2(x_a.min(cx + r + 14.0), y),
                    pos2(x_b.min(cx + r + 18.0), y),
                ],
                sec,
            );
        }
        draw_dim_v_labeled(
            painter,
            top_y,
            bot_y,
            cx + r,
            cx + r,
            rect.right() - 36.0,
            &format!("ΔH={span:.0}"),
            true,
            &pal,
        );
        painter.text(
            pos2(rect.left() + 8.0, rect.top() + 12.0),
            Align2::LEFT_CENTER,
            format!("螺旋盘梯 W={width_mm:.0}"),
            FontId::proportional(9.8),
            pal.text_accent,
        );
    } else {
        let cx = rect.center().x - 12.0;
        let top_y = rect.top() + 30.0;
        let bot_y = rect.bottom() - 30.0;
        let lw = 16.0_f32;
        painter.line_segment([pos2(cx - lw, top_y), pos2(cx - lw, bot_y)], prim);
        painter.line_segment([pos2(cx + lw, top_y), pos2(cx + lw, bot_y)], prim);
        for r in 0..8 {
            let ry = top_y + 10.0 + r as f32 * ((bot_y - top_y - 20.0) / 7.0);
            painter.line_segment([pos2(cx - lw, ry), pos2(cx + lw, ry)], sec);
        }
        if has_fall_arrester {
            painter.line_segment(
                [pos2(cx, top_y), pos2(cx, bot_y)],
                Stroke::new(2.0, pal.highlight_line),
            );
        }
        if intermediate_platform_count > 0 {
            let count = intermediate_platform_count.min(5);
            for k in 0..count {
                let t = (k + 1) as f32 / (count + 1) as f32;
                let y = bot_y - t * (bot_y - top_y);
                painter.line_segment(
                    [pos2(cx - 28.0, y), pos2(cx + 28.0, y)],
                    Stroke::new(2.0, pal.highlight_line),
                );
            }
        }
        if has_cage {
            for k in 0..4 {
                let cy = top_y + 12.0 + k as f32 * ((bot_y - top_y - 46.0) / 3.0);
                let cr = Rect::from_center_size(pos2(cx, cy), egui::vec2(lw * 2.0 + 20.0, 10.0));
                painter.rect_stroke(
                    cr,
                    5.0,
                    Stroke::new(1.0, pal.highlight_line),
                    egui::StrokeKind::Inside,
                );
            }
        }
        draw_dim_h_labeled(
            painter,
            cx - lw,
            cx + lw,
            bot_y,
            bot_y,
            bot_y + 10.0,
            &format!("W={width_mm:.0}"),
            false,
            &pal,
        );
        draw_dim_v_labeled(
            painter,
            top_y,
            bot_y,
            cx + lw + 12.0,
            cx + lw + 12.0,
            rect.right() - 36.0,
            &format!("H={span:.0}"),
            true,
            &pal,
        );
        painter.text(
            pos2(rect.left() + 8.0, rect.top() + 12.0),
            Align2::LEFT_CENTER,
            format!(
                "直梯 · {}",
                if has_fall_arrester {
                    "带防坠导轨"
                } else if has_cage {
                    "带Φ700护笼"
                } else {
                    "无防护"
                }
            ),
            FontId::proportional(9.8),
            pal.text_accent,
        );
    }
}

/// 5. 铭牌座与静电接地极 (TSG 21 / HG/T 20583)
pub fn draw_nameplate_ground_diagram(
    painter: &Painter,
    rect: Rect,
    insulation_thk_mm: f64,
    has_ground_lug: bool,
    axial_mm: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let wall_x = rect.left() + 46.0;
    let cy = rect.center().y;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.2, pal.secondary_line);

    let wall_r = Rect::from_min_max(
        pos2(wall_x - 7.0, rect.top() + 28.0),
        pos2(wall_x, rect.bottom() - 30.0),
    );
    draw_section_hatch_rect(painter, wall_r, 5.0, false, &pal);
    painter.rect_stroke(wall_r, 0.0, prim, egui::StrokeKind::Inside);

    // 保温虚线与铭牌外伸角钢支架
    let ext = (24.0 + insulation_thk_mm as f32 * 0.25).clamp(26.0, 60.0);
    if insulation_thk_mm > 1.0 {
        draw_axis_centerline(
            painter,
            pos2(wall_x + ext * 0.65, rect.top() + 30.0),
            pos2(wall_x + ext * 0.65, rect.bottom() - 32.0),
            pal.dim_line,
        );
    }
    let brk = Rect::from_min_max(pos2(wall_x, cy - 22.0), pos2(wall_x + ext, cy - 16.0));
    painter.rect_stroke(brk, 0.0, prim, egui::StrokeKind::Inside);
    let brk2 = Rect::from_min_max(pos2(wall_x, cy + 4.0), pos2(wall_x + ext, cy + 10.0));
    painter.rect_stroke(brk2, 0.0, prim, egui::StrokeKind::Inside);
    draw_weld_fillet(painter, pos2(wall_x, cy - 22.0), 5.0, -5.0, &pal);

    // 铭牌面板
    let plate = Rect::from_min_max(
        pos2(wall_x + ext, cy - 28.0),
        pos2(wall_x + ext + 6.0, cy + 16.0),
    );
    draw_section_hatch_rect(painter, plate, 4.5, true, &pal);
    painter.rect_stroke(plate, 0.0, sec, egui::StrokeKind::Inside);

    // 接地极示意
    if has_ground_lug {
        let gx = rect.right() - 48.0;
        let ear = Rect::from_center_size(pos2(gx, cy + 12.0), egui::vec2(26.0, 14.0));
        painter.rect_stroke(ear, 3.0, prim, egui::StrokeKind::Inside);
        painter.circle_stroke(ear.center(), 3.2, Stroke::new(1.2, pal.highlight_line));
        painter.text(
            pos2(gx, cy + 28.0),
            Align2::CENTER_CENTER,
            "M10接地极",
            FontId::proportional(9.5),
            pal.text_muted,
        );
    }

    draw_dim_h_labeled(
        painter,
        wall_x,
        wall_x + ext,
        cy - 28.0,
        cy - 28.0,
        cy - 36.0,
        &format!("外伸>{insulation_thk_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("标高 {axial_mm:.0} · 保温={insulation_thk_mm:.0}"),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 6. 磁翻板 / 玻璃板液位计 (HG/T 21584 / 21588：双接管法兰 + 中心距 C + 指示柱)
pub fn draw_level_gauge_diagram(
    painter: &Painter,
    rect: Rect,
    is_magnetic: bool,
    dn_mm: f64,
    center_dist_mm: f64,
    proj_mm: f64,
    pn_mpa: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let wall_x = rect.left() + 48.0;
    let top_y = rect.top() + 36.0;
    let bot_y = rect.bottom() - 36.0;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.2, pal.secondary_line);

    let wall_r = Rect::from_min_max(pos2(wall_x - 7.0, top_y - 10.0), pos2(wall_x, bot_y + 10.0));
    draw_section_hatch_rect(painter, wall_r, 5.0, false, &pal);
    painter.rect_stroke(wall_r, 0.0, prim, egui::StrokeKind::Inside);

    let flg_x = wall_x + 38.0;
    let col_x = flg_x + 28.0;
    for y in [top_y + 14.0, bot_y - 14.0] {
        painter.line_segment([pos2(wall_x, y - 5.0), pos2(flg_x, y - 5.0)], prim);
        painter.line_segment([pos2(wall_x, y + 5.0), pos2(flg_x, y + 5.0)], prim);
        painter.rect_stroke(
            Rect::from_center_size(pos2(flg_x, y), egui::vec2(5.0, 18.0)),
            0.0,
            prim,
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            Rect::from_center_size(pos2(flg_x + 5.0, y), egui::vec2(5.0, 18.0)),
            0.0,
            sec,
            egui::StrokeKind::Inside,
        );
        painter.line_segment([pos2(flg_x + 7.5, y), pos2(col_x - 6.0, y)], prim);
        draw_axis_centerline(
            painter,
            pos2(wall_x - 10.0, y),
            pos2(col_x + 12.0, y),
            pal.centerline,
        );
    }

    // 液位计浮筒/玻璃板主体柱
    let body = Rect::from_min_max(pos2(col_x - 6.0, top_y), pos2(col_x + 6.0, bot_y));
    draw_section_hatch_rect(painter, body, 5.5, true, &pal);
    painter.rect_stroke(body, 1.5, prim, egui::StrokeKind::Inside);
    if is_magnetic {
        let strip = Rect::from_min_max(
            pos2(col_x + 7.0, top_y + 8.0),
            pos2(col_x + 13.0, bot_y - 8.0),
        );
        painter.rect_filled(strip, 1.0, pal.weld_fill);
        painter.rect_stroke(strip, 1.0, sec, egui::StrokeKind::Inside);
    }

    draw_dim_v_labeled(
        painter,
        top_y + 14.0,
        bot_y - 14.0,
        col_x + 14.0,
        col_x + 14.0,
        rect.right() - 40.0,
        &format!("C={center_dist_mm:.0}"),
        true,
        &pal,
    );
    draw_dim_h_labeled(
        painter,
        wall_x,
        col_x,
        bot_y,
        bot_y,
        bot_y + 14.0,
        &format!("H={proj_mm:.0}"),
        false,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "{} DN{dn_mm:.0} PN{pn_mpa:.1}",
            if is_magnetic {
                "磁翻板"
            } else {
                "玻璃板"
            }
        ),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 7. 保温支承圈 (HG/T 20583 / SH/T 3098：双圈间距 E + 外伸 W + 防积水坡口)
pub fn draw_insulation_ring_diagram(
    painter: &Painter,
    rect: Rect,
    ring_count: u32,
    spacing_mm: f64,
    width_mm: f64,
    thk_mm: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let wall_x = rect.center().x - 22.0;
    let top_y = rect.top() + 28.0;
    let bot_y = rect.bottom() - 28.0;
    let prim = Stroke::new(1.7, pal.primary_line);

    let wall_r = Rect::from_min_max(pos2(wall_x - 8.0, top_y), pos2(wall_x, bot_y));
    draw_section_hatch_rect(painter, wall_r, 5.0, false, &pal);
    painter.rect_stroke(wall_r, 0.0, prim, egui::StrokeKind::Inside);

    let ring_w = 48.0_f32;
    let ys = [top_y + 26.0, bot_y - 34.0];
    for y in ys {
        let rr = Rect::from_min_max(pos2(wall_x, y), pos2(wall_x + ring_w, y + 7.0));
        draw_section_hatch_rect(painter, rr, 4.5, true, &pal);
        painter.rect_stroke(rr, 0.0, prim, egui::StrokeKind::Inside);
        draw_weld_fillet(painter, pos2(wall_x, y), 4.5, -4.5, &pal);
    }
    // 虚线表示外包保温层
    draw_axis_centerline(
        painter,
        pos2(wall_x + ring_w + 10.0, top_y),
        pos2(wall_x + ring_w + 10.0, bot_y),
        pal.dim_line,
    );

    draw_dim_h_labeled(
        painter,
        wall_x,
        wall_x + ring_w,
        ys[1] + 7.0,
        ys[1] + 7.0,
        ys[1] + 20.0,
        &format!("W={width_mm:.0}"),
        false,
        &pal,
    );
    draw_dim_v_labeled(
        painter,
        ys[0],
        ys[1],
        wall_x + ring_w,
        wall_x + ring_w,
        wall_x + ring_w + 22.0,
        &format!("E={spacing_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("共 {ring_count} 圈 · 圈厚 δ={thk_mm:.0}"),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 8. 壳内防冲板 / 破涡器 / 液体分布管 (HG/T 20583)
pub fn draw_internal_baffle_diagram(
    painter: &Painter,
    rect: Rect,
    kind_code: &str,
    size_mm: f64,
    thk_mm: f64,
    angle_deg: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x;
    let cy = rect.center().y + 2.0;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.3, pal.secondary_line);

    let r = (rect.width().min(rect.height()) * 0.29).clamp(32.0, 48.0);
    painter.circle_stroke(pos2(cx, cy), r, prim);
    draw_axis_centerline(
        painter,
        pos2(cx - r - 12.0, cy),
        pos2(cx + r + 12.0, cy),
        pal.centerline,
    );
    draw_axis_centerline(
        painter,
        pos2(cx, cy - r - 12.0),
        pos2(cx, cy + r + 12.0),
        pal.centerline,
    );

    if kind_code.contains("分布") {
        // 环状开孔分布管 + 喷孔点
        let dr = r * 0.65;
        painter.circle_stroke(pos2(cx, cy), dr, sec);
        painter.circle_stroke(pos2(cx, cy), dr - 5.0, sec);
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
            painter.circle_filled(
                pos2(cx + (dr - 2.5) * a.cos(), cy + (dr - 2.5) * a.sin()),
                1.5,
                pal.highlight_line,
            );
        }
    } else if kind_code.contains("破涡") {
        // 十字防涡器栅板
        let k = r * 0.48;
        painter.line_segment(
            [pos2(cx - k, cy), pos2(cx + k, cy)],
            Stroke::new(2.2, pal.highlight_line),
        );
        painter.line_segment(
            [pos2(cx, cy - k), pos2(cx, cy + k)],
            Stroke::new(2.2, pal.highlight_line),
        );
    } else {
        // 入口接管 + 内防冲挡板
        let flg_y = cy - r - 14.0;
        painter.line_segment(
            [pos2(cx - 10.0, flg_y), pos2(cx - 10.0, cy - r + 5.0)],
            prim,
        );
        painter.line_segment(
            [pos2(cx + 10.0, flg_y), pos2(cx + 10.0, cy - r + 5.0)],
            prim,
        );
        let baf = Rect::from_center_size(pos2(cx, cy - r + 15.0), egui::vec2(34.0, 5.5));
        draw_section_hatch_rect(painter, baf, 4.0, false, &pal);
        painter.rect_stroke(baf, 0.0, sec, egui::StrokeKind::Inside);
    }

    draw_dim_h_labeled(
        painter,
        cx - r * 0.5,
        cx + r * 0.5,
        cy + r * 0.6,
        cy + r * 0.6,
        cy + r + 13.0,
        &format!("S={size_mm:.0} δ={thk_mm:.0}"),
        false,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("{kind_code} · 方位 {angle_deg:.0}°"),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 9. 支承式 / 刚性环支座双视图 (NB/T 47065.4 / NB/T 47065.5)
pub fn draw_bracket_support_diagram(
    painter: &Painter,
    rect: Rect,
    is_rigid_ring: bool,
    count: u32,
    height_mm: f64,
    base_w_mm: f64,
    has_repad: bool,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cy = rect.center().y + 4.0;
    let wall_x = rect.left() + 44.0;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.2, pal.secondary_line);

    // 左侧：壳壁 + 垫板 + 支承筋板/刚性环剖面
    let wall_r = Rect::from_min_max(
        pos2(wall_x - 6.0, rect.top() + 30.0),
        pos2(wall_x, rect.bottom() - 32.0),
    );
    draw_section_hatch_rect(painter, wall_r, 5.0, false, &pal);
    painter.rect_stroke(wall_r, 0.0, prim, egui::StrokeKind::Inside);

    let pad_x = if has_repad {
        let p = Rect::from_min_max(pos2(wall_x, cy - 32.0), pos2(wall_x + 4.5, cy + 32.0));
        draw_section_hatch_rect(painter, p, 4.0, true, &pal);
        painter.rect_stroke(p, 0.0, sec, egui::StrokeKind::Inside);
        wall_x + 4.5
    } else {
        wall_x
    };

    let out_w = 42.0_f32;
    let bot_y = cy + 26.0;
    let rib_pts = if is_rigid_ring {
        // 刚性环支座：上下双环板 + 梯形垂直肋板
        let top_ring = Rect::from_min_max(pos2(pad_x, cy - 26.0), pos2(pad_x + out_w, cy - 20.0));
        draw_section_hatch_rect(painter, top_ring, 4.0, false, &pal);
        painter.rect_stroke(top_ring, 0.0, prim, egui::StrokeKind::Inside);
        vec![
            pos2(pad_x, cy - 20.0),
            pos2(pad_x + out_w - 6.0, cy - 20.0),
            pos2(pad_x + out_w - 6.0, bot_y),
            pos2(pad_x, bot_y),
        ]
    } else {
        vec![
            pos2(pad_x, cy - 24.0),
            pos2(pad_x + out_w - 4.0, bot_y),
            pos2(pad_x, bot_y),
        ]
    };
    draw_section_hatch_polygon(painter, &rib_pts, 5.0, true, &pal);
    painter.add(Shape::closed_line(rib_pts, prim));
    let base_r = Rect::from_min_max(pos2(pad_x, bot_y), pos2(pad_x + out_w, bot_y + 6.5));
    draw_section_hatch_rect(painter, base_r, 4.0, false, &pal);
    painter.rect_stroke(base_r, 0.0, prim, egui::StrokeKind::Inside);

    // 右侧：环板/底板俯视孔图
    let rcx = rect.right() - 48.0;
    if is_rigid_ring {
        painter.circle_stroke(pos2(rcx, cy), 30.0, prim);
        painter.circle_stroke(pos2(rcx, cy), 19.0, sec);
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
            painter.circle_stroke(pos2(rcx + 24.5 * a.cos(), cy + 24.5 * a.sin()), 2.2, sec);
        }
    } else {
        let fp = Rect::from_center_size(pos2(rcx, cy), egui::vec2(46.0, 40.0));
        draw_section_hatch_rect(painter, fp, 6.0, true, &pal);
        painter.rect_stroke(fp, 1.5, prim, egui::StrokeKind::Inside);
        painter.circle_stroke(pos2(rcx - 10.0, cy), 3.0, sec);
        painter.circle_stroke(pos2(rcx + 10.0, cy), 3.0, sec);
    }

    draw_dim_h_labeled(
        painter,
        pad_x,
        pad_x + out_w,
        bot_y + 6.5,
        bot_y + 6.5,
        bot_y + 18.0,
        &format!("b={base_w_mm:.0}"),
        false,
        &pal,
    );
    draw_dim_v_labeled(
        painter,
        cy - 26.0,
        bot_y + 6.5,
        pad_x + out_w,
        pad_x + out_w,
        pad_x + out_w + 10.0,
        &format!("H={height_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "{} · ×{count}",
            if is_rigid_ring {
                "NB/T 47065.5 刚性环"
            } else {
                "NB/T 47065.4 支承式"
            }
        ),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 10. 超压安全泄放装置（弹簧安全阀 vs 爆破片）
pub fn draw_safety_relief_diagram(
    painter: &Painter,
    rect: Rect,
    is_rupture_disc: bool,
    dn_mm: f64,
    set_p_mpa: f64,
    proj_mm: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x - 8.0;
    let base_y = rect.bottom() - 32.0;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.3, pal.secondary_line);

    // 进口法兰底座
    let flg_r = Rect::from_center_size(pos2(cx, base_y - 10.0), egui::vec2(46.0, 7.0));
    draw_section_hatch_rect(painter, flg_r, 4.5, false, &pal);
    painter.rect_stroke(flg_r, 0.0, prim, egui::StrokeKind::Inside);

    if is_rupture_disc {
        // 爆破片夹持器 + 拱形膜片
        let hold = Rect::from_center_size(pos2(cx, base_y - 22.0), egui::vec2(44.0, 14.0));
        draw_section_hatch_rect(painter, hold, 5.0, true, &pal);
        painter.rect_stroke(hold, 0.0, prim, egui::StrokeKind::Inside);
        painter.line_segment(
            [pos2(cx - 14.0, base_y - 22.0), pos2(cx, base_y - 28.0)],
            Stroke::new(2.0, pal.highlight_line),
        );
        painter.line_segment(
            [pos2(cx, base_y - 28.0), pos2(cx + 14.0, base_y - 22.0)],
            Stroke::new(2.0, pal.highlight_line),
        );
    } else {
        // 弹簧安全阀：阀体 + 侧排出口 + 弹簧罩帽
        let body = Rect::from_min_max(
            pos2(cx - 14.0, base_y - 46.0),
            pos2(cx + 14.0, base_y - 14.0),
        );
        painter.rect_stroke(body, 2.0, prim, egui::StrokeKind::Inside);
        // 侧向泄放接管
        painter.line_segment(
            [
                pos2(cx + 14.0, base_y - 36.0),
                pos2(cx + 38.0, base_y - 36.0),
            ],
            prim,
        );
        painter.line_segment(
            [
                pos2(cx + 14.0, base_y - 22.0),
                pos2(cx + 38.0, base_y - 22.0),
            ],
            prim,
        );
        painter.rect_stroke(
            Rect::from_center_size(pos2(cx + 39.0, base_y - 29.0), egui::vec2(5.0, 22.0)),
            0.0,
            sec,
            egui::StrokeKind::Inside,
        );
        // 弹簧罩帽锯齿螺旋线
        let bonnet = Rect::from_min_max(
            pos2(cx - 10.0, rect.top() + 30.0),
            pos2(cx + 10.0, base_y - 46.0),
        );
        painter.rect_stroke(bonnet, 1.0, prim, egui::StrokeKind::Inside);
        let top_cap = Rect::from_center_size(pos2(cx, rect.top() + 26.0), egui::vec2(14.0, 7.0));
        draw_section_hatch_rect(painter, top_cap, 4.0, false, &pal);
        painter.rect_stroke(top_cap, 0.0, prim, egui::StrokeKind::Inside);
    }
    draw_axis_centerline(
        painter,
        pos2(cx, rect.top() + 18.0),
        pos2(cx, base_y + 10.0),
        pal.centerline,
    );
    draw_dim_v_labeled(
        painter,
        rect.top() + 26.0,
        base_y,
        cx + 20.0,
        cx + 23.0,
        rect.right() - 40.0,
        &format!("H={proj_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "{} DN{dn_mm:.0} P={set_p_mpa:.2}MPa",
            if is_rupture_disc {
                "爆破片"
            } else {
                "安全阀"
            }
        ),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 11. 整体夹套 / 外半管盘管 (NB/T 47003.1 / HG/T 20583：对标 `hfpipe_a~d` 半圆剖切焊缝与夹套双壁)
pub fn draw_jacket_coil_diagram(
    painter: &Painter,
    rect: Rect,
    is_coil: bool,
    jacket_len_mm: f64,
    pipe_dn_mm: f64,
    wall_thk_mm: f64,
    pitch_mm: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x - 10.0;
    let top_y = rect.top() + 30.0;
    let bot_y = rect.bottom() - 30.0;
    let half_w = 34.0_f32;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.2, pal.secondary_line);

    for side in [-1.0_f32, 1.0_f32] {
        let sx = cx + side * half_w;
        let w_rect = Rect::from_min_max(
            pos2(sx.min(sx - side * 5.0), top_y),
            pos2(sx.max(sx - side * 5.0), bot_y),
        );
        draw_section_hatch_rect(painter, w_rect, 5.0, false, &pal);
        painter.rect_stroke(w_rect, 0.0, prim, egui::StrokeKind::Inside);

        if is_coil {
            // 外贴半圆盘管截面圈 (多排对焊剖切)
            for k in 0..4 {
                let py = top_y + 18.0 + k as f32 * ((bot_y - top_y - 36.0) / 3.0);
                let r_coil = 7.5_f32;
                let mut pts = Vec::with_capacity(13);
                for i in 0..=12 {
                    let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / 12.0);
                    let ox = sx + side * (r_coil * a.cos());
                    let oy = py + r_coil * a.sin();
                    pts.push(pos2(ox, oy));
                }
                painter.add(Shape::line(pts, sec));
                draw_weld_fillet(painter, pos2(sx, py - r_coil), side * 3.5, -3.5, &pal);
                draw_weld_fillet(painter, pos2(sx, py + r_coil), side * 3.5, 3.5, &pal);
            }
        } else {
            // 整体环形夹套双壳与上下封环
            let jx = sx + side * 12.0;
            let jw = Rect::from_min_max(
                pos2(jx.min(jx + side * 4.5), top_y + 10.0),
                pos2(jx.max(jx + side * 4.5), bot_y - 10.0),
            );
            draw_section_hatch_rect(painter, jw, 5.0, true, &pal);
            painter.rect_stroke(jw, 0.0, sec, egui::StrokeKind::Inside);
            painter.line_segment([pos2(sx, top_y + 10.0), pos2(jx, top_y + 10.0)], prim);
            painter.line_segment([pos2(sx, bot_y - 10.0), pos2(jx, bot_y - 10.0)], prim);
        }
    }
    draw_axis_centerline(
        painter,
        pos2(cx, top_y - 8.0),
        pos2(cx, bot_y + 8.0),
        pal.centerline,
    );
    draw_dim_v_labeled(
        painter,
        top_y + 10.0,
        bot_y - 10.0,
        cx + half_w,
        cx + half_w,
        rect.right() - 40.0,
        &format!("L={jacket_len_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "{} DN{pipe_dn_mm:.0} δ={wall_thk_mm:.1}{}",
            if is_coil {
                "半管盘管"
            } else {
                "整体夹套"
            },
            if is_coil {
                format!(" P={pitch_mm:.0}")
            } else {
                String::new()
            }
        ),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 12. 顶置搅拌器总成 (HG/T 20569-2013：电机减速机 + 机架 + 搅拌轴 + 多层桨叶)
pub fn draw_agitator_diagram(
    painter: &Painter,
    rect: Rect,
    shaft_dia_mm: f64,
    shaft_len_mm: f64,
    impeller_dia_mm: f64,
    stages: u32,
    power_kw: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x - 8.0;
    let top_y = rect.top() + 24.0;
    let flg_y = top_y + 42.0;
    let bot_y = rect.bottom() - 26.0;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.3, pal.secondary_line);

    // 电机/减速机/机架
    let motor = Rect::from_center_size(pos2(cx, top_y + 11.0), egui::vec2(26.0, 20.0));
    draw_section_hatch_rect(painter, motor, 5.0, false, &pal);
    painter.rect_stroke(motor, 2.0, prim, egui::StrokeKind::Inside);
    let stool = Rect::from_min_max(pos2(cx - 10.0, top_y + 21.0), pos2(cx + 10.0, flg_y));
    painter.rect_stroke(stool, 0.0, sec, egui::StrokeKind::Inside);
    let m_flg = Rect::from_center_size(pos2(cx, flg_y + 3.0), egui::vec2(38.0, 6.0));
    draw_section_hatch_rect(painter, m_flg, 4.0, true, &pal);
    painter.rect_stroke(m_flg, 0.0, prim, egui::StrokeKind::Inside);

    // 搅拌轴与多层桨叶
    let shaft_end = bot_y - 10.0;
    let shaft = Rect::from_min_max(pos2(cx - 2.5, flg_y + 6.0), pos2(cx + 2.5, shaft_end));
    painter.rect_filled(shaft, 0.0, pal.section_fill);
    painter.rect_stroke(shaft, 0.0, prim, egui::StrokeKind::Inside);

    let stg = stages.clamp(1, 4);
    let imp_hw = 28.0_f32;
    for s in 0..stg {
        let iy = shaft_end - 6.0 - s as f32 * ((shaft_end - flg_y - 24.0) / stg as f32).min(26.0);
        let blade = Rect::from_center_size(pos2(cx, iy), egui::vec2(imp_hw * 2.0, 5.5));
        draw_section_hatch_rect(painter, blade, 4.0, false, &pal);
        painter.rect_stroke(blade, 0.5, sec, egui::StrokeKind::Inside);
    }
    draw_axis_centerline(
        painter,
        pos2(cx, top_y - 4.0),
        pos2(cx, bot_y + 4.0),
        pal.centerline,
    );
    draw_dim_h_labeled(
        painter,
        cx - imp_hw,
        cx + imp_hw,
        shaft_end - 4.0,
        shaft_end - 4.0,
        bot_y + 6.0,
        &format!("桨Φ{impeller_dia_mm:.0}"),
        false,
        &pal,
    );
    draw_dim_v_labeled(
        painter,
        flg_y + 6.0,
        shaft_end,
        cx + 18.0,
        cx + imp_hw,
        rect.right() - 40.0,
        &format!("L={shaft_len_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("轴Φ{shaft_dia_mm:.0} · {stages}层 · {power_kw:.1}kW"),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 13. 呼吸阀 + 阻火器总装图 (SY/T 0511 / GB/T 13347)
pub fn draw_breather_arrestor_diagram(
    painter: &Painter,
    rect: Rect,
    dn_mm: f64,
    proj_mm: f64,
    has_arrestor: bool,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x;
    let base_y = rect.bottom() - 32.0;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.3, pal.secondary_line);

    let top_flg_y = if has_arrestor {
        let ar = Rect::from_center_size(pos2(cx, base_y - 20.0), egui::vec2(38.0, 20.0));
        draw_section_hatch_rect(painter, ar, 4.5, false, &pal);
        painter.rect_stroke(ar, 2.0, sec, egui::StrokeKind::Inside);
        // 阻火波纹芯网格线
        for i in -2..=2 {
            painter.line_segment(
                [
                    pos2(cx + i as f32 * 5.0, ar.top() + 2.0),
                    pos2(cx + i as f32 * 5.0, ar.bottom() - 2.0),
                ],
                Stroke::new(0.8, pal.highlight_line),
            );
        }
        base_y - 34.0
    } else {
        base_y - 14.0
    };

    // 呼吸阀防雨罩 + 左右双呼出/吸入腔室
    let body = Rect::from_center_size(pos2(cx, top_flg_y - 16.0), egui::vec2(34.0, 24.0));
    painter.rect_stroke(body, 2.0, prim, egui::StrokeKind::Inside);
    let hood_pts = vec![
        pos2(cx - 28.0, top_flg_y - 28.0),
        pos2(cx + 28.0, top_flg_y - 28.0),
        pos2(cx + 18.0, top_flg_y - 38.0),
        pos2(cx - 18.0, top_flg_y - 38.0),
    ];
    draw_section_hatch_polygon(painter, &hood_pts, 5.0, true, &pal);
    painter.add(Shape::closed_line(hood_pts, prim));

    draw_axis_centerline(
        painter,
        pos2(cx, top_flg_y - 46.0),
        pos2(cx, base_y + 10.0),
        pal.centerline,
    );
    draw_dim_v_labeled(
        painter,
        top_flg_y - 38.0,
        base_y,
        cx + 28.0,
        cx + 20.0,
        rect.right() - 40.0,
        &format!("H={proj_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "呼吸阀 DN{dn_mm:.0}{}",
            if has_arrestor { " + 阻火器" } else { "" }
        ),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 14. 牺牲阳极防腐块组 (GB/T 4948-2002)
pub fn draw_cathodic_anode_diagram(
    painter: &Painter,
    rect: Rect,
    count: u32,
    length_mm: f64,
    axial_mm: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x;
    let base_y = rect.bottom() - 36.0;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.3, pal.secondary_line);

    // 壳底弧与双支角钢焊接阳极棒
    painter.line_segment(
        [
            pos2(rect.left() + 26.0, base_y),
            pos2(rect.right() - 26.0, base_y),
        ],
        prim,
    );
    let bar = Rect::from_center_size(pos2(cx, base_y - 24.0), egui::vec2(96.0, 14.0));
    draw_section_hatch_rect(painter, bar, 5.0, false, &pal);
    painter.rect_stroke(bar, 1.0, prim, egui::StrokeKind::Inside);
    for sx in [cx - 32.0, cx + 32.0] {
        painter.line_segment([pos2(sx, base_y - 17.0), pos2(sx, base_y)], sec);
        draw_weld_fillet(painter, pos2(sx, base_y), 4.0, -4.0, &pal);
    }
    draw_dim_h_labeled(
        painter,
        bar.left(),
        bar.right(),
        bar.top(),
        bar.top(),
        bar.top() - 12.0,
        &format!("L={length_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!("GB/T 4948 牺牲阳极 ×{count} · 标高 {axial_mm:.0}"),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}

/// 15. 排净口 / 放空口 / 虹吸弯管 (HG/T 20583)
pub fn draw_drain_vent_diagram(
    painter: &Painter,
    rect: Rect,
    is_vent: bool,
    is_siphon: bool,
    dn_mm: f64,
    proj_mm: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x - 6.0;
    let prim = Stroke::new(1.7, pal.primary_line);
    let sec = Stroke::new(1.3, pal.secondary_line);

    let (arc_y, flg_y, dir) = if is_vent {
        (rect.bottom() - 48.0, rect.top() + 34.0, -1.0_f32)
    } else {
        (rect.top() + 48.0, rect.bottom() - 34.0, 1.0_f32)
    };
    let mut arc_pts = Vec::with_capacity(21);
    for i in 0..=20 {
        let u = -1.0 + 2.0 * (i as f32 / 20.0);
        arc_pts.push(pos2(cx + u * 66.0, arc_y - dir * u * u * 16.0));
    }
    painter.add(Shape::line(arc_pts, prim));

    let y0 = arc_y.min(flg_y);
    let y1 = arc_y.max(flg_y);
    let neck = Rect::from_min_max(pos2(cx - 10.0, y0), pos2(cx + 10.0, y1));
    draw_section_hatch_rect(painter, neck, 5.0, false, &pal);
    painter.rect_stroke(neck, 0.0, prim, egui::StrokeKind::Inside);

    let flg = Rect::from_center_size(pos2(cx, flg_y), egui::vec2(38.0, 7.0));
    draw_section_hatch_rect(painter, flg, 4.5, true, &pal);
    painter.rect_stroke(flg, 0.0, prim, egui::StrokeKind::Inside);

    if is_siphon {
        // 内伸弧弯吸管探底端
        painter.line_segment([pos2(cx, y0), pos2(cx, arc_y - dir * 18.0)], sec);
        painter.line_segment(
            [
                pos2(cx, arc_y - dir * 18.0),
                pos2(cx + 22.0, arc_y - dir * 14.0),
            ],
            sec,
        );
    }

    draw_axis_centerline(
        painter,
        pos2(cx, y0 - 10.0),
        pos2(cx, y1 + 10.0),
        pal.centerline,
    );
    draw_dim_v_labeled(
        painter,
        y0,
        y1,
        cx + 19.0,
        cx + 19.0,
        rect.right() - 40.0,
        &format!("H={proj_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "{} DN{dn_mm:.0}",
            if is_siphon {
                "虹吸排液"
            } else if is_vent {
                "最高放空"
            } else {
                "零死区排净"
            }
        ),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}
