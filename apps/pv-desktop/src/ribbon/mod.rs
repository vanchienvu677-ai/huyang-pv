//! 桌面顶栏：菜单栏(居中标题) + 独立QAT快速访问栏 + 模式切换胶囊 + 9 大任务 Ribbon 页签 + 纯图标视口快捷工具条

pub(crate) mod menu_bar;
mod tabs;
mod task_tabs;
mod viewport_bar;

pub use viewport_bar::show_viewport_toolbar;

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_ui_kit::icons::CadIcon;
use pv_ui_kit::{theme, toolbar_icon_btn, toolbar_icon_btn_enabled};
use tabs::{
    doc_equipment_tag, open_sphere_quick_calc, render_tab_attachments, render_tab_export,
    render_tab_heat_exchanger, render_tab_ladder, render_tab_main_parts, render_tab_proprietary,
    render_tab_start, ribbon_large_menu_btn, start_sw6_json_picker_async, trigger_clash_check,
};
use task_tabs::{render_tab_design_conditions, render_tab_verification};

/// 全局共享内置示例设备预设清单（供菜单与开始功能区复用）
pub const DEMO_EQUIPMENT_PRESETS: [(&str, &str); 8] = [
    ("3e128", "3E-128 卧式扩径换热器"),
    ("v1101", "V-1101 立式衬氟储罐"),
    ("sphere", "T-201 400m³ 球形储罐"),
    ("aes", "E-208 AES 浮头式换热器"),
    ("y101", "Y-101 干熄焦喷淋塔"),
    ("ydt10", "压送桶 VN=10m³"),
    ("silo", "200m³ 工业散料料仓"),
    ("tank", "500m³ 立式常压储罐"),
];

/// 9 大工程任务 Ribbon 主页签（仅属于 L5 桌面 UI 宿主，不泄漏至 L4 `pv-engine`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RibbonTab {
    /// ① 开始
    Start,
    /// ② 工况与设计条件
    DesignConditions,
    /// ③ 主构件
    #[default]
    MainParts,
    /// ④ 附属件与内衬
    Attachments,
    /// ⑤ 换热器
    HeatExchanger,
    /// ⑥ 专有设备
    ProprietaryEquipment,
    /// ⑦ 梯子与平台
    LadderPlatform,
    /// ⑧ 校核与计算
    Verification,
    /// ⑨ 图纸与交付
    Export,
}

impl RibbonTab {
    /// 全部 9 大任务页签（按完整工业设备设计到交付工作流排列）
    pub const ALL: [Self; 9] = [
        Self::Start,
        Self::DesignConditions,
        Self::MainParts,
        Self::Attachments,
        Self::HeatExchanger,
        Self::ProprietaryEquipment,
        Self::LadderPlatform,
        Self::Verification,
        Self::Export,
    ];

    /// 中文页签名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Start => "开始",
            Self::DesignConditions => "工况与设计条件",
            Self::MainParts => "主构件",
            Self::Attachments => "附属件与内衬",
            Self::HeatExchanger => "换热器",
            Self::ProprietaryEquipment => "专有设备",
            Self::LadderPlatform => "梯子与平台",
            Self::Verification => "校核与计算",
            Self::Export => "图纸与交付",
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

/// 绘制顶部精简 3 层顶栏：合并 QAT 的菜单标题行 + 带示例设备快选的 Ribbon 页签条 + 紧凑大图标区
pub fn show_top_chrome(app: &mut PvStudioApp, ui: &mut Ui) {
    // 第 1 行：HY 菱形徽标 + 6 枚高频快捷图标（合并原独立 QAT 行）+ 无框纯文本菜单 + 居中标题 + 右侧模式切换
    let doc_title = app
        .engine
        .current()
        .map(|t| t.doc.title.clone())
        .unwrap_or_else(|| "未命名".to_string());
    let mut left_end_x = 0.0_f32;
    let row1 = Frame::new()
        .fill(theme::SURFACE_TOP)
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                // 品牌红白菱形矢量徽标
                let (badge_rect, _) =
                    ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                pv_ui_kit::icons::paint_icon(ui.painter(), badge_rect, CadIcon::AppLogo, false);

                // 高频 QAT 快捷图标内联至首行（新建/打开/保存/撤销/重做/命令面板），省去整行独立 QAT
                if toolbar_icon_btn(
                    ui,
                    CadIcon::NewDoc,
                    &format!("新建空白文档 ({})", pv_engine::SHORTCUT_NEW),
                    false,
                )
                .clicked()
                {
                    app.dispatch_core_command(EngineCommand::NewEmptyDocument);
                }
                if toolbar_icon_btn(
                    ui,
                    CadIcon::OpenDoc,
                    &format!("打开本地项目 (.pvdoc / .ghpv, {})", pv_engine::SHORTCUT_OPEN),
                    false,
                )
                .clicked()
                {
                    app.trigger_native_open_project(ui.ctx());
                }
                if toolbar_icon_btn(
                    ui,
                    CadIcon::SaveDoc,
                    &format!("保存本地项目 (.pvdoc, {})", pv_engine::SHORTCUT_SAVE),
                    false,
                )
                .clicked()
                {
                    let _ = app.quick_save_current_document(ui.ctx());
                }
                let (undo_depth, redo_depth, undo_name, redo_name) = app
                    .engine
                    .current()
                    .map(|t| {
                        (
                            t.undo_depth(),
                            t.redo_depth(),
                            t.last_undo_label().map(str::to_string),
                            t.last_redo_label().map(str::to_string),
                        )
                    })
                    .unwrap_or((0, 0, None, None));
                let undo_tip = if let Some(name) = undo_name {
                    format!("撤销：{name} ({}，共 {undo_depth} 步)", pv_engine::SHORTCUT_UNDO)
                } else if undo_depth > 0 {
                    format!("撤销 ({}，可撤销 {undo_depth} 步)", pv_engine::SHORTCUT_UNDO)
                } else {
                    format!("撤销 ({}，暂无可撤销步骤)", pv_engine::SHORTCUT_UNDO)
                };
                if toolbar_icon_btn_enabled(ui, CadIcon::Undo, &undo_tip, false, undo_depth > 0)
                    .clicked()
                {
                    app.dispatch_core_command(EngineCommand::Undo);
                }
                let redo_tip = if let Some(name) = redo_name {
                    format!("重做：{name} ({}，共 {redo_depth} 步)", pv_engine::SHORTCUT_REDO)
                } else if redo_depth > 0 {
                    format!("重做 ({}，可重做 {redo_depth} 步)", pv_engine::SHORTCUT_REDO)
                } else {
                    format!("重做 ({}，暂无可重做步骤)", pv_engine::SHORTCUT_REDO)
                };
                if toolbar_icon_btn_enabled(ui, CadIcon::Redo, &redo_tip, false, redo_depth > 0)
                    .clicked()
                {
                    app.dispatch_core_command(EngineCommand::Redo);
                }
                if toolbar_icon_btn(
                    ui,
                    CadIcon::CommandSearch,
                    "快捷命令面板 (按 S 搜索所有命令)",
                    app.dialogs.show_palette,
                )
                .clicked()
                {
                    app.dialogs.show_palette = !app.dialogs.show_palette;
                    if app.dialogs.show_palette {
                        app.dialogs.palette_query.clear();
                    }
                }

                ui.separator();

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

                // 右侧：模式切换 + 左右面板快捷显隐开关
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if toolbar_icon_btn(
                        ui,
                        CadIcon::PanelRight,
                        "显示/收起右侧属性栏",
                        app.ui.show_inspector_panel,
                    )
                    .clicked()
                    {
                        app.ui.show_inspector_panel = !app.ui.show_inspector_panel;
                    }
                    if toolbar_icon_btn(
                        ui,
                        CadIcon::PanelLeft,
                        "显示/收起左侧元件树",
                        app.ui.show_tree_panel,
                    )
                    .clicked()
                    {
                        app.ui.show_tree_panel = !app.ui.show_tree_panel;
                    }
                    ui.separator();

                    let ui_mode = app.ui_work_mode();
                    if ui
                        .selectable_label(
                            ui_mode == crate::review_mode::UiWorkMode::Workshop,
                            RichText::new("车间看板")
                                .size(theme::FONT_LABEL)
                                .color(if ui_mode == crate::review_mode::UiWorkMode::Workshop {
                                    theme::SUCCESS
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
                            RichText::new("审图")
                                .size(theme::FONT_LABEL)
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
                            RichText::new("建模设计")
                                .size(theme::FONT_LABEL)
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

    // 在第 1 行正中居中绘制当前文档标题（仅当空间充足时绘制，避免与菜单或右侧按钮重叠）
    let row1_rect = row1.response.rect;
    if row1_rect.width() > 1120.0 && row1_rect.center().x > left_end_x + 110.0 {
        ui.painter().text(
            row1_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{doc_title} — PVStudio v{}", env!("CARGO_PKG_VERSION")),
            egui::FontId::proportional(11.0),
            theme::TEXT_SECONDARY,
        );
    }

    // AI 试改预览态常驻提示条（含「采纳并写入模型」「一键还原改前」）
    app.show_ai_trial_preview_banner(ui);

    // 审图模式下已修改报价单价的常驻提示条（票4 X5：可改但需确认并在横幅注明）
    app.show_review_quote_price_banner(ui);

    // 票4 T4-A：无论是否折叠/处于审图模式，均在提前返回前同帧刷新 3D 面包屑与异步原生文件选择结果
    sync_viewport_breadcrumbs(app, ui.ctx());
    tabs::poll_sw6_json_picker(app, ui.ctx());

    // 审图批注模式与车间制造看板模式下自动折叠重型建模 Ribbon（释放 3D 视口高度）
    if matches!(
        app.ui_work_mode(),
        crate::review_mode::UiWorkMode::Review | crate::review_mode::UiWorkMode::Workshop
    ) {
        return;
    }

    // 第 2 行：通栏 9 大工程任务 Ribbon 页签条 + 右侧折叠开关
    let mut active_tab_rect: Option<egui::Rect> = None;
    let row3 = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin {
            left: 8,
            right: 8,
            top: 2,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for tab in RibbonTab::ALL {
                    let active = app.ui.active_ribbon == tab;
                    let tab_text = if active {
                        RichText::new(tab.label())
                            .size(theme::FONT_BODY)
                            .family(theme::semibold_family())
                            .color(theme::ACCENT_DARK)
                    } else {
                        RichText::new(tab.label())
                            .size(theme::FONT_BODY)
                            .color(theme::TEXT_PRIMARY)
                    };
                    let resp = ui
                        .add(
                            egui::Button::new(tab_text)
                                .min_size(egui::vec2(52.0, 23.0))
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
                                    nw: 2,
                                    ne: 2,
                                    sw: 0,
                                    se: 0,
                                }),
                        )
                        .on_hover_text(task_tabs::ribbon_tab_hover_tip(tab));
                    if active && !app.ui.ribbon_collapsed {
                        active_tab_rect = Some(resp.rect);
                    }
                    if resp.double_clicked() {
                        app.ui.active_ribbon = tab;
                        app.ui.ribbon_collapsed = !app.ui.ribbon_collapsed;
                    } else if resp.clicked() {
                        if app.ui.active_ribbon != tab {
                            app.ui.active_ribbon = tab;
                            app.ui.ribbon_collapsed = false;
                        } else if app.ui.ribbon_collapsed {
                            app.ui.ribbon_collapsed = false;
                        }
                    }
                }
                // 右侧：Ribbon 折叠开关
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let toggle_txt = if app.ui.ribbon_collapsed {
                        "▼ 展开"
                    } else {
                        "▲ 折叠"
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(toggle_txt)
                                    .size(theme::FONT_LABEL)
                                    .color(theme::TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("折叠或展开 Ribbon 大图标区（也可双击任意页签）")
                        .clicked()
                    {
                        app.ui.ribbon_collapsed = !app.ui.ribbon_collapsed;
                    }
                });
            });
        });
    draw_row_bottom_line(ui, row3.response.rect, theme::BORDER_LIGHT);
    if let Some(r) = active_tab_rect {
        let y = row3.response.rect.bottom();
        ui.painter().line_segment(
            [
                egui::pos2(r.left() + 1.0, y),
                egui::pos2(r.right() - 1.0, y),
            ],
            Stroke::new(2.0, theme::ACCENT_BLUE),
        );
    }

    sync_viewport_breadcrumbs(app, ui.ctx());

    if app.ui.ribbon_collapsed {
        return;
    }

    // 第 3 行：通栏当前页签对应的紧凑 Ribbon 大图标按钮分组区
    let row4 = Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::horizontal()
                .id_salt("ribbon_scroll")
                .auto_shrink([false, true])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        match app.ui.active_ribbon {
                            RibbonTab::Start => render_tab_start(app, ui),
                            RibbonTab::DesignConditions => render_tab_design_conditions(app, ui),
                            RibbonTab::MainParts => render_tab_main_parts(app, ui),
                            RibbonTab::Attachments => render_tab_attachments(app, ui),
                            RibbonTab::HeatExchanger => render_tab_heat_exchanger(app, ui),
                            RibbonTab::ProprietaryEquipment => render_tab_proprietary(app, ui),
                            RibbonTab::LadderPlatform => render_tab_ladder(app, ui),
                            RibbonTab::Verification => render_tab_verification(app, ui),
                            RibbonTab::Export => render_tab_export(app, ui),
                        }
                    });
                });
        });
    draw_row_bottom_line(ui, row4.response.rect, theme::BORDER_LIGHT);
}

/// 票4 T4-A：同帧把当前「设备 > 装配点 > 主构件 > 附属件(> 子零件)」路径写入 egui 临时状态，供 3D 视口左上角渲染可点击面包屑
fn sync_viewport_breadcrumbs(app: &PvStudioApp, ctx: &egui::Context) {
    let segments = build_viewport_breadcrumb_segments(app);
    pv_viewport_egui::set_viewport_breadcrumbs(ctx, segments);
}

/// 构造 3D 视口左上角面包屑路径（非车间模式下有效；车间模式返回空切片以隐藏）
fn build_viewport_breadcrumb_segments(
    app: &PvStudioApp,
) -> Vec<pv_viewport_egui::ViewportBreadcrumbSegment> {
    let Some(tab) = app.engine.current() else {
        return Vec::new();
    };
    if tab.doc.work_mode == pv_model::WorkMode::Workshop {
        return Vec::new();
    }
    let equip_label = if !tab.doc.meta.equipment_name.trim().is_empty() {
        tab.doc.meta.equipment_name.clone()
    } else if !tab.doc.meta.equipment_tag.trim().is_empty() {
        tab.doc.meta.equipment_tag.clone()
    } else {
        "压力容器设备".to_string()
    };
    let mut segs = vec![pv_viewport_egui::ViewportBreadcrumbSegment {
        label: equip_label,
        node_id: None,
    }];

    if let Some(sel_id) = tab.selected_node {
        for ap in &tab.doc.assemblies {
            let ap_first_id = ap.main_chain.first().map(|m| m.id);
            for mc in &ap.main_chain {
                if mc.id == sel_id {
                    segs.push(pv_viewport_egui::ViewportBreadcrumbSegment {
                        label: ap.name.clone(),
                        node_id: ap_first_id,
                    });
                    segs.push(pv_viewport_egui::ViewportBreadcrumbSegment {
                        label: mc.name.clone(),
                        node_id: Some(mc.id),
                    });
                    if let Some((sub_id, _, sub_label)) = &app.ui.selected_sub_part
                        && *sub_id == mc.id
                    {
                        segs.push(pv_viewport_egui::ViewportBreadcrumbSegment {
                            label: sub_label.clone(),
                            node_id: Some(mc.id),
                        });
                    }
                    return segs;
                }
                if let Some(att) = mc.attachments.iter().find(|a| a.id == sel_id) {
                    segs.push(pv_viewport_egui::ViewportBreadcrumbSegment {
                        label: ap.name.clone(),
                        node_id: ap_first_id,
                    });
                    segs.push(pv_viewport_egui::ViewportBreadcrumbSegment {
                        label: mc.name.clone(),
                        node_id: Some(mc.id),
                    });
                    // 鞍座面包屑清洗手填名旧端型尾缀并显示实际端型（防「鞍座1(固定)」实为滑动端）
                    let att_label = if let pv_model::AttachmentKind::Saddle { spec, .. } = &att.kind
                    {
                        pv_model::saddle_display_name(&att.name, spec.is_sliding)
                    } else {
                        att.name.clone()
                    };
                    segs.push(pv_viewport_egui::ViewportBreadcrumbSegment {
                        label: att_label,
                        node_id: Some(att.id),
                    });
                    if let Some((sub_id, _, sub_label)) = &app.ui.selected_sub_part
                        && *sub_id == att.id
                    {
                        segs.push(pv_viewport_egui::ViewportBreadcrumbSegment {
                            label: sub_label.clone(),
                            node_id: Some(att.id),
                        });
                    }
                    return segs;
                }
            }
        }
    } else if let Some(ap_idx) = app.ui.selected_assembly_idx
        && let Some(ap) = tab.doc.assemblies.get(ap_idx)
    {
        segs.push(pv_viewport_egui::ViewportBreadcrumbSegment {
            label: ap.name.clone(),
            node_id: ap.main_chain.first().map(|m| m.id),
        });
    } else if let Some(ap) = tab.doc.assemblies.first()
        && !ap.main_chain.is_empty()
    {
        segs.push(pv_viewport_egui::ViewportBreadcrumbSegment {
            label: ap.name.clone(),
            node_id: ap.main_chain.first().map(|m| m.id),
        });
    }
    segs
}

fn find_target_main_id(app: &mut PvStudioApp) -> Option<u64> {
    let active_ap = crate::dialogs::resolve_active_assembly_index(app);
    let tab = app.engine.current()?;
    if let Some(sel) = tab.selected_node {
        if tab.doc.find_main(sel).is_some() {
            return Some(sel);
        }
        // 选中附属件时回溯真实父主构件，防止跨装配点串位
        if let Some(parent) = tab
            .doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .find(|mc| mc.attachments.iter().any(|a| a.id == sel))
        {
            return Some(parent.id);
        }
    }
    let preferred_ap = tab
        .doc
        .assemblies
        .get(active_ap)
        .or_else(|| tab.doc.assemblies.first());
    let fallback = preferred_ap
        .and_then(|a| {
            a.main_chain
                .iter()
                .find(|m| matches!(m.kind, pv_model::MainComponentKind::Cylinder { .. }))
                .or_else(|| a.main_chain.first())
        })
        .or_else(|| {
            tab.doc
                .assemblies
                .iter()
                .flat_map(|a| a.main_chain.iter())
                .next()
        })
        .map(|m| m.id);
    if fallback.is_none() {
        app.engine.status_message = "请先至少添加一个主构件（如筒体），再挂载附属件".to_string();
    }
    fallback
}
