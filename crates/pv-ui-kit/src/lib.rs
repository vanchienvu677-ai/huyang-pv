//! L5 共享 UI Kit（零业务引擎依赖，遵循 SolidCraft Shared UI Kit 隔离原则）
//!
//! 严格 1:1 复刻高惠PV (GHPV V2.1) 亮色浅蓝经典工业 CAD 风格（不维护深色主题）：
//! - 自动加载系统中文字体（macOS / Windows / Linux），保证中文零方块
//! - 纯矢量高辨识度 CAD 彩色图标引擎
//! - 工业 Ribbon 大图标按钮与分组容器
//! - 高惠标志性蓝色工程尺寸示意图绘制器（用于三段式参数弹窗）

pub mod canvas_2d;
pub mod diagrams;
pub mod icons;
pub mod theme;

use egui::{Color32, CornerRadius, Response, Sense, Stroke, Ui, Vec2};
use icons::CadIcon;

/// 在 Ribbon 分组内渲染一个高惠风格大图标竖排按钮（上 26×26 SVG 彩色矢量图标 + 下中文短标）
pub fn ribbon_large_btn(
    ui: &mut Ui,
    icon: CadIcon,
    label: &str,
    active: bool,
    planned_badge: Option<&str>,
) -> Response {
    let dim = planned_badge.is_some();
    let text_color = if dim {
        theme::TEXT_MUTED
    } else if active {
        theme::ACCENT_DARK
    } else {
        theme::TEXT_PRIMARY
    };
    // 票4 T4-C：预布局一次 `Arc<Galley>` 兼顾测宽与复绘，消除同帧二次文字排版
    let label_galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(10.5),
        text_color,
    );
    let text_w = label_galley.size().x;
    let desired = Vec2::new((text_w + 8.0).max(50.0), 48.0);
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
        painter.rect(
            rect,
            CornerRadius::same(4),
            bg,
            border,
            egui::StrokeKind::Inside,
        );

        // 图标区（26×26 SVG 纹理居中靠上）
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + 16.0),
            Vec2::splat(26.0),
        );
        icons::paint_icon(painter, icon_rect, icon, dim);

        // 计划阶段角标（如 P2 / P3）
        if let Some(badge) = planned_badge {
            let badge_rect = egui::Rect::from_min_size(
                egui::pos2(rect.right() - 20.0, rect.top() + 2.0),
                Vec2::new(18.0, 12.0),
            );
            painter.rect_filled(
                badge_rect,
                CornerRadius::same(3),
                Color32::from_rgb(235, 240, 246),
            );
            painter.text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                badge,
                egui::FontId::proportional(8.5),
                theme::TEXT_MUTED,
            );
        }

        // 底部标签文字：直接复绘首阶段生成的 `Arc<Galley>`
        let text_pos = egui::Align2::CENTER_CENTER
            .anchor_size(
                egui::pos2(rect.center().x, rect.bottom() - 8.0),
                label_galley.size(),
            )
            .min;
        painter.galley(text_pos, label_galley, text_color);
    }

    response
}

/// 在视口工具条或快速访问栏渲染紧凑 25×25 SVG 图标按钮
pub fn toolbar_icon_btn(ui: &mut Ui, icon: CadIcon, tooltip: &str, active: bool) -> Response {
    toolbar_icon_btn_enabled(ui, icon, tooltip, active, true)
}

/// 在视口工具条或快速访问栏渲染紧凑 25×25 SVG 图标按钮（支持显式禁用态灰显）
pub fn toolbar_icon_btn_enabled(
    ui: &mut Ui,
    icon: CadIcon,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let desired = Vec2::splat(25.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let bg = if !enabled {
            Color32::TRANSPARENT
        } else if active {
            theme::ACCENT_FILL
        } else if hovered {
            theme::HOVER_FILL
        } else {
            Color32::TRANSPARENT
        };
        let border = if !enabled {
            Stroke::NONE
        } else if active {
            Stroke::new(1.0, theme::ACCENT_BLUE)
        } else if hovered {
            Stroke::new(1.0, theme::HOVER_BORDER)
        } else {
            Stroke::NONE
        };
        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(3),
            bg,
            border,
            egui::StrokeKind::Inside,
        );
        icons::paint_icon(painter, rect.shrink(3.0), icon, !enabled);
    }

    response.on_hover_text(tooltip)
}

/// 标准 GHPV V2.1 Ribbon 分组容器（对齐 height=68px 顶对齐 + 底部淡灰居中分组名 + 右侧细竖分割线）
///
/// 使用显式 `top_down` 与 `left_to_right(Center)` 固定高度，避免外层嵌套 `horizontal` 引起
/// 多个分组之间逐组垂直阶梯下沉。调用方需置于 `Layout::left_to_right(Align::TOP)` 容器内。
pub fn ribbon_group(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui)) {
    // 票4 T4-A / T4-C 跨泳道对齐：与 `tabs.rs` 54px 双行微按钮组容器严格等高
    const GROUP_HEIGHT: f32 = 68.0;
    const BTN_ROW_HEIGHT: f32 = 54.0;
    const TITLE_HEIGHT: f32 = 14.0;

    let title_font = egui::FontId::proportional(9.5);
    let title_galley =
        ui.painter()
            .layout_no_wrap(title.to_string(), title_font, theme::TEXT_MUTED);
    let title_w = title_galley.size().x;

    ui.allocate_ui_with_layout(
        Vec2::new(0.0, GROUP_HEIGHT),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let btn_row = ui.allocate_ui_with_layout(
                Vec2::new(0.0, BTN_ROW_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    add_contents(ui);
                },
            );
            let content_w = btn_row.response.rect.width().max(title_w + 8.0);
            let (cap_rect, _) =
                ui.allocate_exact_size(Vec2::new(content_w, TITLE_HEIGHT), Sense::hover());
            let title_pos = egui::Align2::CENTER_CENTER
                .anchor_size(cap_rect.center(), title_galley.size())
                .min;
            ui.painter()
                .galley(title_pos, title_galley, theme::TEXT_MUTED);
        },
    );

    // 右侧细竖向分组线（与分组容器严格等高顶对齐）
    let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(7.0, GROUP_HEIGHT), Sense::hover());
    let x = sep_rect.center().x;
    ui.painter().line_segment(
        [
            egui::pos2(x, sep_rect.top() + 4.0),
            egui::pos2(x, sep_rect.bottom() - 4.0),
        ],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
}

/// 在右侧属性栏渲染一行高惠风格双列 `Property | Value` 只读条目（支持长值自动换行防裁切）
pub fn prop_row(ui: &mut Ui, key: &str, value: &str) {
    ui.label(
        egui::RichText::new(key)
            .size(12.0)
            .color(theme::TEXT_SECONDARY),
    );
    ui.add(
        egui::Label::new(
            egui::RichText::new(value)
                .size(12.0)
                .color(theme::TEXT_PRIMARY),
        )
        .wrap(),
    );
    ui.end_row();
}
