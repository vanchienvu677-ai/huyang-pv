//! 工作区主框架自由函数面板（状态栏、三栏分界、多文档标签、3D 视口与导引浮标）
//!
//! 所有函数仅借用最小必需子状态并向单帧 `Vec<UiAction>` 队列发射动作，
//! 避免界面层直接耦合完整的 `PvStudioApp`（架构解耦 Phase 2-1）。

use crate::app_state::{
    AgentBridgeState, DialogManager, IoCoordinator, UiAction, WorkspaceUiState,
};
use crate::inspector_panel::InspectorTab;
use eframe::egui;
use pv_engine::PvEngine;
use pv_ui_kit::theme;
use pv_viewport_egui::show_cad_viewport;
use std::path::PathBuf;
use std::sync::Arc;

/// 带 `(tab_uid, scene_revision)` 缓存的 DRC 门禁列表与错误数 `(err_count, Arc<Vec<ValidationIssue>>)`
pub fn cached_drc_issues(
    engine: &PvEngine,
    drc_bar_cache: &mut Option<(u64, u64, usize, Arc<Vec<pv_engine::ValidationIssue>>)>,
) -> (usize, Arc<Vec<pv_engine::ValidationIssue>>) {
    let Some(tab) = engine.current() else {
        return (0, Arc::new(Vec::new()));
    };
    let tab_uid = tab.tab_uid;
    let rev = tab.scene.revision;
    if let Some((uid, r, err, issues)) = drc_bar_cache
        && *uid == tab_uid
        && *r == rev
    {
        return (*err, Arc::clone(issues));
    }
    let drc_issues = Arc::new(tab.validate_engineering_gates());
    let err = drc_issues
        .iter()
        .filter(|i| i.severity == pv_engine::IssueSeverity::Error)
        .count();
    *drc_bar_cache = Some((tab_uid, rev, err, Arc::clone(&drc_issues)));
    (err, drc_issues)
}

/// 渲染底部状态栏（分级着色提示 + 打开导出目录 + 整机三态重量、TSG 21 划类、估价与 DRC）
pub fn show_status_bar_panel(
    ui: &mut egui::Ui,
    engine: &PvEngine,
    ui_state: &mut WorkspaceUiState,
    io: &IoCoordinator,
    actions: &mut Vec<UiAction>,
) {
    let (status_color, _) = WorkspaceUiState::classify_status_message(&engine.status_message);
    let export_dir_to_open: Option<PathBuf> = io.last_export_dir.clone();
    let (drc_err, drc_issues) = cached_drc_issues(engine, &mut ui_state.drc_bar_cache);
    let drc_cnt = drc_issues.len();

    let active_jobs = io.bg_pipeline.active_jobs();

    egui::Panel::bottom("ghpv_status_bar")
        .exact_size(27.0)
        .frame(
            egui::Frame::new()
                .fill(theme::SURFACE_TOP)
                .inner_margin(egui::Margin::symmetric(10, 2))
                .stroke(egui::Stroke::new(1.0, theme::BORDER_LIGHT)),
        )
        .show(ui, |ui| {
            let status_w = ui.available_width();
            ui.spacing_mut().button_padding = egui::vec2(6.0, 1.5);
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(tab) = engine.current() {
                    let s = &tab.scene.summary;
                    let quote_label = if let Some(q) = &tab.quote_cache {
                        let total_cny = q.columns.col14_display_cents();
                        if q.missing_tbd_fields.is_empty() {
                            format!("14 列含税总价：¥{total_cny:.2}")
                        } else {
                            format!(
                                "14 列含税总价：¥{total_cny:.2}（{} 项 TBD）",
                                q.missing_tbd_fields.len()
                            )
                        }
                    } else {
                        "14 列报价：待核算".to_string()
                    };
                    if drc_cnt == 0 {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("✓ DRC 合规")
                                        .size(theme::FONT_LABEL)
                                        .color(theme::SUCCESS),
                                )
                                .frame(false),
                            )
                            .on_hover_text("实时工程与制造门禁全部通过（点击查看详情）")
                            .clicked()
                        {
                            actions.push(UiAction::OpenDrcInspector);
                        }
                    } else {
                        let drc_col = if drc_err > 0 {
                            egui::Color32::from_rgb(206, 42, 42)
                        } else {
                            theme::WARN
                        };
                        if ui
                            .small_button(
                                egui::RichText::new(format!("⚠ DRC：{drc_cnt} 项告警"))
                                    .size(theme::FONT_LABEL)
                                    .strong()
                                    .color(drc_col),
                            )
                            .on_hover_text("点击展开右侧属性面板查看并一键定位/修复 DRC 门禁告警")
                            .clicked()
                        {
                            actions.push(UiAction::OpenDrcInspector);
                        }
                    }
                    ui.separator();
                    if ui
                        .small_button(egui::RichText::new("核算报价").size(theme::FONT_LABEL))
                        .on_hover_text("运行 14列报价与焊材定额核算")
                        .clicked()
                    {
                        actions.push(UiAction::ComputeQuote);
                    }
                    let quote_tip = quote_label.clone();
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(quote_label)
                                .size(theme::FONT_BODY)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        )
                        .truncate(),
                    )
                    .on_hover_text(quote_tip);
                    ui.separator();
                    let wt_txt = if status_w < 1220.0 {
                        format!("净重：{:.0} kg", s.dry_weight_kg)
                    } else {
                        format!(
                            "净重：{:.0} kg | 操作重：{:.0} kg | 试压重：{:.0} kg",
                            s.dry_weight_kg, s.operating_weight_kg, s.hydro_test_weight_kg
                        )
                    };
                    ui.label(
                        egui::RichText::new(wt_txt)
                            .size(theme::FONT_BODY)
                            .color(theme::TEXT_SECONDARY),
                    );
                    if status_w >= 1340.0 {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!(
                                "面数：{} | 实例管：{} | {}",
                                s.triangle_count, s.instance_count, s.tsg21_category
                            ))
                            .size(theme::FONT_LABEL)
                            .color(theme::TEXT_MUTED),
                        );
                    }
                }
                let rem_size = ui.available_size();
                if rem_size.x > 16.0 {
                    ui.allocate_ui_with_layout(
                        rem_size,
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            if let Some(dir) = &export_dir_to_open
                                && ui
                                    .small_button(
                                        egui::RichText::new("打开导出目录").size(theme::FONT_LABEL),
                                    )
                                    .on_hover_text(format!(
                                        "在系统文件管理器中打开 {}",
                                        dir.display()
                                    ))
                                    .clicked()
                            {
                                actions.push(UiAction::OpenDirectory(dir.clone()));
                            }
                            for job in &active_jobs {
                                egui::Frame::new()
                                    .fill(egui::Color32::from_rgb(232, 242, 255))
                                    .stroke(egui::Stroke::new(
                                        1.0,
                                        egui::Color32::from_rgb(147, 197, 253),
                                    ))
                                    .corner_radius(egui::CornerRadius::same(3))
                                    .inner_margin(egui::Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        let pct_txt = if job.progress_pct > 0 {
                                            format!("{}%", job.progress_pct)
                                        } else {
                                            format!("{}s", job.elapsed_secs)
                                        };
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "⏳ {} ({pct_txt})",
                                                job.label
                                            ))
                                            .size(theme::FONT_LABEL)
                                            .color(theme::ACCENT_DARK),
                                        );
                                        if ui
                                            .small_button(
                                                egui::RichText::new("×")
                                                    .size(theme::FONT_LABEL)
                                                    .color(egui::Color32::from_rgb(185, 28, 28)),
                                            )
                                            .on_hover_text(format!(
                                                "取消后台任务：{}",
                                                job.kind.display_name()
                                            ))
                                            .clicked()
                                        {
                                            actions.push(UiAction::CancelBackgroundJob(job.kind));
                                        }
                                    });
                            }
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&engine.status_message)
                                        .size(theme::FONT_BODY)
                                        .color(status_color),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&engine.status_message);
                        },
                    );
                }
            });
        });
}

/// 渲染中央主区：多文档标签页条 + 原生 wgpu 3D 视口 + AI 协同徽标 + 空白引导卡片
pub fn show_central_workspace_panel(
    ui: &mut egui::Ui,
    engine: &mut PvEngine,
    ui_state: &mut WorkspaceUiState,
    dialogs: &DialogManager,
    agent: &AgentBridgeState,
    central_rect: egui::Rect,
    actions: &mut Vec<UiAction>,
) {
    let ctx = ui.ctx().clone();
    ui.painter()
        .rect_filled(central_rect, 0.0, theme::SURFACE_TOP);
    let mut central_child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("ghpv_central_manual")
            .max_rect(central_rect),
    );
    central_child.set_clip_rect(central_rect);
    egui::Frame::new()
        .fill(theme::SURFACE_TOP)
        .show(&mut central_child, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.expand_to_include_rect(central_rect);
            show_document_tab_bar(ui, engine, ui_state, actions);
            show_standard_snapshot_banner(ui, engine, actions);

            let events = if let Some(tab) = engine.current_mut() {
                let scene_arc = Arc::clone(&tab.scene);
                let progress = tab.doc.workshop_progress();
                let work_mode = tab.doc.work_mode;
                let selected = tab.selected_node;
                show_cad_viewport(
                    ui,
                    scene_arc,
                    &mut tab.viewport,
                    work_mode,
                    selected,
                    progress,
                    &tab.doc.notes,
                )
            } else {
                Default::default()
            };

            collect_viewport_actions(&events, actions);

            if agent.agent_activity.should_show_badge() {
                show_ai_activity_badge(&ctx, central_rect, agent, actions);
            }

            let is_empty_doc = engine
                .current()
                .is_some_and(|t| t.doc.assemblies.iter().all(|a| a.main_chain.is_empty()));
            if is_empty_doc
                && dialogs.active_dialog.is_none()
                && dialogs.project_dialog.is_none()
                && !dialogs.show_palette
            {
                show_empty_doc_onboarding(&ctx, central_rect, actions);
            }
        });
}

/// 顶部标准快照差异轻量提示条（第 2C-B 批：只读提示，绝不擅自重算改数）
///
/// 打开历史工程且其标准快照与当前程序存在差异时展示一行提示：
/// 默认保持工程原口径不变，仅提供「应用最新标准并锁定」的显式操作入口。
fn show_standard_snapshot_banner(
    ui: &mut egui::Ui,
    engine: &PvEngine,
    actions: &mut Vec<UiAction>,
) {
    let Some(notice) = engine.current_standard_upgrade_notice() else {
        return;
    };
    if !notice.has_diff {
        return;
    }
    let lock_hint = if notice.locked {
        "已锁定原口径"
    } else {
        "未锁定"
    };
    let domains = notice.changed_domains.join("；");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(egui::RichText::new("⚠").color(theme::WARN).small());
        ui.label(
            egui::RichText::new(format!(
                "标准快照差异：{domains}（{lock_hint}，未自动重算改数）"
            ))
            .small()
            .color(theme::TEXT_SECONDARY),
        );
        if ui
            .small_button("应用最新标准并锁定")
            .on_hover_text("仅更新标准目录与公式锁定指纹，不改动任何模型数值")
            .clicked()
        {
            actions.push(UiAction::ApplyLatestStandardsSnapshot);
        }
    });
    ui.separator();
}

fn show_document_tab_bar(
    ui: &mut egui::Ui,
    engine: &PvEngine,
    ui_state: &WorkspaceUiState,
    actions: &mut Vec<UiAction>,
) {
    let mut active_doc_rect: Option<egui::Rect> = None;
    let doc_bar = egui::Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(egui::Margin {
            left: 6,
            right: 6,
            top: 2,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(24.0);
            ui.horizontal(|ui| {
                if !ui_state.show_tree_panel
                    && ui
                        .small_button("» 元件树")
                        .on_hover_text("展开左侧元件树面板")
                        .clicked()
                {
                    actions.push(UiAction::ShowTreePanel(true));
                }

                let total_tabs = engine.tabs.len();
                let active_uid = engine.current().map_or(0, |t| t.tab_uid);
                let last_scrolled_id = egui::Id::NULL.with("pv_doc_tabs_last_uid");
                let last_scrolled_uid = ui
                    .ctx()
                    .data_mut(|d| d.get_temp::<u64>(last_scrolled_id))
                    .unwrap_or(0);
                let should_scroll_active = last_scrolled_uid != active_uid;
                if should_scroll_active {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(last_scrolled_id, active_uid));
                }
                let right_reserve = if total_tabs > 1 { 56.0 } else { 12.0 }
                    + if ui_state.show_inspector_panel {
                        0.0
                    } else {
                        64.0
                    };
                let scroll_max_w = (ui.available_width() - right_reserve).max(120.0);
                egui::ScrollArea::horizontal()
                    .id_salt("doc_tabs_scroll")
                    .max_width(scroll_max_w)
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (i, tab) in engine.tabs.iter().enumerate() {
                                let active = i == engine.active_tab;
                                let frame_fill = if active {
                                    theme::SURFACE_WHITE
                                } else {
                                    egui::Color32::from_rgb(230, 236, 244)
                                };
                                let frame_stroke = if active {
                                    egui::Stroke::new(1.0, theme::BORDER_LIGHT)
                                } else {
                                    egui::Stroke::new(0.6, theme::BORDER_SUBTLE)
                                };
                                let tab_resp = egui::Frame::new()
                                    .fill(frame_fill)
                                    .stroke(frame_stroke)
                                    .corner_radius(egui::CornerRadius {
                                        nw: 3,
                                        ne: 3,
                                        sw: 0,
                                        se: 0,
                                    })
                                    .inner_margin(egui::Margin::symmetric(9, 3))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let title =
                                                if tab.doc.dirty && !tab.doc.title.ends_with('*') {
                                                    format!("{}*", tab.doc.title)
                                                } else {
                                                    tab.doc.title.clone()
                                                };
                                            let color = if active {
                                                theme::ACCENT_DARK
                                            } else {
                                                theme::TEXT_SECONDARY
                                            };
                                            let full_title = title.clone();
                                            let text_w = ui
                                                .painter()
                                                .layout_no_wrap(
                                                    title.clone(),
                                                    egui::FontId::proportional(11.8),
                                                    color,
                                                )
                                                .size()
                                                .x;
                                            let lbl = ui
                                                .add_sized(
                                                    [text_w.min(180.0), 18.0],
                                                    egui::Label::new(
                                                        egui::RichText::new(title)
                                                            .size(11.8)
                                                            .color(color),
                                                    )
                                                    .truncate()
                                                    .sense(egui::Sense::click()),
                                                )
                                                .on_hover_text(full_title);
                                            if lbl.clicked() {
                                                actions.push(UiAction::SwitchTab(i));
                                            }
                                            if total_tabs > 1
                                                && ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("×")
                                                                .size(theme::FONT_TITLE)
                                                                .color(theme::TEXT_MUTED),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                            {
                                                actions.push(UiAction::RequestCloseTab(i));
                                            }
                                        });
                                    });
                                if active {
                                    if should_scroll_active {
                                        tab_resp.response.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    let r = tab_resp.response.rect;
                                    active_doc_rect = Some(r);
                                    ui.painter().line_segment(
                                        [
                                            egui::pos2(r.left() + 1.0, r.top() + 1.0),
                                            egui::pos2(r.right() - 1.0, r.top() + 1.0),
                                        ],
                                        egui::Stroke::new(2.0, theme::ACCENT_BLUE),
                                    );
                                }
                            }
                            if ui
                                .button(egui::RichText::new("＋").size(theme::FONT_TITLE))
                                .on_hover_text(format!(
                                    "新建空白设备文档 ({})",
                                    pv_engine::SHORTCUT_NEW
                                ))
                                .clicked()
                            {
                                actions.push(UiAction::NewEmptyDocument);
                            }
                        });
                    });
                if total_tabs > 1 {
                    ui.menu_button(
                        egui::RichText::new(format!("▼ {total_tabs}"))
                            .size(10.8)
                            .color(theme::TEXT_SECONDARY),
                        |ui| {
                            for (i, tab) in engine.tabs.iter().enumerate() {
                                let active = i == engine.active_tab;
                                let dirty_mark = if tab.doc.dirty && !tab.doc.title.ends_with('*') {
                                    "*"
                                } else {
                                    ""
                                };
                                let prefix = if active { "· " } else { "  " };
                                let label = format!("{prefix}{}{dirty_mark}", tab.doc.title);
                                if ui.selectable_label(active, label).clicked() {
                                    actions.push(UiAction::SwitchTab(i));
                                    ui.close();
                                }
                            }
                        },
                    )
                    .response
                    .on_hover_text("展开全部已打开文档并快速切换");
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !ui_state.show_inspector_panel
                        && ui
                            .small_button("属性 «")
                            .on_hover_text("展开右侧属性与数据面板")
                            .clicked()
                    {
                        actions.push(UiAction::ShowInspectorPanel(true));
                    }
                    let hint_avail = ui.available_width();
                    if let Some(tab) = engine.current() {
                        let (hint_text, hint_color) = if tab.viewport.measure_mode {
                            if tab.viewport.pending_measure_start.is_some() {
                                (
                                    "测量模式: 请点击第 2 个表面测点 (1/2)".to_string(),
                                    egui::Color32::from_rgb(185, 28, 28),
                                )
                            } else if let Some(last) = tab.viewport.measurements.last() {
                                (
                                    format!(
                                        "测量结果: {:.1} mm（继续点击重测）",
                                        last.distance_mm()
                                    ),
                                    egui::Color32::from_rgb(185, 28, 28),
                                )
                            } else {
                                (
                                    "测量模式: 请在模型上依次点击两点 (0/2)".to_string(),
                                    egui::Color32::from_rgb(185, 28, 28),
                                )
                            }
                        } else if tab.viewport.explode_factor > 0.01 {
                            (
                                format!(
                                    "爆炸视图 {:.0}% · 左键旋转 · 滚轮缩放 · 双击编辑",
                                    tab.viewport.explode_factor * 100.0
                                ),
                                theme::ACCENT_DARK,
                            )
                        } else if hint_avail >= 260.0 {
                            (
                                "左键旋转 · 滚轮缩放 · 中键平移 · 单击选中 · 双击编辑".to_string(),
                                theme::TEXT_MUTED,
                            )
                        } else if hint_avail >= 130.0 {
                            ("左键旋转 · 滚轮缩放".to_string(), theme::TEXT_MUTED)
                        } else {
                            (String::new(), theme::TEXT_MUTED)
                        };
                        if !hint_text.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(hint_text).size(10.3).color(hint_color),
                                )
                                .truncate(),
                            );
                        }
                    }
                });
            });
        });
    ui.painter().line_segment(
        [
            doc_bar.response.rect.left_bottom(),
            doc_bar.response.rect.right_bottom(),
        ],
        egui::Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    if let Some(r) = active_doc_rect {
        let y = doc_bar.response.rect.bottom();
        ui.painter().line_segment(
            [
                egui::pos2(r.left() + 1.0, y),
                egui::pos2(r.right() - 1.0, y),
            ],
            egui::Stroke::new(2.0, theme::SURFACE_WHITE),
        );
    }
}

fn collect_viewport_actions(
    events: &pv_viewport_egui::ViewportEvents,
    actions: &mut Vec<UiAction>,
) {
    if let Some(picked) = events.picked_node {
        actions.push(UiAction::SetContextMenu(None));
        if picked >= pv_kernel::REFERENCE_NODE_ID_BASE {
            actions.push(UiAction::SetStatusMessage(
                "已点选只读参考底模（不计入设备重量与 BOM，可在 视图 菜单中显隐、清空或调整位姿）"
                    .to_string(),
            ));
        } else {
            actions.push(UiAction::SelectNode(picked));
        }
    } else if events.clear_selection {
        actions.push(UiAction::ClearSelection);
    }
    if events.double_clicked_node.is_some() {
        actions.push(UiAction::SetContextMenu(None));
        actions.push(UiAction::OpenEditSelected);
    }
    if let Some(menu) = events.context_menu {
        actions.push(UiAction::SetContextMenu(Some(menu)));
    }
    if let Some(toast) = &events.measure_toast {
        actions.push(UiAction::SetStatusMessage(toast.clone()));
    }
    if events.home_clicked {
        actions.push(UiAction::ApplyStandardView(
            pv_viewport::StandardView::Isometric,
        ));
        actions.push(UiAction::FitView);
    } else if let Some(sv) = events.view_cube_clicked {
        actions.push(UiAction::ApplyStandardView(sv));
    }
    if events.fit_clicked {
        actions.push(UiAction::FitView);
    }
    if events.open_tri_clip {
        actions.push(UiAction::OpenClipDrawer);
    }
    if events.show_all_clicked {
        actions.push(UiAction::ShowAllParts);
    }
}

fn show_ai_activity_badge(
    ctx: &egui::Context,
    central_rect: egui::Rect,
    agent: &AgentBridgeState,
    actions: &mut Vec<UiAction>,
) {
    let badge_pos = central_rect.right_top() + egui::vec2(-248.0, 118.0);
    #[allow(deprecated)]
    egui::Area::new(egui::Id::new("pvstudio_ai_activity_badge"))
        .fixed_pos(badge_pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(255, 255, 255, 236))
                .stroke(egui::Stroke::new(
                    1.0,
                    if agent.agent_activity.is_busy {
                        theme::ACCENT_BLUE
                    } else {
                        theme::WORKSHOP_GREEN
                    },
                ))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_max_width(236.0);
                    ui.horizontal(|ui| {
                        if agent.agent_activity.is_busy {
                            ui.spinner();
                        } else {
                            ui.label(
                                egui::RichText::new("●")
                                    .size(10.0)
                                    .color(theme::WORKSHOP_GREEN),
                            );
                        }
                        let title = if agent.agent_activity.last_tool.is_empty() {
                            "AI 协同已就绪".to_string()
                        } else {
                            format!("AI 协同 · {}", agent.agent_activity.last_tool)
                        };
                        ui.label(
                            egui::RichText::new(title)
                                .size(theme::FONT_CAPTION)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("×")
                                            .size(10.0)
                                            .color(theme::TEXT_MUTED),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("隐藏 AI 协同徽标（可在 AI 面板设置中重新开启）")
                                .clicked()
                            {
                                actions.push(UiAction::HideAgentBadge);
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("撤销")
                                            .size(9.8)
                                            .color(theme::ACCENT_BLUE),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("一键撤销最近一次 AI 模型改动")
                                .clicked()
                            {
                                actions.push(UiAction::UndoAgentActivity);
                            }
                        });
                    });
                    if !agent.agent_activity.last_summary.is_empty() {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&agent.agent_activity.last_summary)
                                    .size(9.8)
                                    .color(theme::TEXT_SECONDARY),
                            )
                            .truncate(),
                        );
                    }
                });
        });
}

fn show_empty_doc_onboarding(
    ctx: &egui::Context,
    central_rect: egui::Rect,
    actions: &mut Vec<UiAction>,
) {
    let center_pos = central_rect.center() - egui::vec2(190.0, 56.0);
    #[allow(deprecated)]
    egui::Area::new(egui::Id::new("pvstudio_empty_doc_onboarding"))
        .fixed_pos(center_pos)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(255, 255, 255, 232))
                .stroke(egui::Stroke::new(1.0, theme::BORDER_LIGHT))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(18, 14))
                .show(ui, |ui| {
                    ui.set_width(350.0);
                    ui.label(
                        egui::RichText::new("当前为空白设备文档")
                            .size(13.5)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "可通过整机向导快速建机、添加首节筒体，或直接拖入 .pvdoc / .ghpv / .sc 模型文件。",
                        )
                        .size(theme::FONT_BODY)
                        .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("快速向导建机").clicked() {
                            actions.push(UiAction::TriggerRegisteredCommand(
                                "model.wizard".to_string(),
                            ));
                        }
                        if ui.button("添加首节筒体").clicked() {
                            actions.push(UiAction::TriggerRegisteredCommand(
                                "model.add_cylinder".to_string(),
                            ));
                        }
                        if ui.button("打开 / 导入模型").clicked() {
                            actions.push(UiAction::TriggerNativeOpenProject);
                        }
                    });
                });
        });
}

/// 三栏布局与拖拽手柄共用的宽度约束，避免「拖到 520、渲染却按 400」的松手回弹。
const TREE_W_MIN: f32 = 180.0;
const TREE_W_MAX: f32 = 380.0;
const INSP_W_MIN: f32 = 240.0;
const INSP_W_MAX: f32 = 520.0;

/// 在左右分界拖拽手柄处采集调宽动作，并计算三栏矩形布局
pub fn compute_three_column_layout(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    ui_state: &WorkspaceUiState,
    actions: &mut Vec<UiAction>,
) -> (egui::Rect, egui::Rect, egui::Rect) {
    let avail = ui.available_rect_before_wrap();
    let max_side = (avail.width() * 0.36).max(260.0);
    let tree_max = TREE_W_MAX.min(max_side);
    let insp_max = INSP_W_MAX.min(max_side);
    let tree_w = if ui_state.show_tree_panel {
        ui_state.tree_panel_width.clamp(TREE_W_MIN, tree_max)
    } else {
        0.0
    };
    let insp_base = ui_state.inspector_panel_width;
    let insp_w = if ui_state.show_inspector_panel {
        insp_base.clamp(INSP_W_MIN, insp_max)
    } else {
        0.0
    };
    let tree_rect = egui::Rect::from_min_max(
        avail.left_top(),
        egui::pos2(avail.left() + tree_w, avail.bottom()),
    );
    let insp_rect = egui::Rect::from_min_max(
        egui::pos2(avail.right() - insp_w, avail.top()),
        avail.right_bottom(),
    );
    let central_rect = egui::Rect::from_min_max(
        egui::pos2(avail.left() + tree_w, avail.top()),
        egui::pos2(avail.right() - insp_w, avail.bottom()),
    );

    if ui_state.show_tree_panel {
        let sep_rect = egui::Rect::from_min_max(
            egui::pos2(tree_rect.right() - 3.0, tree_rect.top()),
            egui::pos2(tree_rect.right() + 3.0, tree_rect.bottom()),
        );
        let sep_resp = ui.interact(
            sep_rect,
            egui::Id::unique("pv_tree_resize_handle"),
            egui::Sense::drag(),
        );
        if sep_resp.hovered() || sep_resp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if sep_resp.dragged() {
            actions.push(UiAction::ResizeTreePanel(
                (ui_state.tree_panel_width + sep_resp.drag_delta().x).clamp(TREE_W_MIN, tree_max),
            ));
        }
    }
    if ui_state.show_inspector_panel {
        let sep_rect = egui::Rect::from_min_max(
            egui::pos2(insp_rect.left() - 3.0, insp_rect.top()),
            egui::pos2(insp_rect.left() + 3.0, insp_rect.bottom()),
        );
        let sep_resp = ui.interact(
            sep_rect,
            egui::Id::unique("pv_inspector_resize_handle"),
            egui::Sense::drag(),
        );
        if sep_resp.hovered() || sep_resp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if sep_resp.dragged() {
            actions.push(UiAction::ResizeInspectorPanel(
                (insp_base - sep_resp.drag_delta().x).clamp(INSP_W_MIN, insp_max),
            ));
        }
    }

    let _ = InspectorTab::Properties;
    (tree_rect, insp_rect, central_rect)
}
