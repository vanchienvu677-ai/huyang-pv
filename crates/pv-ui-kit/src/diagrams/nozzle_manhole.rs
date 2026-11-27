//! VCAD 风格工艺接管与人孔/手孔详图（壳壁弧度、斜插、偏心、补强角焊缝、回转/吊盖开盖轨迹双视图）

use super::primitives::{
    draw_axis_centerline, draw_cad_canvas, draw_dim_h_labeled,
    draw_dim_v_labeled, draw_section_hatch_rect, draw_weld_fillet,
};
use egui::{Align2, FontId, Painter, Rect, Shape, Stroke, pos2};

/// 接管详图参数包（对标 `pipe_shell1` / `pipe_dish1` / `pipe_cone1`）
#[derive(Debug, Clone)]
pub struct NozzleDetailInput<'a> {
    pub name: &'a str,
    pub host_kind: &'a str, // "Cylinder" | "EllipticalHead" | "Cone"
    pub dn_mm: f64,
    pub proj_mm: f64,
    pub internal_proj_mm: f64,
    pub eccentricity_mm: f64,
    pub tilt_angle_deg: f64,
    pub angle_deg: f64,
    pub has_repad: bool,
    pub has_blind: bool,
    pub has_elbow: bool,
    pub flange_type: &'a str,
    pub facing: &'a str,
}

/// 绘制工艺接管工程装配剖面详图（区分宿主曲率 + 斜插 + 偏心 + 内伸 + 补强圈焊缝 + 90° 弯头）
pub fn draw_nozzle_detail_diagram(
    painter: &Painter,
    rect: Rect,
    inp: &NozzleDetailInput<'_>,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x - 8.0;
    let shell_y = rect.bottom() - 44.0;
    let flg_y = rect.top() + 36.0;
    let wall_t = 6.0_f32;
    let neck_hw = 14.0_f32;
    let flg_hw = neck_hw + 12.0;
    let flg_h = 7.5_f32;
    let ecc_px = ((inp.eccentricity_mm / 300.0) as f32 * 16.0).clamp(-16.0, 16.0);
    let tilt_shift = ((90.0 - inp.tilt_angle_deg).to_radians().tan() as f32 * 22.0).clamp(-18.0, 18.0);
    let top_cx = cx + ecc_px + tilt_shift;
    let root_cx = cx + ecc_px;

    let teal_st = Stroke::new(1.8, pal.primary_line);
    let blue_st = Stroke::new(1.2, pal.secondary_line);

    // 1. 宿主壳体曲率剖面（圆筒弧 / 椭圆封头曲弧 / 锥壳斜板）
    let arc_w = (rect.width() * 0.40).clamp(58.0, 88.0);
    for (idx, dy) in [0.0_f32, wall_t].into_iter().enumerate() {
        let mut pts = Vec::with_capacity(25);
        for i in 0..=24 {
            let u = -1.0 + 2.0 * (i as f32 / 24.0);
            let x = cx + u * arc_w;
            let curve = if inp.host_kind.contains("Cone") {
                u * 14.0
            } else if inp.host_kind.contains("Head") {
                u * u * 22.0
            } else {
                u * u * 13.0
            };
            pts.push(pos2(x, shell_y + dy + curve));
        }
        painter.add(Shape::line(pts, if idx == 0 { teal_st } else { blue_st }));
    }

    // 2. 接管管壁双线 + 内伸段 L2 + 45° 剖面斜线
    let in_ext_px = if inp.internal_proj_mm > 1.0 { 14.0_f32 } else { 0.0 };
    let noz_wall = 3.5_f32;
    for side in [-1.0_f32, 1.0_f32] {
        let p_top_o = pos2(top_cx + side * neck_hw, flg_y + flg_h);
        let p_top_i = pos2(top_cx + side * (neck_hw - noz_wall), flg_y + flg_h);
        let p_bot_o = pos2(root_cx + side * neck_hw, shell_y + wall_t + in_ext_px);
        let p_bot_i = pos2(root_cx + side * (neck_hw - noz_wall), shell_y + wall_t + in_ext_px);
        let wall_poly = if side < 0.0 {
            vec![p_top_o, p_top_i, p_bot_i, p_bot_o]
        } else {
            vec![p_top_i, p_top_o, p_bot_o, p_bot_i]
        };
        super::primitives::draw_section_hatch_polygon(painter, &wall_poly, 5.0, false, &pal);
        painter.add(Shape::closed_line(wall_poly, teal_st));
    }

    // 3. 补强圈与双向角焊缝示意
    if inp.has_repad {
        let rp_w = neck_hw + 14.0;
        let rp_r = Rect::from_min_max(
            pos2(root_cx - rp_w, shell_y - 5.0),
            pos2(root_cx + rp_w, shell_y + 1.0),
        );
        draw_section_hatch_rect(painter, rp_r, 4.5, true, &pal);
        painter.rect_stroke(rp_r, 0.0, blue_st, egui::StrokeKind::Inside);
        draw_weld_fillet(painter, pos2(root_cx - neck_hw, shell_y - 5.0), -4.5, -4.5, &pal);
        draw_weld_fillet(painter, pos2(root_cx + neck_hw, shell_y - 5.0), 4.5, -4.5, &pal);
    } else {
        draw_weld_fillet(painter, pos2(root_cx - neck_hw, shell_y), -4.5, -4.5, &pal);
        draw_weld_fillet(painter, pos2(root_cx + neck_hw, shell_y), 4.5, -4.5, &pal);
    }

    // 4. 端部管法兰与可选盲板 / 90° 弯头
    let flg_r = Rect::from_min_max(pos2(top_cx - flg_hw, flg_y), pos2(top_cx + flg_hw, flg_y + flg_h));
    draw_section_hatch_rect(painter, flg_r, 5.0, false, &pal);
    painter.rect_stroke(flg_r, 0.5, teal_st, egui::StrokeKind::Inside);
    if inp.has_blind {
        let bl = Rect::from_min_max(pos2(top_cx - flg_hw, flg_y - 5.5), pos2(top_cx + flg_hw, flg_y));
        draw_section_hatch_rect(painter, bl, 4.5, true, &pal);
        painter.rect_stroke(bl, 0.5, blue_st, egui::StrokeKind::Inside);
    }
    if inp.has_elbow {
        // 右拐 90° 弯头示意
        let el_y = flg_y - 16.0;
        painter.line_segment([pos2(top_cx - neck_hw, flg_y), pos2(top_cx + 16.0, el_y)], blue_st);
        painter.line_segment([pos2(top_cx + neck_hw, flg_y), pos2(top_cx + 26.0, el_y + 12.0)], blue_st);
    }

    // 5. 中心轴线与 VCAD 代号标注（L1 / L2 / e / α / DN）
    draw_axis_centerline(painter, pos2(cx, flg_y - 16.0), pos2(cx, shell_y + wall_t + 22.0), pal.centerline);
    if inp.eccentricity_mm.abs() > 1.0 || (inp.tilt_angle_deg - 90.0).abs() > 0.5 {
        draw_axis_centerline(
            painter,
            pos2(top_cx, flg_y - 12.0),
            pos2(root_cx, shell_y + 20.0),
            pal.highlight_line,
        );
    }

    draw_dim_h_labeled(
        painter,
        top_cx - neck_hw,
        top_cx + neck_hw,
        flg_y,
        flg_y,
        flg_y - 14.0,
        &format!("DN{:.0}", inp.dn_mm),
        true,
        &pal,
    );
    draw_dim_v_labeled(
        painter,
        flg_y,
        shell_y + wall_t + 10.0,
        top_cx + flg_hw,
        cx + arc_w * 0.5,
        rect.right() - 40.0,
        &format!("L1={:.0}", inp.proj_mm),
        true,
        &pal,
    );

    let mut tags = vec![format!("{} {}°", inp.name, inp.angle_deg.round())];
    if inp.eccentricity_mm.abs() > 0.5 {
        tags.push(format!("e={:.0}", inp.eccentricity_mm));
    }
    if (inp.tilt_angle_deg - 90.0).abs() > 0.5 {
        tags.push(format!("α={:.0}°", inp.tilt_angle_deg));
    }
    if inp.internal_proj_mm > 0.5 {
        tags.push(format!("L2={:.0}", inp.internal_proj_mm));
    }
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        tags.join(" "),
        FontId::proportional(9.8),
        pal.text_accent,
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() - 11.0),
        Align2::CENTER_CENTER,
        format!(
            "{}·{}{}{}",
            inp.flange_type,
            inp.facing,
            if inp.has_repad { "·补强圈" } else { "" },
            if inp.has_blind { "·配盲盖" } else { "" }
        ),
        FontId::proportional(9.6),
        pal.text_muted,
    );
}

/// 人孔 / 手孔双视图（左剖面 H1/H3/H4/D/b + 右/俯视图开盖铰链轨迹）
#[allow(clippy::too_many_arguments)]
pub fn draw_manhole_handhole_diagram(
    painter: &Painter,
    rect: Rect,
    is_handhole: bool,
    standard: &str,
    facing: &str,
    dn_mm: f64,
    pn_mpa: f64,
    h1_mm: f64,
    flange_od_mm: f64,
    open_dir: &str,
    has_repad: bool,
) {
    let pal = draw_cad_canvas(painter, rect);
    let left_cx = rect.left() + rect.width() * 0.34;
    let right_cx = rect.left() + rect.width() * 0.77;
    let shell_y = rect.bottom() - 42.0;
    let flg_y = rect.top() + 44.0;
    let neck_hw = if is_handhole { 14.0_f32 } else { 20.0_f32 };
    let flg_hw = neck_hw + 12.0;

    let prim_st = Stroke::new(1.7, pal.primary_line);
    let sec_st = Stroke::new(1.2, pal.secondary_line);

    // 1. 左半部：容器壳壁剖面 + 补强圈 + 人孔筒节 + 密封法兰 + 盲盖 + 回转吊臂
    let arc_w = (rect.width() * 0.25).clamp(38.0, 56.0);
    for idx in [0.0_f32, 5.5_f32] {
        let mut pts = Vec::with_capacity(17);
        for i in 0..=16 {
            let u = -1.0 + 2.0 * (i as f32 / 16.0);
            pts.push(pos2(left_cx + u * arc_w, shell_y + idx + u * u * 8.0));
        }
        painter.add(Shape::line(pts, if idx == 0.0 { prim_st } else { sec_st }));
    }
    if has_repad {
        let rp = Rect::from_min_max(pos2(left_cx - neck_hw - 10.0, shell_y - 4.5), pos2(left_cx + neck_hw + 10.0, shell_y));
        draw_section_hatch_rect(painter, rp, 4.5, true, &pal);
        painter.rect_stroke(rp, 0.0, sec_st, egui::StrokeKind::Inside);
    }
    for side in [-1.0_f32, 1.0_f32] {
        let x0 = (left_cx + side * (neck_hw - 3.5)).min(left_cx + side * neck_hw);
        let x1 = (left_cx + side * (neck_hw - 3.5)).max(left_cx + side * neck_hw);
        let wall_r = Rect::from_min_max(pos2(x0, flg_y + 7.0), pos2(x1, shell_y));
        draw_section_hatch_rect(painter, wall_r, 4.5, false, &pal);
        painter.rect_stroke(wall_r, 0.0, prim_st, egui::StrokeKind::Inside);
    }
    let flg_r = Rect::from_min_max(pos2(left_cx - flg_hw, flg_y), pos2(left_cx + flg_hw, flg_y + 7.0));
    draw_section_hatch_rect(painter, flg_r, 4.5, false, &pal);
    painter.rect_stroke(flg_r, 0.5, prim_st, egui::StrokeKind::Inside);
    let cover_r = Rect::from_min_max(pos2(left_cx - flg_hw, flg_y - 6.0), pos2(left_cx + flg_hw, flg_y));
    draw_section_hatch_rect(painter, cover_r, 4.5, true, &pal);
    painter.rect_stroke(cover_r, 0.5, sec_st, egui::StrokeKind::Inside);

    // 铰链支耳位置（根据开启方向切换左右吊耳块）
    let hinge_side = if open_dir.contains("右") { 1.0_f32 } else { -1.0_f32 };
    let hinge_x = left_cx + hinge_side * (flg_hw + 2.5);
    painter.rect_filled(
        Rect::from_center_size(pos2(hinge_x, flg_y - 3.0), egui::vec2(6.0, 12.0)),
        1.0,
        pal.weld_fill,
    );
    painter.rect_stroke(
        Rect::from_center_size(pos2(hinge_x, flg_y - 3.0), egui::vec2(6.0, 12.0)),
        1.0,
        prim_st,
        egui::StrokeKind::Inside,
    );
    draw_axis_centerline(painter, pos2(left_cx, flg_y - 16.0), pos2(left_cx, shell_y + 14.0), pal.centerline);

    draw_dim_h_labeled(
        painter,
        left_cx - flg_hw,
        left_cx + flg_hw,
        flg_y,
        flg_y,
        flg_y - 18.0,
        &format!("D={flange_od_mm:.0}"),
        true,
        &pal,
    );
    draw_dim_v_labeled(
        painter,
        flg_y,
        shell_y + 6.0,
        left_cx + flg_hw,
        left_cx + arc_w * 0.5,
        left_cx + flg_hw + 9.0,
        &format!("H1={h1_mm:.0}"),
        true,
        &pal,
    );

    // 2. 右半部：俯视投影 + 螺栓孔圈 + 铰链开盖虚线轨迹
    let plan_cy = (flg_y + shell_y) * 0.5;
    let plan_r = (rect.width() * 0.14).clamp(24.0, 34.0);
    let bore_r = plan_r * 0.62;
    painter.circle_stroke(pos2(right_cx, plan_cy), plan_r, prim_st);
    painter.circle_stroke(pos2(right_cx, plan_cy), bore_r, sec_st);
    let bolts = if is_handhole { 8 } else { 16 };
    for i in 0..bolts {
        let a = (i as f32) * std::f32::consts::TAU / bolts as f32;
        painter.circle_filled(
            pos2(right_cx + plan_r * 0.82 * a.cos(), plan_cy + plan_r * 0.82 * a.sin()),
            1.3,
            pal.secondary_line,
        );
    }
    draw_axis_centerline(painter, pos2(right_cx - plan_r - 8.0, plan_cy), pos2(right_cx + plan_r + 8.0, plan_cy), pal.centerline);
    draw_axis_centerline(painter, pos2(right_cx, plan_cy - plan_r - 8.0), pos2(right_cx, plan_cy + plan_r + 8.0), pal.centerline);

    // 回转开盖方向示意弧与提示
    let pivot = pos2(right_cx + hinge_side * (plan_r + 4.0), plan_cy);
    painter.circle_filled(pivot, 2.5, pal.highlight_line);
    painter.text(
        pos2(right_cx, plan_cy + plan_r + 14.0),
        Align2::CENTER_CENTER,
        if open_dir.trim().is_empty() { "回转开盖" } else { open_dir },
        FontId::proportional(9.5),
        pal.text_accent,
    );

    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "{} DN{dn_mm:.0} PN{pn_mpa:.1} · {facing}",
            if is_handhole { "手孔" } else { "人孔" }
        ),
        FontId::proportional(10.0),
        pal.text_accent,
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() - 11.0),
        Align2::CENTER_CENTER,
        standard,
        FontId::proportional(9.5),
        pal.text_muted,
    );
}
