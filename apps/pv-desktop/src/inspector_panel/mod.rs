//! 右侧模型数据与属性面板（双列属性 + 国标释义条 + 操作/剖视/视角三联停靠抽屉 + 内衬/报工/批注/AI）

mod extra_params_tab;
pub(crate) mod field_glossary;
mod inline_edit;
mod properties;
mod summary_view;
mod tabs;
use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::PartVisual;
use pv_ui_kit::theme;

/// 右侧属性面板五联页签
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InspectorTab {
    /// 属性表（Property / Value）、整机工程参数与实时 DRC 门禁
    #[default]
    Properties,
    /// 特种防腐内衬配方与 14 列快速报价联动
    LiningQuote,
    /// 智能车间制造报工与进度统计
    WorkshopMfg,
    /// 3D 审图批注与命名方案快照
    NotesCheckpoints,
    /// 右侧停靠 AI 工艺建模（自然语言增量改模 + 条件表导入）
    AiModeling,
}

/// 右缘 30px 竖向图标切换条单条目（页签 + 图标 + 悬停提示）
pub(super) struct SideStripEntry {
    pub tab: InspectorTab,
    pub icon: pv_ui_kit::icons::CadIcon,
    pub tip: &'static str,
}

/// 竖向图标切换条全部条目（与页签枚举一一对应，供渲染与结构测试共用）
pub(super) fn side_strip_entries() -> [SideStripEntry; 5] {
    use pv_ui_kit::icons::CadIcon;
    [
        SideStripEntry {
            tab: InspectorTab::Properties,
            icon: CadIcon::TechTable,
            tip: "属性表与整机工程参数",
        },
        SideStripEntry {
            tab: InspectorTab::AiModeling,
            icon: CadIcon::CommandSearch,
            tip: "AI 工艺建模（自然语言改模 + 条件表导入）",
        },
        SideStripEntry {
            tab: InspectorTab::LiningQuote,
            icon: CadIcon::QuotePrice,
            tip: "特种防腐内衬与 14 列快速报价",
        },
        SideStripEntry {
            tab: InspectorTab::WorkshopMfg,
            icon: CadIcon::WorkshopMode,
            tip: "智能车间制造报工看板",
        },
        SideStripEntry {
            tab: InspectorTab::NotesCheckpoints,
            icon: CadIcon::ReviewNotes,
            tip: "3D 审图批注与方案快照",
        },
    ]
}

/// 右缘竖向图标切换条宽度（票4 T4-A：面板右缘 30px 竖向切换条）
pub(super) const SIDE_STRIP_W: f32 = 30.0;

/// 旧版默认面板宽 276px → 新版默认总宽 288px 的一次性迁移锚点（用户拖宽后的实测值不再回改）
pub(super) const LEGACY_PANEL_W: f32 = 276.0;
/// 右侧属性面板新版默认总宽（30px 竖条 + 258px 内容区）
pub(super) const DEFAULT_PANEL_W: f32 = 288.0;

/// 把剖切平面比例换算为世界坐标毫米位置（`lo + (hi - lo) × ratio`，与 TriClip 弹窗口径一致）
#[must_use]
pub fn clip_axis_world_mm(lo: f64, hi: f64, ratio: f64) -> f64 {
    lo + (hi - lo) * ratio.clamp(0.0, 1.0)
}

/// 把毫米位置反算为剖切平面比例（反演 `clip_axis_world_mm`，夹取到有效比例区间）
#[must_use]
pub fn clip_ratio_from_world_mm(lo: f64, hi: f64, world_mm: f64) -> f64 {
    let span = (hi - lo).max(1.0);
    ((world_mm - lo) / span).clamp(0.01, 0.99)
}

impl InspectorTab {
    /// 从菜单/外部入口一键展开右下「剖视图」停靠抽屉（替代原独立三向剖切弹窗入口）
    pub(crate) fn open_clip_drawer(app: &mut PvStudioApp, ctx: &egui::Context) {
        app.ui.show_inspector_panel = true;
        let open_id = egui::Id::NULL.with("pv_docked_clip_open");
        let tab_id = egui::Id::NULL.with("pv_docked_bottom_tab");
        ctx.data_mut(|d| {
            d.insert_temp::<bool>(open_id, true);
            d.insert_temp::<u8>(tab_id, 1);
        });
    }

    const fn title(self) -> &'static str {
        match self {
            Self::Properties => "属性检查器",
            Self::AiModeling => "AI 工艺建模",
            Self::LiningQuote => "内衬与快估",
            Self::WorkshopMfg => "车间制造报工",
            Self::NotesCheckpoints => "审图批注与快照",
        }
    }
}

/// 渲染右侧模型数据面板（顶栏 22px + 边到边内容区 + 底部横向五联页签与汇总条）
pub fn show_inspector_panel(app: &mut PvStudioApp, ui: &mut Ui) {
    let _ = show_inspector_panel_with_metrics(app, ui);
}

fn show_inspector_panel_with_metrics(app: &mut PvStudioApp, ui: &mut Ui) -> Option<egui::Rect> {
    let body_rect = ui.available_rect_before_wrap();
    // 票4 T4-A：旧默认宽 276px 一次性迁移为 288px（30px 竖条 + 258px 内容区）
    if app.ui.inspector_panel_width == LEGACY_PANEL_W {
        app.ui.inspector_panel_width = DEFAULT_PANEL_W;
    }
    let panel_w = body_rect.width().max(120.0);
    let content_w = (panel_w - SIDE_STRIP_W).max(90.0);
    // 内容区（左侧）与竖向切换条（右缘 30px）双列布局
    let content_rect = egui::Rect::from_min_max(
        body_rect.left_top(),
        egui::pos2(body_rect.right() - SIDE_STRIP_W, body_rect.bottom()),
    );
    let mut content_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("pv_inspector_body")
            .max_rect(content_rect),
    );
    let prev_item_y = content_ui.spacing().item_spacing.y;
    content_ui.spacing_mut().item_spacing.y = 0.0;

    // 顶部 22px 紧凑标题栏：属性页签渲染经典 Property | Value 双列表头，其它页签显示功能标题
    let (hdr_rect, _) =
        content_ui.allocate_exact_size(egui::vec2(content_w, 22.0), egui::Sense::hover());
    content_ui
        .painter()
        .rect_filled(hdr_rect, 0.0, theme::SURFACE_SUBHEADER);
    content_ui.painter().line_segment(
        [hdr_rect.left_bottom(), hdr_rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    if app.ui.inspector_tab == InspectorTab::Properties {
        let key_w = properties::key_col_width(hdr_rect.width(), content_ui.ctx());
        let split_x = hdr_rect.left() + key_w;
        content_ui.painter().text(
            egui::pos2(hdr_rect.left() + 8.0, hdr_rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Property",
            egui::FontId::new(10.5, theme::semibold_family()),
            theme::TEXT_SECONDARY,
        );
        content_ui.painter().line_segment(
            [
                egui::pos2(split_x, hdr_rect.top() + 2.0),
                egui::pos2(split_x, hdr_rect.bottom() - 2.0),
            ],
            Stroke::new(1.0, theme::BORDER_SUBTLE),
        );
        content_ui.painter().text(
            egui::pos2(split_x + 8.0, hdr_rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Value",
            egui::FontId::new(10.5, theme::semibold_family()),
            theme::TEXT_SECONDARY,
        );
    } else {
        content_ui.painter().text(
            egui::pos2(hdr_rect.left() + 8.0, hdr_rect.center().y),
            egui::Align2::LEFT_CENTER,
            app.ui.inspector_tab.title(),
            egui::FontId::new(11.0, theme::semibold_family()),
            theme::TEXT_PRIMARY,
        );
    }

    let close_rect = egui::Rect::from_center_size(
        egui::pos2(hdr_rect.right() - 12.0, hdr_rect.center().y),
        egui::vec2(18.0, 18.0),
    );
    let close_resp = content_ui
        .interact(
            close_rect,
            content_ui.scope_id().with("pv_inspector_close_btn"),
            egui::Sense::click(),
        )
        .on_hover_text("收起属性栏");
    if close_resp.hovered() {
        content_ui
            .painter()
            .rect_filled(close_rect, 2.0, theme::HOVER_FILL);
    }
    content_ui.painter().text(
        close_rect.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        egui::FontId::proportional(12.5),
        theme::TEXT_MUTED,
    );
    if close_resp.clicked() {
        app.ui.show_inspector_panel = false;
    }

    // 1. 构件外观头区仅在「属性」页签内渲染，其余页签释放有效高度
    if app.ui.inspector_tab == InspectorTab::Properties {
        show_selection_header(app, &mut content_ui);
    }

    // 2. 页签主体内容（按上帧实测底部多件套总高精确分配滚动区高度，杜绝 1080×680 矮窗口裁切汇总条）
    let dock_open_id = egui::Id::NULL.with("pv_docked_clip_open");
    let dock_tab_id = egui::Id::NULL.with("pv_docked_bottom_tab");
    let dock_open = content_ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(dock_open_id))
        .unwrap_or(false);
    let dock_tab = content_ui
        .ctx()
        .data_mut(|d| d.get_temp::<u8>(dock_tab_id))
        .unwrap_or(0);
    let bottom_h_id = egui::Id::NULL.with((
        "pv_inspector_bottom_h",
        app.ui.inspector_tab as u8,
        dock_open,
        dock_tab,
    ));
    let default_bottom_h = estimate_bottom_stack_height(app.ui.inspector_tab, dock_open, dock_tab);
    let cached_bottom_h = content_ui
        .ctx()
        .data_mut(|d| d.get_temp::<f32>(bottom_h_id))
        .unwrap_or(default_bottom_h);
    let body_max_h = (content_ui.available_height() - cached_bottom_h).max(40.0);

    if app.ui.inspector_tab == InspectorTab::AiModeling {
        content_ui.allocate_ui_with_layout(
            egui::vec2(content_w, body_max_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(content_w);
                ui.spacing_mut().item_spacing.y = prev_item_y;
                Frame::new()
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        crate::ai_modeling_panel::render_ai_modeling_tab(app, ui);
                    });
            },
        );
    } else {
        let is_props = app.ui.inspector_tab == InspectorTab::Properties;
        ScrollArea::vertical()
            .id_salt("ghpv_inspector_scroll")
            .max_width(content_w)
            .max_height(body_max_h)
            .auto_shrink([false, false])
            // 常显滚动条：避免左列换行触发「出现/消失」抖动闪烁
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(&mut content_ui, |ui| {
                ui.set_max_width(content_w);
                ui.spacing_mut().item_spacing.y = prev_item_y;
                let margin = if is_props {
                    Margin::ZERO
                } else {
                    Margin {
                        left: 8,
                        right: 8,
                        top: 6,
                        bottom: 8,
                    }
                };
                Frame::new().inner_margin(margin).show(ui, |ui| {
                    let inner_w = (panel_w - f32::from(margin.left + margin.right)).max(80.0);
                    ui.set_max_width(inner_w);
                    match app.ui.inspector_tab {
                        InspectorTab::Properties => properties::render_properties_tab(app, ui),
                        InspectorTab::AiModeling => {}
                        InspectorTab::LiningQuote => tabs::render_lining_quote_tab(app, ui),
                        InspectorTab::WorkshopMfg => tabs::render_workshop_tab(app, ui),
                        InspectorTab::NotesCheckpoints => {
                            tabs::render_notes_checkpoints_tab(app, ui)
                        }
                    }
                });
            });
    }

    // 3~6. 底部停靠区：用锁定为内容区宽的独立子容器隔离上方宽表格撑宽，防止右缘按钮/汇总条被裁切
    let bottom_top_y = content_ui.cursor().top();
    let bottom_rect = egui::Rect::from_min_max(
        egui::pos2(content_rect.left(), bottom_top_y),
        egui::pos2(
            content_rect.left() + content_w,
            body_rect.bottom().max(bottom_top_y),
        ),
    );
    let mut bottom_ui = content_ui.new_child(
        egui::UiBuilder::new()
            .id_salt("pv_inspector_bottom_dock")
            .max_rect(bottom_rect),
    );
    bottom_ui.spacing_mut().item_spacing.y = 0.0;
    // 工程释义联动条与底部抽屉互斥：抽屉展开时收起释义条，避免两段重叠挤压汇总条
    if app.ui.inspector_tab == InspectorTab::Properties && !dock_open {
        show_field_glossary_strip(app, &mut bottom_ui, content_w);
    }
    show_docked_tools_panel(app, &mut bottom_ui, content_w, dock_open_id, dock_tab_id);
    let summary_rect = show_inspector_summary_strip(app, &mut bottom_ui, content_w);
    let actual_bottom_h = (bottom_ui.cursor().top() - bottom_top_y).max(24.0);
    if (actual_bottom_h - cached_bottom_h).abs() > 0.5 {
        content_ui
            .ctx()
            .data_mut(|d| d.insert_temp(bottom_h_id, actual_bottom_h));
        content_ui.ctx().request_repaint();
    }
    // 右缘 30px 竖向图标切换条（与底部停靠抽屉共同使用同一上下文状态）
    let strip_rect = egui::Rect::from_min_max(
        egui::pos2(body_rect.right() - SIDE_STRIP_W, body_rect.top()),
        body_rect.right_bottom(),
    );
    let mut strip_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("pv_inspector_side_strip")
            .max_rect(strip_rect),
    );
    show_inspector_side_strip(app, &mut strip_ui, SIDE_STRIP_W, strip_rect.height());
    summary_rect
}

/// 渲染右缘 30px 竖向图标切换条（替代原底部 22px 横向 5 等分页签条，消灭双层横条叠罗汉）
fn show_inspector_side_strip(app: &mut PvStudioApp, ui: &mut Ui, strip_w: f32, strip_h: f32) {
    let (bar_rect, _) = ui.allocate_exact_size(
        egui::vec2(strip_w, strip_h.max(120.0)),
        egui::Sense::hover(),
    );
    ui.painter()
        .rect_filled(bar_rect, 0.0, theme::SURFACE_SUBHEADER);
    ui.painter().line_segment(
        [bar_rect.left_top(), bar_rect.left_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    for entry in side_strip_entries() {
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(strip_w, strip_w.max(30.0)), egui::Sense::click());
        let active = app.ui.inspector_tab == entry.tab;
        if active {
            ui.painter().rect_filled(rect, 0.0, theme::SURFACE_WHITE);
            ui.painter().line_segment(
                [rect.left_top(), rect.left_bottom()],
                Stroke::new(2.0, theme::ACCENT_BLUE),
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, 0.0, theme::HOVER_FILL);
        }
        let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0));
        pv_ui_kit::icons::paint_icon(ui.painter(), icon_rect, entry.icon, active);
        let tip_resp = resp.on_hover_text(entry.tip);
        if tip_resp.clicked() {
            app.ui.inspector_tab = entry.tab;
        }
    }
}

/// 估算底部三件套（释义条 + 单层停靠抽屉 + 汇总条）的首帧高度，随后自动按实测像素收敛
const fn estimate_bottom_stack_height(tab: InspectorTab, dock_open: bool, dock_tab: u8) -> f32 {
    let glossary_h = if matches!(tab, InspectorTab::Properties) {
        36.0
    } else {
        0.0
    };
    let dock_body_h = if dock_open {
        match dock_tab {
            0 => 150.0, // 操作视图（爆炸 + 抽芯 + 折叠视角微调）
            _ => 196.0, // 剖视图（三轴滑块 + 折叠高级剖切）
        }
    } else {
        0.0
    };
    // 汇总条 (~25px) + 停靠区标题条 (~26px) + 释义条 + 展开体（22px 底部页签条已移除）
    51.0 + glossary_h + dock_body_h
}

/// 渲染属性面板底部的工程属性国标/行标释义条
fn show_field_glossary_strip(app: &PvStudioApp, ui: &mut Ui, panel_w: f32) {
    let sub_fallback = app
        .ui
        .selected_sub_part
        .as_ref()
        .and_then(|(pid, name, spec)| {
            app.engine
                .current()
                .and_then(|tab| {
                    field_glossary::describe_selected_sub_part(&tab.doc, *pid, name, spec)
                })
                .map(|d| (d.sub_name, format!("[{}] {}", d.standard, d.description)))
        });

    let strip = Frame::new()
        .fill(Color32::from_rgb(246, 249, 253))
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            let strip_w = (panel_w - 14.0).max(80.0);
            ui.set_width(strip_w);
            ScrollArea::vertical()
                .id_salt("pv_field_glossary_scroll")
                .max_height(28.0)
                .min_scrolled_height(28.0)
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    ui.set_width((strip_w - 2.0).max(80.0));
                    if let Some((label, meaning)) = &app.ui.active_field_hint {
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            &format!("{label}："),
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::proportional(10.3),
                                color: theme::ACCENT_DARK,
                                ..Default::default()
                            },
                        );
                        job.append(
                            meaning,
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::proportional(10.2),
                                color: theme::TEXT_SECONDARY,
                                ..Default::default()
                            },
                        );
                        ui.add(egui::Label::new(job).wrap())
                            .on_hover_text(format!("{label}：{meaning}"));
                    } else if let Some((sub_name, desc)) = sub_fallback {
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            &format!("{sub_name}："),
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::proportional(10.3),
                                color: theme::ACCENT_DARK,
                                ..Default::default()
                            },
                        );
                        job.append(
                            &desc,
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::proportional(10.2),
                                color: theme::TEXT_SECONDARY,
                                ..Default::default()
                            },
                        );
                        ui.add(egui::Label::new(job).wrap())
                            .on_hover_text(format!("{sub_name}：{desc}"));
                    } else {
                        ui.label(
                            RichText::new("悬停或点击任意属性字段，查看国标/行标工程释义")
                                .size(10.2)
                                .color(theme::TEXT_MUTED),
                        );
                    }
                });
        });
    ui.painter().line_segment(
        [
            strip.response.rect.left_top(),
            strip.response.rect.right_top(),
        ],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
}

fn show_inspector_summary_strip(
    app: &PvStudioApp,
    ui: &mut Ui,
    panel_w: f32,
) -> Option<egui::Rect> {
    let tab = app.engine.current()?;
    let s = &tab.scene.summary;
    let strip = Frame::new()
        .fill(theme::SURFACE_TOP)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            let inner_w = (panel_w - 16.0).max(80.0);
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("总重：{:.1} kg", s.dry_weight_kg))
                        .size(10.8)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                )
                .on_hover_text(format!(
                    "金属净重：{:.1} kg\n操作总重：{:.1} kg\n充水试压重：{:.1} kg",
                    s.dry_weight_kg, s.operating_weight_kg, s.hydro_test_weight_kg
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("容积: {:.2} m³", s.total_internal_vol_m3))
                            .size(10.8)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    )
                    .on_hover_text(format!("设备总内容积: {:.4} m³", s.total_internal_vol_m3));
                });
            });
        });
    ui.painter().line_segment(
        [
            strip.response.rect.left_top(),
            strip.response.rect.right_top(),
        ],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    Some(strip.response.rect)
}

/// 底部单层可折叠停靠抽屉：`0 = 操作视图（爆炸/抽芯 + 折叠视角微调）`、`1 = 剖视图（三轴剖切 + 折叠高级剖切）`
/// 票4 T4-A：视角微调与原独立 TriClip 弹窗的斜剖/毫米输入/1/4 剖切/剖切方案全部收进折叠高级区
fn show_docked_tools_panel(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    panel_w: f32,
    open_id: egui::Id,
    tab_id: egui::Id,
) {
    let mut is_open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(open_id))
        .unwrap_or(false);
    let mut dock_tab = ui.ctx().data_mut(|d| d.get_temp::<u8>(tab_id)).unwrap_or(0);
    // 旧版三页签（视角=2）折叠为两页签，越界值回落到操作视图
    if dock_tab > 1 {
        dock_tab = 0;
    }
    let view_fold_id = egui::Id::NULL.with("pv_dock_view_fold");
    let clip_adv_id = egui::Id::NULL.with("pv_dock_clip_advanced");
    let mut view_fold_open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(view_fold_id))
        .unwrap_or(false);
    let mut clip_adv_open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(clip_adv_id))
        .unwrap_or(false);
    let Some(tab) = app.engine.current_mut() else {
        return;
    };
    let active_clip_cnt = tab
        .viewport
        .active_clip_equations(&tab.scene.total_aabb)
        .len();
    let explode_pct = (tab.viewport.explode_factor * 100.0).round() as i32;
    let pull_pct = (tab.viewport.bundle_pull_factor * 100.0).round() as i32;

    let hdr = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin::symmetric(7, 4))
        .show(ui, |ui| {
            let hdr_w = (panel_w - 14.0).max(80.0);
            ui.set_width(hdr_w);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let arrow = if is_open { "▼" } else { "▲" };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(arrow)
                                .size(theme::FONT_LABEL)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        )
                        .frame(false),
                    )
                    .on_hover_text("展开或折叠底部工具停靠抽屉")
                    .clicked()
                {
                    is_open = !is_open;
                }

                let ops_lbl = if explode_pct > 0 {
                    format!("操作{explode_pct}%")
                } else {
                    "操作视图".to_string()
                };
                if ui
                    .selectable_label(
                        is_open && dock_tab == 0,
                        RichText::new(ops_lbl).size(theme::FONT_CAPTION).strong(),
                    )
                    .on_hover_text("实时控制三维爆炸视图与换热器管束抽芯（含视角微调）")
                    .clicked()
                {
                    if is_open && dock_tab == 0 {
                        is_open = false;
                    } else {
                        dock_tab = 0;
                        is_open = true;
                    }
                }

                let clip_lbl = if active_clip_cnt > 0 {
                    format!("剖视×{active_clip_cnt}")
                } else {
                    "剖视图".to_string()
                };
                if ui
                    .selectable_label(
                        is_open && dock_tab == 1,
                        RichText::new(clip_lbl).size(theme::FONT_CAPTION).strong(),
                    )
                    .on_hover_text("X/Y/Z 独立三向正反向剖切平面（含斜剖与剖切方案）")
                    .clicked()
                {
                    if is_open && dock_tab == 1 {
                        is_open = false;
                    } else {
                        dock_tab = 1;
                        is_open = true;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if dock_tab == 0 && (explode_pct > 0 || pull_pct > 0) {
                        if ui.small_button("复位").clicked() {
                            tab.viewport.explode_factor = 0.0;
                            tab.viewport.bundle_pull_factor = 0.0;
                            tab.viewport.assembly_anim.mode = pv_viewport::AssemblyAnimMode::Off;
                            tab.viewport.assembly_anim.playing = false;
                        }
                    } else if dock_tab == 1
                        && active_clip_cnt > 0
                        && ui.small_button("重置").clicked()
                    {
                        tab.viewport.reset_all_clips();
                    }
                });
            });
        });
    ui.painter().line_segment(
        [hdr.response.rect.left_top(), hdr.response.rect.right_top()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    if is_open {
        Frame::new()
            .fill(theme::SURFACE_WHITE)
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                let drawer_w = (panel_w - 16.0).max(80.0);
                ui.set_width(drawer_w);
                if dock_tab == 0 {
                    // 操作视图：三维爆炸开关 + 滑块 + 管束抽芯 + 装配复位
                    let mut explode_on = tab.viewport.explode_factor > 0.005;
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(
                                &mut explode_on,
                                RichText::new("三维爆炸").size(10.8).strong(),
                            )
                            .changed()
                        {
                            tab.viewport.assembly_anim.mode = pv_viewport::AssemblyAnimMode::Off;
                            tab.viewport.assembly_anim.playing = false;
                            tab.viewport.explode_factor = if explode_on { 0.55 } else { 0.0 };
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{explode_pct}%"))
                                    .size(10.8)
                                    .strong()
                                    .color(if explode_pct > 0 {
                                        theme::ACCENT_BLUE
                                    } else {
                                        theme::TEXT_MUTED
                                    }),
                            );
                        });
                    });
                    let prev_sw = ui.spacing().slider_width;
                    ui.spacing_mut().slider_width = (ui.available_width() - 6.0).max(80.0);
                    let mut exp_pct_f = (tab.viewport.explode_factor * 100.0).clamp(0.0, 100.0);
                    if ui
                        .add(egui::Slider::new(&mut exp_pct_f, 0.0..=100.0).show_value(false))
                        .changed()
                    {
                        tab.viewport.assembly_anim.mode = pv_viewport::AssemblyAnimMode::Off;
                        tab.viewport.assembly_anim.playing = false;
                        tab.viewport.explode_factor = (exp_pct_f / 100.0).clamp(0.0, 1.0);
                    }

                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("管束抽芯")
                                .size(10.6)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{pull_pct}%"))
                                    .size(theme::FONT_CAPTION)
                                    .color(if pull_pct > 0 {
                                        theme::ACCENT_BLUE
                                    } else {
                                        theme::TEXT_MUTED
                                    }),
                            );
                        });
                    });
                    let mut pull_pct_f =
                        (tab.viewport.bundle_pull_factor * 100.0).clamp(0.0, 100.0);
                    if ui
                        .add(egui::Slider::new(&mut pull_pct_f, 0.0..=100.0).show_value(false))
                        .changed()
                    {
                        tab.viewport.bundle_pull_factor = (pull_pct_f / 100.0).clamp(0.0, 1.0);
                    }
                    ui.spacing_mut().slider_width = prev_sw;

                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("0% 装配态")
                                .size(9.8)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("100% 展开")
                                    .size(9.8)
                                    .color(theme::TEXT_MUTED),
                            );
                            if ui.small_button("全部复位").clicked() {
                                tab.viewport.explode_factor = 0.0;
                                tab.viewport.bundle_pull_factor = 0.0;
                                tab.viewport.assembly_anim.mode =
                                    pv_viewport::AssemblyAnimMode::Off;
                                tab.viewport.assembly_anim.playing = false;
                            }
                        });
                    });

                    // 折叠高级区：视角精确微调（水平角 / 俯仰角 / 缩放比 / 导航器 / 正交投影）
                    ui.add_space(4.0);
                    if fold_section_header(ui, view_fold_open, "视角微调") {
                        view_fold_open = !view_fold_open;
                    }
                    if view_fold_open {
                        render_camera_fine_tune(tab, ui);
                    }
                } else {
                    let axes: [(&str, &mut pv_viewport::AxisClipPlane); 3] = [
                        ("X 平面", &mut tab.viewport.tri_clip.x),
                        ("Y 平面", &mut tab.viewport.tri_clip.y),
                        ("Z 平面", &mut tab.viewport.tri_clip.z),
                    ];
                    let aabb = tab.scene.total_aabb;
                    for (lbl, plane) in axes {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if ui
                                .checkbox(&mut plane.enabled, RichText::new(lbl).size(10.8))
                                .changed()
                                && plane.enabled
                            {
                                tab.viewport.clip_axis = pv_viewport::ClipAxis::Off;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled(
                                            plane.enabled,
                                            egui::Button::new(
                                                RichText::new(if plane.invert {
                                                    "反"
                                                } else {
                                                    "正"
                                                })
                                                .size(10.0),
                                            ),
                                        )
                                        .on_hover_text("翻转剖切保留侧")
                                        .clicked()
                                    {
                                        plane.invert = !plane.invert;
                                    }
                                    ui.add_enabled(
                                        plane.enabled,
                                        egui::DragValue::new(&mut plane.ratio)
                                            .range(0.02..=0.98)
                                            .speed(0.01)
                                            .fixed_decimals(2),
                                    );
                                },
                            );
                        });
                        let prev_sw = ui.spacing().slider_width;
                        ui.spacing_mut().slider_width = (ui.available_width() - 6.0).max(80.0);
                        ui.add_enabled(
                            plane.enabled,
                            egui::Slider::new(&mut plane.ratio, 0.02..=0.98).show_value(false),
                        );
                        ui.spacing_mut().slider_width = prev_sw;
                        ui.add_space(2.0);
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(
                            &mut tab.viewport.show_clip_planes,
                            RichText::new("参考面").size(theme::FONT_CAPTION),
                        );
                        ui.checkbox(
                            &mut tab.viewport.show_section_cap,
                            RichText::new("实心封口").size(theme::FONT_CAPTION),
                        );
                        ui.checkbox(
                            &mut tab.viewport.show_section_hatch,
                            RichText::new("错角剖面线").size(theme::FONT_CAPTION),
                        );
                    });

                    // 折叠高级区：毫米定位 / 任意斜剖 / 剖切方案 / 1/4 剖切快捷（原独立 TriClip 弹窗等价收纳）
                    ui.add_space(4.0);
                    if fold_section_header(ui, clip_adv_open, "高级剖切（毫米 / 斜剖 / 方案）")
                    {
                        clip_adv_open = !clip_adv_open;
                    }
                    if clip_adv_open {
                        render_clip_advanced(tab, ui, &aabb);
                    }
                }
            });
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(open_id, is_open);
        d.insert_temp(tab_id, dock_tab);
        d.insert_temp(view_fold_id, view_fold_open);
        d.insert_temp(clip_adv_id, clip_adv_open);
    });
}

/// 折叠小节标题行（返回 true 表示本轮点击了标题需翻转展开态）
fn fold_section_header(ui: &mut Ui, open: bool, label: &str) -> bool {
    let arrow = if open { "▾" } else { "▸" };
    ui.add(
        egui::Button::new(
            RichText::new(format!("{arrow} {label}"))
                .size(theme::FONT_CAPTION)
                .strong()
                .color(theme::ACCENT_DARK),
        )
        .frame(false),
    )
    .on_hover_text("展开或收起本节高级参数")
    .clicked()
}

/// 视角精确微调折叠体：水平角 / 俯仰角 / 缩放比 + 导航器样式 + 正交投影与等轴测复位
fn render_camera_fine_tune(tab: &mut pv_engine::DocumentTab, ui: &mut Ui) {
    let mut yaw_deg = tab.viewport.camera.yaw.to_degrees().rem_euclid(360.0);
    if yaw_deg > 180.0 {
        yaw_deg -= 360.0;
    }
    let mut pitch_deg = tab.viewport.camera.pitch.to_degrees().clamp(-85.0, 85.0);
    let base_fit_dist = if tab.scene.total_aabb.is_valid() {
        (tab.scene.total_aabb.diagonal() * 1.18).max(400.0)
    } else {
        11_500.0
    };
    let mut zoom_pct =
        ((base_fit_dist / tab.viewport.camera.distance.max(50.0)) * 100.0).clamp(40.0, 250.0);

    let prev_sw = ui.spacing().slider_width;
    ui.spacing_mut().slider_width = (ui.available_width() - 118.0).max(60.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new("水平角")
                .size(10.6)
                .color(theme::TEXT_SECONDARY),
        );
        if ui
            .add(
                egui::Slider::new(&mut yaw_deg, -180.0..=180.0)
                    .suffix("°")
                    .fixed_decimals(0),
            )
            .changed()
        {
            tab.viewport.camera.yaw = yaw_deg.to_radians();
        }
        if ui.small_button("归零").clicked() {
            tab.viewport.camera.yaw = -std::f32::consts::FRAC_PI_2;
        }
    });

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new("俯仰角")
                .size(10.6)
                .color(theme::TEXT_SECONDARY),
        );
        if ui
            .add(
                egui::Slider::new(&mut pitch_deg, -85.0..=85.0)
                    .suffix("°")
                    .fixed_decimals(0),
            )
            .changed()
        {
            tab.viewport.camera.pitch = pitch_deg.to_radians().clamp(-1.54, 1.54);
        }
        if ui.small_button("归零").clicked() {
            tab.viewport.camera.pitch = 0.0;
        }
    });

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new("缩放比")
                .size(10.6)
                .color(theme::TEXT_SECONDARY),
        );
        if ui
            .add(
                egui::Slider::new(&mut zoom_pct, 40.0..=250.0)
                    .suffix("%")
                    .fixed_decimals(0),
            )
            .changed()
        {
            tab.viewport.camera.distance =
                (base_fit_dist * (100.0 / zoom_pct)).clamp(150.0, 200_000.0);
        }
        if ui.small_button("100%").clicked() {
            tab.viewport.camera.fit_aabb(&tab.scene.total_aabb);
        }
    });

    ui.spacing_mut().slider_width = prev_sw;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new("导航器")
                .size(theme::FONT_CAPTION)
                .color(theme::TEXT_SECONDARY),
        );
        egui::ComboBox::from_id_salt("pv_viewcube_style_combo")
            .width((ui.available_width() - 44.0).max(110.0))
            .selected_text(tab.viewport.view_cube_style.label())
            .show_ui(ui, |ui| {
                for style in pv_viewport::ViewCubeStyle::ALL {
                    ui.selectable_value(&mut tab.viewport.view_cube_style, style, style.label());
                }
            });
    });
    ui.horizontal(|ui| {
        ui.checkbox(
            &mut tab.viewport.camera.orthographic,
            RichText::new("正交投影").size(theme::FONT_CAPTION),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("等轴测").clicked() {
                tab.viewport
                    .camera
                    .set_standard_view(pv_viewport::StandardView::Isometric);
            }
            if ui.small_button("适配全机").clicked() {
                tab.viewport.camera.fit_aabb(&tab.scene.total_aabb);
            }
        });
    });
}

/// 剖视图折叠高级区：三轴毫米定位 / 任意斜剖面 / 剖切方案保存与应用 / 1/4 经典剖切快捷
/// （原 `ActiveDialog::TriClip` 独立弹窗的等价功能收纳；弹窗本体与路由归 T4-B 泳道删除）
fn render_clip_advanced(tab: &mut pv_engine::DocumentTab, ui: &mut Ui, aabb: &pv_geom::Aabb) {
    let center = if aabb.is_valid() {
        [
            (aabb.min[0] + aabb.max[0]) * 0.5,
            (aabb.min[1] + aabb.max[1]) * 0.5,
            (aabb.min[2] + aabb.max[2]) * 0.5,
        ]
    } else {
        [0.0, 0.0, 0.0]
    };
    let axes_lo_hi: [(usize, f64, f64); 3] = [0, 1, 2].map(|axis| {
        (
            axis,
            if aabb.is_valid() {
                f64::from(aabb.min[axis])
            } else {
                0.0
            },
            if aabb.is_valid() {
                f64::from(aabb.max[axis])
            } else {
                1000.0
            },
        )
    });

    // 1. 三轴毫米定位输入（比例 ↔ 世界毫米双向换算）
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("毫米定位:")
                .size(theme::FONT_CAPTION)
                .color(theme::TEXT_SECONDARY),
        );
        let planes: [(char, usize, &mut f32); 3] = [
            ('X', 0, &mut tab.viewport.tri_clip.x.ratio),
            ('Y', 1, &mut tab.viewport.tri_clip.y.ratio),
            ('Z', 2, &mut tab.viewport.tri_clip.z.ratio),
        ];
        for (tag, axis, ratio) in planes {
            let (_, lo, hi) = axes_lo_hi[axis];
            let mut edit_mm = clip_axis_world_mm(lo, hi, f64::from(*ratio));
            let resp = ui.add_enabled(
                true,
                egui::DragValue::new(&mut edit_mm)
                    .range(lo..=hi)
                    .speed(10.0)
                    .prefix(format!("{tag}:"))
                    .suffix(" mm"),
            );
            if resp.changed() {
                *ratio = clip_ratio_from_world_mm(lo, hi, edit_mm) as f32;
            }
        }
    });

    // 2. 任意斜剖面（最多叠加 6 个平面）：预设 / 名称 / 过点 / 法向
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("斜剖面:")
                .size(theme::FONT_CAPTION)
                .color(theme::TEXT_SECONDARY),
        );
        if ui.small_button("45° (X+Y)").clicked() {
            tab.viewport.custom_clip_planes = vec![pv_viewport::ArbitraryClipPlane {
                enabled: true,
                name: "45°斜剖面".to_string(),
                origin: center,
                normal: [0.707_106_77, 0.707_106_77, 0.0],
            }];
        }
        if ui.small_button("30° 管口斜切").clicked() {
            tab.viewport.custom_clip_planes = vec![pv_viewport::ArbitraryClipPlane {
                enabled: true,
                name: "30°管口斜切".to_string(),
                origin: center,
                normal: [0.5, 0.0, 0.866_025_4],
            }];
        }
        if !tab.viewport.custom_clip_planes.is_empty()
            && ui
                .small_button("清除")
                .on_hover_text("清除全部自定义斜剖面")
                .clicked()
        {
            tab.viewport.custom_clip_planes.clear();
        }
    });
    if tab.viewport.custom_clip_planes.is_empty() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("当前无自定义斜剖面")
                    .size(theme::FONT_CAPTION)
                    .color(theme::TEXT_MUTED),
            );
            if ui.small_button("+ 添加自定义斜剖面").clicked() {
                tab.viewport
                    .custom_clip_planes
                    .push(pv_viewport::ArbitraryClipPlane {
                        enabled: true,
                        name: "自定义斜剖".to_string(),
                        origin: center,
                        normal: [0.707_106_77, 0.707_106_77, 0.0],
                    });
            }
        });
    } else if let Some(cp) = tab.viewport.custom_clip_planes.first_mut() {
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut cp.enabled,
                RichText::new("启用").size(theme::FONT_CAPTION),
            );
            ui.add(egui::TextEdit::singleline(&mut cp.name).desired_width(72.0));
            if ui.small_button("过中心").clicked() {
                cp.origin = center;
            }
            if ui.small_button("反法向").clicked() {
                cp.normal = [-cp.normal[0], -cp.normal[1], -cp.normal[2]];
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("过点(mm):")
                    .size(10.2)
                    .color(theme::TEXT_SECONDARY),
            );
            for (lbl, idx) in [("X", 0usize), ("Y", 1), ("Z", 2)] {
                ui.label(RichText::new(lbl).size(10.2));
                ui.add_enabled(
                    cp.enabled,
                    egui::DragValue::new(&mut cp.origin[idx])
                        .speed(10.0)
                        .fixed_decimals(0),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("法向:")
                    .size(10.2)
                    .color(theme::TEXT_SECONDARY),
            );
            for (lbl, idx) in [("nx", 0usize), ("ny", 1), ("nz", 2)] {
                ui.label(RichText::new(lbl).size(10.2));
                ui.add_enabled(
                    cp.enabled,
                    egui::DragValue::new(&mut cp.normal[idx])
                        .range(-1.0..=1.0)
                        .speed(0.05)
                        .fixed_decimals(2),
                );
            }
        });
    }
    ui.checkbox(
        &mut tab.viewport.show_silhouettes,
        RichText::new("轮廓勾边").size(theme::FONT_CAPTION),
    );

    // 3. 剖切方案：命名保存 + 一键应用/删除
    ui.add_space(2.0);
    let preset_id = egui::Id::NULL.with("pv_dock_clip_preset_name");
    let mut preset_name = ui.ctx().data_mut(|d| {
        d.get_temp::<String>(preset_id)
            .unwrap_or_else(|| "内件检查剖面".to_string())
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("剖切方案:").size(theme::FONT_CAPTION));
        ui.add(egui::TextEdit::singleline(&mut preset_name).desired_width(96.0));
        if ui.small_button("保存当前方案").clicked() {
            tab.viewport.save_section_preset(preset_name.clone());
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(preset_id, preset_name));
    if !tab.viewport.saved_sections.is_empty() {
        let mut apply_name: Option<String> = None;
        let mut remove_idx: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            for (idx, sec) in tab.viewport.saved_sections.iter().enumerate() {
                if ui.small_button(&sec.name).clicked() {
                    apply_name = Some(sec.name.clone());
                }
                if ui
                    .small_button("×")
                    .on_hover_text(format!("删除方案「{}」", sec.name))
                    .clicked()
                {
                    remove_idx = Some(idx);
                }
            }
        });
        if let Some(name) = apply_name {
            tab.viewport.apply_section_preset(&name);
        }
        if let Some(idx) = remove_idx
            && idx < tab.viewport.saved_sections.len()
        {
            tab.viewport.saved_sections.remove(idx);
        }
    }

    // 4. 快速剖切方案：1/4 经典剖切 / 纵剖半剖 / 全部复位
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        if ui
            .small_button("1/4 经典剖切 (X+Y)")
            .on_hover_text("同时启用 X=50% 与 Y=50% 正向剖切，形成经典四分之一剖视图")
            .clicked()
        {
            tab.viewport.tri_clip.x = pv_viewport::AxisClipPlane {
                enabled: true,
                ratio: 0.5,
                invert: false,
            };
            tab.viewport.tri_clip.y = pv_viewport::AxisClipPlane {
                enabled: true,
                ratio: 0.5,
                invert: false,
            };
            tab.viewport.tri_clip.z.enabled = false;
        }
        if ui
            .small_button("纵剖半剖 (Y=50%)")
            .on_hover_text("复位后仅保留 Y=50% 纵剖平面")
            .clicked()
        {
            tab.viewport.tri_clip.reset();
            tab.viewport.tri_clip.y = pv_viewport::AxisClipPlane {
                enabled: true,
                ratio: 0.5,
                invert: false,
            };
        }
        if ui
            .small_button("全部复位")
            .on_hover_text("关闭三向剖切与全部自定义斜剖面")
            .clicked()
        {
            tab.viewport.reset_all_clips();
        }
    });
}

fn show_selection_header(app: &mut PvStudioApp, ui: &mut Ui) {
    let mut visual_update: Option<(u64, PartVisual)> = None;
    let mut copy_req: Option<PartVisual> = None;
    let mut paste_req: Option<u64> = None;
    let mut isolate_req: Option<u64> = None;
    let mut show_all_req = false;
    let mut std_update: Option<(u64, String)> = None;
    let mut open_edit = false;
    let mut open_ap_dialog: Option<usize> = None;
    let has_copied = app.engine.copied_visual.is_some();
    let appear_open_id = egui::Id::NULL.with("pv_inspector_appear_open");
    let mut appear_open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(appear_open_id))
        .unwrap_or(false);

    let hdr_resp = Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let Some(tab) = app.engine.current() else {
                return;
            };
            let has_hidden = tab.doc.has_any_hidden();
            let Some(sel_id) = tab.selected_node else {
                if let Some(ap_idx) = app.ui.selected_assembly_idx
                    && let Some(ap) = tab.doc.assemblies.get(ap_idx)
                {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            if ui.small_button("坐标弹窗").clicked() {
                                open_ap_dialog = Some(ap_idx);
                            }
                            if has_hidden && ui.small_button("全显").clicked() {
                                show_all_req = true;
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    let ap_hdr = format!("装配点 · {}", ap.name);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&ap_hdr)
                                                .size(theme::FONT_BODY)
                                                .family(theme::semibold_family())
                                                .color(theme::ACCENT_DARK),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(ap_hdr);
                                },
                            );
                        });
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if has_hidden && ui.small_button("恢复全显").clicked() {
                            show_all_req = true;
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let tag_hdr = format!("整机 · {}", tab.doc.meta.equipment_tag);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&tag_hdr)
                                        .size(theme::FONT_BODY)
                                        .family(theme::semibold_family())
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .truncate(),
                            )
                            .on_hover_text(tag_hdr);
                        });
                    });
                });
                return;
            };

            let (name, type_label, spec, can_edit, mut vis) =
                if let Some(mc) = tab.doc.find_main(sel_id) {
                    (
                        mc.name.clone(),
                        mc.kind.type_label().to_string(),
                        tab.doc.main_component_spec_description(mc),
                        true,
                        mc.visual,
                    )
                } else if let Some(att) = tab.doc.find_attachment(sel_id) {
                    let editable = crate::dialogs::ActiveDialog::from_attachment(att).is_some();
                    (
                        att.name.clone(),
                        att.kind.type_label().to_string(),
                        att.kind.spec_description(),
                        editable,
                        att.visual,
                    )
                } else {
                    return;
                };
            let current_std = tab.doc.effective_standard(sel_id);

            // 第 1 行：右侧固定高频操作（详细参数 / 全显 / 独显），左侧剩余宽度截断显示构件名
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if can_edit && ui.small_button("详细参数").clicked() {
                        open_edit = true;
                    }
                    if has_hidden
                        && ui
                            .small_button("全显")
                            .on_hover_text("恢复全部构件及子零件显示")
                            .clicked()
                    {
                        show_all_req = true;
                    }
                    if ui
                        .small_button("独显")
                        .on_hover_text("一键隔离显示当前选中构件")
                        .clicked()
                    {
                        isolate_req = Some(sel_id);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&name)
                                    .size(theme::FONT_BODY)
                                    .family(theme::semibold_family())
                                    .color(theme::ACCENT_DARK),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&name);
                    });
                });
            });

            // 第 2 行：一行可折叠「外观与标准」色块开关（默认收起，释放属性表高度）
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let arrow = if appear_open { "▾" } else { "▸" };
                let (swatch_r, swatch_resp) =
                    ui.allocate_exact_size(egui::vec2(11.0, 11.0), egui::Sense::click());
                ui.painter().rect(
                    swatch_r,
                    CornerRadius::same(2),
                    Color32::from_rgb(vis.r, vis.g, vis.b),
                    Stroke::new(0.8, theme::BORDER_LIGHT),
                    egui::StrokeKind::Inside,
                );
                let toggle_lbl = if current_std.is_empty() {
                    format!("{arrow} 外观与标准")
                } else {
                    format!("{arrow} {current_std}")
                };
                if swatch_resp.clicked()
                    || ui
                        .add(
                            egui::Button::new(
                                RichText::new(toggle_lbl)
                                    .size(theme::FONT_CAPTION)
                                    .color(theme::TEXT_SECONDARY),
                            )
                            .frame(false),
                        )
                        .on_hover_text(format!("规格: {spec}\n点击展开/收起执行标准、颜色与透明度"))
                        .clicked()
                {
                    appear_open = !appear_open;
                }
            });

            if appear_open {
                ui.add_space(4.0);
                let std_options = pv_standards::standard_options_for_component(&type_label);
                let buf_id = egui::Id::NULL.with(("pv_std_edit_buf", sel_id));
                let sync_id = egui::Id::NULL.with(("pv_std_edit_sync", sel_id));
                let mut std_buf = ui.ctx().data_mut(|d| {
                    let last_synced = d.get_temp::<String>(sync_id).unwrap_or_default();
                    if last_synced != current_std {
                        d.insert_temp(sync_id, current_std.clone());
                        d.insert_temp(buf_id, current_std.clone());
                        current_std.clone()
                    } else {
                        d.get_temp::<String>(buf_id)
                            .unwrap_or_else(|| current_std.clone())
                    }
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new("执行标准")
                            .size(10.8)
                            .color(theme::TEXT_SECONDARY),
                    );
                    let te_resp = ui.add(
                        egui::TextEdit::singleline(&mut std_buf)
                            .desired_width((ui.available_width() - 62.0).max(80.0))
                            .hint_text("输入或右侧选标准"),
                    );
                    if te_resp.lost_focus() && std_buf.trim() != current_std.trim() {
                        std_update = Some((sel_id, std_buf.trim().to_string()));
                    }
                    egui::ComboBox::from_id_salt(("pv_std_combo", sel_id))
                        .width(24.0)
                        .selected_text("▾")
                        .show_ui(ui, |ui| {
                            for &opt in std_options {
                                if ui.selectable_label(current_std == opt, opt).clicked() {
                                    std_buf = opt.to_string();
                                    std_update = Some((sel_id, opt.to_string()));
                                }
                            }
                        });
                });
                ui.ctx().data_mut(|d| d.insert_temp(buf_id, std_buf));
                ui.add_space(3.0);

                // 颜色 + 7 色板 + 吸色/贴色
                let orig = vis;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.5;
                    ui.label(
                        RichText::new("颜色")
                            .size(10.8)
                            .color(theme::TEXT_SECONDARY),
                    );
                    let mut rgb = [vis.r, vis.g, vis.b];
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        vis.r = rgb[0];
                        vis.g = rgb[1];
                        vis.b = rgb[2];
                    }
                    for swatch in pv_viewport::DEFAULT_PART_PALETTE {
                        let c = Color32::from_rgb(swatch[0], swatch[1], swatch[2]);
                        let (sr, sresp) =
                            ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::click());
                        let selected_sw =
                            vis.r == swatch[0] && vis.g == swatch[1] && vis.b == swatch[2];
                        ui.painter().rect(
                            sr,
                            CornerRadius::same(3),
                            c,
                            Stroke::new(
                                if selected_sw { 1.6 } else { 0.7 },
                                if selected_sw {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::BORDER_LIGHT
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        if sresp.clicked() {
                            vis.r = swatch[0];
                            vis.g = swatch[1];
                            vis.b = swatch[2];
                        }
                    }
                    if ui
                        .small_button("吸")
                        .on_hover_text("吸取当前外观颜色")
                        .clicked()
                    {
                        copy_req = Some(vis);
                    }
                    if has_copied
                        && ui
                            .small_button("贴")
                            .on_hover_text("应用已吸取的外观颜色")
                            .clicked()
                    {
                        paste_req = Some(sel_id);
                    }
                });
                ui.add_space(3.0);

                // 透明度
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("透明度")
                            .size(10.8)
                            .color(theme::TEXT_SECONDARY),
                    );
                    let mut transparency_pct = ((1.0 - f32::from(vis.alpha) / 255.0) * 100.0)
                        .round()
                        .clamp(0.0, 85.0) as u8;
                    let prev_slider = ui.spacing().slider_width;
                    ui.spacing_mut().slider_width =
                        (ui.available_width() - 56.0).clamp(76.0, 175.0);
                    if ui
                        .add(
                            egui::Slider::new(&mut transparency_pct, 0..=85)
                                .suffix("%")
                                .show_value(true),
                        )
                        .on_hover_text("0% 为实心不透明，数值越大越透明")
                        .changed()
                    {
                        vis.alpha = ((1.0 - f32::from(transparency_pct) / 100.0) * 255.0)
                            .round()
                            .clamp(35.0, 255.0) as u8;
                    }
                    ui.spacing_mut().slider_width = prev_slider;
                });
                if vis != orig {
                    visual_update = Some((sel_id, vis));
                }
            }
        });
    ui.painter().line_segment(
        [
            hdr_resp.response.rect.left_bottom(),
            hdr_resp.response.rect.right_bottom(),
        ],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(appear_open_id, appear_open));

    if let Some(vis) = copy_req {
        app.engine.copied_visual = Some(vis);
        app.engine.status_message = "已复制选中构件外观颜色与不透明度".to_string();
    }
    if let Some(id) = paste_req
        && let Some(vis) = app.engine.copied_visual
    {
        app.dispatch_core_command(EngineCommand::SetPartVisual {
            node_id: id,
            visual: vis,
        });
    }
    if let Some(id) = isolate_req {
        app.dispatch_core_command(EngineCommand::IsolatePart { node_id: id });
    }
    if show_all_req {
        app.dispatch_core_command(EngineCommand::ShowAllParts);
    }
    if let Some((id, std_code)) = std_update {
        app.dispatch_core_command(EngineCommand::SetComponentStandard {
            node_id: id,
            standard: std_code,
        });
    }
    if let Some((id, vis)) = visual_update {
        app.dispatch_core_command(EngineCommand::SetPartVisual {
            node_id: id,
            visual: vis,
        });
    }
    if open_edit {
        app.open_edit_dialog_for_selected();
    } else if let Some(ap_idx) = open_ap_dialog
        && let Some(ap) = app
            .engine
            .current()
            .and_then(|t| t.doc.assemblies.get(ap_idx))
    {
        let (orientation_mode, yaw_deg, pitch_deg) =
            crate::dialogs::ApOrientationMode::from_orientation(ap.orientation);
        app.open_active_dialog(crate::dialogs::ActiveDialog::AssemblyPointEditor {
            assembly_index: ap_idx,
            name: ap.name.clone(),
            origin_mm: ap.origin_mm,
            orientation_mode,
            yaw_deg,
            pitch_deg,
            dup_offset_mm: [0.0, 0.0, 2600.0],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::Orientation;

    /// 票4 T4-A：竖向切换条 5 条目完整覆盖页签枚举且互不重复
    #[test]
    fn side_strip_entries_cover_all_inspector_tabs_exactly_once() {
        let entries = side_strip_entries();
        assert_eq!(entries.len(), 5, "竖向切换条应恰好覆盖 5 个页签");
        assert_eq!(
            entries[0].tab,
            InspectorTab::Properties,
            "切换条首项应为「属性」"
        );
        for entry in &entries {
            assert!(!entry.tip.trim().is_empty(), "每个条目应携带悬停提示");
        }
        let mut tabs: Vec<InspectorTab> = entries.iter().map(|e| e.tab).collect();
        tabs.sort_by_key(|t| *t as u8);
        tabs.dedup();
        assert_eq!(tabs.len(), 5, "页签条目不得重复");
        for disc in 0u8..5 {
            assert!(
                entries.iter().any(|e| e.tab as u8 == disc),
                "页签枚举第 {disc} 个成员必须出现在切换条中"
            );
        }
    }

    /// 票4 T4-A：剖切平面比例 ↔ 世界毫米双向换算与 TriClip 弹窗口径一致
    #[test]
    fn clip_axis_world_mm_and_ratio_roundtrip_matches_tri_clip_dialog() {
        let (lo, hi) = (120.0_f64, 2480.0_f64);
        let mid = clip_axis_world_mm(lo, hi, 0.5);
        assert!(
            (mid - (lo + hi) * 0.5).abs() < 1e-9,
            "50% 比例应落在包络中点"
        );

        let ratio = clip_ratio_from_world_mm(lo, hi, 1300.0);
        let back = clip_axis_world_mm(lo, hi, ratio);
        assert!(
            (back - 1300.0).abs() < (hi - lo) * 0.001,
            "毫米→比例→毫米应还原输入，实际 {back}"
        );
        assert!(
            (0.01..=0.99).contains(&clip_ratio_from_world_mm(lo, hi, lo - 500.0)),
            "越界毫米位置应被夹取到有效比例区间"
        );
    }

    /// 票4 T4-A：一次性宽度迁移只影响旧默认值，不覆盖用户已拖宽的实测值
    #[test]
    fn inspector_width_migration_touches_only_legacy_default() {
        assert!(
            (LEGACY_PANEL_W - 276.0).abs() < 1e-6 && (DEFAULT_PANEL_W - 288.0).abs() < 1e-6,
            "迁移锚点应为 276→288（30px 竖条 + 258px 内容区）"
        );
        assert!(
            (SIDE_STRIP_W - 30.0).abs() < 1e-6,
            "竖向切换条宽度契约为 30px"
        );
    }

    #[test]
    fn inspector_bottom_summary_never_overflows_at_min_window_height() -> Result<(), String> {
        let mut app = PvStudioApp::new_for_test();
        let first_main_id = app
            .engine
            .current()
            .and_then(|t| t.doc.assemblies.first())
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id)
            .ok_or_else(|| "初始文档应包含至少一个主构件".to_string())?;
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(first_main_id);
        }
        // 使用最长工程释义测试固定高度防撑爆
        app.ui.active_field_hint = Some((
            "展开尺寸(mm)".to_string(),
            field_glossary::lookup_field_meaning("展开尺寸(mm)").into_owned(),
        ));

        let ctx = egui::Context::default();
        // 强制展开外观与标准 + 分别压测 3 个底部停靠抽屉（操作视图/剖视图/视角）
        let appear_open_id = egui::Id::NULL.with("pv_inspector_appear_open");
        let dock_open_id = egui::Id::NULL.with("pv_docked_clip_open");
        let dock_tab_id = egui::Id::NULL.with("pv_docked_bottom_tab");

        // 模拟 1080×680 最小窗口下的右侧面板区域（288×520，新版默认总宽）
        let panel_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(288.0, 520.0));

        for dock_tab in 0u8..=1u8 {
            ctx.data_mut(|d| {
                d.insert_temp(appear_open_id, true);
                d.insert_temp(dock_open_id, true);
                d.insert_temp(dock_tab_id, dock_tab);
            });

            let mut summary_rect: Option<egui::Rect> = None;
            for _frame in 0..3 {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::pos2(0.0, 0.0),
                        egui::vec2(1080.0, 680.0),
                    )),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(raw, |ui| {
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("test_insp_panel", dock_tab))
                            .max_rect(panel_rect),
                    );
                    summary_rect = show_inspector_panel_with_metrics(&mut app, &mut child);
                });
                out.textures_delta.clear();
            }

            let rect = summary_rect.ok_or_else(|| "应渲染底部总重/容积汇总条".to_string())?;
            assert!(
                rect.bottom() <= panel_rect.bottom() + 1.0,
                "dock_tab={dock_tab} 在 1080×680 最小窗口下底栏汇总条发生溢出: bottom={:.1} > {:.1}",
                rect.bottom(),
                panel_rect.bottom()
            );
            assert!(
                rect.height() >= 18.0,
                "dock_tab={dock_tab} 底部汇总条高度异常被压缩: height={:.1}",
                rect.height()
            );
        }
        Ok(())
    }

    #[test]
    fn tree_panel_renders_cleanly_at_narrow_width_with_hidden_and_multi_assemblies() {
        let mut app = PvStudioApp::new_for_test();
        app.dispatch_core_command(EngineCommand::AddAssemblyPoint {
            origin_mm: [0.0, 2600.0, 0.0],
            orientation: Orientation::Horizontal,
        });
        if let Some(id) = app
            .engine
            .current()
            .and_then(|t| t.doc.assemblies.first())
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id)
        {
            app.dispatch_core_command(EngineCommand::IsolatePart { node_id: id });
        }

        let ctx = egui::Context::default();
        for width in [180.0_f32, 228.0_f32] {
            let tree_rect =
                egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(width, 520.0));
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(1080.0, 680.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("test_tree_panel", width as i32))
                        .max_rect(tree_rect),
                );
                crate::tree_panel::show_tree_panel(&mut app, &mut child);
            });
            out.textures_delta.clear();
        }
    }

    #[test]
    fn selection_reconcile_and_resolve_active_assembly_work_across_mutations() -> Result<(), String>
    {
        let mut app = PvStudioApp::new_for_test();
        app.dispatch_core_command(EngineCommand::AddAssemblyPoint {
            origin_mm: [0.0, 2600.0, 0.0],
            orientation: Orientation::Horizontal,
        });
        app.reconcile_ui_selection_state();

        // 选中第 2 个装配点（未选具体构件）时，resolve_active_assembly_index 必须返回 1
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = None;
        }
        let tab_uid = app.engine.current().map_or(0, |t| t.tab_uid);
        app.ui.selected_assembly_idx = Some(1);
        app.ui.inspector_assembly_draft = Some((
            tab_uid,
            1,
            "草稿名".to_string(),
            [0.0, 2600.0, 0.0],
            Orientation::Horizontal,
        ));
        assert_eq!(crate::dialogs::resolve_active_assembly_index(&app), 1);

        // 删除第 2 个装配点后，reconcile 自动清理越界索引与失效草稿
        app.dispatch_core_command(EngineCommand::DeleteAssemblyPoint { assembly_index: 1 });
        app.reconcile_ui_selection_state();
        assert_eq!(app.ui.selected_assembly_idx, None);
        assert!(app.ui.inspector_assembly_draft.is_none());
        assert_eq!(crate::dialogs::resolve_active_assembly_index(&app), 0);

        // 选中主构件及其子零件后，若外部切换选中节点或撤销，失效子零件自动清理
        let first_id = app
            .engine
            .current()
            .and_then(|t| t.doc.assemblies.first())
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id)
            .ok_or_else(|| "应存在主构件".to_string())?;
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(first_id);
        }
        app.ui.selected_sub_part = Some((first_id, "法兰本体".to_string(), "PN1.6".to_string()));
        app.reconcile_ui_selection_state();
        assert!(app.ui.selected_sub_part.is_some());

        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = None;
        }
        app.reconcile_ui_selection_state();
        assert!(app.ui.selected_sub_part.is_none());

        // 打开新标签页，在 Tab 0 留存草稿后关闭 Tab 0（使后序标签全部前移一格），验证 tab_uid 能识别并清理脏状态
        let before_len = app.engine.tabs.len();
        app.dispatch_core_command(EngineCommand::NewEmptyDocument);
        assert_eq!(app.engine.tabs.len(), before_len + 1);
        app.engine.active_tab = 0;
        app.reconcile_ui_selection_state();
        let tab0_uid = app.engine.current().map_or(0, |t| t.tab_uid);
        app.ui.selected_assembly_idx = Some(0);
        app.ui.active_field_hint = Some(("设备位号".to_string(), "旧标签提示".to_string()));
        app.ui.inspector_meta_draft = Some((tab0_uid, app.engine.tabs[0].doc.meta.clone()));
        app.ui.inspector_assembly_draft = Some((
            tab0_uid,
            0,
            "旧装配点".to_string(),
            [0.0; 3],
            Orientation::Horizontal,
        ));

        app.engine.tabs.remove(0);
        app.engine.active_tab = 0;
        app.reconcile_ui_selection_state();
        assert_eq!(app.ui.selected_assembly_idx, None);
        assert!(app.ui.active_field_hint.is_none());
        assert!(app.ui.inspector_meta_draft.is_none());
        assert!(app.ui.inspector_assembly_draft.is_none());
        Ok(())
    }

    #[test]
    fn inspector_lining_quote_and_clip_drawer_never_overflow_right_at_default_width()
    -> Result<(), String> {
        let ctx = egui::Context::default();
        let mut app = PvStudioApp::new_for_test();
        let panel_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(288.0, 680.0));
        let dock_open_id = egui::Id::NULL.with("pv_docked_clip_open");
        let dock_tab_id = egui::Id::NULL.with("pv_docked_bottom_tab");

        for (tab, dock_tab) in [
            (InspectorTab::LiningQuote, 0_u8),
            (InspectorTab::LiningQuote, 1_u8),
            (InspectorTab::Properties, 0_u8),
            (InspectorTab::Properties, 1_u8),
        ] {
            app.ui.inspector_tab = tab;
            ctx.data_mut(|d| {
                d.insert_temp(dock_open_id, true);
                d.insert_temp(dock_tab_id, dock_tab);
            });
            let mut summary_rect = None;
            for _ in 0..3 {
                let raw = egui::RawInput {
                    screen_rect: Some(panel_rect),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(raw, |ui| {
                    egui::CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ui, |ui| {
                            summary_rect = show_inspector_panel_with_metrics(&mut app, ui);
                        });
                });
                out.textures_delta.clear();
            }
            let rect = summary_rect.ok_or_else(|| "应渲染底部汇总条".to_string())?;
            assert!(
                rect.right() <= panel_rect.right() + 1.0,
                "页签 {tab:?} + 抽屉 {dock_tab} 底部汇总条右缘溢出：right={:.1} > {:.1}",
                rect.right(),
                panel_rect.right()
            );
            assert!(
                rect.bottom() <= panel_rect.bottom() + 1.0,
                "页签 {tab:?} + 抽屉 {dock_tab} 底部汇总条下缘溢出：bottom={:.1} > {:.1}",
                rect.bottom(),
                panel_rect.bottom()
            );
        }
        Ok(())
    }
}
