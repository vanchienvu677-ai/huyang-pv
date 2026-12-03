//! 左侧结构树面板底部「建模步骤时间线」可折叠抽屉
//!
//! 展示当前文档的 `operation_history()` 操作流水（序号、`[AI]`/`[手工]` 来源、操作摘要），
//! 支持点击条目定位高亮关联构件，以及点击回退至指定步骤之前（受审图只读闸口保护）。

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::NodeId;
use pv_ui_kit::theme;

/// 在结构树面板底部渲染可折叠「建模步骤 (N)」时间线抽屉
pub(super) fn render_history_drawer(app: &mut PvStudioApp, ui: &mut Ui) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let history_items: Vec<pv_engine::OperationHistoryEntry> =
        tab.operation_history().cloned().collect();
    let redo_count = tab.redo_depth();
    let count = history_items.len();

    ui.separator();
    let header_title = if redo_count > 0 {
        format!("建模步骤 ({count} · 可重做 {redo_count})")
    } else {
        format!("建模步骤 ({count})")
    };

    let mut select_node: Option<NodeId> = None;
    let mut undo_count_req: usize = 0;
    let mut redo_req = false;

    egui::CollapsingHeader::new(
        RichText::new(header_title)
            .size(10.8)
            .strong()
            .color(theme::TEXT_PRIMARY),
    )
    .id_salt("pv_tree_history_timeline_drawer")
    .default_open(false)
    .show(ui, |ui| {
        if history_items.is_empty() && redo_count == 0 {
            ui.label(
                RichText::new("暂无建模历史记录（编辑或 AI 操作后将在此展示时间线）")
                    .size(9.8)
                    .color(theme::TEXT_MUTED),
            );
            return;
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("按时间倒序 · 点击可高亮或回退")
                    .size(9.5)
                    .color(theme::TEXT_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if redo_count > 0 && ui.small_button("重做").clicked() {
                    redo_req = true;
                }
            });
        });

        let total_entries = history_items.len();
        ScrollArea::vertical()
            .id_salt("pv_history_timeline_scroll")
            .max_height(148.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (rev_idx, entry) in history_items.iter().rev().enumerate() {
                    let is_latest = rev_idx == 0;
                    let is_ai = entry.source == "AI";
                    let badge_bg = if is_ai {
                        Color32::from_rgb(230, 240, 255)
                    } else {
                        theme::SURFACE_SUBHEADER
                    };
                    let badge_fg = if is_ai {
                        theme::ACCENT_BLUE
                    } else {
                        theme::TEXT_SECONDARY
                    };
                    let steps_to_rollback = rev_idx + 1;

                    Frame::new()
                        .fill(if is_latest {
                            theme::HOVER_FILL
                        } else {
                            theme::SURFACE_WHITE
                        })
                        .stroke(Stroke::new(0.6, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(6, 3))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                Frame::new()
                                    .fill(badge_bg)
                                    .corner_radius(CornerRadius::same(2))
                                    .inner_margin(Margin::symmetric(4, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(&entry.source)
                                                .size(9.2)
                                                .strong()
                                                .color(badge_fg),
                                        );
                                    });
                                let title_resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "#{} {}",
                                                entry.seq, entry.label
                                            ))
                                            .size(10.2)
                                            .strong(),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_text(&entry.summary);
                                if title_resp.clicked()
                                    && let Some(nid) = entry.touched_node
                                {
                                    select_node = Some(nid);
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let rollback_lbl = if is_latest {
                                            "撤销".to_string()
                                        } else {
                                            format!("回退{steps_to_rollback}步")
                                        };
                                        if ui
                                            .small_button(RichText::new(rollback_lbl).size(9.5))
                                            .on_hover_text(format!(
                                                "回退至「{}」之前的状态（保留共 {} 步前史）",
                                                entry.label,
                                                total_entries.saturating_sub(steps_to_rollback)
                                            ))
                                            .clicked()
                                        {
                                            undo_count_req = steps_to_rollback;
                                        }
                                    },
                                );
                            });
                            ui.label(
                                RichText::new(&entry.summary)
                                    .size(9.5)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                }
            });
    });

    if let Some(nid) = select_node
        && let Some(tab) = app.engine.current_mut()
    {
        tab.selected_node = Some(nid);
        app.ui.selected_assembly_idx = None;
        app.engine.fit_selected_node();
    }
    if undo_count_req > 0 && app.can_mutate_geometry("时间线回退建模步骤") {
        for _ in 0..undo_count_req {
            if !app.dispatch_core_command(EngineCommand::Undo) {
                break;
            }
        }
    } else if redo_req && app.can_mutate_geometry("时间线重做建模步骤") {
        app.dispatch_core_command(EngineCommand::Redo);
    }
}
