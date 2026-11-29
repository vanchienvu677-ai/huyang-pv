//! VCAD 风格管法兰与容器设备法兰实时动态剖面工程图（随型式 + 密封面切换轮廓并同步标注工程代号）

use super::primitives::{
    DiagramPalette, draw_axis_centerline, draw_cad_canvas, draw_dim_h_labeled, draw_dim_v_labeled,
    draw_leader_note, draw_section_hatch_polygon, draw_section_hatch_rect, draw_weld_fillet,
};
use egui::{Align2, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2};

/// 管法兰全维度预览输入模型（驱动法兰剖面轮廓 + 密封面切换 + 图纸字母代号联动）
#[derive(Debug, Clone)]
pub struct PipeFlangeDiagramInput<'a> {
    pub standard: &'a str,
    pub flange_type: &'a str,
    pub facing: &'a str,
    pub dn_mm: f64,
    pub pressure_label: &'a str,
    pub flange_od_mm: f64,
    pub bolt_circle_k_mm: f64,
    pub bolt_hole_l_mm: f64,
    pub bolt_count: u32,
    pub bolt_spec: &'a str,
    pub thickness_c_mm: f64,
    pub total_height_h_mm: f64,
    pub rf_dia_d_mm: f64,
    pub w_mm: Option<f64>,
    pub x_mm: Option<f64>,
    pub y_mm: Option<f64>,
    pub z_mm: Option<f64>,
    pub f1_mm: Option<f64>,
    pub f2_mm: Option<f64>,
    pub rj_ring_no: Option<&'a str>,
    pub rj_p_mm: Option<f64>,
}

/// 绘制对标 VCAD `enwnrf`/`enwnt`/`enplrf`/`enblrf` 的管法兰剖面与全密封面详图
pub fn draw_pipe_flange_detail_diagram(
    painter: &Painter,
    rect: Rect,
    inp: &PipeFlangeDiagramInput<'_>,
) {
    let pal = draw_cad_canvas(painter, rect);
    let ft = inp.flange_type.trim().to_ascii_uppercase();
    let face = inp.facing.trim().to_ascii_uppercase();

    let cx = rect.center().x - 8.0;
    let face_y = rect.top() + 58.0;
    let max_half = (rect.width() * 0.33).clamp(48.0, 88.0);
    let d_mm = inp.flange_od_mm.max(60.0);
    let k_mm = inp.bolt_circle_k_mm.clamp(35.0, d_mm - 12.0);
    let bore_mm = inp.dn_mm.clamp(15.0, k_mm - 20.0);

    let r_d = max_half;
    let r_k = (k_mm / d_mm) as f32 * r_d;
    let r_bore = ((bore_mm / d_mm) as f32).clamp(0.18, 0.56) * r_d;
    let r_hole = (r_d * 0.085).clamp(4.0, 8.5);
    let r_rf = (r_k - r_hole - 4.0).max(r_bore + 12.0);
    let r_neck = (r_bore + (r_k - r_hole - r_bore) * 0.58).max(r_bore + 8.0);

    let c_px = ((inp.thickness_c_mm / d_mm) as f32 * r_d * 2.1).clamp(14.0, 30.0);
    let h_px = if ft == "BL" || ft == "PL" {
        c_px
    } else if ft == "LWN" {
        (rect.height() * 0.44).clamp(c_px + 26.0, 74.0)
    } else {
        ((inp.total_height_h_mm / inp.thickness_c_mm.max(1.0)) as f32 * c_px)
            .clamp(c_px + 14.0, 66.0)
    };
    let ring_bot_y = face_y + c_px;
    let neck_bot_y = face_y + h_px;
    let rf_step = if face == "FF" { 0.0 } else { 5.5_f32 };
    let face_base_y = face_y + rf_step;

    let outline_st = Stroke::new(1.7, pal.primary_line);
    let hole_st = Stroke::new(1.2, pal.secondary_line);

    // 绘制左右对称法兰实体剖面（依据型式切换 BL / PL / SO / SW / WN / LWN）
    if ft == "BL" {
        // 盲板法兰盖：实体整板，仅在螺栓孔带挖通孔
        let left_outer = Rect::from_min_max(
            pos2(cx - r_d, face_base_y),
            pos2(cx - r_k - r_hole, ring_bot_y),
        );
        let mid_body = Rect::from_min_max(
            pos2(cx - r_k + r_hole, face_base_y),
            pos2(cx + r_k - r_hole, ring_bot_y),
        );
        let right_outer = Rect::from_min_max(
            pos2(cx + r_k + r_hole, face_base_y),
            pos2(cx + r_d, ring_bot_y),
        );
        for r in [left_outer, mid_body, right_outer] {
            draw_section_hatch_rect(painter, r, 6.0, false, &pal);
            painter.rect_stroke(r, 0.0, outline_st, egui::StrokeKind::Inside);
        }
        draw_facing_top_cap(
            painter,
            cx,
            face_y,
            face_base_y,
            r_rf,
            r_bore,
            true,
            &face,
            &pal,
            outline_st,
        );
    } else {
        for side in [-1.0_f32, 1.0_f32] {
            let x_out = cx + side * r_d;
            let x_ho = cx + side * (r_k + r_hole);
            let x_hi = cx + side * (r_k - r_hole);
            let x_in = cx + side * r_bore;
            let x_nk = cx + side * r_neck;

            // 外侧螺栓环切片
            let outer_slice = Rect::from_min_max(
                pos2(x_out.min(x_ho), face_base_y),
                pos2(x_out.max(x_ho), ring_bot_y),
            );
            draw_section_hatch_rect(painter, outer_slice, 6.0, false, &pal);
            painter.rect_stroke(outer_slice, 0.0, outline_st, egui::StrokeKind::Inside);

            // 螺栓孔轮廓及中心线
            let bx = cx + side * r_k;
            painter.line_segment([pos2(x_hi, face_base_y), pos2(x_ho, face_base_y)], hole_st);
            painter.line_segment([pos2(x_hi, ring_bot_y), pos2(x_ho, ring_bot_y)], hole_st);
            draw_axis_centerline(
                painter,
                pos2(bx, face_base_y - 8.0),
                pos2(bx, ring_bot_y + 10.0),
                pal.centerline,
            );

            // 内侧环体与法兰颈部几何切换
            let poly: Vec<Pos2> = match ft.as_str() {
                "PL" | "PJ/SE" => vec![
                    pos2(x_hi, face_base_y),
                    pos2(x_hi, ring_bot_y),
                    pos2(x_in, ring_bot_y),
                    pos2(x_in, face_base_y),
                ],
                "SO" | "SW" | "TH" | "LFSE" => vec![
                    pos2(x_hi, face_base_y),
                    pos2(x_hi, ring_bot_y),
                    pos2(x_nk, ring_bot_y),
                    pos2(x_nk - side * 2.0, neck_bot_y),
                    pos2(x_in, neck_bot_y),
                    pos2(x_in, face_base_y),
                ],
                _ => {
                    // WN / IF / LWN 带锥颈 + 末端壁厚 S 坡口
                    let s_wall = (r_bore * 0.28).clamp(4.5, 9.0);
                    let x_neck_tip = cx + side * (r_bore + s_wall);
                    vec![
                        pos2(x_hi, face_base_y),
                        pos2(x_hi, ring_bot_y),
                        pos2(x_nk, ring_bot_y),
                        pos2(x_neck_tip, neck_bot_y - 5.0),
                        pos2(x_neck_tip, neck_bot_y),
                        pos2(x_in, neck_bot_y),
                        pos2(x_in, face_base_y),
                    ]
                }
            };
            let sorted_poly = orient_poly(poly, side < 0.0);
            draw_section_hatch_polygon(painter, &sorted_poly, 6.0, false, &pal);
            painter.add(Shape::closed_line(sorted_poly, outline_st));

            if ft == "PL" || ft == "SO" {
                draw_weld_fillet(painter, pos2(x_in, ring_bot_y), side * 6.0, 6.0, &pal);
            }
            if ft == "WN" || ft == "LWN" || ft == "IF" {
                draw_leader_note(
                    painter,
                    pos2(x_nk, ring_bot_y + 1.0),
                    pos2(x_nk + side * 10.0, ring_bot_y + 10.0),
                    side * 8.0,
                    "R",
                    &pal,
                );
            }
        }
        // 绘制顶部密封面台阶（RF / MFM / TG / RJ）
        draw_facing_top_cap(
            painter,
            cx,
            face_y,
            face_base_y,
            r_rf,
            r_bore,
            false,
            &face,
            &pal,
            outline_st,
        );

        // 内通孔上下水平边界线（剖切后台透视）
        painter.line_segment(
            [
                pos2(cx - r_bore, face_base_y),
                pos2(cx + r_bore, face_base_y),
            ],
            hole_st,
        );
        painter.line_segment(
            [pos2(cx - r_bore, neck_bot_y), pos2(cx + r_bore, neck_bot_y)],
            hole_st,
        );
    }

    // 中心轴线
    draw_axis_centerline(
        painter,
        pos2(cx, face_y - 14.0),
        pos2(cx, neck_bot_y + 20.0),
        pal.centerline,
    );

    // VCAD 风格工程代号标注：D / K / d(或X/W) / f1(或f2) / C / H / n×L
    draw_dim_h_labeled(
        painter,
        cx - r_d,
        cx + r_d,
        face_base_y,
        face_base_y,
        face_y - 30.0,
        &format!("D={d_mm:.0}"),
        true,
        &pal,
    );
    draw_dim_h_labeled(
        painter,
        cx - r_k,
        cx + r_k,
        face_base_y,
        face_base_y,
        face_y - 16.0,
        &format!("K={k_mm:.0}"),
        true,
        &pal,
    );
    let face_lbl = match face.as_str() {
        "TG" => inp.w_mm.map_or_else(
            || "TG".to_string(),
            |w| format!("W={w:.0} X={:.0}", inp.x_mm.unwrap_or(0.0)),
        ),
        "MFM" => inp.y_mm.map_or_else(
            || "MFM".to_string(),
            |y| format!("X={:.0} Y={y:.0}", inp.x_mm.unwrap_or(0.0)),
        ),
        "RJ" => inp.rj_ring_no.map_or_else(
            || "RJ".to_string(),
            |r| format!("{r} P={:.1}", inp.rj_p_mm.unwrap_or(0.0)),
        ),
        "FF" => "FF 全平面".to_string(),
        _ => format!("d={:.0}", inp.rf_dia_d_mm),
    };
    if face != "FF" {
        draw_dim_h_labeled(
            painter,
            cx - r_rf,
            cx + r_rf,
            face_y,
            face_y,
            face_y - 4.0,
            &face_lbl,
            true,
            &pal,
        );
    }
    let f_val = match face.as_str() {
        "TG" | "MFM" => inp.f2_mm.map(|v| format!("f2={v:.1}")),
        _ => inp.f1_mm.map(|v| format!("f1={v:.1}")),
    };
    let c_lbl = if let Some(fl) = f_val {
        format!("C={:.0} ({fl})", inp.thickness_c_mm)
    } else {
        format!("C={:.0}", inp.thickness_c_mm)
    };
    draw_dim_v_labeled(
        painter,
        face_base_y,
        ring_bot_y,
        cx + r_d,
        cx + r_d,
        cx + r_d + 10.0,
        &c_lbl,
        true,
        &pal,
    );
    if ft != "PL" && ft != "BL" {
        draw_dim_v_labeled(
            painter,
            face_y,
            neck_bot_y,
            cx + r_d,
            cx + r_neck,
            rect.right() - 42.0,
            &format!("H={:.0}", inp.total_height_h_mm),
            true,
            &pal,
        );
    }

    // 底部汇总说明行（螺栓规格 + 标准的紧固件孔径标注 n×L）
    painter.text(
        pos2(cx, neck_bot_y + 12.0),
        Align2::CENTER_CENTER,
        format!(
            "{}×Φ{:.0} ({}) | {} {} {}",
            inp.bolt_count,
            inp.bolt_hole_l_mm,
            inp.bolt_spec,
            inp.standard,
            inp.pressure_label,
            face
        ),
        FontId::proportional(9.8),
        pal.text_main,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_facing_top_cap(
    painter: &Painter,
    cx: f32,
    face_y: f32,
    face_base_y: f32,
    r_rf: f32,
    r_bore: f32,
    is_blind: bool,
    face: &str,
    pal: &DiagramPalette,
    st: Stroke,
) {
    if (face_base_y - face_y).abs() < 0.5 {
        return;
    }
    if is_blind {
        let cap = Rect::from_min_max(pos2(cx - r_rf, face_y), pos2(cx + r_rf, face_base_y));
        draw_section_hatch_rect(painter, cap, 5.5, true, pal);
        painter.rect_stroke(cap, 0.0, st, egui::StrokeKind::Inside);
        return;
    }
    for side in [-1.0_f32, 1.0_f32] {
        let x0 = (cx + side * r_bore).min(cx + side * r_rf);
        let x1 = (cx + side * r_bore).max(cx + side * r_rf);
        let cap = Rect::from_min_max(pos2(x0, face_y), pos2(x1, face_base_y));
        draw_section_hatch_rect(painter, cap, 5.5, true, pal);
        painter.rect_stroke(cap, 0.0, st, egui::StrokeKind::Inside);

        // 依据 MFM / TG / RJ 在突台面上切出特征槽或榫肩
        let mid_x = (x0 + x1) * 0.5;
        let span = (x1 - x0).abs();
        match face {
            "TG" => {
                // 绘制榫台或凹槽几何标志
                let groove = Rect::from_center_size(
                    pos2(mid_x, face_y + 2.0),
                    egui::vec2((span * 0.36).max(4.0), 4.0),
                );
                painter.rect_filled(groove, 0.0, pal.bg);
                painter.rect_stroke(
                    groove,
                    0.0,
                    Stroke::new(1.1, pal.highlight_line),
                    egui::StrokeKind::Inside,
                );
            }
            "MFM" => {
                let step = Rect::from_min_max(
                    pos2(x0 + span * 0.25, face_y),
                    pos2(x1 - span * 0.15, face_y + 3.0),
                );
                painter.rect_stroke(
                    step,
                    0.0,
                    Stroke::new(1.1, pal.secondary_line),
                    egui::StrokeKind::Inside,
                );
            }
            "RJ" => {
                // 八角梯形环槽
                let hw = (span * 0.24).clamp(3.0, 6.0);
                let trap = vec![
                    pos2(mid_x - hw, face_y),
                    pos2(mid_x - hw * 0.72, face_y + 4.5),
                    pos2(mid_x + hw * 0.72, face_y + 4.5),
                    pos2(mid_x + hw, face_y),
                ];
                painter.add(Shape::convex_polygon(trap.clone(), pal.bg, Stroke::NONE));
                painter.add(Shape::line(trap, Stroke::new(1.3, pal.highlight_line)));
            }
            _ => {}
        }
    }
}

fn orient_poly(mut pts: Vec<Pos2>, flip: bool) -> Vec<Pos2> {
    if flip {
        pts.reverse();
    }
    pts
}

/// 对标 VCAD `sbfl_1~sbfl_5` 的设备法兰全剖工程图（区分甲型/乙型/长颈对焊，含焊缝坡口、穿螺栓及密封面）
#[allow(clippy::too_many_arguments)]
pub fn draw_vessel_flange_detail_diagram(
    painter: &Painter,
    rect: Rect,
    kind_code: &str, // "A" | "B" | "WN"
    facing: &str,    // "RF" | "MFM" | "TG"
    di_mm: f64,
    do_mm: f64,
    bcd_mm: f64,
    c_mm: f64,
    h_mm: f64,
    bolt_count: u32,
    bolt_spec: &str,
    stud_len_mm: f64,
) {
    let pal = draw_cad_canvas(painter, rect);
    let cx = rect.center().x - 6.0;
    let base_y = rect.bottom() - 40.0;
    let top_y = rect.top() + 30.0;
    let total_h = (base_y - top_y).max(50.0);
    let ring_h = (total_h * 0.34).clamp(16.0, 28.0);
    let rf_h = 4.5_f32;
    let ring_top_y = base_y - rf_h - ring_h;

    let half_do = (rect.width() * 0.36).clamp(48.0, 80.0);
    let ratio = (di_mm / do_mm.max(1.0)).clamp(0.42, 0.78) as f32;
    let half_di = half_do * ratio;
    let k_lo = (ratio + 0.08).min(0.86);
    let half_k = ((bcd_mm / do_mm.max(1.0)) as f32).clamp(k_lo, 0.90) * half_do;
    let r_hole = 4.2_f32;
    let neck_outer = (half_di + (half_k - r_hole - half_di).max(4.0) * 0.45)
        .clamp(half_di + 4.0, (half_k - r_hole).max(half_di + 4.0));
    let rf_outer = (half_k - r_hole - 2.0).max(half_di + 6.0);

    let flg_st = Stroke::new(1.7, pal.primary_line);
    let hole_st = Stroke::new(1.1, pal.secondary_line);

    for side in [-1.0_f32, 1.0_f32] {
        let sx = |r: f32| cx + side * r;
        let outer_rect = Rect::from_min_max(
            pos2(sx(half_do).min(sx(half_k + r_hole)), ring_top_y),
            pos2(sx(half_do).max(sx(half_k + r_hole)), base_y - rf_h),
        );
        draw_section_hatch_rect(painter, outer_rect, 5.5, false, &pal);
        painter.rect_stroke(outer_rect, 0.0, flg_st, egui::StrokeKind::Inside);

        // 依据设备法兰型式绘制内环 + 筒体/锥颈剖面
        let body_pts: Vec<Pos2> = match kind_code {
            "A" => {
                // 甲型平焊：仅平环片直接套焊在筒体上（带 3×45°/角焊缝）
                let shell_w = 5.5_f32;
                let sh = Rect::from_min_max(
                    pos2(sx(half_di).min(sx(half_di + shell_w)), top_y),
                    pos2(sx(half_di).max(sx(half_di + shell_w)), base_y - rf_h),
                );
                draw_section_hatch_rect(painter, sh, 5.0, true, &pal);
                painter.rect_stroke(sh, 0.0, flg_st, egui::StrokeKind::Inside);
                draw_weld_fillet(
                    painter,
                    pos2(sx(half_di + shell_w), ring_top_y),
                    side * 5.0,
                    -5.0,
                    &pal,
                );
                vec![
                    pos2(sx(half_di + shell_w), ring_top_y),
                    pos2(sx(half_k - r_hole), ring_top_y),
                    pos2(sx(half_k - r_hole), base_y - rf_h),
                    pos2(sx(half_di + shell_w), base_y - rf_h),
                ]
            }
            "B" => {
                // 乙型平焊：带加厚短直颈 + 筒体对接焊与背面角焊缝
                let shell_w = 5.5_f32;
                let sh = Rect::from_min_max(
                    pos2(sx(half_di).min(sx(half_di + shell_w)), top_y),
                    pos2(sx(half_di).max(sx(half_di + shell_w)), base_y - rf_h),
                );
                draw_section_hatch_rect(painter, sh, 5.0, true, &pal);
                painter.rect_stroke(sh, 0.0, flg_st, egui::StrokeKind::Inside);
                draw_weld_fillet(
                    painter,
                    pos2(sx(neck_outer), ring_top_y),
                    side * 5.5,
                    -5.5,
                    &pal,
                );
                vec![
                    pos2(sx(half_di + shell_w), ring_top_y - 16.0),
                    pos2(sx(neck_outer), ring_top_y - 16.0),
                    pos2(sx(neck_outer), ring_top_y),
                    pos2(sx(half_k - r_hole), ring_top_y),
                    pos2(sx(half_k - r_hole), base_y - rf_h),
                    pos2(sx(half_di + shell_w), base_y - rf_h),
                ]
            }
            _ => {
                // 长颈对焊 WN：高锥颈过渡到筒壁
                vec![
                    pos2(sx(half_di), top_y),
                    pos2(sx(half_di + 5.5), top_y),
                    pos2(sx(neck_outer + 2.0), ring_top_y),
                    pos2(sx(half_k - r_hole), ring_top_y),
                    pos2(sx(half_k - r_hole), base_y - rf_h),
                    pos2(sx(half_di), base_y - rf_h),
                ]
            }
        };
        let ordered = orient_poly(body_pts, side < 0.0);
        draw_section_hatch_polygon(painter, &ordered, 5.5, false, &pal);
        painter.add(Shape::closed_line(ordered, flg_st));

        // 密封面凸台（含 RF / MFM / TG）
        draw_facing_top_cap(
            painter,
            cx,
            base_y - rf_h,
            base_y,
            rf_outer,
            half_di,
            false,
            facing,
            &pal,
            flg_st,
        );

        // 穿孔双头螺柱 + 螺母剖面示意图
        let bx = sx(half_k);
        painter.line_segment(
            [
                pos2(sx(half_k - r_hole), ring_top_y),
                pos2(sx(half_k + r_hole), ring_top_y),
            ],
            hole_st,
        );
        painter.line_segment(
            [
                pos2(sx(half_k - r_hole), base_y - rf_h),
                pos2(sx(half_k + r_hole), base_y - rf_h),
            ],
            hole_st,
        );
        draw_axis_centerline(
            painter,
            pos2(bx, ring_top_y - 14.0),
            pos2(bx, base_y + 10.0),
            pal.centerline,
        );
        let stud_r = Rect::from_min_max(
            pos2(bx - 2.2, ring_top_y - 11.0),
            pos2(bx + 2.2, base_y + 7.0),
        );
        painter.rect_stroke(
            stud_r,
            0.5,
            Stroke::new(1.0, pal.highlight_line),
            egui::StrokeKind::Inside,
        );
        let nut_top = Rect::from_center_size(pos2(bx, ring_top_y - 4.0), egui::vec2(8.0, 5.0));
        painter.rect_filled(nut_top, 0.5, pal.bg);
        painter.rect_stroke(
            nut_top,
            0.5,
            Stroke::new(1.1, pal.highlight_line),
            egui::StrokeKind::Inside,
        );
    }

    draw_axis_centerline(
        painter,
        pos2(cx, top_y - 12.0),
        pos2(cx, base_y + 16.0),
        pal.centerline,
    );

    // 代号尺寸标尺：DN / D / D1(BCD) / δ / H / n×d
    draw_dim_h_labeled(
        painter,
        cx - half_di,
        cx + half_di,
        top_y,
        top_y,
        top_y - 12.0,
        &format!("DN{di_mm:.0}"),
        true,
        &pal,
    );
    draw_dim_h_labeled(
        painter,
        cx - half_do,
        cx + half_do,
        base_y,
        base_y,
        base_y + 12.0,
        &format!("D={do_mm:.0}  K={bcd_mm:.0}"),
        false,
        &pal,
    );
    draw_dim_v_labeled(
        painter,
        ring_top_y,
        base_y,
        cx + half_do,
        cx + half_do,
        cx + half_do + 9.0,
        &format!("δ={c_mm:.0}"),
        true,
        &pal,
    );
    draw_dim_v_labeled(
        painter,
        top_y,
        base_y,
        cx + half_di + 6.0,
        cx + half_do,
        rect.right() - 36.0,
        &format!("h={h_mm:.0}"),
        true,
        &pal,
    );
    painter.text(
        pos2(cx, rect.bottom() - 12.0),
        Align2::CENTER_CENTER,
        format!("{kind_code}型·{facing} | {bolt_count}×{bolt_spec}×{stud_len_mm:.0}"),
        FontId::proportional(9.8),
        pal.text_accent,
    );
}
