//! VCAD 风格工艺接管与人孔/手孔详图（壳壁弧度、斜插、偏心、补强角焊缝、回转/吊盖开盖轨迹双视图）

use super::primitives::{
    draw_axis_centerline, draw_cad_canvas, draw_dim_h_labeled, draw_dim_v_labeled,
    draw_section_hatch_rect, draw_weld_fillet,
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
pub fn draw_nozzle_detail_diagram(painter: &Painter, rect: Rect, inp: &NozzleDetailInput<'_>) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x - 8.0;
    let shell_y = rect.bottom() - 44.0;
    let flg_y = rect.top() + 36.0;
    let wall_t = 6.0_f32;
    let neck_hw = 14.0_f32;
    let flg_hw = neck_hw + 12.0;
    let flg_h = 7.5_f32;
    let ecc_px = ((inp.eccentricity_mm / 300.0) as f32 * 16.0).clamp(-16.0, 16.0);
    let tilt_shift =
        ((90.0 - inp.tilt_angle_deg).to_radians().tan() as f32 * 22.0).clamp(-18.0, 18.0);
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
    let in_ext_px = if inp.internal_proj_mm > 1.0 {
        14.0_f32
    } else {
        0.0
    };
    let noz_wall = 3.5_f32;
    for side in [-1.0_f32, 1.0_f32] {
        let p_top_o = pos2(top_cx + side * neck_hw, flg_y + flg_h);
        let p_top_i = pos2(top_cx + side * (neck_hw - noz_wall), flg_y + flg_h);
        let p_bot_o = pos2(root_cx + side * neck_hw, shell_y + wall_t + in_ext_px);
        let p_bot_i = pos2(
            root_cx + side * (neck_hw - noz_wall),
            shell_y + wall_t + in_ext_px,
        );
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
        draw_weld_fillet(
            painter,
            pos2(root_cx - neck_hw, shell_y - 5.0),
            -4.5,
            -4.5,
            &pal,
        );
        draw_weld_fillet(
            painter,
            pos2(root_cx + neck_hw, shell_y - 5.0),
            4.5,
            -4.5,
            &pal,
        );
    } else {
        draw_weld_fillet(painter, pos2(root_cx - neck_hw, shell_y), -4.5, -4.5, &pal);
        draw_weld_fillet(painter, pos2(root_cx + neck_hw, shell_y), 4.5, -4.5, &pal);
    }

    // 4. 端部管法兰与可选盲板 / 90° 弯头
    let flg_r = Rect::from_min_max(
        pos2(top_cx - flg_hw, flg_y),
        pos2(top_cx + flg_hw, flg_y + flg_h),
    );
    draw_section_hatch_rect(painter, flg_r, 5.0, false, &pal);
    painter.rect_stroke(flg_r, 0.5, teal_st, egui::StrokeKind::Inside);
    if inp.has_blind {
        let bl = Rect::from_min_max(
            pos2(top_cx - flg_hw, flg_y - 5.5),
            pos2(top_cx + flg_hw, flg_y),
        );
        draw_section_hatch_rect(painter, bl, 4.5, true, &pal);
        painter.rect_stroke(bl, 0.5, blue_st, egui::StrokeKind::Inside);
    }
    if inp.has_elbow {
        // 右拐 90° 弯头示意
        let el_y = flg_y - 16.0;
        painter.line_segment(
            [pos2(top_cx - neck_hw, flg_y), pos2(top_cx + 16.0, el_y)],
            blue_st,
        );
        painter.line_segment(
            [
                pos2(top_cx + neck_hw, flg_y),
                pos2(top_cx + 26.0, el_y + 12.0),
            ],
            blue_st,
        );
    }

    // 5. 中心轴线与 VCAD 代号标注（L1 / L2 / e / α / DN）
    draw_axis_centerline(
        painter,
        pos2(cx, flg_y - 16.0),
        pos2(cx, shell_y + wall_t + 22.0),
        pal.centerline,
    );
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

/// 人孔 / 手孔 1:1 VCAD / 高惠风格双视图输入参数
#[derive(Debug, Clone)]
pub struct ManholeDiagramInput<'a> {
    pub is_handhole: bool,
    pub standard: &'a str,
    pub open_mechanism: &'a str,
    pub facing: &'a str,
    pub dn_mm: f64,
    pub pn_mpa: f64,
    pub h1_mm: f64,
    pub h3_arm_mm: f64,
    pub h4_face_mm: f64,
    pub flange_od_mm: f64,
    pub bolt_count: u32,
    pub open_dir: &'a str,
    pub has_repad: bool,
    /// 开盖预览角度（度，0° 为闭合，> 0.5° 时在右俯视图叠加开盖扫掠轨迹与虚影盖板）
    pub open_angle_deg: f64,
}

/// 人孔 / 手孔双视图（兼容旧调用入口，委托至 `draw_manhole_handhole_detail`）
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
    let mech = if standard.contains("21515") {
        "常压盲盖"
    } else if standard.contains("21519")
        || standard.contains("21520")
        || standard.contains("21521")
        || standard.contains("21599")
    {
        "垂直吊盖"
    } else if standard.contains("21522")
        || standard.contains("21523")
        || standard.contains("21524")
        || open_dir.contains("水平")
    {
        "水平吊盖"
    } else if standard.contains("21525")
        || standard.contains("21533")
        || standard.contains("21534")
        || standard.contains("21535")
    {
        "快开"
    } else if standard.contains("21526") {
        "长圆"
    } else {
        "回转盖"
    };
    draw_manhole_handhole_detail(
        painter,
        rect,
        &ManholeDiagramInput {
            is_handhole,
            standard,
            open_mechanism: mech,
            facing,
            dn_mm,
            pn_mpa,
            h1_mm,
            h3_arm_mm: 0.0,
            h4_face_mm: 0.0,
            flange_od_mm,
            bolt_count: if is_handhole { 8 } else { 16 },
            open_dir,
            has_repad,
            open_angle_deg: 0.0,
        },
    );
}

/// 人孔 / 手孔 1:1 工程蓝图双视图（左剖面：带颈锥颈/突面台阶/90°弯管吊臂/铰链/手轮 + 右俯视：圆形/长圆形螺孔与开盖轨迹）
pub fn draw_manhole_handhole_detail(painter: &Painter, rect: Rect, inp: &ManholeDiagramInput<'_>) {
    let pal = draw_cad_canvas(painter, rect);
    let left_cx = rect.left() + rect.width() * 0.34;
    let right_cx = rect.left() + rect.width() * 0.77;
    let shell_y = rect.bottom() - 40.0;
    let flg_y = rect.top() + 52.0;
    let neck_hw = if inp.is_handhole { 13.0_f32 } else { 18.0_f32 };
    let flg_hw = neck_hw + 12.0;

    let prim_st = Stroke::new(1.7, pal.primary_line);
    let sec_st = Stroke::new(1.2, pal.secondary_line);
    let hi_st = Stroke::new(1.6, pal.highlight_line);

    let has_taper_hub = inp.h4_face_mm > 56.0
        || inp.standard.contains("21517")
        || inp.standard.contains("21518")
        || inp.standard.contains("21519")
        || inp.standard.contains("21520")
        || inp.standard.contains("21521")
        || inp.standard.contains("21522")
        || inp.standard.contains("21523")
        || inp.standard.contains("21524")
        || inp.standard.contains("21530")
        || inp.standard.contains("21531")
        || inp.standard.contains("21532")
        || inp.standard.contains("21596")
        || inp.standard.contains("21599");
    let has_rf = !inp.facing.eq_ignore_ascii_case("FF");
    let is_oblong = inp.standard.contains("21526") || inp.open_mechanism.contains("长圆");
    let is_davit = inp.open_mechanism.contains("吊盖") || inp.open_dir.contains("水平");
    let is_quick = inp.open_mechanism.contains("快开");
    let is_atm = inp.open_mechanism.contains("常压盲盖");
    let hinge_side = if inp.open_dir.contains("左") {
        -1.0_f32
    } else {
        1.0_f32
    };

    // 1. 左半部：壳壁剖面 + 可选补强圈 + 筒节 + 带颈锥颈 + 法兰 + 密封面台阶 + 盲盖
    let arc_w = (rect.width() * 0.24).clamp(36.0, 54.0);
    for idx in [0.0_f32, 5.0_f32] {
        let mut pts = Vec::with_capacity(17);
        for i in 0..=16 {
            let u = -1.0 + 2.0 * (i as f32 / 16.0);
            pts.push(pos2(left_cx + u * arc_w, shell_y + idx + u * u * 7.5));
        }
        painter.add(Shape::line(pts, if idx == 0.0 { prim_st } else { sec_st }));
    }
    if inp.has_repad {
        let rp = Rect::from_min_max(
            pos2(left_cx - neck_hw - 10.0, shell_y - 4.5),
            pos2(left_cx + neck_hw + 10.0, shell_y),
        );
        draw_section_hatch_rect(painter, rp, 4.5, true, &pal);
        painter.rect_stroke(rp, 0.0, sec_st, egui::StrokeKind::Inside);
    }

    let hub_h = if has_taper_hub { 10.0_f32 } else { 0.0_f32 };
    let flg_h = 6.5_f32;
    let cover_h = 5.5_f32;
    let rf_gap = if has_rf { 2.0_f32 } else { 0.0_f32 };

    for side in [-1.0_f32, 1.0_f32] {
        let x_in = left_cx + side * (neck_hw - 3.5);
        let x_out = left_cx + side * neck_hw;
        let wall_r = Rect::from_min_max(
            pos2(x_in.min(x_out), flg_y + flg_h + hub_h),
            pos2(x_in.max(x_out), shell_y),
        );
        draw_section_hatch_rect(painter, wall_r, 4.5, false, &pal);
        painter.rect_stroke(wall_r, 0.0, prim_st, egui::StrokeKind::Inside);
        if has_taper_hub {
            let hub_poly = vec![
                pos2(x_in, flg_y + flg_h),
                pos2(left_cx + side * (neck_hw + 5.0), flg_y + flg_h),
                pos2(x_out, flg_y + flg_h + hub_h),
                pos2(x_in, flg_y + flg_h + hub_h),
            ];
            super::primitives::draw_section_hatch_polygon(painter, &hub_poly, 4.5, false, &pal);
            painter.add(Shape::closed_line(hub_poly, prim_st));
        }
    }

    let flg_r = Rect::from_min_max(
        pos2(left_cx - flg_hw, flg_y),
        pos2(left_cx + flg_hw, flg_y + flg_h),
    );
    draw_section_hatch_rect(painter, flg_r, 4.5, false, &pal);
    painter.rect_stroke(flg_r, 0.5, prim_st, egui::StrokeKind::Inside);
    if has_rf {
        let rf_hw = neck_hw + 6.0;
        let rf_r = Rect::from_min_max(
            pos2(left_cx - rf_hw, flg_y - rf_gap),
            pos2(left_cx + rf_hw, flg_y),
        );
        painter.rect_filled(rf_r, 0.0, pal.weld_fill);
        painter.rect_stroke(rf_r, 0.0, sec_st, egui::StrokeKind::Inside);
    }
    let cover_top_y = flg_y - rf_gap - cover_h;
    let cover_r = Rect::from_min_max(
        pos2(left_cx - flg_hw, cover_top_y),
        pos2(left_cx + flg_hw, flg_y - rf_gap),
    );
    draw_section_hatch_rect(painter, cover_r, 4.5, true, &pal);
    painter.rect_stroke(cover_r, 0.5, sec_st, egui::StrokeKind::Inside);

    // 2. 按人孔机构类型绘制 1:1 启闭机构剖面
    if is_davit {
        let sleeve_x = left_cx + hinge_side * (flg_hw + 5.5);
        let sleeve_r = Rect::from_min_max(
            pos2(sleeve_x - 3.0, flg_y - 2.0),
            pos2(sleeve_x + 3.0, flg_y + flg_h + 18.0),
        );
        painter.rect_filled(sleeve_r, 0.5, pal.weld_fill);
        painter.rect_stroke(sleeve_r, 0.5, prim_st, egui::StrokeKind::Inside);
        painter.line_segment(
            [
                pos2(left_cx + hinge_side * neck_hw, flg_y + flg_h + 10.0),
                pos2(sleeve_x - hinge_side * 3.0, flg_y + flg_h + 10.0),
            ],
            sec_st,
        );
        let arm_y = cover_top_y - 16.0;
        let bend_r = 10.0_f32;
        let bend_cx = sleeve_x - hinge_side * bend_r;
        let bend_cy = arm_y + bend_r;
        let mut arm_pts = Vec::with_capacity(14);
        arm_pts.push(pos2(sleeve_x, flg_y - 2.0));
        arm_pts.push(pos2(sleeve_x, bend_cy));
        for k in 1..=8 {
            let t = k as f32 / 8.0;
            let a = t * std::f32::consts::FRAC_PI_2;
            arm_pts.push(pos2(
                bend_cx + hinge_side * bend_r * a.cos(),
                bend_cy - bend_r * a.sin(),
            ));
        }
        arm_pts.push(pos2(left_cx - hinge_side * 3.0, arm_y));
        painter.add(Shape::line(arm_pts, hi_st));
        painter.line_segment(
            [pos2(left_cx, arm_y - 6.0), pos2(left_cx, cover_top_y)],
            prim_st,
        );
        painter.rect_stroke(
            Rect::from_center_size(pos2(left_cx, arm_y - 3.5), egui::vec2(6.5, 4.0)),
            0.5,
            prim_st,
            egui::StrokeKind::Inside,
        );
        painter.circle_stroke(pos2(left_cx, cover_top_y - 3.0), 3.0, sec_st);
    } else if is_quick {
        let hinge_x = left_cx + hinge_side * (flg_hw + 3.0);
        painter.rect_filled(
            Rect::from_center_size(pos2(hinge_x, flg_y - 2.0), egui::vec2(5.5, 11.0)),
            1.0,
            pal.weld_fill,
        );
        painter.rect_stroke(
            Rect::from_center_size(pos2(hinge_x, flg_y - 2.0), egui::vec2(5.5, 11.0)),
            1.0,
            prim_st,
            egui::StrokeKind::Inside,
        );
        let wheel_y = cover_top_y - 12.0;
        painter.line_segment(
            [pos2(left_cx, cover_top_y), pos2(left_cx, wheel_y)],
            prim_st,
        );
        painter.line_segment(
            [pos2(left_cx - 14.0, wheel_y), pos2(left_cx + 14.0, wheel_y)],
            hi_st,
        );
        painter.circle_filled(pos2(left_cx - 14.0, wheel_y), 2.0, pal.highlight_line);
        painter.circle_filled(pos2(left_cx + 14.0, wheel_y), 2.0, pal.highlight_line);
    } else if is_atm {
        for sx in [-1.0_f32, 1.0_f32] {
            let hx = left_cx + sx * (flg_hw * 0.48);
            painter.add(Shape::line(
                vec![
                    pos2(hx - 4.0, cover_top_y),
                    pos2(hx - 4.0, cover_top_y - 5.5),
                    pos2(hx + 4.0, cover_top_y - 5.5),
                    pos2(hx + 4.0, cover_top_y),
                ],
                hi_st,
            ));
        }
    } else {
        let hinge_x = left_cx + hinge_side * (flg_hw + 3.5);
        let hbox = Rect::from_center_size(pos2(hinge_x, flg_y - 2.0), egui::vec2(6.5, 12.0));
        painter.rect_filled(hbox, 1.0, pal.weld_fill);
        painter.rect_stroke(hbox, 1.0, prim_st, egui::StrokeKind::Inside);
        let hx = left_cx - hinge_side * (flg_hw * 0.48);
        painter.add(Shape::line(
            vec![
                pos2(hx - 4.0, cover_top_y),
                pos2(hx - 4.0, cover_top_y - 5.5),
                pos2(hx + 4.0, cover_top_y - 5.5),
                pos2(hx + 4.0, cover_top_y),
            ],
            sec_st,
        ));
    }

    draw_axis_centerline(
        painter,
        pos2(left_cx, cover_top_y - 22.0),
        pos2(left_cx, shell_y + 12.0),
        pal.centerline,
    );

    draw_dim_h_labeled(
        painter,
        left_cx - flg_hw,
        left_cx + flg_hw,
        flg_y,
        flg_y,
        rect.top() + 24.0,
        &format!("D={:.0}", inp.flange_od_mm),
        true,
        &pal,
    );
    draw_dim_v_labeled(
        painter,
        flg_y,
        shell_y + 5.0,
        left_cx + flg_hw,
        left_cx + arc_w * 0.5,
        left_cx + flg_hw + 12.0,
        &format!("H1={:.0}", inp.h1_mm),
        true,
        &pal,
    );

    // 3. 右半部：俯视投影（圆形或 HG/T 21526 长圆跑道型 + 螺栓孔 + 开盖轨迹与虚影）
    let plan_cy = (flg_y + shell_y) * 0.5;
    let plan_r = (rect.width() * 0.135).clamp(23.0, 33.0);
    let bolts = inp.bolt_count.clamp(6, 24);
    let (pivot_rx, half_flat_px) = if is_oblong {
        let hf = (plan_r * 0.24).clamp(5.0, 9.0);
        let rx_o = plan_r * 0.82;
        let rx_i = rx_o * 0.62;
        let draw_rt = |r: f32, st: Stroke| {
            let mut pts = Vec::with_capacity(34);
            for i in 0..=16 {
                let a = (i as f32) * std::f32::consts::PI / 16.0;
                pts.push(pos2(right_cx + r * a.cos(), plan_cy - hf - r * a.sin()));
            }
            for i in 0..=16 {
                let a = std::f32::consts::PI + (i as f32) * std::f32::consts::PI / 16.0;
                pts.push(pos2(right_cx + r * a.cos(), plan_cy + hf - r * a.sin()));
            }
            painter.add(Shape::closed_line(pts, st));
        };
        draw_rt(rx_o, prim_st);
        draw_rt(rx_i, sec_st);
        let rb = rx_o * 0.82;
        let s_len = 2.0 * hf;
        let a_len = std::f32::consts::PI * rb;
        let perim = 2.0 * s_len + 2.0 * a_len;
        let step = perim / (bolts as f32);
        for i in 0..bolts {
            let mut s = ((i as f32 + 0.5) * step) % perim;
            let (bx, by) = if s < s_len {
                (rb, -hf + s)
            } else {
                s -= s_len;
                if s < a_len {
                    let a = (s / a_len) * std::f32::consts::PI;
                    (rb * a.cos(), hf + rb * a.sin())
                } else {
                    s -= a_len;
                    if s < s_len {
                        (-rb, hf - s)
                    } else {
                        s -= s_len;
                        let a = std::f32::consts::PI + (s / a_len) * std::f32::consts::PI;
                        (rb * a.cos(), -hf + rb * a.sin())
                    }
                }
            };
            painter.circle_filled(pos2(right_cx + bx, plan_cy + by), 1.2, pal.secondary_line);
        }
        (rx_o, hf)
    } else {
        let bore_r = plan_r * 0.62;
        painter.circle_stroke(pos2(right_cx, plan_cy), plan_r, prim_st);
        painter.circle_stroke(pos2(right_cx, plan_cy), bore_r, sec_st);
        for i in 0..bolts {
            let a = (i as f32 + 0.5) * std::f32::consts::TAU / bolts as f32;
            painter.circle_filled(
                pos2(
                    right_cx + plan_r * 0.82 * a.cos(),
                    plan_cy + plan_r * 0.82 * a.sin(),
                ),
                1.2,
                pal.secondary_line,
            );
        }
        (plan_r, 0.0_f32)
    };
    draw_axis_centerline(
        painter,
        pos2(right_cx - pivot_rx - 8.0, plan_cy),
        pos2(right_cx + pivot_rx + 8.0, plan_cy),
        pal.centerline,
    );
    draw_axis_centerline(
        painter,
        pos2(right_cx, plan_cy - pivot_rx - half_flat_px - 8.0),
        pos2(right_cx, plan_cy + pivot_rx + half_flat_px + 8.0),
        pal.centerline,
    );

    let pivot = pos2(right_cx + hinge_side * (pivot_rx + 4.5), plan_cy);
    if is_davit {
        painter.circle_stroke(pivot, 3.2, hi_st);
        painter.line_segment([pivot, pos2(right_cx, plan_cy)], hi_st);
        painter.circle_filled(pos2(right_cx, plan_cy), 2.8, pal.highlight_line);
    } else if !is_atm {
        painter.circle_filled(pivot, 2.5, pal.highlight_line);
    }

    // 开盖角度动态扫掠轨迹与虚影盖板（> 0.5° 时叠加显示）
    let open_deg = (inp.open_angle_deg as f32).clamp(0.0, 120.0);
    if open_deg > 0.5 && !is_atm {
        let sweep_r = (pivot.x - right_cx).abs();
        let start_ang = if hinge_side > 0.0 {
            std::f32::consts::PI
        } else {
            0.0_f32
        };
        let end_ang = start_ang + hinge_side * open_deg.to_radians();
        let ghost_st = Stroke::new(1.1, pal.highlight_line);
        let steps = 14usize;
        for k in 0..steps {
            if k % 2 == 1 {
                continue;
            }
            let a0 = start_ang + (end_ang - start_ang) * (k as f32 / steps as f32);
            let a1 = start_ang + (end_ang - start_ang) * ((k + 1) as f32 / steps as f32);
            painter.line_segment(
                [
                    pos2(pivot.x + sweep_r * a0.cos(), pivot.y - sweep_r * a0.sin()),
                    pos2(pivot.x + sweep_r * a1.cos(), pivot.y - sweep_r * a1.sin()),
                ],
                ghost_st,
            );
        }
        let g_cx = pivot.x + sweep_r * end_ang.cos();
        let g_cy = pivot.y - sweep_r * end_ang.sin();
        painter.line_segment([pivot, pos2(g_cx, g_cy)], ghost_st);
        painter.circle_stroke(pos2(g_cx, g_cy), pivot_rx * 0.42, ghost_st);
    }

    let dir_label = if open_deg > 0.5 {
        format!(
            "{} · 开盖 {:.0}°",
            if inp.open_dir.trim().is_empty() {
                inp.open_mechanism
            } else {
                inp.open_dir
            },
            open_deg
        )
    } else if inp.open_dir.trim().is_empty() {
        inp.open_mechanism.to_string()
    } else {
        inp.open_dir.to_string()
    };
    painter.text(
        pos2(right_cx, plan_cy + pivot_rx + half_flat_px + 13.0),
        Align2::CENTER_CENTER,
        dir_label,
        FontId::proportional(9.2),
        pal.text_accent,
    );

    let pn_str = if inp.pn_mpa <= 0.0 {
        "常压".to_string()
    } else {
        format!("PN{:.1}", inp.pn_mpa)
    };
    let dn_lbl = if is_oblong {
        if (inp.dn_mm - 450.0).abs() < 15.0 {
            "450×350".to_string()
        } else if (inp.dn_mm - 500.0).abs() < 15.0 {
            "500×400".to_string()
        } else {
            format!("DN{:.0}", inp.dn_mm)
        }
    } else {
        format!("DN{:.0}", inp.dn_mm)
    };
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 11.0),
        Align2::LEFT_CENTER,
        format!(
            "{} {dn_lbl} {pn_str} · {}",
            if inp.is_handhole { "手孔" } else { "人孔" },
            inp.facing
        ),
        FontId::proportional(9.8),
        pal.text_accent,
    );
    let footer = if inp.h3_arm_mm > 0.0 && inp.h4_face_mm > 0.0 {
        format!(
            "{} · H3={:.0} H4={:.0}",
            inp.standard, inp.h3_arm_mm, inp.h4_face_mm
        )
    } else {
        format!("{} · {}", inp.standard, inp.open_mechanism)
    };
    painter.text(
        pos2(rect.center().x, rect.bottom() - 10.0),
        Align2::CENTER_CENTER,
        footer,
        FontId::proportional(9.2),
        pal.text_muted,
    );
}
