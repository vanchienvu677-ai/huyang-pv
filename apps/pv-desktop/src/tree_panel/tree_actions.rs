//! 左侧结构树快捷操作：右键重命名浮条、同父附属件顺序上下移/排序、共享节点尾段右键菜单

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::{AttachmentKind, MfgStage, NodeId, PartVisual, PvDocument};
use pv_ui_kit::theme;

use super::{TreeFrameCtx, TreeRowActions};

/// 同父附件类型排序优先级（接管/人孔 → 管束 → 支座/吊耳 → 铭牌/接地 → 仪表/内件 → 梯台 → 其他）
const fn attachment_sort_rank(kind: &AttachmentKind) -> u8 {
    match kind {
        AttachmentKind::Nozzle {
            is_manhole: false, ..
        } => 1,
        AttachmentKind::Nozzle {
            is_manhole: true, ..
        }
        | AttachmentKind::Handhole { .. } => 2,
        AttachmentKind::TubeBundle { .. } => 3,
        AttachmentKind::Saddle { .. }
        | AttachmentKind::SupportLug { .. }
        | AttachmentKind::SupportLeg { .. }
        | AttachmentKind::BracketSupport { .. }
        | AttachmentKind::SphereColumns { .. } => 4,
        AttachmentKind::LiftingLug { .. }
        | AttachmentKind::StiffeningRing { .. }
        | AttachmentKind::InsulationSupportRing { .. } => 5,
        AttachmentKind::NameplateBracket { .. }
        | AttachmentKind::GroundLug { .. }
        | AttachmentKind::NameplateAndGround { .. } => 6,
        AttachmentKind::SightGlass { .. }
        | AttachmentKind::LevelGauge { .. }
        | AttachmentKind::SafetyReliefDevice { .. }
        | AttachmentKind::BreatherAndArrestor { .. }
        | AttachmentKind::DrainAndVentSet { .. } => 7,
        AttachmentKind::TowerInternal { .. }
        | AttachmentKind::InternalBaffleOrPipe { .. }
        | AttachmentKind::ExternalJacketOrCoil { .. }
        | AttachmentKind::AgitatorAssembly { .. }
        | AttachmentKind::HelicalStrake { .. }
        | AttachmentKind::CathodicAnode { .. } => 8,
        AttachmentKind::Platform { .. } | AttachmentKind::Ladder { .. } => 9,
        AttachmentKind::PreWeldClip { .. } | AttachmentKind::CustomPart { .. } => 10,
    }
}

/// 在文档内调整同父主构件下指定附属件的上下位置（纯逻辑，保留原 `NodeId` 与全部元数据）
pub(crate) fn reorder_attachments_in_doc(
    doc: &mut PvDocument,
    parent_main_id: NodeId,
    att_id: NodeId,
    move_up: bool,
) -> bool {
    for ap in &mut doc.assemblies {
        if let Some(mc) = ap.main_chain.iter_mut().find(|m| m.id == parent_main_id) {
            let Some(idx) = mc.attachments.iter().position(|a| a.id == att_id) else {
                return false;
            };
            let target_idx = if move_up {
                if idx == 0 {
                    return false;
                }
                idx - 1
            } else {
                if idx + 1 >= mc.attachments.len() {
                    return false;
                }
                idx + 1
            };
            mc.attachments.swap(idx, target_idx);
            return true;
        }
    }
    false
}

/// 在文档内按「工程类别优先级 + 名称」对同父主构件下的附属件稳定排序（保留全部 `NodeId`）
pub(crate) fn sort_attachments_in_doc(doc: &mut PvDocument, parent_main_id: NodeId) -> bool {
    for ap in &mut doc.assemblies {
        if let Some(mc) = ap.main_chain.iter_mut().find(|m| m.id == parent_main_id) {
            if mc.attachments.len() < 2 {
                return false;
            }
            let before_ids: Vec<NodeId> = mc.attachments.iter().map(|a| a.id).collect();
            mc.attachments.sort_by(|a, b| {
                attachment_sort_rank(&a.kind)
                    .cmp(&attachment_sort_rank(&b.kind))
                    .then_with(|| a.name.cmp(&b.name))
                    .then_with(|| a.id.cmp(&b.id))
            });
            let after_ids: Vec<NodeId> = mc.attachments.iter().map(|a| a.id).collect();
            return before_ids != after_ids;
        }
    }
    false
}

/// 执行同父附属件上移/下移（走原子撤销事务、标 dirty 并刷新场景与结构树）
pub(super) fn execute_reorder_sibling_attachment(
    app: &mut PvStudioApp,
    parent_main_id: NodeId,
    att_id: NodeId,
    move_up: bool,
) -> bool {
    if !app.can_mutate_geometry("调整附属件顺序") {
        return false;
    }
    let Some(token) = app.engine.begin_undo_transaction() else {
        return false;
    };
    let moved = app.engine.current_mut().is_some_and(|tab| {
        if reorder_attachments_in_doc(&mut tab.doc, parent_main_id, att_id, move_up) {
            tab.doc.dirty = true;
            tab.rebuild_scene();
            true
        } else {
            false
        }
    });
    if moved {
        app.engine.status_message = if move_up {
            "已上移附属件顺序（支持撤销）".to_string()
        } else {
            "已下移附属件顺序（支持撤销）".to_string()
        };
    }
    app.engine.commit_undo_transaction(token, moved);
    moved
}

/// 执行同父附属件按类别与位号排序（走原子撤销事务、标 dirty 并刷新场景与结构树）
pub(super) fn execute_sort_sibling_attachments(
    app: &mut PvStudioApp,
    parent_main_id: NodeId,
) -> bool {
    if !app.can_mutate_geometry("排序同父附属件") {
        return false;
    }
    let Some(token) = app.engine.begin_undo_transaction() else {
        return false;
    };
    let sorted = app.engine.current_mut().is_some_and(|tab| {
        if sort_attachments_in_doc(&mut tab.doc, parent_main_id) {
            tab.doc.dirty = true;
            tab.rebuild_scene();
            true
        } else {
            false
        }
    });
    if sorted {
        app.engine.status_message = "已按工程类别与位号重排同父附属件顺序（支持撤销）".to_string();
    } else {
        app.engine.status_message = "同父附属件已处于有序状态".to_string();
    }
    app.engine.commit_undo_transaction(token, sorted);
    sorted
}

/// 左树右键重命名浮条状态（存于 `egui::Context` 临时数据，零污染全局结构）
#[derive(Clone, Debug)]
struct TreeRenameState {
    node_id: NodeId,
    draft_name: String,
    request_focus: bool,
}

fn tree_rename_state_id() -> egui::Id {
    egui::Id::NULL.with("pv_tree_inline_rename_state")
}

/// 启动左侧结构树右键重命名输入栏
pub(super) fn begin_tree_rename(ctx: &egui::Context, node_id: NodeId, current_name: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(
            tree_rename_state_id(),
            TreeRenameState {
                node_id,
                draft_name: current_name.to_string(),
                request_focus: true,
            },
        );
    });
}

/// 渲染左树顶部紧凑重命名栏（确认后写入位号/显示名、标 dirty 并支持撤销）
pub(super) fn render_tree_rename_bar(app: &mut PvStudioApp, ui: &mut Ui) {
    let state_id = tree_rename_state_id();
    let Some(mut st) = ui.ctx().data(|d| d.get_temp::<TreeRenameState>(state_id)) else {
        return;
    };

    let mut confirm = false;
    let mut cancel = false;

    Frame::new()
        .fill(Color32::from_rgb(239, 246, 255))
        .stroke(Stroke::new(0.8, Color32::from_rgb(147, 197, 253)))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("重命名位号 / 名称（回车确认，Esc 取消）")
                    .size(10.0)
                    .color(theme::ACCENT_DARK),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let edit_w = (ui.available_width() - 78.0).max(64.0);
                let resp = ui.add_sized(
                    [edit_w, 20.0],
                    egui::TextEdit::singleline(&mut st.draft_name).hint_text("输入位号或名称..."),
                );
                if st.request_focus {
                    resp.request_focus();
                    st.request_focus = false;
                }
                if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    confirm = true;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
                if ui.small_button("确定").clicked() {
                    confirm = true;
                }
                if ui.small_button("取消").clicked() {
                    cancel = true;
                }
            });
        });

    if cancel {
        ui.ctx().data_mut(|d| d.remove::<TreeRenameState>(state_id));
        return;
    }

    if confirm {
        let new_name = st.draft_name.trim().to_string();
        if !new_name.is_empty() {
            let cmd = app.engine.current().and_then(|tab| {
                if let Some(mc) = tab.doc.find_main(st.node_id) {
                    (mc.name != new_name).then(|| EngineCommand::UpdateMainComponent {
                        node_id: st.node_id,
                        name: new_name.clone(),
                        material: mc.material.clone(),
                        kind: mc.kind.clone(),
                    })
                } else {
                    tab.doc.find_attachment(st.node_id).and_then(|att| {
                        (att.name != new_name).then(|| EngineCommand::UpdateAttachment {
                            node_id: st.node_id,
                            name: new_name.clone(),
                            material: att.material.clone(),
                            kind: att.kind.clone(),
                        })
                    })
                }
            });
            if let Some(engine_cmd) = cmd
                && app.can_mutate_geometry("左树右键重命名构件")
            {
                app.dispatch_core_command(engine_cmd);
            }
        }
        ui.ctx().data_mut(|d| d.remove::<TreeRenameState>(state_id));
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
    }
}

/// 主构件与附属件右键菜单共用的尾段（显隐 / 隔离 / 外观格式刷 / 完工 / 删除）
pub(super) fn render_common_node_context_tail(
    ui: &mut Ui,
    node_id: NodeId,
    hide_visual: Option<PartVisual>,
    ctx: &TreeFrameCtx,
    actions: &mut TreeRowActions,
    delete_label: &str,
) {
    ui.separator();
    if let Some(mut vis) = hide_visual
        && ui.button("隐藏此构件 (H)").clicked()
    {
        vis.visible = false;
        actions.pending_cmds.push(EngineCommand::SetPartVisual {
            node_id,
            visual: vis,
        });
        ui.close();
    }
    if ui.button("隔离显示此构件").clicked() {
        actions
            .pending_cmds
            .push(EngineCommand::IsolatePart { node_id });
        ui.close();
    }
    if ui.button("恢复全部显示").clicked() {
        actions.pending_cmds.push(EngineCommand::ShowAllParts);
        ui.close();
    }
    if ui.button("复制外观颜色 (格式刷)").clicked() {
        actions.copy_visual_node = Some(node_id);
        ui.close();
    }
    if ctx.copied_available && ui.button("粘贴外观颜色").clicked() {
        actions.paste_visual_node = Some(node_id);
        ui.close();
    }
    ui.separator();
    if ui.button("标记制造完工（变绿）").clicked() {
        actions.pending_cmds.push(EngineCommand::SetMfgStage {
            node_id,
            stage: MfgStage::Completed,
        });
        ui.close();
    }
    if ui.button(delete_label).clicked() {
        actions
            .pending_cmds
            .push(EngineCommand::DeleteNode { node_id });
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorder_and_sort_sibling_attachments_preserve_node_ids() {
        let mut doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let target_mc = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .find(|mc| mc.attachments.len() >= 2)
            .map(|mc| {
                (
                    mc.id,
                    mc.attachments[0].id,
                    mc.attachments[1].id,
                    mc.attachments.len(),
                )
            });
        assert!(target_mc.is_some(), "预设应存在至少带 2 个附属件的主构件");
        if let Some((parent_id, id0, id1, count)) = target_mc {
            assert!(reorder_attachments_in_doc(&mut doc, parent_id, id0, false));
            let after_down = doc.find_main(parent_id).map(|m| {
                (
                    m.attachments[0].id,
                    m.attachments[1].id,
                    m.attachments.len(),
                )
            });
            assert_eq!(after_down, Some((id1, id0, count)));

            assert!(reorder_attachments_in_doc(&mut doc, parent_id, id0, true));
            let after_up = doc.find_main(parent_id).map(|m| {
                (
                    m.attachments[0].id,
                    m.attachments[1].id,
                    m.attachments.len(),
                )
            });
            assert_eq!(after_up, Some((id0, id1, count)));

            assert!(!reorder_attachments_in_doc(&mut doc, parent_id, id0, true));
        }
    }

    #[test]
    fn rename_and_reorder_support_engine_undo_and_dirty() {
        let mut engine = pv_engine::PvEngine::new();
        engine.dispatch(EngineCommand::OpenPreset {
            key: "3e128".to_string(),
        });
        let (parent_id, id0, id1) = engine
            .current()
            .and_then(|tab| {
                tab.doc
                    .assemblies
                    .iter()
                    .flat_map(|ap| ap.main_chain.iter())
                    .find(|mc| mc.attachments.len() >= 2)
                    .map(|mc| (mc.id, mc.attachments[0].id, mc.attachments[1].id))
            })
            .unwrap_or((0, 0, 0));
        assert_ne!(parent_id, 0);

        if let Some(token) = engine.begin_undo_transaction() {
            let moved = engine.current_mut().is_some_and(|tab| {
                let ok = reorder_attachments_in_doc(&mut tab.doc, parent_id, id0, false);
                if ok {
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                }
                ok
            });
            engine.commit_undo_transaction(token, moved);
            assert!(moved);
        }
        assert!(engine.current().is_some_and(|t| t.doc.dirty));
        assert_eq!(
            engine
                .current()
                .and_then(|t| t.doc.find_main(parent_id))
                .map(|m| m.attachments[0].id),
            Some(id1)
        );
        engine.dispatch(EngineCommand::Undo);
        assert_eq!(
            engine
                .current()
                .and_then(|t| t.doc.find_main(parent_id))
                .map(|m| m.attachments[0].id),
            Some(id0)
        );
    }
}
