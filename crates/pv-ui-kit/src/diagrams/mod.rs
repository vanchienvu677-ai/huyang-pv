//! 三段式参数对话框右侧工程示意图绘制器（统一对标 VCAD 剖面斜线 + 焊缝坡口 + 工程代号引线）

mod attachments;
mod auxiliary_parts;
mod flange_diagrams;
mod main_parts;
mod nozzle_manhole;
mod primitives;
mod special_parts;
mod type_picker;

pub use attachments::{
    draw_lifting_lug_diagram, draw_nozzle_diagram, draw_saddle_diagram, draw_sight_glass_diagram,
    draw_support_leg_diagram, draw_tower_internal_diagram,
};
pub use auxiliary_parts::{
    draw_agitator_diagram, draw_bracket_support_diagram, draw_breather_arrestor_diagram,
    draw_cathodic_anode_diagram, draw_drain_vent_diagram, draw_equatorial_columns_diagram,
    draw_helical_strake_diagram, draw_insulation_ring_diagram, draw_internal_baffle_diagram,
    draw_jacket_coil_diagram, draw_ladder_diagram, draw_level_gauge_diagram,
    draw_nameplate_ground_diagram, draw_preweld_clip_diagram, draw_safety_relief_diagram,
};
pub use flange_diagrams::{
    PipeFlangeDiagramInput, draw_pipe_flange_detail_diagram, draw_vessel_flange_detail_diagram,
};
pub use main_parts::{
    draw_cone_diagram, draw_cylinder_diagram, draw_elliptical_head_diagram,
    draw_elliptical_head_diagram_clad, draw_expansion_joint_diagram, draw_flange_diagram,
    draw_platform_plan_preview, draw_spherical_dished_head_diagram,
};
pub use nozzle_manhole::{
    ManholeDiagramInput, NozzleDetailInput, draw_manhole_handhole_detail,
    draw_manhole_handhole_diagram, draw_nozzle_detail_diagram,
};
pub use primitives::{
    DiagramPalette, DiagramTransform, DiagramZoomCanvas, adaptive_diagram_rect,
    diagram_zoom_canvas, is_dark_cad_diagram_mode, set_dark_cad_diagram_mode,
};
pub use special_parts::{
    draw_flat_cover_diagram, draw_gasket_diagram, draw_lug_support_diagram, draw_skirt_diagram,
    draw_sphere_shell_diagram, draw_stiffener_ring_diagram, draw_tank_bottom_diagram,
    draw_tank_roof_diagram, draw_tubesheet_diagram,
};
pub use type_picker::{
    TypeDiagramKind, TypeDiagramParams, TypePickerView, draw_type_picker_diagram,
};

use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2};

const CENTER_RED: Color32 = Color32::from_rgb(184, 72, 72);
const DIM_DARK: Color32 = Color32::from_rgb(55, 65, 81);
const WALL_FILL: Color32 = Color32::from_rgba_premultiplied(147, 197, 253, 180);
const STEEL_BLUE: Color32 = Color32::from_rgb(29, 78, 216);

fn draw_canvas(painter: &Painter, rect: Rect) {
    let _ = primitives::draw_cad_canvas(painter, rect);
}

/// 绘制工程红色点划线中心轴（— · — · —）
fn draw_centerline(painter: &Painter, a: Pos2, b: Pos2) {
    primitives::draw_axis_centerline(painter, a, b, DiagramPalette::current().centerline);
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
        draw_skirt_diagram(
            &painter, rect, 1600.0, 1800.0, 14.0, 3200.0, 1920.0, 16, "M30",
        );
        draw_gasket_diagram(&painter, rect, 800.0, 860.0, 4.5, "PTFE包覆垫片");
        draw_tubesheet_diagram(&painter, rect, 1040.0, 65.0, 25.0, 32.0, 420);
        draw_flat_cover_diagram(&painter, rect, 820.0, 48.0, 34.5);
        draw_lug_support_diagram(&painter, rect, 4, 45.0, true, "AN-3", 80.0);
        draw_stiffener_ring_diagram(
            &painter,
            rect,
            "等边角钢",
            "∠100×10",
            100.0,
            10.0,
            1400.0,
            false,
            177.0,
        );
        // 边界零值输入防呆
        draw_sphere_shell_diagram(&painter, rect, 0.0, 0.0, 0);
        draw_skirt_diagram(&painter, rect, 0.0, 0.0, 0.0, 0.0, 0.0, 0, "M20");

        // 全套 VCAD 风格新图元与 15 类专属辅助工程图验证（含黑/白模式）
        for dark in [false, true] {
            set_dark_cad_diagram_mode(dark);
            for facing in ["RF", "FF", "MFM", "TG", "RJ"] {
                for ft in ["WN", "SO", "PL", "BL"] {
                    draw_pipe_flange_detail_diagram(
                        &painter,
                        rect,
                        &PipeFlangeDiagramInput {
                            standard: "HG/T 20592-2009",
                            flange_type: ft,
                            facing,
                            dn_mm: 100.0,
                            pressure_label: "PN16",
                            flange_od_mm: 220.0,
                            bolt_circle_k_mm: 180.0,
                            bolt_hole_l_mm: 18.0,
                            bolt_count: 8,
                            bolt_spec: "M16",
                            thickness_c_mm: 20.0,
                            total_height_h_mm: 52.0,
                            rf_dia_d_mm: 158.0,
                            w_mm: Some(129.0),
                            x_mm: Some(149.0),
                            y_mm: Some(150.0),
                            z_mm: Some(128.0),
                            f1_mm: Some(3.0),
                            f2_mm: Some(4.5),
                            rj_ring_no: Some("R37"),
                            rj_p_mm: Some(149.2),
                        },
                    );
                }
            }
            draw_vessel_flange_detail_diagram(
                &painter, rect, "A", "RF", 1000.0, 1230.0, 1160.0, 62.0, 80.0, 28, "M33", 170.0,
            );
            draw_vessel_flange_detail_diagram(
                &painter, rect, "B", "TG", 1000.0, 1250.0, 1180.0, 76.0, 110.0, 28, "M33", 210.0,
            );
            draw_nozzle_detail_diagram(
                &painter,
                rect,
                &NozzleDetailInput {
                    name: "N1",
                    host_kind: "EllipticalHead",
                    dn_mm: 150.0,
                    proj_mm: 250.0,
                    internal_proj_mm: 40.0,
                    eccentricity_mm: 120.0,
                    tilt_angle_deg: 75.0,
                    angle_deg: 90.0,
                    has_repad: true,
                    has_blind: true,
                    has_elbow: true,
                    flange_type: "WN",
                    facing: "TG",
                },
            );
            draw_manhole_handhole_diagram(
                &painter,
                rect,
                false,
                "HG/T 21517-2014",
                "TG",
                450.0,
                1.6,
                300.0,
                640.0,
                "垂直右开",
                true,
            );
            draw_manhole_handhole_diagram(
                &painter,
                rect,
                true,
                "HG/T 21528-2014",
                "RF",
                200.0,
                1.6,
                205.0,
                340.0,
                "回转开盖",
                true,
            );
            draw_equatorial_columns_diagram(&painter, rect, 9200.0, 8, 530.0, 5600.0);
            draw_preweld_clip_diagram(
                &painter,
                rect,
                4,
                15.0,
                180.0,
                120.0,
                &[0.0, 90.0, 180.0, 270.0],
            );
            draw_helical_strake_diagram(&painter, rect, 3, 8000.0, 4500.0, 160.0);
            draw_ladder_diagram(&painter, rect, false, 0.0, 6500.0, 450.0, true, false, 1);
            draw_ladder_diagram(&painter, rect, true, 0.0, 6500.0, 750.0, false, false, 0);
            draw_nameplate_ground_diagram(&painter, rect, 80.0, true, 1200.0);
            draw_level_gauge_diagram(&painter, rect, true, 25.0, 1200.0, 320.0, 1.6);
            draw_insulation_ring_diagram(&painter, rect, 4, 2800.0, 80.0, 8.0);
            draw_internal_baffle_diagram(&painter, rect, "破涡器", 300.0, 8.0, 180.0);
            draw_bracket_support_diagram(&painter, rect, true, 4, 450.0, 280.0, true);
            draw_safety_relief_diagram(&painter, rect, false, 80.0, 1.8, 340.0);
            draw_jacket_coil_diagram(&painter, rect, true, 1800.0, 80.0, 6.0, 120.0);
            draw_agitator_diagram(&painter, rect, 65.0, 2600.0, 950.0, 2, 15.0);
            draw_breather_arrestor_diagram(&painter, rect, 150.0, 420.0, true);
            draw_cathodic_anode_diagram(&painter, rect, 6, 500.0, 300.0);
            draw_drain_vent_diagram(&painter, rect, false, true, 50.0, 220.0);
        }
        set_dark_cad_diagram_mode(false);

        let mut output = ctx.end_pass();
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}
