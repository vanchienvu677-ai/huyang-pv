//! 3D 视口平面参考底图网格投影绘制与两点比例校准交互

use egui::{Align2, Color32, FontId, Pos2, Stroke, pos2};
use glam::Vec3;
use pv_viewport::ViewportState;

/// 处理两点比例校准左键点击（返回 true 表示本帧点击已被校准模式消费）
pub(crate) fn handle_calibration_click(
    vp_state: &mut ViewportState,
    ray_o: Vec3,
    ray_d: Vec3,
    toast: &mut Option<String>,
) -> bool {
    let Some(canvas) = vp_state.reference_canvas.as_mut() else {
        return false;
    };
    if !canvas.active || !canvas.calibrate_mode {
        return false;
    }
    let Some(hit) = canvas.ray_intersect_plane(ray_o, ray_d) else {
        *toast = Some("未命中底图参考平面，请倾斜视角后点击底图所在平面".to_string());
        return true;
    };
    if let Some(p0) = canvas.calibrate_p0 {
        canvas.calibrate_p1 = Some(hit);
        let known = canvas.known_distance_mm;
        if let Some(factor) = canvas.apply_two_point_calibration(p0, hit, known) {
            *toast = Some(format!(
                "已完成参考底图比例校准（真实 {known:.1} mm，缩放 {factor:.3}×，当前图幅 {:.0}×{:.0} mm）",
                canvas.width_mm, canvas.height_mm
            ));
        } else {
            *toast = Some("两点间距过小或目标距离无效，请重新选点".to_string());
        }
    } else {
        canvas.calibrate_p0 = Some(hit);
        canvas.calibrate_p1 = None;
        *toast = Some("已采点 P1，请继续在底图上点击第 2 个校准端点 P2".to_string());
    }
    true
}

/// 在 3D 视口投影绘制半透明参考底图、边框与校准标线（单 Draw-Call 顶点色网格）
pub(crate) fn paint_reference_canvas(
    vp_state: &ViewportState,
    painter: &egui::Painter,
    vp_origin: [f32; 2],
    vp_size: [f32; 2],
) {
    let Some(canvas) = vp_state.reference_canvas.as_ref() else {
        return;
    };
    if !canvas.active {
        return;
    }
    let (u_axis, v_axis, _) = canvas.plane.axes();
    let center = Vec3::from_array(canvas.origin_mm);
    let half_w = canvas.width_mm * 0.5;
    let half_h = canvas.height_mm * 0.5;
    let u0 = center - u_axis * half_w - v_axis * half_h;

    let cols = canvas.preview_cols;
    let rows = canvas.preview_rows;
    if cols > 0 && rows > 0 && canvas.cells_rgba.len() == cols * rows {
        let mut grid_pts: Vec<Option<Pos2>> = Vec::with_capacity((rows + 1) * (cols + 1));
        for r in 0..=rows {
            let tv = r as f32 / rows as f32;
            for c in 0..=cols {
                let tu = c as f32 / cols as f32;
                let world = u0 + u_axis * (canvas.width_mm * tu) + v_axis * (canvas.height_mm * tv);
                let proj = vp_state
                    .camera
                    .project_to_screen(world, vp_origin, vp_size)
                    .map(|[x, y]| pos2(x, y));
                grid_pts.push(proj);
            }
        }

        let mut mesh = egui::Mesh::default();
        let alpha_mul = f32::from(canvas.alpha) / 255.0;
        for r in 0..rows {
            for c in 0..cols {
                let [cr, cg, cb, ca] = canvas.cells_rgba[r * cols + c];
                if ca < 8 {
                    continue;
                }
                let final_a = (f32::from(ca) * alpha_mul).round().clamp(0.0, 255.0) as u8;
                if final_a == 0 {
                    continue;
                }
                let idx00 = r * (cols + 1) + c;
                let (Some(p00), Some(p10), Some(p11), Some(p01)) = (
                    grid_pts[idx00],
                    grid_pts[idx00 + 1],
                    grid_pts[idx00 + (cols + 1) + 1],
                    grid_pts[idx00 + (cols + 1)],
                ) else {
                    continue;
                };
                let color = Color32::from_rgba_unmultiplied(cr, cg, cb, final_a);
                let base = mesh.vertices.len() as u32;
                for p in [p00, p10, p11, p01] {
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: p,
                        uv: egui::epaint::WHITE_UV,
                        color,
                    });
                }
                mesh.indices.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base,
                    base + 2,
                    base + 3,
                ]);
            }
        }
        if !mesh.indices.is_empty() {
            painter.add(egui::Shape::mesh(mesh));
        }
    }

    // 绘制底图外轮廓线
    let corners_world = [
        u0,
        u0 + u_axis * canvas.width_mm,
        u0 + u_axis * canvas.width_mm + v_axis * canvas.height_mm,
        u0 + v_axis * canvas.height_mm,
    ];
    let corners_2d: Vec<Pos2> = corners_world
        .iter()
        .filter_map(|&w| {
            vp_state
                .camera
                .project_to_screen(w, vp_origin, vp_size)
                .map(|[x, y]| pos2(x, y))
        })
        .collect();
    if corners_2d.len() == 4 {
        let stroke = Stroke::new(1.2, Color32::from_rgb(38, 122, 206));
        for i in 0..4 {
            painter.line_segment([corners_2d[i], corners_2d[(i + 1) % 4]], stroke);
        }
        painter.text(
            pos2(corners_2d[0].x + 6.0, corners_2d[0].y - 12.0),
            Align2::LEFT_CENTER,
            format!(
                "参考底图「{}」({:.0}×{:.0} mm)",
                canvas.label, canvas.width_mm, canvas.height_mm
            ),
            FontId::proportional(10.5),
            Color32::from_rgb(24, 92, 168),
        );
    }

    // 绘制两点校准锚点与连线
    if let Some(p0) = canvas.calibrate_p0
        && let Some([x0, y0]) = vp_state.camera.project_to_screen(p0, vp_origin, vp_size)
    {
        let s0 = pos2(x0, y0);
        let gold = Color32::from_rgb(232, 148, 18);
        painter.circle_filled(s0, 5.0, gold);
        painter.text(
            pos2(s0.x + 8.0, s0.y - 8.0),
            Align2::LEFT_CENTER,
            "P1",
            FontId::proportional(10.5),
            gold,
        );
        if let Some(p1) = canvas.calibrate_p1
            && let Some([x1, y1]) = vp_state.camera.project_to_screen(p1, vp_origin, vp_size)
        {
            let s1 = pos2(x1, y1);
            painter.line_segment([s0, s1], Stroke::new(2.0, gold));
            painter.circle_filled(s1, 5.0, gold);
            painter.text(
                pos2(s1.x + 8.0, s1.y - 8.0),
                Align2::LEFT_CENTER,
                "P2",
                FontId::proportional(10.5),
                gold,
            );
        }
    }
}

/// 绘制整机重心坐标球标记（供 3D 视口覆盖层调用）
pub(crate) fn paint_cg_marker(
    vp_state: &ViewportState,
    cg_world_mm: [f64; 3],
    painter: &egui::Painter,
    vp_origin: [f32; 2],
    vp_size: [f32; 2],
) {
    let cg = Vec3::new(
        cg_world_mm[0] as f32,
        cg_world_mm[1] as f32,
        cg_world_mm[2] as f32,
    );
    if let Some([sx, sy]) = vp_state.camera.project_to_screen(cg, vp_origin, vp_size) {
        let p = pos2(sx, sy);
        painter.circle_filled(p, 7.0, Color32::from_rgb(245, 166, 35));
        painter.circle_stroke(p, 7.0, Stroke::new(2.0, Color32::from_rgb(185, 32, 32)));
        painter.line_segment(
            [pos2(p.x - 11.0, p.y), pos2(p.x + 11.0, p.y)],
            Stroke::new(1.5, Color32::BLACK),
        );
        painter.line_segment(
            [pos2(p.x, p.y - 11.0), pos2(p.x, p.y + 11.0)],
            Stroke::new(1.5, Color32::BLACK),
        );
        painter.text(
            pos2(p.x + 12.0, p.y - 10.0),
            Align2::LEFT_CENTER,
            format!("CG ({:.0}, {:.0}, {:.0})", cg.x, cg.y, cg.z),
            FontId::proportional(11.0),
            Color32::from_rgb(152, 24, 24),
        );
    }
}
