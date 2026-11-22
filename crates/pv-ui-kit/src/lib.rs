//! L5 共享 UI Kit（零业务引擎依赖，遵循 SolidCraft Shared UI Kit 隔离原则）
//!
//! 严格 1:1 复刻高惠PV (GHPV V2.1) 亮色浅蓝经典工业 CAD 风格（不维护深色主题）：
//! - 自动加载系统中文字体（macOS / Windows / Linux），保证中文零方块
//! - 纯矢量高辨识度 CAD 彩色图标引擎
//! - 工业 Ribbon 大图标按钮与分组容器
//! - 高惠标志性蓝色工程尺寸示意图绘制器（用于三段式参数弹窗）

pub mod diagrams;
pub mod icons;
pub mod theme;

use egui::{Color32, CornerRadius, Frame, Margin, Response, Sense, Stroke, Ui, Vec2};
use icons::CadIcon;

/// 在 Ribbon 分组内渲染一个高惠风格大图标竖排按钮（上 30×30 彩色矢量图标 + 下中文短标）
pub fn ribbon_large_btn(
    ui: &mut Ui,
    icon: CadIcon,
    label: &str,
    active: bool,
    planned_badge: Option<&str>,
) -> Response {
    // 根据中文短标实际宽度自适应扩展（最小 62px，防止 5~7 字按钮文字裁切或挤压）
    let text_w = ui
        .painter()
        .layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(11.0),
            theme::TEXT_PRIMARY,
        )
        .size()
        .x;
    let desired = Vec2::new((text_w + 12.0).max(62.0), 56.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if active {
            theme::ACCENT_FILL
        } else if hovered {
            theme::HOVER_FILL
        } else {
            Color32::TRANSPARENT
        };
        let border = if active {
            Stroke::new(1.0, theme::ACCENT_BLUE)
        } else if hovered {
            Stroke::new(1.0, theme::HOVER_BORDER)
        } else {
            Stroke::NONE
        };

        let painter = ui.painter();
        painter.rect(rect, CornerRadius::same(4), bg, border, egui::StrokeKind::Inside);

        // 图标区（居中靠上）
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + 20.0),
            Vec2::splat(28.0),
        );
        let dim = planned_badge.is_some();
        icons::paint_icon(painter, icon_rect, icon, dim);

        // 计划阶段角标（如 P2 / P3）
        if let Some(badge) = planned_badge {
            let badge_rect = egui::Rect::from_min_size(
                egui::pos2(rect.right() - 20.0, rect.top() + 2.0),
                Vec2::new(18.0, 12.0),
            );
            painter.rect_filled(badge_rect, CornerRadius::same(3), Color32::from_rgb(235, 240, 246));
            painter.text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                badge,
                egui::FontId::proportional(8.5),
                theme::TEXT_MUTED,
            );
        }

        // 底部标签文字
        let text_color = if dim {
            theme::TEXT_MUTED
        } else if active {
            theme::ACCENT_DARK
        } else {
            theme::TEXT_PRIMARY
        };
        painter.text(
            egui::pos2(rect.center().x, rect.bottom() - 10.0),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(11.0),
            text_color,
        );
    }

    response
}

/// 在视口工具条或快速访问栏渲染紧凑 24×24 图标按钮
pub fn toolbar_icon_btn(
    ui: &mut Ui,
    icon: CadIcon,
    tooltip: &str,
    active: bool,
) -> Response {
    let desired = Vec2::splat(24.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if active {
            theme::ACCENT_FILL
        } else if hovered {
            theme::HOVER_FILL
        } else {
            Color32::TRANSPARENT
        };
        let border = if active {
            Stroke::new(1.0, theme::ACCENT_BLUE)
        } else if hovered {
            Stroke::new(1.0, theme::HOVER_BORDER)
        } else {
            Stroke::NONE
        };
        let painter = ui.painter();
        painter.rect(rect, CornerRadius::same(3), bg, border, egui::StrokeKind::Inside);
        icons::paint_icon(painter, rect.shrink(3.0), icon, false);
    }

    response.on_hover_text(tooltip)
}

/// 标准 GHPV V2.1 Ribbon 分组容器（内容横向排布 + 底部淡灰分组名 + 右侧细竖分割线）
///
/// 关键约束：分组必须按**自身内容宽度**收缩，组名严格在按钮行宽度内居中。
/// 若用 `with_layout(Layout::top_down, Align::Center)` 在整行可用宽度里居中组名，
/// 组名会被推到 Ribbon 行尾、分组容器被撑成整行宽，后续分组会被挤出
/// `ScrollArea` 视口且测不到溢出（既看不见也滚不到）——已实测复现并修复。
pub fn ribbon_group(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        Frame::new()
            .inner_margin(Margin::symmetric(5, 2))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    // 1) 先排版按钮区，并取其真实内容宽度（仅覆盖已放置控件的包围盒）
                    let content_w = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            add_contents(ui);
                            ui.min_rect()
                        })
                        .inner
                        .width();
                    // 2) 组名按「按钮行宽 ∪ 组名文本宽」居中，保证容器收缩到内容宽度
                    let title_w = ui
                        .painter()
                        .layout_no_wrap(
                            title.to_string(),
                            egui::FontId::proportional(10.5),
                            theme::TEXT_MUTED,
                        )
                        .size()
                        .x;
                    let (cap_rect, _) =
                        ui.allocate_exact_size(Vec2::new(content_w.max(title_w), 14.0), Sense::hover());
                    ui.painter().text(
                        cap_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        title,
                        egui::FontId::proportional(10.5),
                        theme::TEXT_MUTED,
                    );
                });
            });

        // 右侧竖向分组细线
        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(5.0, 68.0), Sense::hover());
        let x = sep_rect.center().x;
        ui.painter().line_segment(
            [
                egui::pos2(x, sep_rect.top() + 4.0),
                egui::pos2(x, sep_rect.bottom() - 4.0),
            ],
            Stroke::new(1.0, theme::BORDER_LIGHT),
        );
    });
}

/// 在右侧属性栏渲染一行高惠风格双列 `Property | Value` 只读条目
pub fn prop_row(ui: &mut Ui, key: &str, value: &str) {
    ui.label(egui::RichText::new(key).size(12.0).color(theme::TEXT_SECONDARY));
    ui.label(egui::RichText::new(value).size(12.0).color(theme::TEXT_PRIMARY));
    ui.end_row();
}
