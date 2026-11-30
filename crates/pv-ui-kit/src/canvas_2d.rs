//! 统一 2D 工程图矢量画布渲染器（架构解耦 Phase 1-1）
//!
//! 自 `pv-desktop::drawing_2d_preview` 收敛的所见即所得 CAD 画布：视图变换在
//! `f64` 空间完成 `(world - camera_center) * zoom` 后再降 `f32`，消除大坐标
//! （如 1e7 mm）局部放大时的抖动退化；封装 world<->screen 变换、像素比对齐、
//! 视口裁剪、预裁剪线型、14 图层显隐（`LayerMask`）与坐标 HUD。

use crate::theme;
use egui::{Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use pv_geom::drafting::{BoundingBox2D, DrawingSheet, Entity2D, TextAlign};

// 画布图层类型对调用方统一出口（桌面端经 pv-ui-kit 使用，避免直连 pv-geom 路径分叉）
pub use pv_geom::drafting::{BuiltinLayer, CadLayer, LayerMask};

/// 2D 画布视图变换（f64 全程，最后一步才降 f32 屏幕坐标）
///
/// 大坐标（设备绝对毫米可达 1e7 级）下若先转 f32 再做差值乘缩放，
/// 差值精度随绝对值坍缩、局部放大出现抖动；本类型保证差值与乘法全部
/// 在 f64 完成，屏幕像素域内才降 f32（像素量级 1e4，f32 精度无损）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanvasTransform2D {
    world_center: [f64; 2],
    px_per_mm: f64,
    screen_center: [f32; 2],
}

impl CanvasTransform2D {
    /// 直接构造（世界中心 / 像素比 / 屏幕中心）
    #[must_use]
    pub fn new(world_center: [f64; 2], px_per_mm: f64, screen_center: [f32; 2]) -> Self {
        Self {
            world_center,
            px_per_mm,
            screen_center,
        }
    }

    /// 按外包络适配屏幕矩形：基础比例由「矩形内缩 pad 后装下 extents」推出，
    /// 叠加用户 zoom 与 pan 得最终变换（等价于适配-缩放两段式视图）。
    #[must_use]
    pub fn fit(
        extents: &BoundingBox2D,
        screen_rect: Rect,
        pad_px: f32,
        zoom: f32,
        pan: Vec2,
    ) -> Self {
        let world_w = extents.width().max(1.0);
        let world_h = extents.height().max(1.0);
        let base_scale = ((f64::from(screen_rect.width()) - 2.0 * f64::from(pad_px)) / world_w)
            .min((f64::from(screen_rect.height()) - 2.0 * f64::from(pad_px)) / world_h)
            .max(1e-5);
        let world_center = [
            0.5 * (extents.min_x + extents.max_x),
            0.5 * (extents.min_y + extents.max_y),
        ];
        let center = screen_rect.center() + pan;
        Self {
            world_center,
            px_per_mm: base_scale * f64::from(zoom),
            screen_center: [center.x, center.y],
        }
    }

    /// 世界坐标（mm）转屏幕像素坐标（f64 差值乘法，降 f32 收尾）
    #[must_use]
    pub fn world_to_screen(&self, world: [f64; 2]) -> Pos2 {
        let sx =
            f64::from(self.screen_center[0]) + (world[0] - self.world_center[0]) * self.px_per_mm;
        let sy =
            f64::from(self.screen_center[1]) - (world[1] - self.world_center[1]) * self.px_per_mm;
        Pos2::new(sx as f32, sy as f32)
    }

    /// 屏幕像素坐标反变换回世界坐标（mm，HUD/拾取用，同样 f64 全程）
    #[must_use]
    pub fn screen_to_world(&self, screen: Pos2) -> [f64; 2] {
        let dx = f64::from(screen.x) - f64::from(self.screen_center[0]);
        let dy = f64::from(self.screen_center[1]) - f64::from(screen.y);
        [
            dx / self.px_per_mm + self.world_center[0],
            dy / self.px_per_mm + self.world_center[1],
        ]
    }

    /// 当前像素比（px/mm）
    #[must_use]
    pub fn px_per_mm(&self) -> f64 {
        self.px_per_mm
    }

    /// 视图世界中心（mm）
    #[must_use]
    pub fn world_center(&self) -> [f64; 2] {
        self.world_center
    }
}

/// 将逻辑像素坐标吸附到物理像素半格网格（消除 HiDPI 下 1px 发丝线闪烁）
///
/// `pixels_per_point` 为 egui 像素比；吸附后仍在原值半物理像素内，不改变几何观感。
#[must_use]
pub fn align_to_device_pixel(v: f32, pixels_per_point: f32) -> f32 {
    if !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
        return v;
    }
    let physical = v * pixels_per_point;
    (physical * 2.0).round() / 2.0 / pixels_per_point
}

/// 2D 工程图画布渲染选项
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawingCanvasOptions {
    /// CAD 黑底模式
    pub dark_bg: bool,
    /// 白底纯黑打印校对模式（粗实线:细实线 = 2:1）
    pub monochrome_print: bool,
    /// 14 内建图层显隐位掩码（自定义图层恒可见）
    pub layer_mask: LayerMask,
}

impl Default for DrawingCanvasOptions {
    fn default() -> Self {
        Self {
            dark_bg: true,
            monochrome_print: false,
            layer_mask: LayerMask::all(),
        }
    }
}

/// Liang-Barsky 2D 线段视口裁剪（CPU 端先裁掉视口外线段，杜绝放大时虚线/点划线分段爆炸）
fn clip_segment_to_rect(a: Pos2, b: Pos2, clip: Rect) -> Option<(Pos2, Pos2)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;

    let checks = [
        (-dx, a.x - clip.min.x),
        (dx, clip.max.x - a.x),
        (-dy, a.y - clip.min.y),
        (dy, clip.max.y - a.y),
    ];
    for (p, q) in checks {
        if p.abs() < 1e-6 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some((
        Pos2::new(a.x + t0 * dx, a.y + t0 * dy),
        Pos2::new(a.x + t1 * dx, a.y + t1 * dy),
    ))
}

/// 绘制已裁剪至视口内的 CAD 点划线（中心线）或虚线（内衬/隐藏线）
fn draw_cad_patterned_line(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    stroke: Stroke,
    dash_dot: bool,
) {
    const MAX_DASH_SEGMENTS: usize = 256;
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = dx.hypot(dy);
    if len < 2.0 {
        painter.line_segment([a, b], stroke);
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    // 当单条可见线段极长时自动放大步长，确保单线分段数有硬上限
    let min_step = len / (MAX_DASH_SEGMENTS as f32);
    let gap = 3.5_f32.max(min_step * 0.35);
    let mut t = 0.0_f32;
    let mut long_seg = true;
    let mut count = 0_usize;
    while t < len && count < MAX_DASH_SEGMENTS {
        let base_seg: f32 = if dash_dot {
            if long_seg { 10.0 } else { 2.0 }
        } else {
            6.0
        };
        let seg = base_seg.max(min_step * 0.65);
        let t1 = (t + seg).min(len);
        painter.line_segment(
            [
                Pos2::new(a.x + ux * t, a.y + uy * t),
                Pos2::new(a.x + ux * t1, a.y + uy * t1),
            ],
            stroke,
        );
        t = t1 + gap;
        long_seg = !long_seg;
        count += 1;
    }
}

/// 图层在三种显示模式下的画布颜色（黑底 CAD / 白底浅色 / 打印校对纯黑）
fn layer_color(layer: &str, dark_bg: bool, monochrome_print: bool) -> Color32 {
    if monochrome_print {
        match layer {
            "PV_FRAME" | "PV_OUTLINE" => Color32::from_rgb(12, 14, 18),
            "PV_HIDDEN" | "PV_HATCH" => Color32::from_rgb(96, 102, 112),
            "PV_WATERMARK" => Color32::from_rgba_unmultiplied(150, 155, 165, 90),
            _ => Color32::from_rgb(28, 32, 38),
        }
    } else if dark_bg {
        match layer {
            "PV_FRAME" => Color32::from_rgb(185, 200, 218),
            "PV_OUTLINE" => Color32::from_rgb(245, 248, 252),
            "PV_HIDDEN" => Color32::from_rgb(142, 156, 174),
            "PV_CENTER" => Color32::from_rgb(232, 92, 92),
            "PV_DIM" => Color32::from_rgb(76, 212, 128),
            "PV_TABLE" => Color32::from_rgb(138, 178, 224),
            "PV_TEXT" => Color32::from_rgb(240, 224, 136),
            "PV_NOZZLE_TAG" => Color32::from_rgb(112, 198, 255),
            "PV_HATCH" => Color32::from_rgb(132, 146, 162),
            "PV_LINING" => Color32::from_rgb(236, 128, 216),
            "PV_WELD" => Color32::from_rgb(245, 166, 66),
            "PV_WATERMARK" => Color32::from_rgba_unmultiplied(150, 160, 175, 72),
            _ => Color32::from_rgb(200, 210, 220),
        }
    } else {
        match layer {
            "PV_FRAME" => Color32::from_rgb(45, 58, 74),
            "PV_OUTLINE" => Color32::from_rgb(18, 24, 34),
            "PV_HIDDEN" => Color32::from_rgb(112, 124, 138),
            "PV_CENTER" => Color32::from_rgb(196, 42, 42),
            "PV_DIM" => Color32::from_rgb(18, 138, 66),
            "PV_TABLE" => Color32::from_rgb(48, 92, 152),
            "PV_TEXT" => Color32::from_rgb(30, 40, 56),
            "PV_NOZZLE_TAG" => Color32::from_rgb(18, 96, 186),
            "PV_HATCH" => Color32::from_rgb(122, 134, 148),
            "PV_LINING" => Color32::from_rgb(168, 36, 148),
            "PV_WELD" => Color32::from_rgb(198, 108, 16),
            "PV_WATERMARK" => Color32::from_rgba_unmultiplied(140, 150, 165, 88),
            _ => Color32::from_rgb(60, 72, 86),
        }
    }
}

/// 所见即所得 2D CAD 工程图纸矢量画布（光标中心滚轮缩放 + 拖曳平移 + 双击复位
/// + 视口裁剪 + 图层显隐 + 线型 + 坐标 HUD）
///
/// `zoom`/`pan` 由调用方持有（弹窗状态），画布内部就地更新交互；
/// 渲染管线与原 `drawing_2d_preview::render_2d_drawing_canvas` 逐行为等价，
/// 仅视图变换升级为 `CanvasTransform2D` 的 f64 全程实现。
pub fn draw_drawing_sheet_canvas(
    ui: &mut egui::Ui,
    sheet: &DrawingSheet,
    zoom: &mut f32,
    pan: &mut Vec2,
    opts: &DrawingCanvasOptions,
) {
    let desired = Vec2::new(
        ui.available_width().max(320.0),
        (ui.available_height() - 6.0).max(380.0),
    );
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click_and_drag());
    if resp.double_clicked() {
        *zoom = 1.0;
        *pan = Vec2::ZERO;
    }
    if resp.dragged() {
        *pan += resp.drag_delta();
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let old_zoom = *zoom;
            let factor = (1.0 + scroll * 0.0018).clamp(0.75, 1.35);
            let new_zoom = (old_zoom * factor).clamp(0.25, 18.0);
            if let Some(pointer) = resp.hover_pos() {
                let rel = pointer - (rect.center() + *pan);
                *pan -= rel * (new_zoom / old_zoom - 1.0);
            }
            *zoom = new_zoom;
        }
    }

    let bg = if opts.monochrome_print {
        Color32::WHITE
    } else if opts.dark_bg {
        Color32::from_rgb(20, 24, 30)
    } else {
        Color32::from_rgb(252, 253, 255)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(3), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );

    if !sheet.extents.is_valid() {
        return;
    }

    // f64 全程视图变换：大坐标差值乘缩放不再经 f32 中转
    let view = CanvasTransform2D::fit(&sheet.extents, rect, 18.0, *zoom, *pan);
    let to_screen = |wx: f64, wy: f64| -> Pos2 { view.world_to_screen([wx, wy]) };

    let clip_rect = rect.expand(3.0);
    let text_clip_rect = rect.expand2(Vec2::new(260.0, 40.0));
    let mask = opts.layer_mask;

    for ent in &sheet.entities {
        let ent_layer = ent.layer();
        if !mask.is_visible_name(ent_layer) {
            continue;
        }
        match ent {
            Entity2D::Line {
                layer,
                x1,
                y1,
                x2,
                y2,
                ..
            } => {
                let p1 = to_screen(*x1, *y1);
                let p2 = to_screen(*x2, *y2);
                let Some((c1, c2)) = clip_segment_to_rect(p1, p2, clip_rect) else {
                    continue;
                };
                let col = layer_color(layer, opts.dark_bg, opts.monochrome_print);
                if *layer == "PV_CENTER" {
                    draw_cad_patterned_line(&painter, c1, c2, Stroke::new(0.85, col), true);
                } else if *layer == "PV_LINING" || *layer == "PV_HIDDEN" {
                    draw_cad_patterned_line(&painter, c1, c2, Stroke::new(0.85, col), false);
                } else {
                    let width = if *layer == "PV_OUTLINE" || *layer == "PV_FRAME" {
                        if opts.monochrome_print { 1.75 } else { 1.45 }
                    } else {
                        0.85
                    };
                    painter.line_segment([c1, c2], Stroke::new(width, col));
                }
            }
            Entity2D::Circle {
                layer,
                cx,
                cy,
                radius,
                ..
            } => {
                let r_px = (*radius * view.px_per_mm()) as f32;
                if r_px < 0.6 {
                    continue;
                }
                let c = to_screen(*cx, *cy);
                if c.x + r_px < clip_rect.min.x
                    || c.x - r_px > clip_rect.max.x
                    || c.y + r_px < clip_rect.min.y
                    || c.y - r_px > clip_rect.max.y
                {
                    continue;
                }
                painter.circle_stroke(
                    c,
                    r_px,
                    Stroke::new(1.1, layer_color(layer, opts.dark_bg, opts.monochrome_print)),
                );
            }
            Entity2D::Arc {
                layer,
                cx,
                cy,
                radius,
                start_angle_deg,
                end_angle_deg,
                ..
            } => {
                let r_px = (*radius * view.px_per_mm()) as f32;
                if r_px < 0.6 {
                    continue;
                }
                let c = to_screen(*cx, *cy);
                if c.x + r_px < clip_rect.min.x
                    || c.x - r_px > clip_rect.max.x
                    || c.y + r_px < clip_rect.min.y
                    || c.y - r_px > clip_rect.max.y
                {
                    continue;
                }
                let mut span = end_angle_deg - start_angle_deg;
                if span <= 0.0 {
                    span += 360.0;
                }
                let arc_px = r_px * (span as f32).to_radians();
                let segs = ((arc_px / 6.0).ceil() as usize).clamp(4, 48);
                let mut pts = Vec::with_capacity(segs + 1);
                for i in 0..=segs {
                    let ang = (start_angle_deg + span * (i as f64 / segs as f64)).to_radians();
                    pts.push(to_screen(cx + radius * ang.cos(), cy + radius * ang.sin()));
                }
                let col = layer_color(layer, opts.dark_bg, opts.monochrome_print);
                if *layer == "PV_CENTER" || *layer == "PV_HIDDEN" || *layer == "PV_LINING" {
                    let dash_dot = *layer == "PV_CENTER";
                    for w in pts.windows(2) {
                        if let Some((c1, c2)) = clip_segment_to_rect(w[0], w[1], clip_rect) {
                            draw_cad_patterned_line(
                                &painter,
                                c1,
                                c2,
                                Stroke::new(0.95, col),
                                dash_dot,
                            );
                        }
                    }
                } else {
                    painter.add(egui::Shape::line(pts, Stroke::new(1.1, col)));
                }
            }
            Entity2D::Polyline {
                layer,
                points,
                closed,
                ..
            } => {
                if points.len() >= 2 {
                    let mut min_x = f32::INFINITY;
                    let mut min_y = f32::INFINITY;
                    let mut max_x = f32::NEG_INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    for &(x, y) in points {
                        let sp = to_screen(x, y);
                        min_x = min_x.min(sp.x);
                        min_y = min_y.min(sp.y);
                        max_x = max_x.max(sp.x);
                        max_y = max_y.max(sp.y);
                    }
                    if max_x < clip_rect.min.x
                        || min_x > clip_rect.max.x
                        || max_y < clip_rect.min.y
                        || min_y > clip_rect.max.y
                    {
                        continue;
                    }
                    let mut pts = Vec::with_capacity(points.len() + usize::from(*closed));
                    for &(x, y) in points {
                        pts.push(to_screen(x, y));
                    }
                    if *closed && let Some(&first) = pts.first() {
                        pts.push(first);
                    }
                    let col = layer_color(layer, opts.dark_bg, opts.monochrome_print);
                    if *layer == "PV_CENTER" || *layer == "PV_HIDDEN" || *layer == "PV_LINING" {
                        let dash_dot = *layer == "PV_CENTER";
                        for w in pts.windows(2) {
                            if let Some((c1, c2)) = clip_segment_to_rect(w[0], w[1], clip_rect) {
                                draw_cad_patterned_line(
                                    &painter,
                                    c1,
                                    c2,
                                    Stroke::new(0.95, col),
                                    dash_dot,
                                );
                            }
                        }
                    } else {
                        let width = if *layer == "PV_OUTLINE" || *layer == "PV_FRAME" {
                            1.3
                        } else {
                            1.05
                        };
                        painter.add(egui::Shape::line(pts, Stroke::new(width, col)));
                    }
                }
            }
            Entity2D::Text {
                layer,
                x,
                y,
                height,
                rotation_deg,
                align,
                content,
                ..
            } => {
                let raw_px = (*height * view.px_per_mm() * 1.15) as f32;
                if raw_px < 4.0 {
                    continue;
                }
                let font_px = raw_px.clamp(5.0, 96.0);
                let sp = to_screen(*x, *y);
                if !text_clip_rect.contains(sp) {
                    continue;
                }
                let col = layer_color(layer, opts.dark_bg, opts.monochrome_print);
                if rotation_deg.abs() > 0.5 {
                    let galley = painter.layout_no_wrap(
                        content.clone(),
                        egui::FontId::proportional(font_px),
                        col,
                    );
                    let sz = galley.size();
                    let ox = match align {
                        TextAlign::Left => 0.0,
                        TextAlign::Center => -sz.x * 0.5,
                        TextAlign::Right => -sz.x,
                    };
                    let oy = -sz.y;
                    let angle_rad = -(*rotation_deg as f32).to_radians();
                    let (sin_a, cos_a) = angle_rad.sin_cos();
                    let pos = Pos2::new(
                        sp.x + ox * cos_a - oy * sin_a,
                        sp.y + ox * sin_a + oy * cos_a,
                    );
                    painter
                        .add(egui::epaint::TextShape::new(pos, galley, col).with_angle(angle_rad));
                } else {
                    let anchor = match align {
                        TextAlign::Left => egui::Align2::LEFT_BOTTOM,
                        TextAlign::Center => egui::Align2::CENTER_BOTTOM,
                        TextAlign::Right => egui::Align2::RIGHT_BOTTOM,
                    };
                    painter.text(
                        sp,
                        anchor,
                        content,
                        egui::FontId::proportional(font_px),
                        col,
                    );
                }
            }
        }
    }

    // 右下角 CAD 实时坐标与缩放比 HUD 胶囊（反变换同样 f64 全程）
    let hud_text = if let Some(ptr) = resp.hover_pos() {
        let [wx, wy] = view.screen_to_world(ptr);
        format!(
            "X: {wx:.0} mm   Y: {wy:.0} mm   |   缩放 {:.0}%",
            *zoom * 100.0
        )
    } else {
        format!("比例 1:{:.0}   |   缩放 {:.0}%", sheet.scale, *zoom * 100.0)
    };
    let hud_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 255.0, rect.bottom() - 24.0),
        Vec2::new(248.0, 19.0),
    );
    let hud_bg = if opts.dark_bg {
        Color32::from_rgba_unmultiplied(15, 22, 32, 210)
    } else {
        Color32::from_rgba_unmultiplied(242, 246, 252, 225)
    };
    let hud_fg = if opts.dark_bg {
        Color32::from_rgb(210, 224, 240)
    } else {
        theme::TEXT_PRIMARY
    };
    painter.rect_filled(hud_rect, CornerRadius::same(4), hud_bg);
    painter.rect_stroke(
        hud_rect,
        CornerRadius::same(4),
        Stroke::new(0.8, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );
    painter.text(
        hud_rect.center(),
        egui::Align2::CENTER_CENTER,
        hud_text,
        egui::FontId::proportional(10.5),
        hud_fg,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_segment_handles_inside_outside_and_crossing() {
        let clip = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(100.0, 100.0));

        // 完全在视口外
        assert!(
            clip_segment_to_rect(Pos2::new(-50.0, 10.0), Pos2::new(-10.0, 90.0), clip).is_none()
        );

        // 完全在视口内
        let inside = clip_segment_to_rect(Pos2::new(10.0, 20.0), Pos2::new(80.0, 90.0), clip);
        assert_eq!(inside, Some((Pos2::new(10.0, 20.0), Pos2::new(80.0, 90.0))));

        // 水平跨越视口左右边界
        let cross = clip_segment_to_rect(Pos2::new(-50.0, 50.0), Pos2::new(150.0, 50.0), clip);
        assert_eq!(cross, Some((Pos2::new(0.0, 50.0), Pos2::new(100.0, 50.0))));
    }

    #[test]
    fn f64_transform_keeps_monotonic_at_huge_coordinates() {
        // 大坐标（1e7 mm 级）+ 高倍放大：相邻世界点的屏幕映射必须严格单调，
        // 且步长与理论像素步一致（f32 先行实现在此处会坍缩为抖动）。
        let view = CanvasTransform2D::new([1.0e7, 5.0e6], 8.0, [400.0, 300.0]);
        let step_mm = 1.0e-4; // 放大 8 px/mm 下相邻点间距 0.0008 px 仍应单调
        let mut prev_x = f32::NEG_INFINITY;
        for i in 0..2000 {
            let p = view.world_to_screen([1.0e7 + f64::from(i) * step_mm, 5.0e6]);
            assert!(
                p.x > prev_x,
                "大坐标下相邻世界点映射非单调（第 {i} 点，px={:.6}）",
                p.x
            );
            prev_x = p.x;
        }
        // 单步像素增量 ≈ step_mm * px_per_mm
        let d =
            view.world_to_screen([1.0e7 + 1.0, 5.0e6]).x - view.world_to_screen([1.0e7, 5.0e6]).x;
        assert!(
            (d - 8.0).abs() < 1e-3,
            "单位世界长度像素增量应约等于 px_per_mm：{d}"
        );
    }

    #[test]
    fn screen_world_roundtrip_is_exact_at_huge_coordinates() {
        // 视图中心本身位于 1e7 mm 大坐标，往返点限制在视口像素量级（±1e3 px）
        // 对应的世界邻域内 —— 这正是画布实际工作的坐标域。
        let view = CanvasTransform2D::new([9.876_543_21e6, -1.234_567_89e6], 3.75, [640.0, 480.0]);
        for w in [
            [9.876_543_21e6, -1.234_567_89e6],
            [9.876_543_21e6 + 123.456, -1.234_567_89e6 - 654.321],
            [9.876_543_21e6 - 266.6, -1.234_567_89e6 + 0.0015],
        ] {
            let s = view.world_to_screen(w);
            let back = view.screen_to_world(s);
            assert!(
                (back[0] - w[0]).abs() < 1.0e-3,
                "X 往返失真：{} -> {} -> {}",
                w[0],
                s.x,
                back[0]
            );
            assert!(
                (back[1] - w[1]).abs() < 1.0e-3,
                "Y 往返失真：{} -> {} -> {}",
                w[1],
                s.y,
                back[1]
            );
        }
        // 视口内屏幕点直接反变换后再次正变换，屏幕坐标逐像素还原
        for sp in [
            Pos2::new(0.0, 0.0),
            Pos2::new(640.0, 480.0),
            Pos2::new(317.5, 202.25),
        ] {
            let w = view.screen_to_world(sp);
            let back = view.world_to_screen(w);
            assert!(
                (back.x - sp.x).abs() < 1e-3 && (back.y - sp.y).abs() < 1e-3,
                "屏幕点往返失真：{:?} -> {:?}",
                sp,
                back
            );
        }
    }

    #[test]
    fn device_pixel_alignment_snaps_within_half_physical_pixel() {
        let ppp = 2.0; // Retina 像素比
        for v in [10.3, 10.7, 0.1, 99.95] {
            let aligned = align_to_device_pixel(v, ppp);
            assert!(
                (aligned - v).abs() <= 0.25 + 1e-6,
                "吸附偏移超半物理像素：{v} -> {aligned}"
            );
            // 吸附后落在物理像素半格网格上（0.5 物理像素的整数倍）
            let physical = aligned * ppp;
            let grid = (physical * 2.0).round() / 2.0;
            assert!(
                (grid - physical).abs() < 1e-3,
                "吸附结果不在半物理像素网格：{v} -> {aligned}（{physical} px）"
            );
        }
        // 非法像素比原样返回
        assert_eq!(align_to_device_pixel(7.3, 0.0), 7.3);
        assert_eq!(align_to_device_pixel(7.3, f32::NAN), 7.3);
    }
}
