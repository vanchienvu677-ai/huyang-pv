//! 管板三区端面参数化弹窗右栏双切原生 2D 矢量简图
//!
//! - 视图 1（[`draw_tubesheet_radial_half_section`]）：管板径向半剖 2D 简图，
//!   实时呈现外圈连接（兼作法兰/焊接/夹持/双管板）、管程侧端面（密封面/隔板槽/管程覆层/管端伸出）、
//!   壳程侧端面（焊颈与圆角 R/壳程覆层/拉杆螺纹盲孔及打穿红警）；
//! - 视图 2（[`draw_tubesheet_drilling_face_layout`]）：端面布管钻孔图，
//!   实时呈现外圆、螺栓孔圆、布管限定圆、1/2/4/6 程分程隔板槽与管孔阵。

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};
use pv_model::{TubesheetEdgeConnection, TubesheetFaceSpec};
use pv_ui_kit::theme;

/// 管板双切 2D 简图绘制参数包
#[derive(Debug, Clone)]
pub struct TubesheetDiagramParams<'a> {
    pub outer_diameter_mm: f64,
    pub thickness_mm: f64,
    pub tube_od_mm: f64,
    pub tube_pitch_mm: f64,
    pub hole_count: u32,
    pub tube_passes: u32,
    pub groove_width_mm: f64,
    pub groove_depth_mm: f64,
    pub paired_bolt_circle_mm: Option<f64>,
    pub paired_bolt_count: Option<u32>,
    pub blind_hole_penetrates: bool,
    pub face: &'a TubesheetFaceSpec,
}

/// 视图 1：管板径向半剖 2D 简图（上侧为外圈，下侧为设备中心轴线，左侧管程，右侧壳程）
pub fn draw_tubesheet_radial_half_section(
    painter: &Painter,
    rect: Rect,
    p: &TubesheetDiagramParams<'_>,
) {
    // 浅蓝工程蓝图背景 + 边框
    painter.rect_filled(rect, 3.0, Color32::from_rgb(245, 250, 255));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );

    let pad = 16.0_f32;
    let inner = rect.shrink(pad);
    let cx = inner.center().x;
    let axis_y = inner.bottom() - 18.0;
    let top_y = inner.top() + 20.0;
    let half_h = (axis_y - top_y).max(40.0);

    // 将管板厚度与外半径映射到画布坐标
    let plate_w = (p.thickness_mm as f32 * 0.65).clamp(26.0, inner.width() * 0.34);
    let x_tube_face = cx - plate_w * 0.5;
    let x_shell_face = cx + plate_w * 0.5;
    let scale_x = plate_w / (p.thickness_mm.max(10.0) as f32);

    // 中心轴线（点划线）
    let axis_stroke = Stroke::new(1.0, Color32::from_rgb(200, 60, 60));
    let mut x = inner.left();
    while x < inner.right() {
        let x2 = (x + 10.0).min(inner.right());
        painter.line_segment([Pos2::new(x, axis_y), Pos2::new(x2, axis_y)], axis_stroke);
        x += 15.0;
    }
    painter.text(
        Pos2::new(inner.left() + 2.0, axis_y - 9.0),
        Align2::LEFT_BOTTOM,
        "中心轴线 CL",
        FontId::proportional(9.0),
        Color32::from_rgb(185, 55, 55),
    );

    // 管程侧 / 壳程侧方位标头
    painter.text(
        Pos2::new(inner.left() + 4.0, rect.top() + 6.0),
        Align2::LEFT_TOP,
        "← 管程侧 (管箱)",
        FontId::proportional(9.5),
        theme::ACCENT_DARK,
    );
    painter.text(
        Pos2::new(inner.right() - 4.0, rect.top() + 6.0),
        Align2::RIGHT_TOP,
        "壳程侧 (筒体) →",
        FontId::proportional(9.5),
        theme::ACCENT_DARK,
    );

    // 管板本体剖面矩形
    let plate_rect = Rect::from_min_max(
        Pos2::new(x_tube_face, top_y),
        Pos2::new(x_shell_face, axis_y),
    );
    let outline = Stroke::new(1.5, Color32::from_rgb(24, 66, 118));
    painter.rect_filled(plate_rect, 0.0, Color32::from_rgb(212, 228, 246));
    painter.rect_stroke(plate_rect, 0.0, outline, egui::StrokeKind::Inside);

    // 双管板第二块管板示意
    if p.face.edge_connection == TubesheetEdgeConnection::DoubleTubesheet {
        let gap = 14.0_f32;
        let second_w = (plate_w * 0.55).max(14.0);
        let second_rect = Rect::from_min_max(
            Pos2::new(x_shell_face + gap, top_y + 8.0),
            Pos2::new(x_shell_face + gap + second_w, axis_y),
        );
        painter.rect_filled(second_rect, 0.0, Color32::from_rgb(222, 234, 248));
        painter.rect_stroke(second_rect, 0.0, outline, egui::StrokeKind::Inside);
        painter.text(
            Pos2::new(x_shell_face + gap * 0.5, top_y + 18.0),
            Align2::CENTER_TOP,
            "隔离腔",
            FontId::proportional(8.5),
            theme::TEXT_MUTED,
        );
    }

    // ① 外圈连接区结构特征
    match p.face.edge_connection {
        TubesheetEdgeConnection::FlangeIntegral => {
            // 延长法兰外圈 + 螺栓孔中心线
            let bolt_y = top_y + half_h * 0.14;
            painter.line_segment(
                [
                    Pos2::new(x_tube_face - 6.0, bolt_y),
                    Pos2::new(x_shell_face + 6.0, bolt_y),
                ],
                Stroke::new(1.0, Color32::from_rgb(200, 80, 40)),
            );
            let hole_r = 3.2_f32;
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(x_tube_face, bolt_y - hole_r),
                    Pos2::new(x_shell_face, bolt_y + hole_r),
                ),
                0.0,
                Color32::from_rgb(245, 250, 255),
            );
            painter.line_segment(
                [
                    Pos2::new(x_tube_face, bolt_y - hole_r),
                    Pos2::new(x_shell_face, bolt_y - hole_r),
                ],
                Stroke::new(0.9, Color32::from_rgb(40, 80, 130)),
            );
            painter.line_segment(
                [
                    Pos2::new(x_tube_face, bolt_y + hole_r),
                    Pos2::new(x_shell_face, bolt_y + hole_r),
                ],
                Stroke::new(0.9, Color32::from_rgb(40, 80, 130)),
            );
        }
        TubesheetEdgeConnection::Clamped => {
            // 夹持式外缘止口台阶
            let step = Rect::from_min_max(
                Pos2::new(x_tube_face - 4.0, top_y + 2.0),
                Pos2::new(x_shell_face + 4.0, top_y + 12.0),
            );
            painter.rect_stroke(
                step,
                0.0,
                Stroke::new(1.0, Color32::from_rgb(90, 110, 140)),
                egui::StrokeKind::Inside,
            );
        }
        TubesheetEdgeConnection::Welded | TubesheetEdgeConnection::DoubleTubesheet => {
            // 焊接式壳体延伸线
            let shell_y = top_y + 6.0;
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(x_shell_face, shell_y),
                    Pos2::new((x_shell_face + 28.0).min(inner.right()), shell_y + 8.0),
                ),
                0.0,
                Color32::from_rgb(188, 210, 236),
            );
            painter.rect_stroke(
                Rect::from_min_max(
                    Pos2::new(x_shell_face, shell_y),
                    Pos2::new((x_shell_face + 28.0).min(inner.right()), shell_y + 8.0),
                ),
                0.0,
                outline,
                egui::StrokeKind::Inside,
            );
        }
    }

    // ② 管程侧端面：复合层、密封面、分程隔板槽、换热管伸出
    if p.face.tubeside_clad_thk_mm > 0.1 {
        let cw = (p.face.tubeside_clad_thk_mm as f32 * scale_x).clamp(2.5, plate_w * 0.25);
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x_tube_face, top_y + 2.0),
                Pos2::new(x_tube_face + cw, axis_y),
            ),
            0.0,
            Color32::from_rgb(245, 206, 132),
        );
    }
    let facing = p.face.tubeside_facing.trim();
    if !facing.is_empty() && !facing.eq_ignore_ascii_case("FF") {
        let fh = if facing.eq_ignore_ascii_case("RF") {
            3.5
        } else {
            5.5
        };
        let fy0 = top_y + half_h * 0.22;
        let fy1 = top_y + half_h * 0.34;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x_tube_face - fh, fy0),
                Pos2::new(x_tube_face, fy1),
            ),
            0.0,
            Color32::from_rgb(168, 204, 240),
        );
        painter.rect_stroke(
            Rect::from_min_max(
                Pos2::new(x_tube_face - fh, fy0),
                Pos2::new(x_tube_face, fy1),
            ),
            0.0,
            outline,
            egui::StrokeKind::Inside,
        );
        painter.text(
            Pos2::new(x_tube_face - fh - 2.0, (fy0 + fy1) * 0.5),
            Align2::RIGHT_CENTER,
            facing,
            FontId::proportional(8.8),
            theme::ACCENT_DARK,
        );
    }
    if p.face.tubeside_partition_groove && p.groove_depth_mm > 0.1 {
        let gd = (p.groove_depth_mm as f32 * scale_x).clamp(3.0, plate_w * 0.28);
        let gw = (p.groove_width_mm as f32 * 0.45).clamp(4.0, 12.0);
        let gy = axis_y - gw;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x_tube_face, gy),
                Pos2::new(x_tube_face + gd, axis_y),
            ),
            0.0,
            Color32::from_rgb(245, 250, 255),
        );
        painter.rect_stroke(
            Rect::from_min_max(
                Pos2::new(x_tube_face, gy),
                Pos2::new(x_tube_face + gd, axis_y),
            ),
            0.0,
            Stroke::new(1.0, Color32::from_rgb(186, 98, 22)),
            egui::StrokeKind::Inside,
        );
    }

    // 换热管代表管孔与管端伸出
    let proj_px = (p.face.tube_projection_mm as f32 * 1.4).clamp(0.0, 12.0);
    for frac in [0.46_f32, 0.66, 0.84] {
        let ty = top_y + half_h * frac;
        let tr = 3.0_f32;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x_tube_face - proj_px, ty - tr),
                Pos2::new((x_shell_face + 24.0).min(inner.right()), ty + tr),
            ),
            0.0,
            Color32::from_rgb(142, 180, 220),
        );
        painter.rect_stroke(
            Rect::from_min_max(
                Pos2::new(x_tube_face - proj_px, ty - tr),
                Pos2::new((x_shell_face + 24.0).min(inner.right()), ty + tr),
            ),
            0.0,
            Stroke::new(0.8, Color32::from_rgb(36, 82, 134)),
            egui::StrokeKind::Inside,
        );
    }

    // ③ 壳程侧端面：复合层、对接焊颈与圆角 R、拉杆螺纹盲孔
    if p.face.shellside_clad_thk_mm > 0.1 {
        let cw = (p.face.shellside_clad_thk_mm as f32 * scale_x).clamp(2.5, plate_w * 0.25);
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x_shell_face - cw, top_y + 2.0),
                Pos2::new(x_shell_face, axis_y),
            ),
            0.0,
            Color32::from_rgb(245, 206, 132),
        );
    }
    if p.face.shellside_neck_kind.eq_ignore_ascii_case("wn") {
        let nh = (p.face.neck_height_mm as f32 * 0.45).clamp(12.0, 34.0);
        let ny = top_y + half_h * 0.24;
        let neck_rect = Rect::from_min_max(
            Pos2::new(x_shell_face, ny),
            Pos2::new((x_shell_face + nh).min(inner.right()), ny + 10.0),
        );
        painter.rect_filled(neck_rect, 0.0, Color32::from_rgb(186, 212, 240));
        painter.rect_stroke(neck_rect, 0.0, outline, egui::StrokeKind::Inside);
        painter.text(
            Pos2::new(neck_rect.right() + 2.0, ny + 5.0),
            Align2::LEFT_CENTER,
            format!(
                "焊颈h={:.0}/R{:.0}",
                p.face.neck_height_mm, p.face.neck_fillet_r_mm
            ),
            FontId::proportional(8.4),
            theme::TEXT_SECONDARY,
        );
    }
    if p.face.tie_rod_blind_hole_depth_mm > 0.1 {
        let depth_px =
            (p.face.tie_rod_blind_hole_depth_mm as f32 * scale_x).clamp(4.0, plate_w + 6.0);
        let by = top_y + half_h * 0.56;
        let bh_col = if p.blind_hole_penetrates {
            Color32::from_rgb(218, 36, 36)
        } else {
            Color32::from_rgb(38, 128, 72)
        };
        let bh_rect = Rect::from_min_max(
            Pos2::new((x_shell_face - depth_px).max(x_tube_face - 4.0), by - 2.6),
            Pos2::new(x_shell_face, by + 2.6),
        );
        painter.rect_filled(bh_rect, 0.0, Color32::from_rgb(255, 236, 236));
        painter.rect_stroke(
            bh_rect,
            0.0,
            Stroke::new(1.2, bh_col),
            egui::StrokeKind::Inside,
        );
        painter.text(
            Pos2::new(x_shell_face + 3.0, by),
            Align2::LEFT_CENTER,
            if p.blind_hole_penetrates {
                format!("⚠ 盲孔{:.0}mm打穿!", p.face.tie_rod_blind_hole_depth_mm)
            } else {
                format!("拉杆盲孔{:.0}mm", p.face.tie_rod_blind_hole_depth_mm)
            },
            FontId::proportional(8.6),
            bh_col,
        );
    }

    // 底部主要尺寸标注
    painter.text(
        Pos2::new(cx, rect.bottom() - 4.0),
        Align2::CENTER_BOTTOM,
        format!(
            "D = {:.0} mm  |  δ = {:.0} mm  |  管端伸出 {:.1} mm",
            p.outer_diameter_mm, p.thickness_mm, p.face.tube_projection_mm
        ),
        FontId::proportional(9.4),
        theme::TEXT_PRIMARY,
    );
}

/// 视图 2：端面布管钻孔图（外圆 / 螺栓分布圆 / 分程隔板槽 / 换热管孔阵）
pub fn draw_tubesheet_drilling_face_layout(
    painter: &Painter,
    rect: Rect,
    p: &TubesheetDiagramParams<'_>,
) {
    painter.rect_filled(rect, 3.0, Color32::from_rgb(245, 250, 255));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );

    let center = rect.center() - Vec2::new(0.0, 4.0);
    let r_outer = (rect.width().min(rect.height()) * 0.5 - 20.0).max(28.0);
    let scale = r_outer / (p.outer_diameter_mm.max(100.0) as f32 * 0.5);

    // 管板外圆
    painter.circle_filled(center, r_outer, Color32::from_rgb(224, 236, 250));
    painter.circle_stroke(
        center,
        r_outer,
        Stroke::new(1.5, Color32::from_rgb(24, 66, 118)),
    );

    // 兼作法兰时绘螺栓孔分布圆
    if p.face.edge_connection == TubesheetEdgeConnection::FlangeIntegral {
        let r_bcd = p.paired_bolt_circle_mm.map_or(r_outer * 0.90, |k| {
            (k as f32 * 0.5 * scale).min(r_outer * 0.93)
        });
        let n_bolts = p.paired_bolt_count.unwrap_or(24).clamp(8, 64);
        painter.circle_stroke(
            center,
            r_bcd,
            Stroke::new(0.8, Color32::from_rgb(200, 80, 40)),
        );
        for i in 0..n_bolts {
            let ang = (i as f32) * std::f32::consts::TAU / (n_bolts as f32);
            let pos = center + Vec2::new(ang.cos() * r_bcd, ang.sin() * r_bcd);
            painter.circle_filled(pos, 2.0, Color32::from_rgb(245, 250, 255));
            painter.circle_stroke(pos, 2.0, Stroke::new(0.8, Color32::from_rgb(40, 80, 130)));
        }
    }

    // 布管限定圆
    let r_bundle = r_outer * 0.78;
    painter.circle_stroke(
        center,
        r_bundle,
        Stroke::new(0.9, Color32::from_rgb(80, 132, 192)),
    );

    // 简化正三角管孔阵预览（封顶绘制数量保证 60fps）
    let pitch_px = (p.tube_pitch_mm as f32 * scale).clamp(6.0, 16.0);
    let hole_r = ((p.tube_od_mm as f32 * 0.5 * scale).max(1.5)).min(pitch_px * 0.38);
    let row_pitch = pitch_px * 0.866;
    let max_rows = ((r_bundle / row_pitch).ceil() as i32).min(10);
    let lane_half = if p.face.tubeside_partition_groove && p.tube_passes >= 2 {
        (p.groove_width_mm as f32 * 0.25).clamp(3.0, 7.0)
    } else {
        0.0
    };
    for row in -max_rows..=max_rows {
        let dy = row as f32 * row_pitch;
        if lane_half > 0.0 && dy.abs() < lane_half + hole_r {
            continue;
        }
        let max_cols = ((r_bundle / pitch_px).ceil() as i32).min(10);
        let stagger = if row.rem_euclid(2) == 1 {
            pitch_px * 0.5
        } else {
            0.0
        };
        for col in -max_cols..=max_cols {
            let dx = col as f32 * pitch_px + stagger;
            if lane_half > 0.0 && p.tube_passes >= 4 && dx.abs() < lane_half + hole_r {
                continue;
            }
            if dx * dx + dy * dy <= (r_bundle - hole_r).powi(2) {
                let pos = center + Vec2::new(dx, dy);
                painter.circle_filled(pos, hole_r, Color32::WHITE);
                painter.circle_stroke(
                    pos,
                    hole_r,
                    Stroke::new(0.7, Color32::from_rgb(36, 86, 140)),
                );
            }
        }
    }

    // 分程隔板槽线（2/4/6 程）
    if p.face.tubeside_partition_groove && p.tube_passes >= 2 {
        let groove_stroke = Stroke::new(2.0, Color32::from_rgb(206, 108, 20));
        painter.line_segment(
            [
                center + Vec2::new(-r_bundle, 0.0),
                center + Vec2::new(r_bundle, 0.0),
            ],
            groove_stroke,
        );
        if p.tube_passes >= 4 {
            painter.line_segment(
                [
                    center + Vec2::new(0.0, -r_bundle),
                    center + Vec2::new(0.0, r_bundle),
                ],
                groove_stroke,
            );
        }
        if p.tube_passes >= 6 {
            let off = r_bundle * 0.45;
            let span = (r_bundle * r_bundle - off * off).max(1.0).sqrt();
            painter.line_segment(
                [
                    center + Vec2::new(-span, -off),
                    center + Vec2::new(span, -off),
                ],
                groove_stroke,
            );
            painter.line_segment(
                [
                    center + Vec2::new(-span, off),
                    center + Vec2::new(span, off),
                ],
                groove_stroke,
            );
        }
    }

    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 4.0),
        Align2::CENTER_BOTTOM,
        format!(
            "Φ{:.1} × {} 孔  |  t={:.1}  |  {} 程",
            p.tube_od_mm, p.hole_count, p.tube_pitch_mm, p.tube_passes
        ),
        FontId::proportional(9.4),
        theme::TEXT_PRIMARY,
    );
}
