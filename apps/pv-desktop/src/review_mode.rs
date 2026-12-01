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
}

impl PvStudioApp {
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
        if self.review.review_mode_active && self.review.ai_trial_preview.is_none() {
            self.engine.status_message = format!(
                "当前处于审图批注只读模式，已拦截「{action_label}」；如需修改请切换至三维建模设计，或在批注旁点击「AI 试改」"
            );
            return false;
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

    /// 采纳 AI 试改结果：写入当前模型、自动销项关联批注并退出预览态
    pub fn accept_ai_trial_preview(&mut self) {
        let Some(trial) = self.review.ai_trial_preview.take() else {
            return;
        };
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
        let Some(trial) = self.review.ai_trial_preview.take() else {
            return;
        };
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
}
