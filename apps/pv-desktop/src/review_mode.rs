//! 会话态「审图批注只读模式」与「AI 试改预览态」受控闭环
//!
//! 架构红线（参见 `docs/CAD_UX_AND_MENU_OPTIMIZATION.md` §4.1~4.3 & §5.6）：
//! 1. `UiWorkMode::Review` 仅存在于桌面端会话态，绝不写入 `pv_model::WorkMode`（零 `.pvdoc` 存档破坏）；
//! 2. 只读锁在命令与弹窗入口统一拦截，防止快捷键/菜单/右键误改几何；
//! 3. 首次触发「AI 试改」自动打改前基线快照并进入显式预览态，未点击「采纳」前拦截 `Ctrl+S` 覆写源文件。

use crate::PvStudioApp;
use crate::inspector_panel::InspectorTab;
use eframe::egui::{self, Color32, Frame, Margin, RichText, Stroke};
use pv_engine::EngineCommand;
use pv_model::{NodeId, WorkMode};
use pv_ui_kit::theme;

/// 桌面端会话级三态工作模式（持久化仍保持 `pv_model::WorkMode::{Design, Workshop}`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiWorkMode {
    /// 三维参数化建模设计（默认）
    Design,
    /// 审图批注只读模式（自动折叠 Ribbon、开启 3D 批注气泡、手工建模加锁、支持 AI 试改）
    Review,
    /// 车间制造报工看板（完工变绿）
    Workshop,
}

/// 审图「AI 试改」受控预览态（保存改前基线快照索引，供一键采纳或还原）
#[derive(Debug, Clone)]
pub struct AiTrialPreviewState {
    /// 改前基线检查点在 `doc.checkpoints` 中的索引
    pub baseline_checkpoint_index: usize,
    /// 关联的审图批注 ID（采纳后自动标记已销项）
    pub note_id: Option<u64>,
    /// 关联的目标构件 ID
    pub target_node: Option<NodeId>,
    /// 试改摘要说明
    pub summary: String,
    /// 发起试改时所在文档标签（结算时必须校验，防止误改另一份文档）
    pub origin_tab_uid: u64,
    /// 发起试改时的场景版本（信息留存；试改本身会推进版本，不作为拦截条件）
    pub origin_revision: u64,
}

impl PvStudioApp {
    /// 审图试改仅对发起该试改的原标签解除只读闸口。
    pub(crate) fn ai_trial_matches_current_tab(&self) -> bool {
        self.review.ai_trial_preview.as_ref().is_some_and(|trial| {
            self.engine
                .current()
                .is_some_and(|tab| tab.tab_uid == trial.origin_tab_uid)
        })
    }

    /// 当前桌面端会话工作模式
    #[must_use]
    pub fn ui_work_mode(&self) -> UiWorkMode {
        if self.review.review_mode_active {
            UiWorkMode::Review
        } else {
            match self
                .engine
                .current()
                .map(|t| t.doc.work_mode)
                .unwrap_or(WorkMode::Design)
            {
                WorkMode::Design => UiWorkMode::Design,
                WorkMode::Workshop => UiWorkMode::Workshop,
            }
        }
    }

    /// 切换桌面端三态工作模式（不破坏 `.pvdoc` 持久化的 `WorkMode` 枚举）
    pub fn set_ui_work_mode(&mut self, mode: UiWorkMode) {
        match mode {
            UiWorkMode::Design => {
                self.review.review_mode_active = false;
                self.review.quote_price_modified_in_review = false;
                self.engine.dispatch(EngineCommand::SetWorkMode {
                    mode: WorkMode::Design,
                });
                self.ui.inspector_tab = InspectorTab::Properties;
            }
            UiWorkMode::Review => {
                self.review.review_mode_active = true;
                self.ui.show_inspector_panel = true;
                self.ui.inspector_tab = InspectorTab::NotesCheckpoints;
                if let Some(tab) = self.engine.current_mut() {
                    tab.viewport.show_review_notes = true;
                }
                self.engine.status_message =
                    "已进入「审图批注只读模式」：手工改模已锁定，支持 3D 批注与「AI 试改」预览"
                        .to_string();
            }
            UiWorkMode::Workshop => {
                self.review.review_mode_active = false;
                self.review.quote_price_modified_in_review = false;
                self.engine.dispatch(EngineCommand::SetWorkMode {
                    mode: WorkMode::Workshop,
                });
                self.ui.show_inspector_panel = true;
                self.ui.inspector_tab = InspectorTab::WorkshopMfg;
            }
        }
    }

    /// 几何修改只读闸口：审图模式下禁止手工建模/编辑/删除，仅在退出审图或进入 AI 试改后放行
    pub fn can_mutate_geometry(&mut self, action_label: &str) -> bool {
        if self.review.review_mode_active && !self.ai_trial_matches_current_tab() {
            self.engine.status_message = format!(
                "当前处于审图批注只读模式，已拦截「{action_label}」；如需修改请切换至三维建模设计，或在批注旁点击「AI 试改」"
            );
            return false;
        }
        true
    }

    /// 报价单价编辑闸口：报价单价属商务数据而非几何，审图模式下按
    /// 「可改但需确认并在横幅注明」先行放行（最终口径待用户裁决，见
    /// `docs/evolution/LEDGER.md` v2.4.0 升级账）；实际写入在「应用单价并重算」时
    /// 弹确认并置顶部横幅（见 `project_dialogs::show_project_dialog`）。
    pub fn can_mutate_quote_pricing(&mut self) -> bool {
        if self.review.review_mode_active {
            self.engine.status_message =
                "审图模式下报价单价可编辑：应用修改前将弹出确认，并在顶部横幅注明".to_string();
        }
        true
    }

    /// 从审图批注或 DRC 告警启动「AI 试改」受控预览态：自动打改前基线快照并聚焦目标构件
    pub fn begin_ai_trial_for_note(
        &mut self,
        note_id: Option<u64>,
        target_node: Option<NodeId>,
        prompt: String,
    ) {
        if self.review.ai_trial_preview.is_none() {
            let (origin_tab_uid, origin_revision) = self
                .engine
                .current()
                .map(|t| (t.tab_uid, t.scene.revision))
                .unwrap_or((0, 0));
            let baseline_idx = self
                .engine
                .current()
                .map(|t| t.doc.checkpoints.len())
                .unwrap_or(0);
            let cp_label = match note_id {
                Some(id) => format!("AI试改前基线(批注#{id})"),
                None => "AI试改前基线".to_string(),
            };
            self.engine
                .dispatch(EngineCommand::SaveCheckpoint { label: cp_label });
            let summary = prompt.chars().take(36).collect::<String>();
            self.review.ai_trial_preview = Some(AiTrialPreviewState {
                baseline_checkpoint_index: baseline_idx,
                note_id,
                target_node,
                summary,
                origin_tab_uid,
                origin_revision,
            });
        }
        if let Some(tid) = target_node {
            if let Some(tab) = self.engine.current_mut() {
                tab.selected_node = Some(tid);
            }
            self.engine.fit_selected_node();
        }
        self.ui.show_inspector_panel = true;
        self.ui.inspector_tab = InspectorTab::AiModeling;
        self.agent.ai_modeling.input_draft = prompt;
        self.engine.status_message =
            "已保存改前基线并进入「AI 试改预览态」：请在右侧 AI 面板确认指令执行，满意后点击顶部「采纳并写入模型」"
                .to_string();
    }

    /// 校验 AI 试改是否仍属于当前文档标签；跨标签时提示并返回 false（调用方据此放弃结算）
    fn ai_trial_source_is_current(&mut self, origin_tab_uid: u64) -> bool {
        if self.engine.current().map(|t| t.tab_uid) == Some(origin_tab_uid) {
            true
        } else {
            self.engine.status_message =
                "AI 试改来源文档已切换，已丢弃本次试改结算；请回到原文档重新试改".to_string();
            false
        }
    }

    /// 采纳 AI 试改结果：写入当前模型、自动销项关联批注并退出预览态
    pub fn accept_ai_trial_preview(&mut self) {
        let Some(trial) = self.review.ai_trial_preview.as_ref().cloned() else {
            return;
        };
        if !self.ai_trial_source_is_current(trial.origin_tab_uid) {
            return;
        }
        self.review.ai_trial_preview = None;
        if let Some(nid) = trial.note_id {
            let need_resolve = self
                .engine
                .current()
                .is_some_and(|t| t.doc.notes.iter().any(|n| n.id == nid && !n.resolved));
            if need_resolve {
                self.engine
                    .dispatch(EngineCommand::ToggleNoteResolved { note_id: nid });
            }
        }
        self.engine.status_message =
            "已采纳 AI 试改结果并写入模型（关联批注已自动销项），现在可正常保存文档".to_string();
    }

    /// 一键还原 AI 试改前基线快照并退出预览态
    pub fn revert_ai_trial_preview(&mut self) {
        let Some(trial) = self.review.ai_trial_preview.as_ref().cloned() else {
            return;
        };
        if !self.ai_trial_source_is_current(trial.origin_tab_uid) {
            return;
        }
        self.review.ai_trial_preview = None;
        self.engine.dispatch(EngineCommand::RestoreCheckpoint {
            index: trial.baseline_checkpoint_index,
        });
        if let Some(tid) = trial.target_node {
            if let Some(tab) = self.engine.current_mut() {
                tab.selected_node = Some(tid);
            }
        }
        self.engine.status_message = "已一键还原至 AI 试改前基线快照，模型保持只读保护".to_string();
    }

    /// 在顶部功能区下方渲染「AI 试改预览态」常驻提示条（含采纳与一键还原按钮）
    pub fn show_ai_trial_preview_banner(&mut self, ui: &mut egui::Ui) {
        let Some(trial_summary) = self
            .review
            .ai_trial_preview
            .as_ref()
            .map(|t| t.summary.clone())
        else {
            return;
        };
        let mut do_accept = false;
        let mut do_revert = false;
        Frame::new()
            .fill(Color32::from_rgb(255, 247, 230))
            .stroke(Stroke::new(1.0, Color32::from_rgb(230, 162, 60)))
            .inner_margin(Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "AI 试改预览中（未确认前已锁定 Ctrl+S 保存）：{trial_summary}"
                        ))
                        .size(11.8)
                        .strong()
                        .color(Color32::from_rgb(168, 98, 0)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("一键还原改前").clicked() {
                            do_revert = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("采纳并写入模型").color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE),
                            )
                            .clicked()
                        {
                            do_accept = true;
                        }
                    });
                });
            });
        if do_accept {
            self.accept_ai_trial_preview();
        } else if do_revert {
            self.revert_ai_trial_preview();
        }
    }

    /// 在顶部功能区下方渲染「审图模式下已修改报价单价」常驻提示条（含「知道了」消隐）
    pub fn show_review_quote_price_banner(&mut self, ui: &mut egui::Ui) {
        if !self.review.quote_price_modified_in_review {
            return;
        }
        let mut dismiss = false;
        Frame::new()
            .fill(Color32::from_rgb(255, 247, 230))
            .stroke(Stroke::new(1.0, Color32::from_rgb(230, 162, 60)))
            .inner_margin(Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            "审图模式下已修改报价单价：14 列报价已按新单价重算，请与审图基线核对",
                        )
                        .size(11.8)
                        .strong()
                        .color(Color32::from_rgb(168, 98, 0)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("知道了").clicked() {
                            dismiss = true;
                        }
                    });
                });
            });
        if dismiss {
            self.review.quote_price_modified_in_review = false;
        }
    }
}

/// 报价单价「应用并重算」在审图模式下的处理策略（最终口径待用户裁决，账本已记录）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteApplyPolicy {
    /// 非审图模式：直接应用单价并重算 14 列报价
    ApplyNow,
    /// 审图模式：先弹确认，确认后应用并在顶部横幅注明
    ConfirmFirst,
}

/// 报价单价「应用并重算」的审图口径：审图模式下可改但需确认（票4 X5 第 2 条）
#[must_use]
pub fn quote_apply_policy(review_active: bool) -> QuoteApplyPolicy {
    if review_active {
        QuoteApplyPolicy::ConfirmFirst
    } else {
        QuoteApplyPolicy::ApplyNow
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PvStudioApp;

    /// 报价单价闸口：审图模式下放行并提示「可改但需确认」口径；设计模式下静默放行不改写状态栏
    #[test]
    fn quote_pricing_gate_passes_with_review_hint() {
        let mut app = PvStudioApp::new_for_test();
        app.set_ui_work_mode(UiWorkMode::Review);
        assert!(
            app.can_mutate_quote_pricing(),
            "报价单价闸口在审图模式下应放行（可改但需确认口径）"
        );
        assert!(
            app.engine.status_message.contains("报价单价"),
            "审图模式下报价闸口应提示确认口径，实际状态栏：{}",
            app.engine.status_message
        );

        app.set_ui_work_mode(UiWorkMode::Design);
        let before = app.engine.status_message.clone();
        assert!(app.can_mutate_quote_pricing());
        assert_eq!(
            app.engine.status_message, before,
            "设计模式下报价闸口不得改写状态栏"
        );
    }

    /// 设备主材预设弹窗在审图模式下被拦截（与几何编辑同一闸口），设计模式下正常打开
    #[test]
    fn material_preset_dialog_blocked_in_review_mode() {
        let mut app = PvStudioApp::new_for_test();
        app.set_ui_work_mode(UiWorkMode::Review);
        app.open_material_preset_dialog();
        assert!(
            app.dialogs.project_dialog.is_none(),
            "审图模式下不得打开设备主材预设弹窗"
        );
        assert!(
            app.engine.status_message.contains("已拦截"),
            "拦截提示应写入状态栏，实际状态栏：{}",
            app.engine.status_message
        );

        app.set_ui_work_mode(UiWorkMode::Design);
        app.open_material_preset_dialog();
        assert!(
            app.dialogs.project_dialog.is_some(),
            "设计模式下设备主材预设弹窗应正常打开"
        );
    }

    /// 报价单价「应用并重算」口径：审图模式需先确认，设计模式直接应用
    #[test]
    fn quote_apply_policy_requires_confirmation_in_review_mode() {
        assert_eq!(
            quote_apply_policy(true),
            QuoteApplyPolicy::ConfirmFirst,
            "审图模式下应用报价单价必须先确认"
        );
        assert_eq!(
            quote_apply_policy(false),
            QuoteApplyPolicy::ApplyNow,
            "设计模式下应用报价单价直接生效"
        );
    }

    /// 审图报价横幅状态：默认隐藏；退出审图模式自动清除
    #[test]
    fn review_quote_price_banner_state_clears_when_leaving_review() {
        let mut app = PvStudioApp::new_for_test();
        assert!(
            !app.review.quote_price_modified_in_review,
            "默认不显示报价修改横幅"
        );
        app.set_ui_work_mode(UiWorkMode::Review);
        app.review.quote_price_modified_in_review = true;
        app.set_ui_work_mode(UiWorkMode::Design);
        assert!(
            !app.review.quote_price_modified_in_review,
            "退出审图模式应自动清除报价修改横幅状态"
        );
    }

    /// P0 回归：AI 试改发起后切到另一份文档，结算必须被拒，不得改动新文档
    #[test]
    fn ai_trial_preview_settlement_is_blocked_after_tab_switch() {
        let mut app = PvStudioApp::new_for_test();
        app.set_ui_work_mode(UiWorkMode::Review);
        app.begin_ai_trial_for_note(None, None, "试改".to_string());
        assert!(
            app.ai_trial_matches_current_tab(),
            "来源标签应保留试改写权限"
        );
        let origin_uid = app
            .review
            .ai_trial_preview
            .as_ref()
            .map(|t| t.origin_tab_uid)
            .unwrap_or(0);

        // 切到新文档（新标签 UID 必然不同）
        app.dispatch_core_command(EngineCommand::NewEmptyDocument);
        let new_uid = app.engine.current().map(|t| t.tab_uid).unwrap_or(0);
        assert_ne!(new_uid, origin_uid, "测试前提：切换后标签 UID 应不同");
        let cp_before = app
            .engine
            .current()
            .map(|t| t.doc.checkpoints.len())
            .unwrap_or(0);

        assert!(
            !app.ai_trial_matches_current_tab(),
            "跨标签不得继承试改写权限"
        );
        let revision_before = app.engine.current().map(|t| t.scene.revision);
        assert!(
            !app.dispatch_core_command(EngineCommand::UpdateLining {
                lining: pv_model::LiningSpec::default(),
            }),
            "跨标签模型命令必须继续受审图闸口拦截"
        );
        assert_eq!(
            app.engine.current().map(|t| t.scene.revision),
            revision_before
        );
        app.revert_ai_trial_preview();
        assert!(
            app.review.ai_trial_preview.is_some(),
            "切换标签结算失败时必须保留原试改状态"
        );
        assert_eq!(
            app.engine
                .current()
                .map(|t| t.doc.checkpoints.len())
                .unwrap_or(0),
            cp_before,
            "不得在新文档上恢复旧文档快照"
        );
        assert!(
            app.engine.status_message.contains("来源文档已切换"),
            "应提示跨标签被拒，实际状态栏：{}",
            app.engine.status_message
        );
    }
}
