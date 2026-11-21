//! 纯矢量工业 CAD 图标引擎（高辨识度青蓝/深蓝工程风格，Retina 屏无损锐利）

use crate::theme;
use egui::{Color32, CornerRadius, Painter, Rect, Stroke, Vec2, pos2};

/// 全软件矢量图标枚举（覆盖 9 大 Ribbon 与视口工具条）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CadIcon {
    // 文件与通用
    NewDoc,
    OpenDoc,
    SaveDoc,
    SaveAs,
    Undo,
    Redo,
    Delete,
    Refresh,
    OrientationFlip,
    CommandSearch,
    Checkpoint,
    FormatBrush,
    Settings,
    PanelLeft,
    PanelRight,
    HomeView,
    // 主构件
    TechTable,
    Cylinder,
    EllipticalHead,
    SphereHead,
    Cone,
    EquipmentFlange,
    Gasket,
    Tubesheet,
    Skirt,
    Lining,
    // 附属件
    Nozzle,
    Manhole,
    Saddle,
    SupportLug,
    StiffeningRing,
    TubeBundle,
    LadderPlatform,
    Silo,
    StorageTank,
    SpherePetal,
    SphereColumn,
    PreWeld,
    CalcTool,
    // 视口与检验
    ZoomFit,
    ViewCube,
    ViewFront,
    ViewBack,
    ViewLeft,
    ViewRight,
    ViewTop,
    ViewBottom,
    ViewIso,
    Shaded,
    Wireframe,
    HiddenLine,
    Xray,
    Clip,
    Explode,
    Measure,
    OriginAxis,
    NozzleText,
    CenterMass,
    ClashCheck,
    EyeAll,
    EyeHide,
    AutoColor,
    // 输出与业务
    ExportStep,
    ExportDxf,
    BomExcel,
    QuotePrice,
    WorkshopMode,
    CappCard,
    FeaMesh,
    ServerSync,
}

/// 用 `egui::Painter` 绘制高保真工业矢量图标
pub fn paint_icon(painter: &Painter, rect: Rect, icon: CadIcon, dimmed: bool) {
    let teal = if dimmed {
        Color32::from_rgb(165, 190, 200)
    } else {
        theme::GH_TEAL
    };
    let blue = if dimmed {
        Color32::from_rgb(155, 172, 192)
    } else {
        theme::ACCENT_BLUE
    };
    let dark = if dimmed {
        Color32::from_rgb(138, 150, 165)
    } else {
        Color32::from_rgb(35, 62, 92)
    };
    let warm = if dimmed {
        Color32::from_rgb(190, 178, 165)
    } else {
        Color32::from_rgb(232, 134, 42)
    };
    let green = if dimmed {
        Color32::from_rgb(162, 192, 172)
    } else {
        theme::WORKSHOP_GREEN
    };
    let stroke = Stroke::new(1.3, dark);
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();

    match icon {
        CadIcon::Cylinder => {
            let body = Rect::from_center_size(c, Vec2::new(w * 0.62, h * 0.72));
            painter.rect_filled(body, CornerRadius::same(3), teal);
            painter.rect_stroke(body, CornerRadius::same(3), stroke, egui::StrokeKind::Inside);
            let top = Rect::from_center_size(pos2(c.x, body.top() + 3.0), Vec2::new(w * 0.62, 6.0));
            painter.rect_filled(top, CornerRadius::same(3), Color32::from_rgb(152, 224, 236));
            painter.rect_stroke(top, CornerRadius::same(3), stroke, egui::StrokeKind::Inside);
        }
        CadIcon::EllipticalHead => {
            let dome = Rect::from_center_size(pos2(c.x, c.y + 1.0), Vec2::new(w * 0.82, h * 0.48));
            painter.rect_filled(dome, CornerRadius::same(10), teal);
            painter.rect_stroke(dome, CornerRadius::same(10), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [pos2(dome.left() + 2.0, dome.bottom() - 2.0), pos2(dome.right() - 2.0, dome.bottom() - 2.0)],
                Stroke::new(1.5, dark),
            );
        }
        CadIcon::SphereHead | CadIcon::SpherePetal => {
            let r = w.min(h) * 0.42;
            painter.circle_filled(c, r, teal);
            painter.circle_stroke(c, r, stroke);
            // 球罐经纬分瓣线（1:1 对齐 V2.1 截图的球壳板图标）
            painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], Stroke::new(1.0, Color32::WHITE));
            painter.line_segment([pos2(c.x, c.y - r), pos2(c.x, c.y + r)], Stroke::new(1.0, Color32::WHITE));
            painter.circle_stroke(c, r * 0.55, Stroke::new(0.9, Color32::from_rgba_unmultiplied(255, 255, 255, 190)));
        }
        CadIcon::Cone => {
            let pts = vec![
                pos2(c.x - w * 0.20, rect.top() + 3.0),
                pos2(c.x + w * 0.20, rect.top() + 3.0),
                pos2(c.x + w * 0.42, rect.bottom() - 3.0),
                pos2(c.x - w * 0.42, rect.bottom() - 3.0),
            ];
            painter.add(egui::Shape::convex_polygon(pts, teal, stroke));
        }
        CadIcon::EquipmentFlange | CadIcon::Gasket => {
            let r_out = w.min(h) * 0.42;
            let r_in = r_out * 0.50;
            painter.circle_filled(c, r_out, if icon == CadIcon::Gasket { warm } else { blue });
            painter.circle_stroke(c, r_out, stroke);
            painter.circle_filled(c, r_in, Color32::WHITE);
            painter.circle_stroke(c, r_in, stroke);
            if icon == CadIcon::EquipmentFlange {
                for i in 0..8 {
                    let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                    let p = pos2(c.x + a.cos() * r_out * 0.76, c.y + a.sin() * r_out * 0.76);
                    painter.circle_filled(p, 1.3, Color32::WHITE);
                }
            }
        }
        CadIcon::Tubesheet | CadIcon::TubeBundle => {
            let r = w.min(h) * 0.42;
            painter.circle_filled(c, r, if icon == CadIcon::TubeBundle { warm } else { teal });
            painter.circle_stroke(c, r, stroke);
            for dx in [-4.5_f32, 0.0, 4.5] {
                for dy in [-4.5_f32, 0.0, 4.5] {
                    if dx * dx + dy * dy < (r * 0.72).powi(2) {
                        painter.circle_filled(pos2(c.x + dx, c.y + dy), 1.4, Color32::WHITE);
                    }
                }
            }
        }
        CadIcon::Skirt | CadIcon::Silo => {
            let top = Rect::from_center_size(pos2(c.x, c.y - 4.0), Vec2::new(w * 0.56, h * 0.42));
            painter.rect_filled(top, CornerRadius::same(2), blue);
            painter.rect_stroke(top, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let leg = vec![
                pos2(top.left(), top.bottom()),
                pos2(top.right(), top.bottom()),
                pos2(c.x + w * 0.36, rect.bottom() - 2.0),
                pos2(c.x - w * 0.36, rect.bottom() - 2.0),
            ];
            painter.add(egui::Shape::convex_polygon(leg, teal, stroke));
        }
        CadIcon::Lining => {
            let outer = rect.shrink(3.0);
            painter.rect_filled(outer, CornerRadius::same(4), blue);
            painter.rect_stroke(outer, CornerRadius::same(4), stroke, egui::StrokeKind::Inside);
            let inner = outer.shrink(4.0);
            painter.rect_filled(inner, CornerRadius::same(2), Color32::from_rgb(245, 212, 66));
            painter.rect_stroke(inner, CornerRadius::same(2), Stroke::new(1.0, dark), egui::StrokeKind::Inside);
        }
        CadIcon::Nozzle | CadIcon::Manhole => {
            let neck = Rect::from_center_size(pos2(c.x, c.y + 2.0), Vec2::new(w * 0.36, h * 0.54));
            painter.rect_filled(neck, CornerRadius::same(1), teal);
            painter.rect_stroke(neck, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            let flg = Rect::from_center_size(pos2(c.x, rect.top() + 5.5), Vec2::new(w * 0.72, 5.5));
            painter.rect_filled(flg, CornerRadius::same(2), if icon == CadIcon::Manhole { warm } else { blue });
            painter.rect_stroke(flg, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
        }
        CadIcon::Saddle => {
            let base = Rect::from_min_max(pos2(rect.left() + 2.0, rect.bottom() - 6.0), pos2(rect.right() - 2.0, rect.bottom() - 2.0));
            painter.rect_filled(base, CornerRadius::same(1), dark);
            let body = Rect::from_min_max(pos2(rect.left() + 4.0, c.y - 2.0), pos2(rect.right() - 4.0, rect.bottom() - 6.0));
            painter.rect_filled(body, CornerRadius::same(1), teal);
            painter.rect_stroke(body, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.circle_filled(pos2(c.x, c.y - 5.0), w * 0.25, Color32::WHITE);
            painter.circle_stroke(pos2(c.x, c.y - 5.0), w * 0.25, stroke);
        }
        CadIcon::SupportLug | CadIcon::PreWeld => {
            let base = Rect::from_center_size(pos2(c.x, rect.bottom() - 5.0), Vec2::new(w * 0.72, 5.0));
            painter.rect_filled(base, CornerRadius::same(1), blue);
            let web = Rect::from_center_size(pos2(c.x, c.y - 1.0), Vec2::new(w * 0.34, h * 0.52));
            painter.rect_filled(web, CornerRadius::same(1), teal);
            painter.rect_stroke(web, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
        }
        CadIcon::StiffeningRing => {
            let r = w.min(h) * 0.40;
            painter.circle_stroke(c, r, Stroke::new(4.2, warm));
            painter.circle_stroke(c, r + 2.0, Stroke::new(0.9, dark));
        }
        CadIcon::LadderPlatform => {
            // 竖向爬梯与环形平台弧
            let x1 = c.x - 4.0;
            let x2 = c.x + 4.0;
            painter.line_segment([pos2(x1, rect.top() + 3.0), pos2(x1, rect.bottom() - 3.0)], Stroke::new(1.8, blue));
            painter.line_segment([pos2(x2, rect.top() + 3.0), pos2(x2, rect.bottom() - 3.0)], Stroke::new(1.8, blue));
            for i in 0..4 {
                let y = rect.top() + 6.0 + i as f32 * 5.0;
                painter.line_segment([pos2(x1, y), pos2(x2, y)], Stroke::new(1.2, teal));
            }
            painter.line_segment([pos2(rect.left() + 2.0, rect.top() + 6.0), pos2(rect.right() - 2.0, rect.top() + 6.0)], Stroke::new(2.0, dark));
        }
        CadIcon::StorageTank => {
            let body = Rect::from_min_max(pos2(rect.left() + 3.0, c.y - 3.0), pos2(rect.right() - 3.0, rect.bottom() - 3.0));
            painter.rect_filled(body, CornerRadius::same(1), teal);
            painter.rect_stroke(body, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            let roof = vec![
                pos2(rect.left() + 2.0, c.y - 3.0),
                pos2(c.x, rect.top() + 3.0),
                pos2(rect.right() - 2.0, c.y - 3.0),
            ];
            painter.add(egui::Shape::convex_polygon(roof, blue, stroke));
        }
        CadIcon::SphereColumn => {
            for dx in [-6.0_f32, 0.0, 6.0] {
                painter.line_segment(
                    [pos2(c.x + dx, rect.top() + 4.0), pos2(c.x + dx, rect.bottom() - 3.0)],
                    Stroke::new(2.0, blue),
                );
            }
            painter.line_segment(
                [pos2(rect.left() + 3.0, rect.top() + 8.0), pos2(rect.right() - 3.0, rect.top() + 8.0)],
                Stroke::new(1.5, teal),
            );
        }
        CadIcon::CalcTool | CadIcon::TechTable | CadIcon::CappCard => {
            let card = rect.shrink(3.0);
            painter.rect_filled(card, CornerRadius::same(2), Color32::WHITE);
            painter.rect_stroke(card, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let hdr = Rect::from_min_max(card.min, pos2(card.right(), card.top() + 5.5));
            painter.rect_filled(hdr, CornerRadius::same(1), blue);
            for i in 1..=3 {
                let y = card.top() + 5.0 + i as f32 * 4.5;
                if y < card.bottom() - 1.5 {
                    painter.line_segment([pos2(card.left() + 3.0, y), pos2(card.right() - 3.0, y)], Stroke::new(1.0, teal));
                }
            }
        }
        CadIcon::ExportStep | CadIcon::ViewCube | CadIcon::Shaded => {
            let s = w.min(h) * 0.34;
            let top = vec![
                pos2(c.x, c.y - s),
                pos2(c.x + s * 0.9, c.y - s * 0.45),
                pos2(c.x, c.y + s * 0.1),
                pos2(c.x - s * 0.9, c.y - s * 0.45),
            ];
            let left = vec![
                pos2(c.x - s * 0.9, c.y - s * 0.45),
                pos2(c.x, c.y + s * 0.1),
                pos2(c.x, c.y + s),
                pos2(c.x - s * 0.9, c.y + s * 0.45),
            ];
            let right = vec![
                pos2(c.x + s * 0.9, c.y - s * 0.45),
                pos2(c.x + s * 0.9, c.y + s * 0.45),
                pos2(c.x, c.y + s),
                pos2(c.x, c.y + s * 0.1),
            ];
            painter.add(egui::Shape::convex_polygon(top, Color32::from_rgb(165, 218, 250), stroke));
            painter.add(egui::Shape::convex_polygon(left, blue, stroke));
            painter.add(egui::Shape::convex_polygon(right, teal, stroke));
        }
        CadIcon::ViewFront
        | CadIcon::ViewBack
        | CadIcon::ViewLeft
        | CadIcon::ViewRight
        | CadIcon::ViewTop
        | CadIcon::ViewBottom
        | CadIcon::ViewIso => {
            paint_view_cube_icon(painter, rect, icon, blue, teal, dark);
        }
        CadIcon::Wireframe => {
            let r = rect.shrink(3.5);
            painter.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.3, blue), egui::StrokeKind::Inside);
            painter.line_segment([pos2(r.left(), c.y), pos2(r.right(), c.y)], Stroke::new(1.0, teal));
            painter.line_segment([pos2(c.x, r.top()), pos2(c.x, r.bottom())], Stroke::new(1.0, teal));
            painter.line_segment([r.left_top(), r.right_bottom()], Stroke::new(0.9, blue));
            painter.line_segment([r.right_top(), r.left_bottom()], Stroke::new(0.9, blue));
        }
        CadIcon::HiddenLine => {
            // 高惠消隐线框图标：白色实心圆筒前视轮廓（遮挡内部背面线），青蓝粗描边
            let body = Rect::from_center_size(pos2(c.x, c.y + 1.0), Vec2::new(w * 0.66, h * 0.64));
            painter.rect_filled(body, CornerRadius::same(3), Color32::WHITE);
            painter.rect_stroke(body, CornerRadius::same(3), Stroke::new(1.4, blue), egui::StrokeKind::Inside);
            let top = Rect::from_center_size(pos2(c.x, body.top() + 2.5), Vec2::new(w * 0.66, 5.0));
            painter.rect_filled(top, CornerRadius::same(2), Color32::from_rgb(232, 244, 255));
            painter.rect_stroke(top, CornerRadius::same(2), Stroke::new(1.2, dark), egui::StrokeKind::Inside);
        }
        CadIcon::Xray => {
            let r = rect.shrink(4.0);
            painter.rect_filled(r, CornerRadius::same(3), Color32::from_rgba_unmultiplied(45, 165, 220, 90));
            painter.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.3, blue), egui::StrokeKind::Inside);
            painter.circle_filled(c, 3.5, warm);
        }
        CadIcon::Clip => {
            let r = rect.shrink(4.0);
            let left = Rect::from_min_max(r.min, pos2(c.x, r.bottom()));
            painter.rect_filled(left, CornerRadius::same(1), teal);
            painter.rect_stroke(r, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(c.x, rect.top() + 1.0), pos2(c.x, rect.bottom() - 1.0)], Stroke::new(2.0, Color32::from_rgb(220, 56, 62)));
        }
        CadIcon::Explode => {
            let u = w.min(h);
            let sz = (u * 0.28).max(4.5);
            for (fx, fy, col) in [(-0.22, -0.18, blue), (0.22, -0.18, teal), (0.0, 0.22, warm)] {
                let b = Rect::from_center_size(pos2(c.x + u * fx, c.y + u * fy), Vec2::splat(sz));
                painter.rect_filled(b, CornerRadius::same(1), col);
                painter.rect_stroke(b, CornerRadius::same(1), Stroke::new(0.9, dark), egui::StrokeKind::Inside);
            }
        }
        CadIcon::Measure => {
            let pad = (w.min(h) * 0.16).max(2.5);
            let p0 = pos2(rect.left() + pad, rect.bottom() - pad);
            let p1 = pos2(rect.right() - pad, rect.top() + pad);
            painter.line_segment([p0, p1], Stroke::new(1.8, blue));
            painter.circle_filled(p0, (w.min(h) * 0.11).max(2.0), warm);
            painter.circle_filled(p1, (w.min(h) * 0.11).max(2.0), warm);
        }
        CadIcon::OriginAxis => {
            let u = w.min(h);
            let origin = pos2(c.x - u * 0.08, c.y + u * 0.12);
            painter.line_segment([origin, pos2(origin.x + u * 0.34, origin.y)], Stroke::new(1.6, Color32::from_rgb(218, 52, 52)));
            painter.line_segment([origin, pos2(origin.x - u * 0.22, origin.y + u * 0.18)], Stroke::new(1.6, green));
            painter.line_segment([origin, pos2(origin.x, origin.y - u * 0.36)], Stroke::new(1.6, blue));
            painter.circle_filled(origin, (u * 0.09).max(1.8), dark);
        }
        CadIcon::NozzleText => {
            let r = rect.shrink(2.5);
            painter.rect_filled(r, CornerRadius::same(2), Color32::from_rgb(232, 243, 255));
            painter.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, blue), egui::StrokeKind::Inside);
            painter.text(
                pos2(c.x, c.y - 3.0),
                egui::Align2::CENTER_CENTER,
                "TEXT",
                egui::FontId::proportional((rect.height() * 0.28).max(6.5)),
                dark,
            );
            painter.text(
                pos2(c.x, c.y + 4.0),
                egui::Align2::CENTER_CENTER,
                "N1",
                egui::FontId::proportional((rect.height() * 0.42).max(8.0)),
                blue,
            );
        }
        CadIcon::CenterMass => {
            let r = w.min(h) * 0.36;
            painter.circle_stroke(c, r, Stroke::new(1.5, dark));
            painter.circle_filled(c, r * 0.45, warm);
            painter.line_segment([pos2(c.x - r - 2.0, c.y), pos2(c.x + r + 2.0, c.y)], Stroke::new(1.1, dark));
            painter.line_segment([pos2(c.x, c.y - r - 2.0), pos2(c.x, c.y + r + 2.0)], Stroke::new(1.1, dark));
        }
        CadIcon::ClashCheck => {
            painter.circle_stroke(pos2(c.x - 3.5, c.y), w * 0.25, Stroke::new(1.6, blue));
            painter.circle_stroke(pos2(c.x + 3.5, c.y), w * 0.25, Stroke::new(1.6, Color32::from_rgb(220, 56, 56)));
        }
        CadIcon::ExportDxf => {
            let pts = vec![pos2(c.x, rect.top() + 3.0), pos2(rect.right() - 3.0, rect.bottom() - 3.0), pos2(rect.left() + 3.0, rect.bottom() - 3.0)];
            painter.add(egui::Shape::convex_polygon(pts, Color32::from_rgb(212, 56, 52), stroke));
        }
        CadIcon::BomExcel => {
            let r = rect.shrink(3.0);
            painter.rect_filled(r, CornerRadius::same(2), green);
            painter.text(c, egui::Align2::CENTER_CENTER, "X", egui::FontId::proportional(rect.height() * 0.62), Color32::WHITE);
        }
        CadIcon::QuotePrice => {
            let r = w.min(h) * 0.42;
            painter.circle_filled(c, r, warm);
            painter.text(c, egui::Align2::CENTER_CENTER, "¥", egui::FontId::proportional(rect.height() * 0.62), Color32::WHITE);
        }
        CadIcon::WorkshopMode => {
            let r = rect.shrink(3.0);
            painter.rect_filled(r, CornerRadius::same(4), green);
            painter.text(c, egui::Align2::CENTER_CENTER, "产", egui::FontId::proportional(rect.height() * 0.56), Color32::WHITE);
        }
        CadIcon::ZoomFit => {
            let r = rect.shrink(4.0);
            let s = Stroke::new(1.6, blue);
            let k = 5.0;
            painter.line_segment([r.left_top(), pos2(r.left() + k, r.top())], s);
            painter.line_segment([r.left_top(), pos2(r.left(), r.top() + k)], s);
            painter.line_segment([r.right_top(), pos2(r.right() - k, r.top())], s);
            painter.line_segment([r.right_top(), pos2(r.right(), r.top() + k)], s);
            painter.line_segment([r.left_bottom(), pos2(r.left() + k, r.bottom())], s);
            painter.line_segment([r.left_bottom(), pos2(r.left(), r.bottom() - k)], s);
            painter.line_segment([r.right_bottom(), pos2(r.right() - k, r.bottom())], s);
            painter.line_segment([r.right_bottom(), pos2(r.right(), r.bottom() - k)], s);
        }
        CadIcon::EyeAll | CadIcon::EyeHide => {
            let r = rect.shrink(3.0);
            let col = if icon == CadIcon::EyeHide { theme::TEXT_MUTED } else { blue };
            painter.circle_stroke(c, r.height() * 0.34, Stroke::new(1.5, col));
            painter.circle_filled(c, 2.5, if icon == CadIcon::EyeHide { theme::TEXT_MUTED } else { dark });
            if icon == CadIcon::EyeHide {
                painter.line_segment(
                    [pos2(r.left() + 1.0, r.bottom() - 1.0), pos2(r.right() - 1.0, r.top() + 1.0)],
                    Stroke::new(1.6, Color32::from_rgb(208, 62, 62)),
                );
            }
        }
        CadIcon::AutoColor | CadIcon::FormatBrush => {
            painter.circle_filled(pos2(c.x - 4.0, c.y - 3.0), 4.0, Color32::from_rgb(225, 78, 128));
            painter.circle_filled(pos2(c.x + 4.0, c.y - 2.0), 4.0, green);
            painter.circle_filled(pos2(c.x, c.y + 4.0), 4.0, blue);
        }
        CadIcon::NewDoc => {
            let r = rect.shrink(4.0);
            painter.rect_filled(r, CornerRadius::same(2), Color32::WHITE);
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(r.left() + 3.0, c.y - 2.0), pos2(r.right() - 3.0, c.y - 2.0)], Stroke::new(1.0, teal));
            painter.line_segment([pos2(r.left() + 3.0, c.y + 2.0), pos2(r.right() - 3.0, c.y + 2.0)], Stroke::new(1.0, teal));
        }
        CadIcon::OpenDoc => {
            let tab = Rect::from_min_max(pos2(rect.left() + 3.0, rect.top() + 4.0), pos2(c.x + 1.0, rect.top() + 7.5));
            let body = Rect::from_min_max(pos2(rect.left() + 3.0, rect.top() + 6.5), pos2(rect.right() - 3.0, rect.bottom() - 3.5));
            painter.rect_filled(tab, CornerRadius::same(1), warm);
            painter.rect_filled(body, CornerRadius::same(2), Color32::from_rgb(245, 198, 78));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
        }
        CadIcon::SaveDoc | CadIcon::SaveAs => {
            let r = rect.shrink(3.5);
            painter.rect_filled(r, CornerRadius::same(2), blue);
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let top = Rect::from_min_max(pos2(r.left() + 3.0, r.top() + 1.0), pos2(r.right() - 3.0, c.y));
            painter.rect_filled(top, CornerRadius::same(1), Color32::WHITE);
            if icon == CadIcon::SaveAs {
                painter.circle_filled(pos2(r.right() - 2.0, r.bottom() - 2.0), 3.2, warm);
            }
        }
        CadIcon::Undo | CadIcon::Redo => {
            let u = w.min(h);
            let dir = if icon == CadIcon::Undo { -1.0_f32 } else { 1.0_f32 };
            let s = Stroke::new(1.7, blue);
            let span = u * 0.30;
            let head = u * 0.18;
            painter.line_segment([pos2(c.x - span * dir, c.y), pos2(c.x + span * dir, c.y)], s);
            painter.line_segment([pos2(c.x + span * dir, c.y), pos2(c.x + (span - head) * dir, c.y - head)], s);
            painter.line_segment([pos2(c.x + span * dir, c.y), pos2(c.x + (span - head) * dir, c.y + head)], s);
        }
        CadIcon::Delete => {
            // 垃圾桶图标（对齐高惠 QAT 删除按钮）
            let lid = Rect::from_center_size(pos2(c.x, rect.top() + h * 0.24), Vec2::new(w * 0.62, 2.2));
            let bin = Rect::from_min_max(pos2(c.x - w * 0.25, rect.top() + h * 0.34), pos2(c.x + w * 0.25, rect.bottom() - h * 0.14));
            let red = Color32::from_rgb(208, 56, 56);
            painter.rect_filled(lid, CornerRadius::same(1), red);
            painter.rect_filled(bin, CornerRadius::same(1), Color32::from_rgb(245, 224, 224));
            painter.rect_stroke(bin, CornerRadius::same(1), Stroke::new(1.2, red), egui::StrokeKind::Inside);
            painter.line_segment([pos2(c.x - w * 0.08, bin.top() + 2.0), pos2(c.x - w * 0.08, bin.bottom() - 2.0)], Stroke::new(1.0, red));
            painter.line_segment([pos2(c.x + w * 0.08, bin.top() + 2.0), pos2(c.x + w * 0.08, bin.bottom() - 2.0)], Stroke::new(1.0, red));
        }
        CadIcon::OrientationFlip => {
            // 立/卧姿态切换比例化图标
            let u = w.min(h);
            let horiz = Rect::from_center_size(pos2(c.x - u * 0.14, c.y + u * 0.14), Vec2::new(u * 0.38, u * 0.22));
            let vert = Rect::from_center_size(pos2(c.x + u * 0.16, c.y - u * 0.12), Vec2::new(u * 0.22, u * 0.40));
            painter.rect_filled(horiz, CornerRadius::same(1), teal);
            painter.rect_stroke(horiz, CornerRadius::same(1), Stroke::new(1.0, dark), egui::StrokeKind::Inside);
            painter.rect_filled(vert, CornerRadius::same(1), blue);
            painter.rect_stroke(vert, CornerRadius::same(1), Stroke::new(1.0, dark), egui::StrokeKind::Inside);
        }
        CadIcon::PanelLeft | CadIcon::PanelRight => {
            let r = rect.shrink(3.0);
            painter.rect_filled(r, CornerRadius::same(2), Color32::WHITE);
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let side = if icon == CadIcon::PanelLeft {
                Rect::from_min_max(r.min, pos2(r.left() + r.width() * 0.36, r.bottom()))
            } else {
                Rect::from_min_max(pos2(r.right() - r.width() * 0.36, r.top()), r.max)
            };
            painter.rect_filled(side, CornerRadius::same(1), blue);
        }
        CadIcon::HomeView => {
            let roof = vec![
                pos2(c.x, rect.top() + h * 0.14),
                pos2(rect.right() - w * 0.12, c.y),
                pos2(rect.left() + w * 0.12, c.y),
            ];
            let house = Rect::from_min_max(pos2(rect.left() + w * 0.22, c.y), pos2(rect.right() - w * 0.22, rect.bottom() - h * 0.14));
            painter.add(egui::Shape::convex_polygon(roof, blue, stroke));
            painter.rect_filled(house, CornerRadius::same(1), Color32::WHITE);
            painter.rect_stroke(house, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
        }
        CadIcon::Settings => {
            // 纯矢量齿轮（零字体符号依赖，杜绝 ⚙ 豆腐块）
            let r_outer = w.min(h) * 0.38;
            let r_ring = r_outer * 0.72;
            let r_hole = r_outer * 0.32;
            for i in 0..8 {
                let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                let p0 = pos2(c.x + a.cos() * r_ring * 0.85, c.y + a.sin() * r_ring * 0.85);
                let p1 = pos2(c.x + a.cos() * r_outer, c.y + a.sin() * r_outer);
                painter.line_segment([p0, p1], Stroke::new(2.2, blue));
            }
            painter.circle_filled(c, r_ring, blue);
            painter.circle_stroke(c, r_ring, Stroke::new(1.0, dark));
            painter.circle_filled(c, r_hole, Color32::WHITE);
            painter.circle_stroke(c, r_hole, Stroke::new(0.9, dark));
        }
        CadIcon::CommandSearch => {
            // 纯矢量放大镜（零字形依赖）
            let u = w.min(h);
            let lc = pos2(c.x - u * 0.08, c.y - u * 0.08);
            let lr = u * 0.26;
            painter.circle_filled(lc, lr, Color32::from_rgb(232, 244, 255));
            painter.circle_stroke(lc, lr, Stroke::new(1.7, blue));
            painter.line_segment(
                [pos2(lc.x + lr * 0.72, lc.y + lr * 0.72), pos2(c.x + u * 0.34, c.y + u * 0.34)],
                Stroke::new(2.2, dark),
            );
        }
        CadIcon::Checkpoint => {
            // 纯矢量书签/快照旗帜
            let u = w.min(h);
            let flag = vec![
                pos2(c.x - u * 0.24, rect.top() + u * 0.14),
                pos2(c.x + u * 0.24, rect.top() + u * 0.14),
                pos2(c.x + u * 0.24, rect.bottom() - u * 0.14),
                pos2(c.x, c.y + u * 0.10),
                pos2(c.x - u * 0.24, rect.bottom() - u * 0.14),
            ];
            painter.add(egui::Shape::convex_polygon(flag[0..3].to_vec(), warm, Stroke::NONE));
            painter.add(egui::Shape::closed_line(flag, Stroke::new(1.4, dark)));
            painter.circle_filled(pos2(c.x, c.y - u * 0.08), u * 0.10, warm);
        }
        CadIcon::Refresh => {
            // 纯矢量循环刷新弧线+箭头（杜绝 ↻ 豆腐块）
            let r = w.min(h) * 0.32;
            let mut pts = Vec::with_capacity(14);
            for i in 0..=12 {
                let a = -0.3 + (i as f32 / 12.0) * 4.6;
                pts.push(pos2(c.x + a.cos() * r, c.y + a.sin() * r));
            }
            painter.add(egui::Shape::line(pts, Stroke::new(1.7, blue)));
            let tip = pos2(c.x + (-0.3_f32).cos() * r, c.y + (-0.3_f32).sin() * r);
            painter.line_segment([tip, pos2(tip.x - 4.0, tip.y - 2.0)], Stroke::new(1.6, dark));
            painter.line_segment([tip, pos2(tip.x + 1.5, tip.y - 4.5)], Stroke::new(1.6, dark));
        }
        CadIcon::FeaMesh => {
            // 纯矢量 3×3 有限元四边形壳网格
            let r = rect.shrink(w.min(h) * 0.16);
            painter.rect_filled(r, CornerRadius::same(2), Color32::from_rgb(232, 246, 252));
            painter.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.2, dark), egui::StrokeKind::Inside);
            for f in [0.33_f32, 0.67] {
                let x = r.left() + r.width() * f;
                let y = r.top() + r.height() * f;
                painter.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, teal));
                painter.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, teal));
            }
        }
        CadIcon::ServerSync => {
            // 纯矢量双向数据流/协同节点
            let u = w.min(h);
            let top_box = Rect::from_center_size(pos2(c.x, c.y - u * 0.20), Vec2::new(u * 0.56, u * 0.24));
            let bot_box = Rect::from_center_size(pos2(c.x, c.y + u * 0.20), Vec2::new(u * 0.56, u * 0.24));
            painter.rect_filled(top_box, CornerRadius::same(2), blue);
            painter.rect_stroke(top_box, CornerRadius::same(2), Stroke::new(1.0, dark), egui::StrokeKind::Inside);
            painter.rect_filled(bot_box, CornerRadius::same(2), teal);
            painter.rect_stroke(bot_box, CornerRadius::same(2), Stroke::new(1.0, dark), egui::StrokeKind::Inside);
        }
    }
}

/// 绘制高惠风格 7 标准视角小立方体图标，按对应朝向高亮相应面
fn paint_view_cube_icon(
    painter: &Painter,
    rect: Rect,
    icon: CadIcon,
    blue: Color32,
    teal: Color32,
    dark: Color32,
) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.38;
    let dx = s * 0.88;
    let dy = s * 0.46;
    let top_p = pos2(c.x, c.y - s);
    let bot_p = pos2(c.x, c.y + s);
    let lt_p = pos2(c.x - dx, c.y - dy);
    let rt_p = pos2(c.x + dx, c.y - dy);
    let lb_p = pos2(c.x - dx, c.y + dy);
    let rb_p = pos2(c.x + dx, c.y + dy);
    let back_o = pos2(c.x, c.y - dy * 0.25);

    let edge = Stroke::new(1.0, dark);
    let faint_edge = Stroke::new(0.8, Color32::from_rgb(138, 156, 176));
    let white = Color32::from_rgb(246, 250, 255);

    // 背面朝向（后/左/底）：绘出背面对应矩形区域并以蓝高亮，再叠绘前景轮廓线
    match icon {
        CadIcon::ViewBack => {
            let back_face = vec![top_p, rt_p, rb_p, back_o];
            painter.add(egui::Shape::convex_polygon(back_face, blue, edge));
            let outline = vec![top_p, rt_p, rb_p, bot_p, lb_p, lt_p];
            painter.add(egui::Shape::closed_line(outline, edge));
            painter.line_segment([lt_p, c], faint_edge);
            painter.line_segment([rt_p, c], faint_edge);
            painter.line_segment([c, bot_p], faint_edge);
        }
        CadIcon::ViewLeft => {
            let left_back = vec![top_p, back_o, lb_p, lt_p];
            painter.add(egui::Shape::convex_polygon(left_back, blue, edge));
            let outline = vec![top_p, rt_p, rb_p, bot_p, lb_p, lt_p];
            painter.add(egui::Shape::closed_line(outline, edge));
            painter.line_segment([lt_p, c], faint_edge);
            painter.line_segment([rt_p, c], faint_edge);
            painter.line_segment([c, bot_p], faint_edge);
        }
        CadIcon::ViewBottom => {
            let bottom_face = vec![back_o, rb_p, bot_p, lb_p];
            painter.add(egui::Shape::convex_polygon(bottom_face, blue, edge));
            let outline = vec![top_p, rt_p, rb_p, bot_p, lb_p, lt_p];
            painter.add(egui::Shape::closed_line(outline, edge));
            painter.line_segment([lt_p, c], faint_edge);
            painter.line_segment([rt_p, c], faint_edge);
            painter.line_segment([c, bot_p], faint_edge);
        }
        _ => {
            // 前/右/顶/等轴测：标准三可见面立方体
            let top_poly = vec![top_p, rt_p, c, lt_p];
            let left_poly = vec![lt_p, c, bot_p, lb_p];
            let right_poly = vec![c, rt_p, rb_p, bot_p];
            let (top_col, left_col, right_col) = match icon {
                CadIcon::ViewFront => (white, blue, white),
                CadIcon::ViewRight => (white, white, blue),
                CadIcon::ViewTop => (blue, white, white),
                _ => (Color32::from_rgb(165, 218, 250), blue, teal),
            };
            painter.add(egui::Shape::convex_polygon(top_poly, top_col, edge));
            painter.add(egui::Shape::convex_polygon(left_poly, left_col, edge));
            painter.add(egui::Shape::convex_polygon(right_poly, right_col, edge));
        }
    }
}
