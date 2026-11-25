//! 三段式参数对话框右侧高惠标志性蓝色工程示意图绘制器（1:1 复刻手册第 9 页）

mod attachments;
mod main_parts;
mod special_parts;

pub use attachments::{
    draw_generic_part_diagram, draw_lifting_lug_diagram, draw_nozzle_diagram, draw_saddle_diagram,
    draw_sight_glass_diagram, draw_support_leg_diagram, draw_tower_internal_diagram,
};
pub use main_parts::{
    draw_cone_diagram, draw_cylinder_diagram, draw_elliptical_head_diagram,
    draw_elliptical_head_diagram_clad, draw_expansion_joint_diagram, draw_flange_diagram,
    draw_platform_plan_preview, draw_spherical_dished_head_diagram,
};
pub use special_parts::{
    draw_flat_cover_diagram, draw_gasket_diagram, draw_lug_support_diagram, draw_skirt_diagram,
    draw_sphere_shell_diagram, draw_stiffener_ring_diagram, draw_tank_bottom_diagram,
    draw_tank_roof_diagram, draw_tubesheet_diagram,
};

use crate::theme;
use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2};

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
