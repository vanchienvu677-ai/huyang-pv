//! 桌面端五子状态解构与单帧动作队列（架构解耦 Phase 2-1）
//!
//! 将原单体 `PvStudioApp` 状态拆分至 5 个正交子域，配合顶层自由函数面板与
//! `Vec<UiAction>` 单帧动作队列，避免跨模块直接持有全局 `&mut PvStudioApp`：
//! 1. [`WorkspaceUiState`]：Ribbon、树/属性栏布局、草稿与提示 Toast
//! 2. [`DialogManager`]：三段式参数弹窗、业务弹窗、命令面板与二次确认弹窗
//! 3. [`IoCoordinator`]：自动备份、后台管线、原生文件选择器与导出偏好
//! 4. [`AgentBridgeState`]：AI 建模会话、控制桥与协同活动徽标
//! 5. [`ReviewOverlayState`]：审图只读批注模式与 AI 试改预览态

use crate::ai_modeling_panel::AiModelingState;
use crate::background_tasks::BackgroundTaskPipeline;
use crate::control_bridge::{AgentActivityState, ControlBridge};
use crate::dialogs::ActiveDialog;
use crate::inspector_panel::InspectorTab;
use crate::plugins::{PendingPluginJob, PluginRegistry};
use crate::project_dialogs::{AsyncNativePicker, ExportPreferences, ProjectDialog};
use crate::review_mode::AiTrialPreviewState;
use crate::ribbon::RibbonTab;
use eframe::egui;
use pv_engine::ExportCommand;
use pv_ui_kit::theme;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// 开发模式总开关（启动参数 `--dev` 置位）：仅开发自检入口（如万管渲染自检）
/// 在此开关下可见，正式生产界面一律隐藏，避免调试工具污染正常工程操作
static DEV_MODE: AtomicBool = AtomicBool::new(false);

/// 启动时按命令行参数 `--dev` 置位开发模式开关（仅进程初始化调用一次）
pub fn set_dev_mode(enabled: bool) {
    DEV_MODE.store(enabled, Ordering::Release);
}

/// 当前是否处于 `--dev` 开发模式（决定开发自检入口是否在界面可见）
#[must_use]
pub fn is_dev_mode() -> bool {
    DEV_MODE.load(Ordering::Acquire)
}

/// 待确认的关闭保护动作（存在未保存 dirty 修改时拦截提示）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingCloseAction {
    CloseTab(usize),
    ExitApp,
}

/// 待确认的破坏性删除动作（删除含附属件的主构件或非空装配点时二次确认）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingDeleteAction {
    Node {
        node_id: pv_model::NodeId,
        name: String,
        child_count: usize,
    },
    AssemblyPoint {
        index: usize,
        name: String,
        part_count: usize,
    },
}

/// 待确认的文件导出动作（导出任何文件前均弹窗确认目标路径与覆盖提示）
#[derive(Debug, Clone)]
pub enum PendingExportAction {
    /// 引擎导出命令（STEP / DXF / DWG / 部件图集 / 制造图 / 网格 / FEA / PDMS / 离线 3D 看图包 / 交付包 / SW6 等）
    EngineCommand {
        label: String,
        target_path: String,
        extra_path: Option<String>,
        command: Box<ExportCommand>,
    },
    /// 直接文本文件导出（CSV / Markdown / JSON / Word .doc 等）
    TextFile {
        label: String,
        target_path: String,
        content: String,
    },
}

/// 子状态 1：工作区界面布局、选中校准、编辑草稿与状态提示
pub struct WorkspaceUiState {
    pub active_ribbon: RibbonTab,
    pub ribbon_collapsed: bool,
    pub tree_search: String,
    pub tree_search_open: bool,
    pub inspector_tab: InspectorTab,
    pub show_tree_panel: bool,
    pub show_inspector_panel: bool,
    pub tree_expand_override: Option<bool>,
    pub tree_panel_width: f32,
    pub inspector_panel_width: f32,
    pub viewport_context_menu: Option<(Option<pv_model::NodeId>, egui::Pos2)>,
    pub drc_bar_cache: Option<(u64, u64, usize, Arc<Vec<pv_engine::ValidationIssue>>)>,
    pub inspector_meta_draft: Option<(u64, pv_model::ProjectMeta)>,
    pub inspector_assembly_draft: Option<(u64, usize, String, [f64; 3], pv_model::Orientation)>,
    pub inspector_tube_wt_draft: Option<(u64, pv_model::NodeId, f64)>,
    pub selected_sub_part: Option<(pv_model::NodeId, String, String)>,
    pub selected_assembly_idx: Option<usize>,
    pub active_field_hint: Option<(String, String)>,
    pub prop_subtab: u8,
    pub status_toast: Option<(String, bool, Instant)>,
    pub last_status_seen: String,
    pub last_ui_sync_state: (u64, u64, Option<pv_model::NodeId>),
}

impl WorkspaceUiState {
    /// 构造默认工作区界面状态
    #[must_use]
    pub fn new(init_tab_uid: u64, init_rev: u64) -> Self {
        Self {
            active_ribbon: RibbonTab::MainParts,
            ribbon_collapsed: false,
            tree_search: String::new(),
            tree_search_open: false,
            inspector_tab: InspectorTab::Properties,
            show_tree_panel: true,
            show_inspector_panel: true,
            tree_expand_override: None,
            tree_panel_width: 224.0,
            inspector_panel_width: 276.0,
            viewport_context_menu: None,
            drc_bar_cache: None,
            inspector_meta_draft: None,
            inspector_assembly_draft: None,
            inspector_tube_wt_draft: None,
            selected_sub_part: None,
            selected_assembly_idx: None,
            active_field_hint: None,
            prop_subtab: 0,
            status_toast: None,
            last_status_seen: String::new(),
            last_ui_sync_state: (init_tab_uid, init_rev, None),
        }
    }

    /// 切换或关闭页签后清理悬空选中与临时草稿
    pub fn clear_selection_and_drafts(&mut self) {
        self.viewport_context_menu = None;
        self.inspector_meta_draft = None;
        self.inspector_assembly_draft = None;
        self.inspector_tube_wt_draft = None;
        self.selected_sub_part = None;
        self.selected_assembly_idx = None;
        self.active_field_hint = None;
    }

    /// 分类状态栏消息并返回颜色与是否触发 Toast
    #[must_use]
    pub fn classify_status_message(msg: &str) -> (egui::Color32, Option<bool>) {
        if msg.contains("失败")
            || msg.contains("错误")
            || msg.contains("拒绝")
            || msg.contains("越界")
            || msg.contains("超时")
            || msg.contains("无法")
            || msg.contains("不存在")
        {
            (egui::Color32::from_rgb(192, 34, 34), Some(true))
        } else if msg.contains("告警")
            || msg.contains('⚠')
            || msg.contains("忽略")
            || msg.contains("暂不支持")
            || msg.contains("请先")
            || msg.contains("尚未")
        {
            (egui::Color32::from_rgb(172, 96, 12), Some(false))
        } else if msg.contains("已导出")
            || msg.contains("已保存")
            || msg.contains("已备份")
            || msg.contains("完成")
            || msg.contains('✓')
        {
            (egui::Color32::from_rgb(18, 126, 56), None)
        } else {
            (theme::TEXT_PRIMARY, None)
        }
    }

    /// 检测新状态消息并触发 Toast（必要时返回新增导出目录记录请求）
    pub fn sync_status_toast(
        &mut self,
        status_message: &str,
        export_output_dir: &str,
        last_export_dir: &mut Option<PathBuf>,
    ) {
        if status_message != self.last_status_seen {
            self.last_status_seen = status_message.to_string();
            let (_, toast_kind) = Self::classify_status_message(status_message);
            if let Some(is_error) = toast_kind {
                self.status_toast = Some((status_message.to_string(), is_error, Instant::now()));
            }
            if status_message.contains("已导出") && last_export_dir.is_none() {
                *last_export_dir = Some(PathBuf::from(export_output_dir.trim()));
            }
        }
    }

    /// 按当前激活文档校准跨面板选中态与输入草稿
    pub fn reconcile_selection(&mut self, current_tab: Option<&pv_engine::DocumentTab>) {
        let Some(tab) = current_tab else {
            self.selected_sub_part = None;
            self.selected_assembly_idx = None;
            self.active_field_hint = None;
            self.inspector_assembly_draft = None;
            self.inspector_meta_draft = None;
            self.inspector_tube_wt_draft = None;
            return;
        };
        let cur_tab_uid = tab.tab_uid;
        let rev = tab.scene.revision;
        let sel_node = tab.selected_node;
        let ap_len = tab.doc.assemblies.len();
        let (prev_tab_uid, prev_rev, prev_sel) = self.last_ui_sync_state;

        if cur_tab_uid != prev_tab_uid {
            self.selected_sub_part = None;
            self.selected_assembly_idx = None;
            self.active_field_hint = None;
            self.inspector_assembly_draft = None;
            self.inspector_meta_draft = None;
            self.inspector_tube_wt_draft = None;
        } else {
            if rev != prev_rev {
                self.inspector_assembly_draft = None;
                self.inspector_meta_draft = None;
                self.inspector_tube_wt_draft = None;
            }
            if sel_node != prev_sel {
                if sel_node.is_some() {
                    self.selected_assembly_idx = None;
                }
                self.active_field_hint = None;
            }
        }

        if let Some(ap_idx) = self.selected_assembly_idx
            && ap_idx >= ap_len
        {
            self.selected_assembly_idx = None;
            self.inspector_assembly_draft = None;
            self.active_field_hint = None;
        }

        if let Some((parent_id, _, _)) = &self.selected_sub_part {
            let parent_exists = tab.doc.find_main(*parent_id).is_some()
                || tab.doc.find_attachment(*parent_id).is_some();
            if !parent_exists || sel_node != Some(*parent_id) {
                self.selected_sub_part = None;
            }
        }

        self.last_ui_sync_state = (cur_tab_uid, rev, sel_node);
    }
}

/// 子状态 2：弹窗栈与待确认操作状态机
#[derive(Default)]
pub struct DialogManager {
    pub active_dialog: Option<ActiveDialog>,
    pub project_dialog: Option<ProjectDialog>,
    pub step_import: crate::step_import_dialog::StepImportDialogState,
    pub ref_canvas: crate::ref_canvas_dialog::RefCanvasDialogState,
    pub show_palette: bool,
    pub palette_query: String,
    pub show_about_dialog: bool,
    pub pending_close_action: Option<PendingCloseAction>,
    pub pending_after_save_close: Option<PendingCloseAction>,
    /// 发起「另存为」时所在文档标签与场景版本；文件框返回后据此校验，
    /// 防止期间切换文档时把另一份文档写到所选路径（P0 回归）。
    pub pending_save_pvdoc_origin: Option<(u64, u64)>,
    pub pending_delete_action: Option<PendingDeleteAction>,
    pub pending_export_action: Option<PendingExportAction>,
    pub allow_force_exit: bool,
    /// 当前参数弹窗是否发生过文本编辑（用于 Esc/× 的丢弃确认）
    pub active_dialog_dirty: bool,
    /// 上一帧是否有参数弹窗（用于忽略打开弹窗的那次点击）
    pub active_dialog_was_open: bool,
    /// 参数弹窗是否正在显示「放弃未保存修改」确认框
    pub confirm_discard_active_dialog: bool,
    /// 项目级弹窗是否正在显示「放弃未保存修改」确认框
    pub confirm_discard_project_dialog: bool,
    /// 技术特性表弹窗是否发生过文本编辑（用于关闭前丢弃确认）
    pub project_dialog_dirty: bool,
    /// 上一帧是否有项目级弹窗（忽略打开弹窗的首次点击）
    pub project_dialog_was_open: bool,
    /// 技术特性表派生字段只读回显（打开弹窗时由引擎一次性计算）
    pub tech_spec_derived: Option<crate::project_dialogs::tech_spec_dialog::TechSpecDerived>,
    /// 技术特性表自定义扩展行的待新增键/值输入
    pub tech_spec_custom_key: String,
    pub tech_spec_custom_value: String,
    /// 待消费的「初始页签」种子（票1 E6①：双击构造子件打开父构件弹窗时跳到对应页签，
    /// 首帧渲染后由对应页签弹窗一次性取走）
    pub active_dialog_initial_tab: Option<usize>,
    /// 是否正在显示「审图模式下修改报价单价」确认框（票4 X5：审图模式下报价单价可改但需确认）
    pub confirm_review_quote_apply: bool,
    /// 轻悬浮实时预览弹窗的未结算撤销事务（票4 T4-B：编辑/新建态调参期间模型实时刷新，
    /// 关窗时确定提交合并为 1 步撤销、取消整段回滚零撤销污染）
    pub dialog_undo_token: Option<pv_engine::UndoTransactionToken>,
    /// 当前活跃实时预览事务所属的弹窗种类键（防跨弹窗混淆事务）
    pub live_preview_kind: Option<&'static str>,
    /// 新建态 80ms 预览已预先追加/挂载到文档中的临时节点 ID（提交时改写为 Update 避免重复创建）
    pub live_preview_node: Option<pv_model::NodeId>,
    /// 开启实时预览事务前对应文档标签页的选区状态（外层 `Some` 表示已登记）
    pub live_preview_saved_sel: Option<Option<pv_model::NodeId>>,
    /// 开启实时预览事务时对应的文档标签索引（跨 Tab 切换后仍能精准复原原标签选区）
    pub live_preview_tab_idx: Option<usize>,
    /// 实时预览防抖代次（每次打开/取消/确定后递增，防止同参数二次开窗被旧防抖缓存拦截）
    pub live_preview_epoch: u64,
}

impl DialogManager {
    /// 切换标签页时清空挂起的普通编辑/项目弹窗（调用方须先行回滚 `dialog_undo_token`）
    pub fn clear_document_dialogs(&mut self) {
        self.active_dialog = None;
        self.project_dialog = None;
        self.confirm_review_quote_apply = false;
        self.active_dialog_dirty = false;
        self.active_dialog_was_open = false;
        self.confirm_discard_active_dialog = false;
        self.dialog_undo_token = None;
        self.live_preview_kind = None;
        self.live_preview_node = None;
        self.live_preview_saved_sel = None;
        self.live_preview_tab_idx = None;
        self.live_preview_epoch = self.live_preview_epoch.wrapping_add(1);
    }
}

/// 子状态 3：磁盘 I/O、原生选择器、插件与后台重计算/备份管线
pub struct IoCoordinator {
    pub plugins: PluginRegistry,
    pub pending_plugin: Option<PendingPluginJob>,
    pub auto_backup_enabled: bool,
    pub last_auto_backup: Instant,
    pub last_export_dir: Option<PathBuf>,
    pub recent_files: Vec<String>,
    pub native_picker: AsyncNativePicker,
    pub export_prefs: ExportPreferences,
    pub bg_pipeline: BackgroundTaskPipeline,
    /// 当前后台强度校核签名（防止同一文档+参数在计算完成前每帧重复触发）
    pub pending_strength_key: Option<(u64, u64, pv_engine::MediumHazardGroup, bool)>,
    /// 状态栏主动取消/失败的强度校核签名（仅同签名抑制自动重生，参数或版本变更即解除）
    pub cancelled_strength_key: Option<(u64, u64, pv_engine::MediumHazardGroup, bool)>,
}

impl IoCoordinator {
    /// 生产环境构造：扫描本地插件并加载最近打开文件与导出偏好
    #[must_use]
    pub fn new(
        plugins: PluginRegistry,
        recent_files: Vec<String>,
        export_prefs: ExportPreferences,
        auto_backup_enabled: bool,
    ) -> Self {
        Self {
            plugins,
            pending_plugin: None,
            auto_backup_enabled,
            last_auto_backup: Instant::now(),
            last_export_dir: None,
            recent_files,
            native_picker: AsyncNativePicker::default(),
            export_prefs,
            bg_pipeline: BackgroundTaskPipeline::default(),
            pending_strength_key: None,
            cancelled_strength_key: None,
        }
    }
}

/// 子状态 4：AI 建模会话、外部控制桥接与实时协同状态
pub struct AgentBridgeState {
    pub ai_modeling: AiModelingState,
    pub control_bridge: Option<ControlBridge>,
    pub agent_activity: AgentActivityState,
    pub workspace_root: PathBuf,
    /// 是否允许 AI 工具执行磁盘读写（如读取图纸文件、保存检查点/截图导出）
    pub allow_ai_disk_write: bool,
}

/// 子状态 5：审图只读批注与 AI 试改预览态
pub struct ReviewOverlayState {
    pub review_mode_active: bool,
    pub ai_trial_preview: Option<AiTrialPreviewState>,
    pub note_draft: String,
    pub checkpoint_draft: String,
    /// 审图模式下已修改报价单价（置位后顶部横幅常驻注明，退出审图或点「知道了」清除）
    pub quote_price_modified_in_review: bool,
}

impl Default for ReviewOverlayState {
    fn default() -> Self {
        Self {
            review_mode_active: false,
            ai_trial_preview: None,
            note_draft: String::new(),
            checkpoint_draft: "报价方案V1".to_string(),
            quote_price_modified_in_review: false,
        }
    }
}

/// 单帧 UI 动作队列条目（由自由函数面板产生，帧内统一结算）
#[derive(Debug, Clone)]
pub enum UiAction {
    SwitchTab(usize),
    RequestCloseTab(usize),
    NewEmptyDocument,
    OpenEditSelected,
    ClearSelection,
    SelectNode(pv_model::NodeId),
    SetContextMenu(Option<(Option<pv_model::NodeId>, egui::Pos2)>),
    OpenClipDrawer,
    FitView,
    ApplyStandardView(pv_viewport::StandardView),
    ShowAllParts,
    ComputeQuote,
    OpenDrcInspector,
    OpenDirectory(PathBuf),
    SetStatusMessage(String),
    UndoAgentActivity,
    HideAgentBadge,
    TriggerRegisteredCommand(String),
    TriggerNativeOpenProject,
    ShowTreePanel(bool),
    ShowInspectorPanel(bool),
    ResizeTreePanel(f32),
    ResizeInspectorPanel(f32),
    CancelBackgroundJob(crate::background_tasks::TaskKind),
    /// 显式应用最新标准快照并锁定当前工程口径（第 2C-B 批，不改模型数值）
    ApplyLatestStandardsSnapshot,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_engine::PvEngine;

    #[test]
    fn reconcile_selection_clears_drafts_on_tab_switch() {
        let mut engine = PvEngine::new();
        let tab_uid = engine.current().map(|t| t.tab_uid).unwrap_or(0);
        let rev = engine.current().map(|t| t.scene.revision).unwrap_or(0);
        let mut ui = WorkspaceUiState::new(tab_uid, rev);
        ui.reconcile_selection(engine.current());
        ui.active_field_hint = Some(("字段".to_string(), "说明".to_string()));
        ui.reconcile_selection(engine.current());
        assert!(ui.active_field_hint.is_some());

        engine.dispatch(pv_engine::EngineCommand::NewEmptyDocument);
        ui.reconcile_selection(engine.current());
        assert!(ui.active_field_hint.is_none());
    }

    #[test]
    fn status_message_classification_identifies_errors_warnings_and_success() {
        assert_eq!(
            WorkspaceUiState::classify_status_message("导出失败：权限不足").1,
            Some(true)
        );
        assert_eq!(
            WorkspaceUiState::classify_status_message("⚠ 存在越界参数").1,
            Some(true)
        );
        assert_eq!(
            WorkspaceUiState::classify_status_message("⚠ 请先选中节点").1,
            Some(false)
        );
        assert_eq!(
            WorkspaceUiState::classify_status_message("已保存当前模型").1,
            None
        );
    }
}
