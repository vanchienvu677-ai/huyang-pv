//! 1:1 GHPV V2.1 顶栏：菜单栏(居中标题) + 独立QAT快速访问栏 + 模式切换胶囊 + 完整 9 大 Ribbon 页签 + 纯图标视口快捷工具条

pub(crate) mod menu_bar;
mod tabs;
mod viewport_bar;

pub use viewport_bar::show_viewport_toolbar;

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_ui_kit::icons::CadIcon;
use pv_ui_kit::{theme, toolbar_icon_btn};
use tabs::{
    render_tab_attachments, render_tab_export, render_tab_heat_exchanger, render_tab_ladder,
    render_tab_main_parts, render_tab_silo, render_tab_spherical_tank, render_tab_start,
    render_tab_storage_tank,
};

/// 9 大 GHPV V2.1 Ribbon 主页签（仅属于 L5 桌面 UI 宿主，不泄漏至 L4 `pv-engine`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RibbonTab {
    /// 开始
    Start,
    /// 主构件
    #[default]
    MainParts,
    /// 附属件
    Attachments,
    /// 换热器
    HeatExchanger,
    /// 梯子平台
    LadderPlatform,
    /// 料仓
    Silo,
    /// 储罐
    StorageTank,
    /// 球罐
    SphericalTank,
    /// 输出
    Export,
}

impl RibbonTab {
    /// 全部 9 大页签（严格 1:1 复刻 GHPV V2.1 截图顺序）
    pub const ALL: [Self; 9] = [
        Self::Start,
        Self::MainParts,
        Self::Attachments,
        Self::HeatExchanger,
        Self::LadderPlatform,
        Self::Silo,
        Self::StorageTank,
        Self::SphericalTank,
        Self::Export,
    ];

    /// 中文页签名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Start => "开始",
            Self::MainParts => "主构件",
            Self::Attachments => "附属件",
            Self::HeatExchanger => "换热器",
            Self::LadderPlatform => "梯子平台",
            Self::Silo => "料仓",
            Self::StorageTank => "储罐",
            Self::SphericalTank => "球罐",
            Self::Export => "输出",
        }
    }
}

/// 绘制通栏水平分割底线（避免 egui Frame 仅按子控件宽度绘制半截边框）
pub(super) fn draw_row_bottom_line(ui: &Ui, rect: egui::Rect, color: Color32) {
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.bottom()),
            egui::pos2(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, color),
    );
}

/// 绘制顶部菜单栏 + 独立快速访问栏 + 9 大 Ribbon 页签与按钮区
pub fn show_top_chrome(app: &mut PvStudioApp, ui: &mut Ui) {
    // 第 1 行：HY 菱形徽标 + 无框纯文本菜单 + 居中标题 + 右侧模式切换胶囊 & 面板快捷显隐
    let doc_title = app
        .engine
        .current()
        .map(|t| t.doc.title.clone())
        .unwrap_or_else(|| "未命名".to_string());
    let mut left_end_x = 0.0_f32;
    let row1 = Frame::new()
        .fill(theme::SURFACE_TOP)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                // 品牌红白菱形矢量徽标（1:1 对齐 GHPV 左上角菱形徽标）
                let (badge_rect, _) =
                    ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                pv_ui_kit::icons::paint_icon(ui.painter(), badge_rect, CadIcon::AppLogo, false);

                // 原版无边框纯文本菜单项（仅悬停/展开时浮现淡蓝高亮）
                ui.scope(|ui| {
                    let vis = &mut ui.style_mut().visuals;
                    vis.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    vis.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                    vis.widgets.inactive.bg_stroke = Stroke::NONE;
                    vis.widgets.hovered.weak_bg_fill = theme::HOVER_FILL;
                    vis.widgets.hovered.bg_stroke = Stroke::new(1.0, theme::HOVER_BORDER);
                    vis.widgets.open.weak_bg_fill = theme::ACCENT_FILL;
                    vis.widgets.open.bg_stroke = Stroke::new(1.0, theme::ACCENT_BLUE);

                    menu_bar::show_top_menu_bar(app, ui);
                });

                left_end_x = ui.next_widget_position().x;

                // 右侧：GHPV V2.1 / GHPV View 模式切换胶囊 + 左右面板快捷显隐开关
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if toolbar_icon_btn(
                        ui,
                        CadIcon::PanelRight,
                        "显示/收起右侧属性栏",
                        app.show_inspector_panel,
                    )
                    .clicked()
                    {
                        app.show_inspector_panel = !app.show_inspector_panel;
                    }
                    if toolbar_icon_btn(
                        ui,
                        CadIcon::PanelLeft,
                        "显示/收起左侧元件树",
                        app.show_tree_panel,
                    )
                    .clicked()
                    {
                        app.show_tree_panel = !app.show_tree_panel;
                    }
                    ui.separator();

                    let ui_mode = app.ui_work_mode();
                    if ui
                        .selectable_label(
                            ui_mode == crate::review_mode::UiWorkMode::Workshop,
                            RichText::new("车间制造看板")
                                .size(11.5)
                                .color(if ui_mode == crate::review_mode::UiWorkMode::Workshop {
                                    Color32::from_rgb(16, 132, 58)
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                        )
                        .on_hover_text("切换智能车间制造报工看板模式（完工变绿）")
                        .clicked()
                    {
                        app.set_ui_work_mode(crate::review_mode::UiWorkMode::Workshop);
                    }
                    if ui
                        .selectable_label(
                            ui_mode == crate::review_mode::UiWorkMode::Review,
                            RichText::new("审图批注")
                                .size(11.5)
                                .color(if ui_mode == crate::review_mode::UiWorkMode::Review {
                                    Color32::from_rgb(180, 106, 0)
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                        )
                        .on_hover_text("只读审图模式：自动折叠建模区、锁定手工编辑，支持 3D 批注与 AI 试改预览")
                        .clicked()
                    {
                        app.set_ui_work_mode(crate::review_mode::UiWorkMode::Review);
                    }
                    if ui
                        .selectable_label(
                            ui_mode == crate::review_mode::UiWorkMode::Design,
                            RichText::new("三维建模设计")
                                .size(11.5)
                                .color(if ui_mode == crate::review_mode::UiWorkMode::Design {
                                    theme::ACCENT_DARK
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                        )
                        .clicked()
                    {
                        app.set_ui_work_mode(crate::review_mode::UiWorkMode::Design);
                    }
                });
            });
        });
    draw_row_bottom_line(ui, row1.response.rect, theme::BORDER_SUBTLE);

    // 在第 1 行正中居中绘制当前文档标题（对齐 GHPV V2.1 `3E-128.ghpv - GHPV V2.1`）
    let row1_rect = row1.response.rect;
    if row1_rect.width() > 900.0 && row1_rect.center().x > left_end_x + 110.0 {
        ui.painter().text(
            row1_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{doc_title} — PVStudio v{}", env!("CARGO_PKG_VERSION")),
            egui::FontId::proportional(11.5),
            theme::TEXT_SECONDARY,
        );
    }

    // 第 2 行：通栏独立快速访问图标栏 QAT（1:1 对齐 GHPV V2.1 截图第二行纯图标行）
    let row2 = Frame::new()
        .fill(theme::SURFACE_QAT)
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if toolbar_icon_btn(ui, CadIcon::NewDoc, "新建空白文档 (Ctrl+N)", false).clicked() {
                    app.engine.dispatch(EngineCommand::NewEmptyDocument);
                }
                if toolbar_icon_btn(ui, CadIcon::OpenDoc, "打开本地项目 (.pvdoc, Ctrl+O)", false)
                    .clicked()
                {
                    app.open_project_file_io_dialog();
                }
                if toolbar_icon_btn(ui, CadIcon::SaveDoc, "保存本地项目 (.pvdoc, Ctrl+S)", false)
                    .clicked()
                {
                    let _ = app.quick_save_current_document();
                }
                if toolbar_icon_btn(ui, CadIcon::SaveAs, "另存为 / 本地项目管理 (.pvdoc / .ghpv)", false)
                    .clicked()
                {
                    app.open_project_file_io_dialog();
                }

                ui.separator();

                if toolbar_icon_btn(ui, CadIcon::EyeHide, "隐藏当前选中构件", false).clicked() {
                    let hide_cmd = app.engine.current().and_then(|t| {
                        let id = t.selected_node?;
                        let mut vis = t.doc.get_visual(id)?;
                        vis.visible = false;
                        Some(EngineCommand::SetPartVisual {
                            node_id: id,
                            visual: vis,
                        })
                    });
                    if let Some(cmd) = hide_cmd {
                        app.engine.dispatch(cmd);
                    } else {
                        app.engine.status_message = "请先在元件树或视口中选中要隐藏的构件".to_string();
                    }
                }
                if toolbar_icon_btn(ui, CadIcon::EyeAll, "显示全部隐藏构件", false).clicked() {
                    app.engine.dispatch(EngineCommand::ShowAllParts);
                }

                ui.separator();

                if toolbar_icon_btn(ui, CadIcon::Undo, "撤销 (Ctrl+Z)", false).clicked() {
                    app.engine.dispatch(EngineCommand::Undo);
                }
                if toolbar_icon_btn(ui, CadIcon::Redo, "重做 (Ctrl+Y)", false).clicked() {
                    app.engine.dispatch(EngineCommand::Redo);
                }

                ui.separator();

                if toolbar_icon_btn(ui, CadIcon::OrientationFlip, "立式 / 卧式姿态转换", false)
                    .clicked()
                {
                    let ap_idx = crate::dialogs::resolve_active_assembly_index(app);
                    app.engine
                        .dispatch(EngineCommand::ToggleOrientation { assembly_index: ap_idx });
                }
                if toolbar_icon_btn(ui, CadIcon::Delete, "删除当前选中构件", false).clicked() {
                    let del_id = app.engine.current().and_then(|t| t.selected_node);
                    if let Some(node_id) = del_id {
                        app.request_delete_node(node_id);
                    } else {
                        app.engine.status_message = "请先选中需要删除的构件".to_string();
                    }
                }
                if toolbar_icon_btn(ui, CadIcon::Refresh, "刷新并缩放适配全机 (F)", false).clicked() {
                    app.engine.fit_current_view();
                }

                ui.separator();

                if toolbar_icon_btn(ui, CadIcon::Checkpoint, "保存命名检查点快照", false).clicked() {
                    app.trigger_registered_command("edit.checkpoint");
                }
                if toolbar_icon_btn(
                    ui,
                    CadIcon::CommandSearch,
                    "快捷命令面板 (按 S 搜索所有命令)",
                    app.show_palette,
                )
                .clicked()
                {
                    app.show_palette = !app.show_palette;
                    if app.show_palette {
                        app.palette_query.clear();
                    }
                }

                ui.separator();
                if toolbar_icon_btn(ui, CadIcon::BomExcel, "BOM 零部件明细与材料采购汇总表", false)
                    .clicked()
                {
                    app.open_bom_dialog();
                }
                if toolbar_icon_btn(ui, CadIcon::QuotePrice, "14 列设备成本报价单", false).clicked() {
                    app.open_quote14_dialog();
                }
                if toolbar_icon_btn(ui, CadIcon::DxfPreview, "2D 施工图实时矢量预览", false).clicked() {
                    app.open_dxf_preview_dialog();
                }
                if toolbar_icon_btn(ui, CadIcon::StrengthCalc, "GB/T 150-2024 强度校核与计算书", false)
                    .clicked()
                {
                    app.open_strength_calc_dialog();
                }
            });
        });
    draw_row_bottom_line(ui, row2.response.rect, theme::BORDER_LIGHT);

    // AI 试改预览态常驻提示条（含「采纳并写入模型」「一键还原改前」）
    app.show_ai_trial_preview_banner(ui);

    // 审图批注模式与车间制造看板模式下自动折叠重型建模 Ribbon（释放 3D 视口高度）
    if matches!(
        app.ui_work_mode(),
        crate::review_mode::UiWorkMode::Review | crate::review_mode::UiWorkMode::Workshop
    ) {
        return;
    }

    // 第 3 行：通栏 9 大 GHPV V2.1 Ribbon 页签条（激活页签纯白融合进下方白色 Ribbon）
    let mut active_tab_rect: Option<egui::Rect> = None;
    let row3 = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin {
            left: 8,
            right: 8,
            top: 3,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for tab in RibbonTab::ALL {
                    let active = app.active_ribbon == tab;
                    let resp = ui.add(
                        egui::Button::new(
                            RichText::new(tab.label()).size(12.0).color(if active {
                                theme::ACCENT_DARK
                            } else {
                                theme::TEXT_PRIMARY
                            }),
                        )
                        .min_size(egui::vec2(56.0, 25.0))
                        .fill(if active {
                            theme::SURFACE_WHITE
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if active {
                            Stroke::new(1.0, theme::BORDER_LIGHT)
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius(CornerRadius {
                            nw: 4,
                            ne: 4,
                            sw: 0,
                            se: 0,
                        }),
                    );
                    if active {
                        active_tab_rect = Some(resp.rect);
                    }
                    if resp.clicked() {
                        app.active_ribbon = tab;
                    }
                }
            });
        });
    draw_row_bottom_line(ui, row3.response.rect, theme::BORDER_LIGHT);
    if let Some(r) = active_tab_rect {
        let y = row3.response.rect.bottom();
        ui.painter().line_segment(
            [egui::pos2(r.left() + 1.0, y), egui::pos2(r.right() - 1.0, y)],
            Stroke::new(2.0, theme::SURFACE_WHITE),
        );
    }

    // 第 4 行：通栏当前页签对应的 Ribbon 大图标按钮分组区（显式顶对齐，彻底消除分组阶梯下沉）
    let row4 = Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::horizontal()
                .id_salt("ribbon_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        match app.active_ribbon {
                            RibbonTab::Start => render_tab_start(app, ui),
                            RibbonTab::MainParts => render_tab_main_parts(app, ui),
                            RibbonTab::Attachments => render_tab_attachments(app, ui),
                            RibbonTab::HeatExchanger => render_tab_heat_exchanger(app, ui),
                            RibbonTab::LadderPlatform => render_tab_ladder(app, ui),
                            RibbonTab::Silo => render_tab_silo(app, ui),
                            RibbonTab::StorageTank => render_tab_storage_tank(app, ui),
                            RibbonTab::SphericalTank => render_tab_spherical_tank(app, ui),
                            RibbonTab::Export => render_tab_export(app, ui),
                        }
                    });
                });
        });
    draw_row_bottom_line(ui, row4.response.rect, theme::BORDER_LIGHT);
}


fn find_target_main_id(app: &mut PvStudioApp) -> Option<u64> {
    let tab = app.engine.current()?;
    if let Some(sel) = tab.selected_node
        && tab.doc.find_main(sel).is_some()
    {
        return Some(sel);
    }
    let fallback = tab
        .doc
        .assemblies
        .first()
        .and_then(|a| a.main_chain.iter().find(|m| matches!(m.kind, pv_model::MainComponentKind::Cylinder { .. })))
        .or_else(|| tab.doc.assemblies.first().and_then(|a| a.main_chain.first()))
        .map(|m| m.id);
    if fallback.is_none() {
        app.engine.status_message = "请先至少添加一个主构件（如筒体），再挂载附属件".to_string();
    }
    fallback
}
