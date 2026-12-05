//! HuyangPV 1:1 高惠PV (GHPV V2.1 + GHPV View) 纯 Rust 原生桌面主程序

#![allow(clippy::collapsible_if)]

mod acp_client;
mod ai_agent;
mod ai_file_ingest;
mod ai_micro_form;
mod ai_modeling_panel;
mod ai_prefs;
mod ai_settings_dialog;
mod app_commands;
mod app_overlays;
mod app_state;
mod background_tasks;
mod control_bridge;
mod diagnostics;
mod dialog_helpers;
mod dialogs;
mod drawing_2d_preview;
mod enterprise_db_dialog;
mod handbook_dialog;
mod inspector_panel;
mod plugins;
mod project_dialogs;
mod quick_calc_prefill;
mod ref_canvas_dialog;
mod review_mode;
mod ribbon;
mod save_guard;
mod step_import_dialog;
mod tree_panel;
mod tube_layout_dialog;
mod workspace_chrome;

use app_state::{
    AgentBridgeState, DialogManager, IoCoordinator, ReviewOverlayState, UiAction, WorkspaceUiState,
};
pub use app_state::{PendingCloseAction, PendingDeleteAction, PendingExportAction};
use background_tasks::{
    AsyncDirScanPayload, AsyncMultiLoadedPayload, AsyncPreview2DPayload, AsyncQuotePayload,
    AsyncStrengthPayload, AsyncTabLoadedPayload, BackgroundJobResult, TaskKind,
};
use diagnostics::{DiagnosticDocSummary, DiagnosticsRuntime};
use dialogs::{ActiveDialog, show_active_dialog, show_command_palette};
use eframe::egui;
use inspector_panel::{InspectorTab, show_inspector_panel};
use project_dialogs::{ProjectDialog, show_project_dialog, tech_spec_dialog};
use pv_engine::{EngineCommand, ExportCommand, PvEngine};
use pv_ui_kit::theme;
use pv_viewport_gpu::GpuCadResources;
use ribbon::{RibbonTab, show_top_chrome, show_viewport_toolbar};
use std::sync::Arc;
use tree_panel::show_tree_panel;

/// 桌面端主应用状态（解耦五子状态 + 引擎 + 诊断运行时）
pub struct PvStudioApp {
    /// L4 统一引擎（多文档 + 命令注册表 + Undo/Redo）
    pub engine: PvEngine,
    /// 工作区 UI 布局、选中态、草稿与提示 Toast
    pub ui: WorkspaceUiState,
    /// 弹窗栈与确认状态机
    pub dialogs: DialogManager,
    /// 磁盘 I/O、原生文件选择器、插件与超 50ms 后台管线
    pub io: IoCoordinator,
    /// AI 建模会话、外部控制桥与实时协同徽标
    pub agent: AgentBridgeState,
    /// 审图只读批注与 AI 试改预览态
    pub review: ReviewOverlayState,
    /// 可观测性与脱敏诊断中心（op_id + 心跳看门狗 + 诊断包导出）
    pub diag: DiagnosticsRuntime,
}

impl PvStudioApp {
    /// 带 `(tab_uid, scene_revision)` 缓存的 DRC 门禁列表与错误数 `(err_count, Arc<Vec<ValidationIssue>>)`
    pub(crate) fn cached_drc_issues(&mut self) -> (usize, Arc<Vec<pv_engine::ValidationIssue>>) {
        workspace_chrome::cached_drc_issues(&self.engine, &mut self.ui.drc_bar_cache)
    }

    /// 带 `(tab_uid, scene_revision)` 缓存的 DRC 门禁告警统计 `(err_count, total_count)`
    pub(crate) fn cached_drc_counts(&mut self) -> (usize, usize) {
        let (err, issues) = self.cached_drc_issues();
        (err, issues.len())
    }

    /// 构造主程序并初始化 `wgpu` CAD 渲染管线与 GHPV 亮色主题
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_ghpv_light_theme(&cc.egui_ctx);

        if let Some(render_state) = &cc.wgpu_render_state {
            let gpu_res = GpuCadResources::new_with_adapter(
                &render_state.adapter,
                &render_state.device,
                render_state.target_format,
            );
            render_state
                .renderer
                .write()
                .callback_resources
                .insert(gpu_res);
        }

        let control_port = parse_control_port();
        let mut agent_activity = control_bridge::AgentActivityState::default();
        let control_bridge = match control_port {
            None => {
                agent_activity.bridge_status = "已通过参数禁用".to_string();
                None
            }
            Some(port) => match control_bridge::ControlBridge::start(port, cc.egui_ctx.clone()) {
                Ok(bridge) => {
                    agent_activity.bridge_port = Some(bridge.bound_port);
                    agent_activity.bridge_status =
                        format!("已监听 127.0.0.1:{}", bridge.bound_port);
                    Some(bridge)
                }
                Err(err) => {
                    agent_activity.bridge_status = err;
                    None
                }
            },
        };
        let workspace_root =
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));

        let engine = PvEngine::new();
        let init_tab_uid = engine.current().map_or(0, |t| t.tab_uid);
        let init_rev = engine.current().map_or(0, |t| t.scene.revision);
        let mut app = Self {
            engine,
            ui: WorkspaceUiState::new(init_tab_uid, init_rev),
            dialogs: DialogManager::default(),
            io: IoCoordinator::new(
                plugins::PluginRegistry::discover_default(),
                project_dialogs::load_recent_files(),
                project_dialogs::load_export_preferences(),
                true,
            ),
            agent: AgentBridgeState {
                ai_modeling: ai_modeling_panel::AiModelingState::default(),
                control_bridge,
                agent_activity,
                workspace_root,
                allow_ai_disk_write: true,
            },
            review: ReviewOverlayState::default(),
            diag: DiagnosticsRuntime::new(),
        };

        let app_paths = pv_storage::app_paths::AppPaths::resolve();
        migrate_legacy_user_data(&app_paths);
        let viewport_scheme_path = app_paths.config_dir.join("viewport_scheme.json");
        if let Ok(raw) = std::fs::read_to_string(&viewport_scheme_path)
            && let Ok(scheme) = serde_json::from_str::<pv_viewport::ViewportColorScheme>(&raw)
        {
            let precision_changed = pv_engine::set_mesh_precision(scheme.display_precision);
            for tab in &mut app.engine.tabs {
                tab.viewport.apply_color_scheme(&scheme);
                if precision_changed {
                    tab.rebuild_scene();
                }
            }
        }

        app.load_cli_startup_inputs();
        app
    }

    fn load_cli_startup_inputs(&mut self) {
        let mut cli_models: Vec<String> = Vec::new();
        let mut cli_refs: Vec<String> = Vec::new();
        let mut cli_missing: Vec<String> = Vec::new();
        let mut skip_next_arg = false;
        for arg in std::env::args().skip(1) {
            if skip_next_arg {
                skip_next_arg = false;
                continue;
            }
            if arg == "--control" {
                skip_next_arg = true;
                continue;
            }
            if arg.starts_with('-') {
                continue;
            }
            let p = std::path::Path::new(&arg);
            if !p.exists() {
                cli_missing.push(arg);
            } else if p.is_dir() {
                cli_models.extend(project_dialogs::scan_model_files_in_dir(p, 6));
                cli_refs.extend(project_dialogs::scan_reference_mesh_files_in_dir(p, 6));
            } else if project_dialogs::is_reference_mesh_file(p) {
                cli_refs.push(arg);
            } else {
                cli_models.push(arg);
            }
        }
        for p in cli_models.into_iter().take(12) {
            let op = self.diag.next_op_id();
            self.diag
                .record_event(op, "INFO", "startup", &format!("命令行加载模型：{p}"));
            self.engine
                .dispatch_export(ExportCommand::LoadDocument { path: p });
        }
        for mp in cli_refs.into_iter().take(6) {
            self.dispatch_core_command(EngineCommand::LoadReferenceMesh {
                path: mp,
                scale: 1.0,
            });
        }
        if !cli_missing.is_empty() {
            self.engine.status_message =
                format!("命令行指定路径不存在：{}", cli_missing.join("、"));
        }
    }

    /// 触发后台异步文档备份至 `backups/`（超过 50ms 的序列化与写盘交由后台管线执行，不卡 UI）
    pub fn perform_backup_now(&mut self, manual: bool) {
        let Some(tab) = self.engine.current() else {
            return;
        };
        if !manual && !tab.doc.dirty {
            return;
        }
        let tag: String = tab
            .doc
            .meta
            .equipment_tag
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe_tag = if tag.is_empty() {
            "vessel".to_string()
        } else {
            tag
        };
        let backup_dir = pv_storage::app_paths::AppPaths::resolve().backup_dir;
        let op = self.diag.next_op_id();
        self.diag.record_event(
            op,
            "INFO",
            "backup",
            &format!(
                "提交后台备份任务（manual={manual}, rev={}）",
                tab.scene.revision
            ),
        );
        self.io.bg_pipeline.spawn_backup(
            tab.tab_uid,
            tab.scene.revision,
            backup_dir,
            safe_tag,
            tab.doc.clone(),
            manual,
        );
        self.io.last_auto_backup = std::time::Instant::now();
    }

    /// 导出脱敏诊断包（`.zip`），用于问题排查且不泄露个人路径/商业字段
    pub fn trigger_export_diagnostic_bundle(&mut self) {
        let (err_cnt, drc_issues) = self.cached_drc_issues();
        let doc_summary = self.engine.current().map(|tab| {
            let main_cnt = tab.doc.assemblies.iter().map(|a| a.main_chain.len()).sum();
            let att_cnt = tab
                .doc
                .assemblies
                .iter()
                .flat_map(|a| a.main_chain.iter())
                .map(|m| m.attachments.len())
                .sum();
            DiagnosticDocSummary {
                equipment_type: tab.doc.meta.equipment_type.clone(),
                design_code: tab.doc.meta.design_code.clone(),
                work_mode: format!("{:?}", tab.doc.work_mode),
                assembly_count: tab.doc.assemblies.len(),
                main_component_count: main_cnt,
                attachment_count: att_cnt,
                tsg21_category: tab.scene.summary.tsg21_category.clone(),
                drc_error_count: err_cnt,
                drc_total_count: drc_issues.len(),
                drc_titles: drc_issues
                    .iter()
                    .take(20)
                    .map(|i| i.title.clone())
                    .collect(),
            }
        });
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let out_path = self.export_file_path(&format!("PVStudio_诊断包_{ts}.zip"));
        match self
            .diag
            .export_diagnostic_bundle(std::path::Path::new(&out_path), doc_summary)
        {
            Ok(bytes) => {
                self.io.last_export_dir = std::path::Path::new(&out_path)
                    .parent()
                    .map(std::path::Path::to_path_buf);
                self.engine.status_message =
                    format!("已导出脱敏诊断包：{out_path}（{bytes} 字节）");
            }
            Err(err) => {
                self.engine.status_message = format!("导出诊断包失败：{err}");
            }
        }
    }

    /// 打开或编辑选中构件（主构件或接管/人孔/鞍座附属件）的三段式弹窗
    pub fn open_edit_dialog_for_selected(&mut self) {
        self.open_edit_dialog_for_selected_with_sub_hint(None);
    }

    /// 打开或编辑选中构件的三段式弹窗（票1 E6①：携带构造子件名时播种对应初始页签）
    ///
    /// - 双击裙座「螺栓座」构造子件 → 裙座 5 页签弹窗直接落到「螺栓座(NB/T 47041)」页签
    /// - 双击接管「配对法兰盖」构造子件 → 接管 4 页签弹窗直接落到「配对法兰盖」页签
    pub fn open_edit_dialog_for_selected_with_sub_hint(&mut self, sub_hint: Option<&str>) {
        if !self.can_mutate_geometry("编辑构件参数") {
            return;
        }
        let Some(tab) = self.engine.current() else {
            return;
        };
        let Some(sel) = tab.selected_node else {
            self.engine.status_message = "请先选中需要编辑参数的构件".to_string();
            return;
        };
        // 默认清空页签种子，命中下方已知映射时再播种
        self.dialogs.active_dialog_initial_tab = None;
        if let Some(mc) = tab.doc.find_main(sel) {
            if matches!(mc.kind, pv_model::MainComponentKind::Skirt { .. })
                && let Some(sub) = sub_hint.filter(|s| !s.is_empty())
            {
                let seed = if sub.contains("螺栓座") {
                    1
                } else if sub.contains("检查孔") {
                    2
                } else if sub.contains("引出管") {
                    3
                } else if sub.contains("排气") {
                    4
                } else {
                    0
                };
                self.dialogs.active_dialog_initial_tab = Some(seed);
            }
            let mut dlg = ActiveDialog::from_main_component(mc);
            dlg.hydrate_from_doc(&tab.doc);
            self.open_active_dialog(dlg);
        } else if let Some(att) = tab.doc.find_attachment(sel) {
            if let pv_model::AttachmentKind::Nozzle { is_manhole, .. } = &att.kind
                && let Some(sub) = sub_hint.filter(|s| !s.is_empty())
            {
                let seed = if sub.contains("弯头") {
                    1
                } else if sub.contains("法兰盖") || sub.contains("垫片") || sub.contains("螺柱")
                {
                    2
                } else if sub.contains("启闭机构") || (*is_manhole && sub.contains("人孔筒节"))
                {
                    3
                } else {
                    0
                };
                self.dialogs.active_dialog_initial_tab = Some(seed);
            }
            if let Some(mut dlg) = ActiveDialog::from_attachment(att) {
                dlg.hydrate_from_doc(&tab.doc);
                self.open_active_dialog(dlg);
            } else {
                self.engine.status_message =
                    "该类型附属件可在右侧属性栏直接修改颜色、显隐与制造报工".to_string();
            }
        }
    }

    /// 统一打开/切换前端参数弹窗：打开新弹窗前先安全回滚任何挂起的实时预览事务并复原选区
    pub fn open_active_dialog(&mut self, dlg: ActiveDialog) {
        dialogs::rollback_pending_dialog_preview(self, None);
        self.dialogs.active_dialog = Some(dlg);
        self.dialogs.active_dialog_dirty = false;
        self.dialogs.active_dialog_was_open = false;
        self.dialogs.confirm_discard_active_dialog = false;
    }

    /// 统一关闭并清零全部文档弹窗（先回滚挂起的实时预览事务，保证原标签 Undo 栈零损失）
    pub fn clear_document_dialogs_and_rollback(&mut self) {
        dialogs::rollback_pending_dialog_preview(self, None);
        self.dialogs.clear_document_dialogs();
    }

    /// 打开新建元件弹窗并自动向下继承当前文档的设备主材预设与装配上下文
    pub fn open_new_dialog(&mut self, mut dlg: ActiveDialog) {
        if !self.can_mutate_geometry("新建元件") {
            return;
        }
        if let Some(tab) = self.engine.current() {
            let has_main = tab.doc.assemblies.iter().any(|a| !a.main_chain.is_empty());
            if dlg.requires_parent_main() && !has_main {
                self.ui.active_ribbon = RibbonTab::MainParts;
                self.engine.status_message =
                    "当前设备尚无主构件，已切至「主构件」页签，请先添加筒体或封头后再挂载附属件"
                        .to_string();
                return;
            }
            dlg.apply_material_preset(&tab.doc.meta.material_preset);
            dlg.hydrate_from_doc(&tab.doc);
        }
        dlg.apply_modeling_context(self);
        self.open_active_dialog(dlg);
    }

    /// 打开设备主材预设弹窗（借鉴 VCAD `mainmt`）
    pub fn open_material_preset_dialog(&mut self) {
        // 审图只读门禁：主材预设影响新建元件继承与主壳体换材，与几何编辑共用同一闸口
        if !self.can_mutate_geometry("编辑设备主材预设") {
            return;
        }
        if let Some(tab) = self.engine.current() {
            self.dialogs.project_dialog = Some(ProjectDialog::MaterialPresetEditor(
                tab.doc.meta.material_preset.clone(),
            ));
        }
    }

    /// 打开企业数据库管理中心（自定义 `.pvedb`）
    pub fn open_enterprise_settings_dialog(&mut self) {
        let state = enterprise_db_dialog::EnterpriseDbDialogState::load_for_app(self);
        self.dialogs.project_dialog = Some(ProjectDialog::EnterpriseDb(Box::new(state)));
    }

    /// 打开工程规范速查工具箱
    pub fn open_code_handbook_dialog(&mut self) {
        let state = handbook_dialog::CodeHandbookState::from_app(self);
        self.dialogs.project_dialog = Some(ProjectDialog::CodeHandbook(state));
    }

    /// 打开可编辑技术特性表 & GB/T 150 材料库弹窗
    pub fn open_tech_spec_dialog(&mut self) {
        // T3 审图只读门禁：与几何编辑共用同一闸口
        if !self.can_mutate_geometry("编辑技术特性表") {
            return;
        }
        if let Some(tab) = self.engine.current() {
            // 派生字段在打开时一次性核算，弹窗内只读回显并标注来源
            self.dialogs.tech_spec_derived = Some(tech_spec_dialog::TechSpecDerived::from_tab(tab));
            self.dialogs.project_dialog = Some(ProjectDialog::TechSpecAndMaterial {
                meta: tab.doc.meta.clone(),
                mat_query: String::new(),
            });
        }
    }

    /// 打开完整 14 列报价单 & PricingProfile 在线配置弹窗
    pub fn open_quote14_dialog(&mut self) {
        // 报价单价属商务数据而非几何：审图模式下按「可改但需确认并在横幅注明」放行
        // （最终口径待用户裁决，见 docs/evolution/LEDGER.md v2.4.0 升级账）
        if !self.can_mutate_quote_pricing() {
            return;
        }
        if let Some(tab) = self.engine.current() {
            self.dialogs.project_dialog = Some(ProjectDialog::Quote14 {
                profile: tab.pricing_profile.clone(),
                show_profile_editor: tab.pricing_profile.missing_tbd_fields().len() > 2,
                cache: None,
            });
        }
    }

    /// 干涉检查统一入口：开启 3D 干涉与净距高亮并打开干涉检查报告弹窗
    ///
    /// Ribbon「干涉净距」按钮与 `inspect.clash` 注册命令两个入口必须共用本函数，
    /// 保证「弹窗 / 提示 / 高亮参数」行为完全一致（重复触发只保持高亮，不翻转关闭；
    /// 显隐开关仍由视图菜单「高亮干涉与安全净距告警构件」复选项单独控制）。
    pub fn open_clash_check_dialog(&mut self) {
        if let Some(tab) = self.engine.current_mut() {
            tab.viewport.highlight_clashes = true;
        }
        self.open_active_dialog(ActiveDialog::ClashReport);
    }

    /// 打开高惠风格 BOM 零部件明细弹窗
    pub fn open_bom_dialog(&mut self) {
        self.dialogs.project_dialog = Some(ProjectDialog::BomTable {
            active_tab: project_dialogs::BomViewTab::DetailBySection,
            filter_text: String::new(),
            cache: None,
        });
    }

    /// 打开 CAPP 制造工艺过程卡 & 焊缝汇总弹窗
    pub fn open_capp_dialog(&mut self) {
        self.dialogs.project_dialog = Some(ProjectDialog::CappAndWelds { cache: None });
    }

    pub fn open_strength_calc_dialog(&mut self) {
        let hazard_group = self
            .engine
            .current()
            .map(pv_engine::DocumentTab::infer_hazard_group)
            .unwrap_or(pv_engine::MediumHazardGroup::Group2General);
        self.dialogs.project_dialog = Some(ProjectDialog::StrengthCalc {
            hazard_group,
            check_full_vacuum: false,
            cache: None,
        });
    }

    pub fn open_export_config_dialog(&mut self) {
        let (tag, inferred_hazard) = self
            .engine
            .current()
            .map(|t| {
                (
                    t.doc.meta.equipment_tag.clone(),
                    t.infer_hazard_group() == pv_engine::MediumHazardGroup::Group1ToxicOrExplosive,
                )
            })
            .unwrap_or_else(|| ("vessel".to_string(), false));
        let bundle_dir = self.export_file_path(&format!("{tag}_工程交付包"));
        let dxf_path = self.export_file_path(&format!("{tag}.dxf"));
        let step_path = self.export_file_path(&format!("{tag}.stp"));
        self.dialogs.project_dialog = Some(ProjectDialog::ExportConfig {
            bundle_dir,
            output_dir: self.io.export_prefs.output_dir.clone(),
            high_hazard_medium: inferred_hazard || self.io.export_prefs.high_hazard_medium,
            check_full_vacuum: self.io.export_prefs.check_full_vacuum,
            dxf_path,
            dxf_opts: self.io.export_prefs.dxf_opts.clone(),
            step_path,
            step_opts: self.io.export_prefs.step_opts.clone(),
        });
    }

    fn current_doc_default_stem(&self) -> String {
        self.engine
            .current()
            .and_then(|t| {
                t.source_path.as_deref().and_then(|p| {
                    std::path::Path::new(p)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                })
            })
            .or_else(|| {
                self.engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| "vessel".to_string())
    }

    fn resolve_default_save_dir(&self) -> Option<String> {
        if let Some(dir) = self.engine.current().and_then(|t| {
            t.source_path
                .as_deref()
                .and_then(|p| std::path::Path::new(p).parent())
                .filter(|d| !d.as_os_str().is_empty() && d.is_dir())
                .map(|d| d.to_string_lossy().into_owned())
        }) {
            return Some(dir);
        }
        let projects_dir = pv_storage::app_paths::AppPaths::resolve()
            .data_dir
            .join("projects");
        if projects_dir.is_dir() {
            return Some(projects_dir.to_string_lossy().into_owned());
        }
        let exp = std::path::Path::new(self.io.export_prefs.output_dir.trim());
        exp.is_dir().then(|| exp.to_string_lossy().into_owned())
    }

    /// 规范 `.pvdoc` 后缀、确保父目录存在并保存当前激活文档，同时更新最近打开记录
    pub fn save_current_document_to_path(&mut self, raw_path: &str) -> bool {
        if self.review.ai_trial_preview.is_some() {
            self.engine.status_message =
                "AI 试改预览尚未确认：请先在顶部提示条点击「采纳并写入模型」或「一键还原改前」再保存"
                    .to_string();
            return false;
        }
        let target_path = project_dialogs::ensure_pvdoc_extension(raw_path);
        let p = std::path::Path::new(&target_path);
        if let Some(parent) = p.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let op = self.diag.next_op_id();
        self.diag
            .record_event(op, "INFO", "io", &format!("保存文档：{target_path}"));
        let outcome = match self
            .engine
            .try_dispatch_export(ExportCommand::SaveDocument {
                path: target_path.clone(),
            }) {
            Ok(outcome) => outcome,
            Err(err) => pv_engine::CommandOutcome {
                ok: false,
                message: err.to_string(),
                active_tab: self.engine.active_tab,
                scene_revision: self.engine.current().map(|t| t.scene.revision).unwrap_or(0),
            },
        };
        if outcome.ok {
            project_dialogs::record_recent_file(&mut self.io.recent_files, &target_path);
        }
        outcome.ok && self.engine.current().is_some_and(|t| !t.doc.dirty)
    }

    /// 快捷保存当前文档
    pub fn quick_save_current_document(&mut self, ctx: &egui::Context) -> bool {
        if self.review.ai_trial_preview.is_some() {
            self.engine.status_message =
                "AI 试改预览尚未确认：请先在顶部提示条点击「采纳并写入模型」或「一键还原改前」再保存"
                    .to_string();
            return false;
        }
        let direct_path = self.engine.current().and_then(|t| {
            t.source_path
                .as_ref()
                .filter(|p| !p.to_ascii_lowercase().ends_with(".ghpv"))
                .cloned()
        });
        if let Some(path) = direct_path {
            self.save_current_document_to_path(&path)
        } else {
            self.trigger_native_save_pvdoc(ctx);
            false
        }
    }

    /// 直接呼出系统原生打开文件对话选取 `.pvdoc` / `.ghpv`
    pub fn trigger_native_open_project(&mut self, ctx: &egui::Context) {
        if self.io.native_picker.is_busy() {
            self.engine.status_message = "系统文件选择框已打开，请先完成或取消当前选择".to_string();
            return;
        }
        self.io
            .native_picker
            .start(project_dialogs::NativePickTarget::ModelFile, ctx.clone());
    }

    /// 打开工作区管理器并立即拉起系统原生文件夹选择器
    pub fn trigger_native_open_folder_dialog(&mut self, ctx: &egui::Context) {
        self.open_project_file_io_dialog();
        if !self.io.native_picker.is_busy() {
            self.io
                .native_picker
                .start(project_dialogs::NativePickTarget::Folder, ctx.clone());
        }
    }

    /// 直接呼出系统原生文件框导入 `.stl` / `.obj` 参考底模
    pub fn trigger_native_import_reference_mesh(&mut self, ctx: &egui::Context) {
        if self.io.native_picker.is_busy() {
            self.engine.status_message = "系统文件选择框已打开，请先完成或取消当前选择".to_string();
            return;
        }
        self.io.native_picker.start(
            project_dialogs::NativePickTarget::ReferenceMesh,
            ctx.clone(),
        );
    }

    /// 直接呼出系统原生保存框另存为 `.pvdoc`
    pub fn trigger_native_save_pvdoc(&mut self, ctx: &egui::Context) {
        if self.review.ai_trial_preview.is_some() {
            self.engine.status_message =
                "AI 试改预览尚未确认：请先在顶部提示条点击「采纳并写入模型」或「一键还原改前」再保存"
                    .to_string();
            return;
        }
        if self.io.native_picker.is_busy() {
            self.engine.status_message = "系统文件保存框已打开，请先完成或取消当前选择".to_string();
            return;
        }
        let dir = self.resolve_default_save_dir();
        let stem = self.current_doc_default_stem();
        save_guard::record_save_origin(self);
        self.io.native_picker.start_with_default(
            project_dialogs::NativePickTarget::SavePvdoc,
            dir,
            &stem,
            ctx.clone(),
        );
    }

    /// 直接呼出系统原生保存框导出 `.ghpv` 兼容归档包
    pub fn trigger_native_export_ghpv(&mut self, ctx: &egui::Context) {
        if self.io.native_picker.is_busy() {
            self.engine.status_message = "系统文件保存框已打开，请先完成或取消当前选择".to_string();
            return;
        }
        let dir = Some(self.io.export_prefs.output_dir.clone());
        let stem = self.current_doc_default_stem();
        self.io.native_picker.start_with_default(
            project_dialogs::NativePickTarget::SaveGhpv,
            dir,
            &stem,
            ctx.clone(),
        );
    }

    /// 在导出设置窗中拉起系统原生文件夹框选择默认导出目录
    pub fn trigger_native_pick_export_dir(&mut self, ctx: &egui::Context) {
        if !self.io.native_picker.is_busy() {
            self.io
                .native_picker
                .start(project_dialogs::NativePickTarget::ExportDir, ctx.clone());
        }
    }

    /// 另存成功后继续推进等待中的标签页关闭或整体退出流程
    pub fn advance_pending_close_after_save(&mut self, ctx: &egui::Context) {
        let Some(after_close) = self.dialogs.pending_after_save_close.take() else {
            return;
        };
        match after_close {
            PendingCloseAction::CloseTab(idx) => {
                self.clear_document_dialogs_and_rollback();
                self.engine.close_tab(idx);
                self.ui.clear_selection_and_drafts();
            }
            PendingCloseAction::ExitApp => {
                self.begin_save_all_dirty_and_exit(ctx);
            }
        }
    }

    /// 多脏标签页顺序保存与退出闭环
    pub fn begin_save_all_dirty_and_exit(&mut self, ctx: &egui::Context) {
        loop {
            let Some(first_dirty) = self.engine.tabs.iter().position(|t| t.doc.dirty) else {
                self.dialogs.pending_close_action = None;
                self.dialogs.pending_after_save_close = None;
                self.dialogs.allow_force_exit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            };
            self.engine.active_tab = first_dirty;
            let has_pvdoc_path = self.engine.tabs[first_dirty]
                .source_path
                .as_ref()
                .is_some_and(|p| !p.to_ascii_lowercase().ends_with(".ghpv"));
            if has_pvdoc_path {
                if !self.quick_save_current_document(ctx) {
                    self.dialogs.pending_after_save_close = None;
                    return;
                }
            } else {
                self.dialogs.pending_after_save_close = Some(PendingCloseAction::ExitApp);
                self.trigger_native_save_pvdoc(ctx);
                return;
            }
        }
    }

    /// 每帧非阻塞轮询全局原生文件/目录选择任务
    pub fn poll_native_picker(&mut self, ctx: &egui::Context) {
        if self.io.native_picker.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        let Some((target, picked)) = self.io.native_picker.poll() else {
            return;
        };
        use project_dialogs::NativePickTarget;
        match (target, picked) {
            (NativePickTarget::ModelFile, Some(chosen)) => {
                let op = self.diag.next_op_id();
                self.diag
                    .record_event(op, "INFO", "io", &format!("打开文件：{chosen}"));
                let _ = project_dialogs::open_or_route_local_file(self, &chosen);
            }
            (NativePickTarget::ReferenceMesh, Some(chosen)) => {
                let path = std::path::Path::new(chosen.trim());
                if !project_dialogs::is_reference_mesh_file(path) {
                    self.engine.status_message =
                        format!("导入底模失败：支持 .stl/.obj/.3mf/.glb/.gltf（{chosen}）");
                } else {
                    let scale =
                        if let Some(ProjectDialog::ProjectFileIo { ref_mesh_scale, .. }) =
                            &self.dialogs.project_dialog
                        {
                            *ref_mesh_scale
                        } else {
                            1.0
                        };
                    let outcome = self
                        .try_dispatch_core_command(EngineCommand::LoadReferenceMesh {
                            path: chosen.clone(),
                            scale,
                        })
                        .map(|o| o.ok)
                        .unwrap_or(false);
                    if outcome {
                        project_dialogs::record_recent_file(&mut self.io.recent_files, &chosen);
                    }
                }
            }
            (NativePickTarget::Folder, Some(chosen)) => {
                let p = std::path::Path::new(chosen.trim());
                if p.is_dir() {
                    self.spawn_async_dir_scan(chosen, false);
                }
            }
            (NativePickTarget::SavePvdoc, Some(chosen)) => {
                let origin = self.dialogs.pending_save_pvdoc_origin.take();
                let current_uid = self.engine.current().map(|t| t.tab_uid);
                if !save_guard::save_pvdoc_target_matches(origin, current_uid) {
                    self.engine.status_message =
                        "另存为的来源文档已切换，已取消本次保存；请回到原文档或重新为当前文档另存"
                            .to_string();
                    self.dialogs.pending_after_save_close = None;
                } else if self.save_current_document_to_path(&chosen) {
                    self.advance_pending_close_after_save(ctx);
                } else {
                    self.dialogs.pending_after_save_close = None;
                }
            }
            (NativePickTarget::SavePvdoc, None) => {
                self.dialogs.pending_save_pvdoc_origin = None;
                if self.dialogs.pending_after_save_close.take().is_some() {
                    self.engine.status_message = "已取消文件另存，终止后续关闭/退出".to_string();
                } else {
                    self.engine.status_message = "已取消保存文件选择".to_string();
                }
            }
            (NativePickTarget::SaveGhpv, Some(chosen)) => {
                let path = project_dialogs::ensure_ghpv_extension(&chosen);
                let p = std::path::Path::new(&path);
                if let Some(parent) = p.parent()
                    && !parent.as_os_str().is_empty()
                {
                    let _ = std::fs::create_dir_all(parent);
                }
                self.engine
                    .dispatch_export(ExportCommand::ExportGhpv { path });
            }
            (NativePickTarget::ExportDir, Some(chosen)) => {
                let dir = chosen.trim().to_string();
                if !dir.is_empty() {
                    self.io.export_prefs.output_dir = dir.clone();
                    let _ = project_dialogs::save_export_preferences(&self.io.export_prefs);
                    let tag = self.current_doc_default_stem();
                    if let Some(ProjectDialog::ExportConfig {
                        output_dir,
                        bundle_dir,
                        dxf_path,
                        step_path,
                        ..
                    }) = &mut self.dialogs.project_dialog
                    {
                        *output_dir = dir.clone();
                        let base = std::path::PathBuf::from(&dir);
                        *bundle_dir = base
                            .join(format!("{tag}_工程交付包"))
                            .to_string_lossy()
                            .into_owned();
                        *dxf_path = base
                            .join(format!("{tag}.dxf"))
                            .to_string_lossy()
                            .into_owned();
                        *step_path = base
                            .join(format!("{tag}.stp"))
                            .to_string_lossy()
                            .into_owned();
                    }
                    self.engine.status_message = format!("已更新默认导出目录：{dir}");
                }
            }
            (
                NativePickTarget::ModelFile
                | NativePickTarget::ReferenceMesh
                | NativePickTarget::Folder
                | NativePickTarget::SaveGhpv
                | NativePickTarget::ExportDir,
                None,
            ) => {
                self.engine.status_message = "已取消文件或目录选择".to_string();
            }
            (NativePickTarget::AiConditionFile | NativePickTarget::AiWorkspaceDir, _) => {}
        }
    }

    pub fn open_project_file_io_dialog(&mut self) {
        let scanned = project_dialogs::scan_local_pvdoc_files();
        let projects_dir = pv_storage::app_paths::AppPaths::resolve()
            .data_dir
            .join("projects");
        self.dialogs.project_dialog = Some(ProjectDialog::ProjectFileIo {
            scanned_files: scanned,
            folder_path: projects_dir.to_string_lossy().into_owned(),
            folder_scanned_files: Vec::new(),
            folder_ref_meshes: Vec::new(),
            ref_mesh_scale: 1.0,
        });
    }

    /// 处理从系统文件管理器拖入窗口的 `.pvdoc`/`.ghpv` 模型、`.stl`/`.obj` 参考底模或文件夹
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let (dropped, hovering) =
            ctx.input(|i| (i.raw.dropped_files.clone(), !i.raw.hovered_files.is_empty()));

        if hovering {
            let rect = ctx.content_rect();
            #[allow(deprecated)]
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("ghpv_drop_overlay"),
            ));
            painter.rect_filled(
                rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(18, 66, 128, 72),
            );
            let banner = egui::Rect::from_center_size(rect.center(), egui::vec2(500.0, 76.0));
            painter.rect(
                banner,
                egui::CornerRadius::same(8),
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 245),
                egui::Stroke::new(2.0, theme::ACCENT_BLUE),
                egui::StrokeKind::Inside,
            );
            painter.text(
                banner.center(),
                egui::Align2::CENTER_CENTER,
                "松开鼠标即可导入 .pvdoc/.ghpv/.sc 模型、.stl/.obj 底模，或 .xlsx/.docx/.csv/.json/.dxf/.txt AI 工艺条件\n（拖入文件夹将自动递归扫描，单次最多打开 12 个模型 / 6 个底模）",
                egui::FontId::proportional(12.4),
                theme::ACCENT_DARK,
            );
        }

        if dropped.is_empty() {
            return;
        }

        let mut model_paths: Vec<String> = Vec::new();
        let mut ref_mesh_paths: Vec<String> = Vec::new();
        let mut ai_cond_paths: Vec<String> = Vec::new();
        let mut dir_paths: Vec<String> = Vec::new();
        let mut skipped_other = 0_usize;
        for file in dropped {
            let path = file.path();
            if path.is_dir() {
                dir_paths.push(path.to_string_lossy().into_owned());
            } else if project_dialogs::is_supported_model_file(path) {
                model_paths.push(path.to_string_lossy().to_string());
            } else if project_dialogs::is_reference_mesh_file(path) {
                ref_mesh_paths.push(path.to_string_lossy().to_string());
            } else if ai_file_ingest::is_ai_condition_file(path) {
                ai_cond_paths.push(path.to_string_lossy().to_string());
            } else {
                skipped_other += 1;
            }
        }
        model_paths.sort();
        model_paths.dedup();
        ref_mesh_paths.sort();
        ref_mesh_paths.dedup();
        ai_cond_paths.sort();
        ai_cond_paths.dedup();
        dir_paths.sort();
        dir_paths.dedup();

        if !ai_cond_paths.is_empty() {
            self.ui.show_inspector_panel = true;
            self.ui.inspector_tab = InspectorTab::AiModeling;
            ai_file_ingest::ingest_batch_files_into_ai_chat(self, &ai_cond_paths);
        }

        if !dir_paths.is_empty() {
            let has_only_dirs = model_paths.is_empty() && ref_mesh_paths.is_empty();
            self.spawn_async_dirs_scan(dir_paths, true);
            if has_only_dirs {
                return;
            }
        }

        if model_paths.is_empty() && ref_mesh_paths.is_empty() {
            if !ai_cond_paths.is_empty() {
                self.engine.status_message = format!(
                    "已通过拖放将 {} 个工程条件文件送入「AI 工艺建模」解析",
                    ai_cond_paths.len()
                );
                return;
            }
            self.engine.status_message = if skipped_other > 0 {
                format!(
                    "拖入的 {skipped_other} 个文件暂不支持导入（支持 .pvdoc/.ghpv/.sc 模型、.stl/.obj 底模与 .xlsx/.docx/.csv/.json/.dxf/.txt 条件文件）"
                )
            } else {
                "拖入的文件夹中未找到支持的模型、底模或工艺条件文件".to_string()
            };
            return;
        }

        const MAX_BATCH: usize = 12;
        const MAX_REF: usize = 6;
        let selected_models: Vec<String> = model_paths.into_iter().take(MAX_BATCH).collect();
        let queued_models = selected_models.len();
        if !selected_models.is_empty() {
            self.spawn_async_load_files(selected_models);
        }
        let mut loaded_refs = 0_usize;
        for mp in ref_mesh_paths.into_iter().take(MAX_REF) {
            self.dispatch_core_command(EngineCommand::LoadReferenceMesh {
                path: mp,
                scale: 1.0,
            });
            loaded_refs += 1;
        }
        if queued_models > 0 && loaded_refs > 0 {
            self.engine.status_message = format!(
                "已叠加 {loaded_refs} 个只读参考底模，并在后台异步加载 {queued_models} 个模型"
            );
        } else if skipped_other > 0 && queued_models > 0 {
            self.engine.status_message = format!(
                "已在后台异步加载 {queued_models} 个模型（忽略 {skipped_other} 个不支持格式的文件）"
            );
        }
    }

    pub fn open_dxf_preview_dialog(&mut self) {
        self.dialogs.project_dialog = Some(ProjectDialog::Drawing2DPreview(Box::new(
            drawing_2d_preview::Drawing2DPreviewState::new(false),
        )));
    }

    /// 打开 3D 直出筒体环纵焊缝展开图实时预览弹窗
    pub fn open_fab_unfold_preview_dialog(&mut self) {
        self.dialogs.project_dialog = Some(ProjectDialog::Drawing2DPreview(Box::new(
            drawing_2d_preview::Drawing2DPreviewState::new(true),
        )));
    }

    /// 打开 3D 当前可见构件正交消隐轮廓预览弹窗
    pub fn open_visible_projection_preview_dialog(&mut self) {
        self.dialogs.project_dialog = Some(ProjectDialog::Drawing2DPreview(Box::new(
            drawing_2d_preview::Drawing2DPreviewState::new_with_mode(
                drawing_2d_preview::PreviewMode::VisibleProjection,
            ),
        )));
    }

    /// 重新扫描本地 `plugins/` 目录刷新插件清单
    pub fn reload_plugins(&mut self) {
        self.io.plugins = plugins::PluginRegistry::discover_default();
        let cnt = self.io.plugins.plugins.len();
        let warn_cnt = self.io.plugins.load_warnings.len();
        self.engine.status_message = if warn_cnt > 0 {
            format!("已重新扫描 plugins/：加载 {cnt} 个插件（{warn_cnt} 个清单解析告警）")
        } else {
            format!("已重新扫描 plugins/：加载 {cnt} 个插件")
        };
    }

    /// 按索引运行指定本地插件
    pub fn run_plugin_by_index(&mut self, idx: usize) {
        let Some(plugin) = self.io.plugins.plugins.get(idx).cloned() else {
            return;
        };
        match plugin.manifest.kind {
            plugins::PluginKind::PricingProfile => {
                match plugins::load_pricing_profile_plugin(&plugin) {
                    Ok(profile) => {
                        if self.dispatch_core_command(EngineCommand::UpdatePricingProfile {
                            profile: profile.clone(),
                        }) {
                            self.dispatch_core_command(EngineCommand::ComputeQuote {
                                profile_override: Some(profile),
                            });
                        }
                    }
                    Err(err) => {
                        self.engine.status_message = err;
                    }
                }
            }
            plugins::PluginKind::Command => {
                if let Some(running) = &self.io.pending_plugin {
                    self.engine.status_message = format!(
                        "插件「{}」正在后台运行中（已耗时 {}s），请等待完成后再启动新插件",
                        running.plugin_name,
                        running.elapsed_secs()
                    );
                    return;
                }
                let Some(doc) = self.engine.current().map(|t| t.doc.clone()) else {
                    self.engine.status_message = "当前无打开的设备文档，无法运行插件".to_string();
                    return;
                };
                let name = plugin.manifest.name.clone();
                self.io.pending_plugin = Some(plugins::start_command_plugin(plugin, doc));
                self.engine.status_message = format!(
                    "正在后台运行插件「{name}」（超时上限 {}s）...",
                    plugins::PLUGIN_TIMEOUT_SECS
                );
            }
        }
    }

    /// 解析统一导出文件路径
    pub fn export_file_path(&mut self, filename: &str) -> String {
        let env_dir = std::env::var("PVSTUDIO_EXPORT_DIR")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let base_str = env_dir.unwrap_or_else(|| {
            let trimmed = self.io.export_prefs.output_dir.trim();
            if trimmed.is_empty() {
                pv_storage::app_paths::AppPaths::resolve()
                    .export_dir
                    .display()
                    .to_string()
            } else {
                trimmed.to_string()
            }
        });
        std::path::PathBuf::from(base_str)
            .join(filename)
            .to_string_lossy()
            .into_owned()
    }

    /// 判定引擎命令在审图只读模式下是否应被拦截（直接复用 `EngineCommand::is_document_mutating` 唯一真源，
    /// 并叠加审图模式特例：放行批注记录、模式切换与新建/预设切换，拦截检查点写入）
    pub(crate) fn is_document_mutating(cmd: &EngineCommand) -> bool {
        match cmd {
            EngineCommand::BatchTransaction { commands, .. } => {
                commands.iter().any(Self::is_document_mutating)
            }
            EngineCommand::AddReviewNote { .. }
            | EngineCommand::ToggleNoteResolved { .. }
            | EngineCommand::SetWorkMode { .. }
            | EngineCommand::NewEmptyDocument
            | EngineCommand::OpenPreset { .. } => false,
            EngineCommand::SaveCheckpoint { .. } => true,
            other => other.is_document_mutating(),
        }
    }

    /// 桌面端核心引擎命令统一派发闸口：审图只读模式下（且非 AI 试改预览态）拦截全部写模型命令
    /// 桌面端核心引擎命令统一派发闸口：带审图模式只读守卫与全局安全拦截
    pub fn dispatch_core_command(&mut self, cmd: EngineCommand) -> bool {
        if self.review.review_mode_active
            && self.review.ai_trial_preview.is_none()
            && Self::is_document_mutating(&cmd)
        {
            self.engine.status_message =
                "当前处于审图批注只读模式，已拦截修改模型命令；如需试改请点击「AI 试改」或切换至三维建模设计"
                    .to_string();
            return false;
        }
        if matches!(
            cmd,
            EngineCommand::NewEmptyDocument | EngineCommand::OpenPreset { .. }
        ) {
            self.clear_document_dialogs_and_rollback();
        }
        self.engine.dispatch(cmd);
        true
    }

    /// 桌面端核心引擎命令统一派发闸口（带结果返回，供需要读取 `CommandOutcome` 的调用方使用）
    pub fn try_dispatch_core_command(
        &mut self,
        cmd: EngineCommand,
    ) -> Result<pv_engine::CommandOutcome, String> {
        if self.review.review_mode_active
            && self.review.ai_trial_preview.is_none()
            && Self::is_document_mutating(&cmd)
        {
            let msg = "当前处于审图批注只读模式，已拦截修改模型命令；如需试改请点击「AI 试改」或切换至三维建模设计".to_string();
            self.engine.status_message = msg.clone();
            return Err(msg);
        }
        self.engine.try_dispatch(cmd).map_err(|e| e.to_string())
    }

    /// 统一导出拦截入口：导出与文档文件 I/O 命令先弹窗确认路径
    pub fn dispatch_or_confirm_export(&mut self, cmd: ExportCommand) {
        let export_meta: Option<(&'static str, String, Option<String>)> = match &cmd {
            ExportCommand::ExportStep { path, .. } => {
                Some(("3D 装配模型 (STEP)", path.clone(), None))
            }
            ExportCommand::ExportDxf { path, .. } => {
                Some(("2D 工程施工图 (DXF)", path.clone(), None))
            }
            ExportCommand::ExportDwg { path, .. } => {
                Some(("2D 工程施工图 (原生 DWG)", path.clone(), None))
            }
            ExportCommand::ExportPartDrawings { output_dir, .. } => {
                Some(("独立部件图集 (目录)", output_dir.clone(), None))
            }
            ExportCommand::ExportFabricationDxf { path, .. } => {
                Some(("制造排板与开孔下料图 (DXF)", path.clone(), None))
            }
            ExportCommand::ExportVisibleProjectionDxf { path, .. } => {
                Some(("当前可见模型投影轮廓 (DXF)", path.clone(), None))
            }
            ExportCommand::ExportMesh { path, .. } => Some(("三维网格模型", path.clone(), None)),
            ExportCommand::ExportHlrIsometricDxf { path, .. } => {
                Some(("HLR 消隐轴测图 (DXF)", path.clone(), None))
            }
            ExportCommand::ExportFoundationPackage {
                dxf_path, csv_path, ..
            } => Some((
                "土建基础提资包 (DXF + CSV)",
                dxf_path.clone(),
                Some(csv_path.clone()),
            )),
            ExportCommand::ExportGhpv { path } => {
                Some(("兼容工程模型 (.ghpv)", path.clone(), None))
            }
            ExportCommand::ExportFeaInp { path, .. } => {
                Some(("FEA 中面壳单元 (.inp)", path.clone(), None))
            }
            ExportCommand::ExportPdmsMacro { path, .. } => {
                Some(("PDMS/E3D 宏脚本 (.mac)", path.clone(), None))
            }
            ExportCommand::ExportNozzleDataCsv { path } => {
                Some(("管口提资表 (CSV)", path.clone(), None))
            }
            ExportCommand::ExportHtmlDelivery { path, .. } => {
                Some(("离线 3D 看图包 (.html)", path.clone(), None))
            }
            ExportCommand::ExportDeliveryBundle { output_dir, .. } => {
                Some(("一键全套工程交付包 (目录)", output_dir.clone(), None))
            }
            ExportCommand::ExportSw6Transfer { path } => {
                Some(("SW6 数据桥中转文件 (.json)", path.clone(), None))
            }
            ExportCommand::GenerateCappCard {
                output_md_path: Some(path),
            } => Some(("CAPP 制造工艺过程卡 (Markdown)", path.clone(), None)),
            _ => None,
        };
        if let Some((label, target_path, extra_path)) = export_meta {
            let op = self.diag.next_op_id();
            self.diag.record_event(
                op,
                "INFO",
                "export",
                &format!("请求导出 {label} -> {target_path}"),
            );
            self.dialogs.pending_export_action = Some(PendingExportAction::EngineCommand {
                label: label.to_string(),
                target_path,
                extra_path,
                command: Box::new(cmd),
            });
        } else {
            self.engine.dispatch_export(cmd);
        }
    }

    /// 请求导出文本文件
    pub fn request_export_text_file(
        &mut self,
        label: impl Into<String>,
        target_path: String,
        content: String,
    ) {
        self.dialogs.pending_export_action = Some(PendingExportAction::TextFile {
            label: label.into(),
            target_path,
            content,
        });
    }

    /// 在操作系统文件管理器中打开指定目录
    pub fn open_directory_in_os(dir: &std::path::Path) {
        let _ = std::fs::create_dir_all(dir);
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(dir).spawn();
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("explorer").arg(dir).spawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }

    /// 安全删除构件
    pub fn request_delete_node(&mut self, node_id: pv_model::NodeId) {
        if !self.can_mutate_geometry("删除构件") {
            return;
        }
        let confirm = self.engine.current().and_then(|tab| {
            tab.doc.find_main(node_id).and_then(|mc| {
                (!mc.attachments.is_empty()).then(|| PendingDeleteAction::Node {
                    node_id,
                    name: mc.name.clone(),
                    child_count: mc.attachments.len(),
                })
            })
        });
        if let Some(action) = confirm {
            self.dialogs.pending_delete_action = Some(action);
        } else {
            self.dispatch_core_command(EngineCommand::DeleteNode { node_id });
            if self.engine.status_message
                != "当前处于审图批注只读模式，已拦截修改模型命令；如需试改请点击「AI 试改」或切换至三维建模设计"
                && !self
                    .engine
                    .status_message
                    .contains(pv_engine::SHORTCUT_UNDO)
            {
                self.engine
                    .status_message
                    .push_str(&format!("（{} 可撤销）", pv_engine::SHORTCUT_UNDO));
            }
        }
    }

    /// 安全删除装配点
    pub fn request_delete_assembly(&mut self, index: usize) {
        if !self.can_mutate_geometry("删除装配点") {
            return;
        }
        let confirm = self.engine.current().and_then(|tab| {
            tab.doc.assemblies.get(index).and_then(|ap| {
                (!ap.main_chain.is_empty()).then(|| PendingDeleteAction::AssemblyPoint {
                    index,
                    name: ap.name.clone(),
                    part_count: ap.main_chain.len(),
                })
            })
        });
        if let Some(action) = confirm {
            self.dialogs.pending_delete_action = Some(action);
        } else {
            self.dispatch_core_command(EngineCommand::DeleteAssemblyPoint {
                assembly_index: index,
            });
        }
    }

    /// 请求关闭指定文档标签
    pub fn request_close_tab(&mut self, idx: usize) {
        if self.engine.tabs.len() <= 1 {
            return;
        }
        // 先回滚任何尚未确认的轻悬浮预览事务，避免只开窗预览却误将原干净模型判成“未保存”或丢失原标签 Undo 栈
        dialogs::rollback_pending_dialog_preview(self, None);
        if self.engine.tabs.get(idx).is_some_and(|t| t.doc.dirty) {
            self.dialogs.pending_close_action = Some(PendingCloseAction::CloseTab(idx));
        } else {
            if matches!(
                self.dialogs.active_dialog,
                Some(ActiveDialog::ViewportConfig { .. })
            ) {
                dialogs::rollback_mesh_precision(self);
            }
            self.clear_document_dialogs_and_rollback();
            self.engine.close_tab(idx);
            self.ui.clear_selection_and_drafts();
        }
    }

    /// 每帧非阻塞轮询后台插件任务
    fn poll_pending_plugin(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.io.pending_plugin else {
            return;
        };
        let Some(result) = job.try_poll() else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        };
        let plugin_name = job.plugin_name.clone();
        self.io.pending_plugin = None;
        match result {
            Ok(out) => {
                let cmd_count = out.commands.len();
                let allowed = if cmd_count > 1 {
                    self.dispatch_core_command(EngineCommand::BatchTransaction {
                        label: format!("插件「{plugin_name}」批量操作"),
                        commands: out.commands,
                    })
                } else if let Some(cmd) = out.commands.into_iter().next() {
                    self.dispatch_core_command(cmd)
                } else {
                    true
                };
                if allowed {
                    if let Some(msg) = out.status_message {
                        self.engine.status_message = msg;
                    } else if !out.exported_files.is_empty() {
                        self.engine.status_message = format!(
                            "插件「{plugin_name}」已导出：{}",
                            out.exported_files.join(", ")
                        );
                    } else {
                        self.engine.status_message =
                            format!("插件「{plugin_name}」执行完成（已派发 {cmd_count} 条命令）");
                    }
                }
            }
            Err(err) => {
                self.engine.status_message = err;
            }
        }
    }

    /// 后台工作线程异步加载单个或批量 `.pvdoc` / `.ghpv` / `.sc` 模型（不阻塞 60fps UI 主循环）
    pub fn spawn_async_load_files(&mut self, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        if paths.len() == 1 {
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let file_name = std::path::Path::new(&path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&path)
                .to_string();
            let path_for_worker = path.clone();
            self.io.bg_pipeline.spawn_job_with_payload(
                TaskKind::BigFileLoad,
                0,
                0,
                format!("加载 {file_name}"),
                Box::new(move |token, progress| {
                    if token.is_cancelled() {
                        return Err("文件加载已取消".to_string());
                    }
                    progress.set_pct(25);
                    let (tab, message) = pv_engine::load_document_tab_from_path(&path_for_worker)
                        .map_err(|e| e.to_string())?;
                    if token.is_cancelled() {
                        return Err("文件加载已取消".to_string());
                    }
                    progress.set_pct(100);
                    Ok((
                        message.clone(),
                        Box::new(AsyncTabLoadedPayload {
                            path: path_for_worker,
                            tab: Box::new(tab),
                            message,
                        }),
                    ))
                }),
            );
            self.engine.status_message = format!("正在后台加载模型：{file_name}…");
        } else {
            let total = paths.len();
            self.io.bg_pipeline.spawn_job_with_payload(
                TaskKind::MultiFileLoad,
                0,
                0,
                format!("批量加载 {total} 份模型"),
                Box::new(move |token, progress| {
                    let mut loaded = Vec::new();
                    let mut errors = Vec::new();
                    for (idx, p) in paths.iter().enumerate() {
                        if token.is_cancelled() {
                            return Err("批量加载已取消".to_string());
                        }
                        let pct = (((idx + 1) * 100) / total.max(1)).min(100) as u8;
                        match pv_engine::load_document_tab_from_path(p) {
                            Ok((tab, msg)) => loaded.push((p.clone(), tab, msg)),
                            Err(err) => errors.push(format!("{p}: {err}")),
                        }
                        progress.set_pct(pct);
                    }
                    if token.is_cancelled() {
                        return Err("批量加载已取消".to_string());
                    }
                    let summary = if errors.is_empty() {
                        format!("批量加载完成：共 {} 份模型", loaded.len())
                    } else {
                        format!(
                            "批量加载完成：成功 {} 份，失败 {} 份",
                            loaded.len(),
                            errors.len()
                        )
                    };
                    Ok((
                        summary,
                        Box::new(AsyncMultiLoadedPayload { loaded, errors }),
                    ))
                }),
            );
            self.engine.status_message = format!("正在后台批量加载 {total} 份模型…");
        }
    }

    /// 后台线程递归扫描单/多个目录下的模型、`.stl/.obj` 底模与 AI 条件文件
    pub fn spawn_async_dirs_scan(&mut self, dir_paths: Vec<String>, open_loaded_batch: bool) {
        if dir_paths.is_empty() {
            return;
        }
        let primary_dir = dir_paths.first().cloned().unwrap_or_default();
        let primary_dir_display = primary_dir.clone();
        let dir_count = dir_paths.len();
        self.io.bg_pipeline.spawn_job_with_payload(
            TaskKind::DirScan,
            0,
            0,
            if dir_count > 1 {
                format!("扫描 {dir_count} 个目录")
            } else {
                "扫描项目目录".to_string()
            },
            Box::new(move |token, progress| {
                if token.is_cancelled() {
                    return Err("目录扫描已取消".to_string());
                }
                let mut models = Vec::new();
                let mut ref_meshes = Vec::new();
                let mut ai_conds = Vec::new();
                for (idx, dp) in dir_paths.iter().enumerate() {
                    if token.is_cancelled() {
                        return Err("目录扫描已取消".to_string());
                    }
                    let root = std::path::Path::new(dp);
                    models.extend(project_dialogs::scan_model_files_in_dir(root, 6));
                    ref_meshes.extend(project_dialogs::scan_reference_mesh_files_in_dir(root, 6));
                    for c in pv_ai::planner::batch_build::collect_batch_spec_files(root, 4) {
                        ai_conds.push(c.to_string_lossy().into_owned());
                    }
                    let pct = (((idx + 1) * 100) / dir_count.max(1)).min(100) as u8;
                    progress.set_pct(pct);
                }
                models.sort();
                models.dedup();
                ref_meshes.sort();
                ref_meshes.dedup();
                ai_conds.sort();
                ai_conds.dedup();
                let msg = format!(
                    "目录扫描完成：{} 个模型，{} 个 .stl/.obj 底模",
                    models.len(),
                    ref_meshes.len()
                );
                Ok((
                    msg,
                    Box::new(AsyncDirScanPayload {
                        dir_path: primary_dir,
                        models,
                        ref_meshes,
                        ai_conds,
                        open_loaded_batch,
                    }),
                ))
            }),
        );
        self.engine.status_message = if dir_count > 1 {
            format!("正在后台扫描 {dir_count} 个目录…")
        } else {
            format!("正在后台扫描目录：{primary_dir_display}…")
        };
    }

    /// 后台线程递归扫描单个目录下的模型与 `.stl/.obj` 底模文件
    pub fn spawn_async_dir_scan(&mut self, dir_path: String, open_loaded_batch: bool) {
        self.spawn_async_dirs_scan(vec![dir_path], open_loaded_batch);
    }

    /// 后台线程异步重算 14 列设备报价与 BOM（过期 revision 自动作废）
    pub fn spawn_async_quote_compute(&mut self) {
        let Some(tab) = self.engine.current() else {
            return;
        };
        let tab_uid = tab.tab_uid;
        let doc_rev = tab.scene.revision;
        let doc = tab.doc.clone();
        let scene = Arc::clone(&tab.scene);
        let profile = tab.pricing_profile.clone();
        self.io.bg_pipeline.spawn_job_with_payload(
            TaskKind::BomRecalc,
            tab_uid,
            doc_rev,
            "14 列报价核算".to_string(),
            Box::new(move |token, progress| {
                if token.is_cancelled() {
                    return Err("报价核算已取消".to_string());
                }
                progress.set_pct(30);
                let report = pv_engine::QuoteEngine::evaluate(&doc, &scene, &profile)
                    .map_err(|e| format!("报价核算失败：{e}"))?;
                if token.is_cancelled() {
                    return Err("报价核算已取消".to_string());
                }
                progress.set_pct(100);
                Ok((
                    "后台 14 列报价与 BOM 核算完成".to_string(),
                    Box::new(AsyncQuotePayload { report }),
                ))
            }),
        );
        self.engine.status_message = "正在后台核算 BOM 与 14 列报价…".to_string();
    }

    fn poll_background_pipeline(&mut self, ctx: &egui::Context) {
        let open_tabs: Vec<(u64, u64)> = self
            .engine
            .tabs
            .iter()
            .map(|t| (t.tab_uid, t.scene.revision))
            .collect();
        self.io.bg_pipeline.cancel_stale_for_open_tabs(&open_tabs);

        if self.io.bg_pipeline.has_active_jobs() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        for mut ev in self.io.bg_pipeline.poll_jobs() {
            if let Some(BackgroundJobResult::BackupFinished {
                path,
                bytes,
                manual,
                result,
                ..
            }) = ev.backup.take()
            {
                let op = self.diag.next_op_id();
                match result {
                    Ok(()) => {
                        self.diag.record_event(
                            op,
                            "INFO",
                            "backup",
                            &format!("后台备份完成：{path}（{bytes} 字节）"),
                        );
                        if manual {
                            self.engine.status_message =
                                format!("已备份当前模型至 {path}（{bytes} 字节）");
                        }
                    }
                    Err(err) => {
                        self.diag.record_event(
                            op,
                            "WARN",
                            "backup",
                            &format!("后台备份异常：{err}"),
                        );
                        if manual {
                            self.engine.status_message = format!("手动备份失败：{err}");
                        }
                    }
                }
                continue;
            }
            if ev.cancelled {
                continue;
            }
            match ev.kind {
                TaskKind::Backup => {}
                TaskKind::StepExport
                | TaskKind::DxfExport
                | TaskKind::DwgExport
                | TaskKind::PackageExport => {
                    let op = self.diag.next_op_id();
                    match ev.outcome {
                        Ok(msg) => {
                            self.diag.record_event(op, "INFO", "export", &msg);
                            self.engine.status_message = msg;
                        }
                        Err(err) => {
                            self.diag.record_event(op, "WARN", "export", &err);
                            self.engine.status_message = err;
                        }
                    }
                }
                TaskKind::BigFileLoad => {
                    let payload = ev.take_payload::<AsyncTabLoadedPayload>();
                    match (ev.outcome, payload) {
                        (Ok(_), Some(payload)) => {
                            project_dialogs::record_recent_file(
                                &mut self.io.recent_files,
                                &payload.path,
                            );
                            self.engine.attach_loaded_tab(
                                &payload.path,
                                *payload.tab,
                                payload.message,
                            );
                        }
                        (Err(err), _) => {
                            self.engine.status_message = err;
                        }
                        _ => {}
                    }
                }
                TaskKind::MultiFileLoad => {
                    if let Some(payload) = ev.take_payload::<AsyncMultiLoadedPayload>() {
                        let ok_cnt = payload.loaded.len();
                        let err_cnt = payload.errors.len();
                        for (p, tab, msg) in payload.loaded {
                            project_dialogs::record_recent_file(&mut self.io.recent_files, &p);
                            self.engine.attach_loaded_tab(&p, tab, msg);
                        }
                        self.engine.status_message = if err_cnt > 0 {
                            let hint = payload.errors.first().map_or("加载异常", String::as_str);
                            format!("批量加载完成：成功 {ok_cnt} 个，失败 {err_cnt} 个（{hint}）")
                        } else {
                            format!("已在后台打开 {ok_cnt} 个模型标签页")
                        };
                    } else if let Err(err) = ev.outcome {
                        self.engine.status_message = err;
                    }
                }
                TaskKind::DirScan => {
                    if let Some(payload) = ev.take_payload::<AsyncDirScanPayload>() {
                        if payload.open_loaded_batch {
                            const MAX_BATCH: usize = 12;
                            const MAX_REF: usize = 6;
                            if !payload.ai_conds.is_empty() {
                                self.ui.show_inspector_panel = true;
                                self.ui.inspector_tab = InspectorTab::AiModeling;
                                ai_file_ingest::ingest_batch_files_into_ai_chat(
                                    self,
                                    &payload.ai_conds,
                                );
                            }
                            let m_batch: Vec<String> =
                                payload.models.into_iter().take(MAX_BATCH).collect();
                            let m_cnt = m_batch.len();
                            if !m_batch.is_empty() {
                                self.spawn_async_load_files(m_batch);
                            }
                            let mut ref_cnt = 0_usize;
                            for mp in payload.ref_meshes.into_iter().take(MAX_REF) {
                                self.dispatch_core_command(EngineCommand::LoadReferenceMesh {
                                    path: mp,
                                    scale: 1.0,
                                });
                                ref_cnt += 1;
                            }
                            if m_cnt == 0 && ref_cnt == 0 && !payload.ai_conds.is_empty() {
                                self.engine.status_message = format!(
                                    "已从拖放目录解析 {} 个 AI 工程条件文件",
                                    payload.ai_conds.len()
                                );
                            } else if m_cnt == 0 && ref_cnt == 0 && payload.ai_conds.is_empty() {
                                self.engine.status_message =
                                    "拖入的文件夹中未找到支持的模型、底模或工艺条件文件"
                                        .to_string();
                            }
                        } else {
                            let m_cnt = payload.models.len();
                            let r_cnt = payload.ref_meshes.len();
                            if let Some(ProjectDialog::ProjectFileIo {
                                folder_path,
                                folder_scanned_files,
                                folder_ref_meshes,
                                ..
                            }) = &mut self.dialogs.project_dialog
                            {
                                *folder_path = payload.dir_path;
                                *folder_scanned_files = payload.models;
                                *folder_ref_meshes = payload.ref_meshes;
                            } else {
                                self.dialogs.project_dialog = Some(ProjectDialog::ProjectFileIo {
                                    scanned_files: project_dialogs::scan_local_pvdoc_files(),
                                    folder_path: payload.dir_path,
                                    folder_scanned_files: payload.models,
                                    folder_ref_meshes: payload.ref_meshes,
                                    ref_mesh_scale: 1.0,
                                });
                            }
                            self.engine.status_message = format!(
                                "目录扫描完成：发现 {m_cnt} 个模型文件、{r_cnt} 个 .stl/.obj 底模"
                            );
                        }
                    } else if let Err(err) = ev.outcome {
                        self.engine.status_message = err;
                    }
                }
                TaskKind::Preview2DRebuild => {
                    let payload = ev.take_payload::<AsyncPreview2DPayload>();
                    match (ev.outcome, payload) {
                        (Ok(_), Some(payload)) => {
                            if let Some(ProjectDialog::Drawing2DPreview(state)) =
                                &mut self.dialogs.project_dialog
                            {
                                state.pending_key = None;
                                state.rebuild_deferred = false;
                                if self.engine.current().is_some_and(|t| {
                                    t.tab_uid == payload.cache.key.tab_uid
                                        && t.scene.revision == payload.cache.key.scene_revision
                                }) {
                                    if !payload.part_nos.is_empty() {
                                        let active_nos: std::collections::BTreeSet<&str> =
                                            payload.part_nos.iter().map(String::as_str).collect();
                                        state
                                            .checked_parts
                                            .retain(|p| active_nos.contains(p.as_str()));
                                        state
                                            .known_parts
                                            .retain(|p| active_nos.contains(p.as_str()));
                                        for pno in payload.part_nos {
                                            if state.known_parts.insert(pno.clone()) {
                                                state.checked_parts.insert(pno);
                                            }
                                        }
                                    }
                                    state.cache = Some(payload.cache);
                                    state.cancelled_key = None;
                                }
                            }
                        }
                        (Err(err), _) => {
                            if let Some(ProjectDialog::Drawing2DPreview(state)) =
                                &mut self.dialogs.project_dialog
                            {
                                state.cancelled_key = state.pending_key.take();
                                state.rebuild_deferred = false;
                            }
                            self.engine.status_message = err;
                        }
                        _ => {
                            if let Some(ProjectDialog::Drawing2DPreview(state)) =
                                &mut self.dialogs.project_dialog
                            {
                                state.pending_key = None;
                            }
                        }
                    }
                }
                TaskKind::BomRecalc => {
                    let payload = ev.take_payload::<AsyncQuotePayload>();
                    if let (Ok(_), Some(payload)) = (&ev.outcome, payload) {
                        let _ = self.engine.apply_async_quote_if_matching(
                            ev.key.tab_uid,
                            ev.key.doc_revision,
                            payload.report,
                        );
                    } else if let Err(err) = ev.outcome {
                        self.engine.status_message = err;
                    }
                }
                TaskKind::StrengthRecalc => {
                    let prev_pending = self.io.pending_strength_key.take();
                    let payload = ev.take_payload::<AsyncStrengthPayload>();
                    match (ev.outcome, payload) {
                        (Ok(_), Some(payload)) => {
                            if let Some(ProjectDialog::StrengthCalc {
                                hazard_group,
                                check_full_vacuum,
                                cache,
                            }) = &mut self.dialogs.project_dialog
                                && *hazard_group == payload.hazard_group
                                && *check_full_vacuum == payload.check_full_vacuum
                                && self.engine.current().is_some_and(|t| {
                                    t.tab_uid == payload.tab_uid
                                        && t.scene.revision == payload.scene_revision
                                })
                            {
                                *cache = Some(Box::new(project_dialogs::StrengthCalcCache {
                                    tab_uid: payload.tab_uid,
                                    scene_revision: payload.scene_revision,
                                    hazard_group: payload.hazard_group,
                                    check_full_vacuum: payload.check_full_vacuum,
                                    report: payload.report,
                                }));
                                self.io.cancelled_strength_key = None;
                            }
                        }
                        (Err(err), _) => {
                            self.io.cancelled_strength_key = prev_pending;
                            self.engine.status_message = err;
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// 统一校准跨面板 UI 选中态与输入草稿
    pub(crate) fn reconcile_ui_selection_state(&mut self) {
        self.ui.reconcile_selection(self.engine.current());
    }

    /// 单帧动作队列结算（来自状态栏 / 多文档条 / 3D 视口 / 分栏句柄等自由函数面板）
    fn settle_ui_actions(&mut self, ctx: &egui::Context, actions: Vec<UiAction>) {
        for act in actions {
            match act {
                UiAction::SwitchTab(i) => {
                    if i != self.engine.active_tab {
                        self.clear_document_dialogs_and_rollback();
                        self.engine.active_tab = i;
                        self.ui.clear_selection_and_drafts();
                    }
                }
                UiAction::RequestCloseTab(i) => self.request_close_tab(i),
                UiAction::NewEmptyDocument => {
                    self.dispatch_core_command(EngineCommand::NewEmptyDocument);
                }
                UiAction::OpenEditSelected => self.open_edit_dialog_for_selected(),
                UiAction::ClearSelection => {
                    self.ui.clear_selection_and_drafts();
                    if let Some(tab) = self.engine.current_mut()
                        && tab.selected_node.take().is_some()
                    {
                        self.engine.status_message = "已取消构件选中".to_string();
                    }
                }
                UiAction::SelectNode(picked) => {
                    if let Some(tab) = self.engine.current_mut() {
                        tab.selected_node = Some(picked);
                        self.ui.selected_sub_part = None;
                        self.ui.selected_assembly_idx = None;
                        self.ui.active_field_hint = None;
                        if self.ui.inspector_tab == InspectorTab::Properties {
                            self.ui.prop_subtab = 0;
                        }
                        if let Some(m) = tab.doc.find_main(picked) {
                            self.engine.status_message = format!(
                                "3D 拾取主构件「{}」— {}",
                                m.name,
                                m.kind.spec_description()
                            );
                        } else if let Some(a) = tab.doc.find_attachment(picked) {
                            self.engine.status_message = format!(
                                "3D 拾取附属件「{}」— {}",
                                a.name,
                                a.kind.spec_description()
                            );
                        }
                    }
                }
                UiAction::SetContextMenu(menu) => {
                    self.ui.viewport_context_menu = menu;
                }
                UiAction::OpenClipDrawer => {
                    InspectorTab::open_clip_drawer(self, ctx);
                }
                UiAction::FitView => self.engine.fit_current_view(),
                UiAction::ApplyStandardView(sv) => self.engine.apply_standard_view(sv),
                UiAction::ShowAllParts => {
                    self.dispatch_core_command(EngineCommand::ShowAllParts);
                }
                UiAction::ComputeQuote => {
                    self.spawn_async_quote_compute();
                }
                UiAction::CancelBackgroundJob(kind) => {
                    self.io.bg_pipeline.cancel_job(kind);
                    match kind {
                        TaskKind::StrengthRecalc => {
                            self.io.cancelled_strength_key = self.io.pending_strength_key.take();
                        }
                        TaskKind::Preview2DRebuild => {
                            if let Some(ProjectDialog::Drawing2DPreview(state)) =
                                &mut self.dialogs.project_dialog
                            {
                                state.cancelled_key = state.pending_key.take();
                                state.rebuild_deferred = false;
                            }
                        }
                        _ => {}
                    }
                    self.engine.status_message = format!("已取消后台任务：{}", kind.display_name());
                }
                UiAction::OpenDrcInspector => {
                    self.ui.show_inspector_panel = true;
                    self.ui.inspector_tab = InspectorTab::Properties;
                    self.ui.prop_subtab = 3;
                }
                UiAction::OpenDirectory(dir) => Self::open_directory_in_os(&dir),
                UiAction::SetStatusMessage(msg) => {
                    self.engine.status_message = msg;
                }
                UiAction::UndoAgentActivity => {
                    if self.dispatch_core_command(EngineCommand::Undo) {
                        self.agent.agent_activity.record_activity(
                            "undo",
                            "已通过视口徽标撤销最近改动",
                            None,
                        );
                    }
                }
                UiAction::HideAgentBadge => {
                    self.agent.agent_activity.cursor_visible = false;
                }
                UiAction::TriggerRegisteredCommand(id) => {
                    self.trigger_registered_command(ctx, &id);
                }
                UiAction::TriggerNativeOpenProject => {
                    self.trigger_native_open_project(ctx);
                }
                UiAction::ShowTreePanel(v) => {
                    self.ui.show_tree_panel = v;
                }
                UiAction::ShowInspectorPanel(v) => {
                    self.ui.show_inspector_panel = v;
                }
                UiAction::ResizeTreePanel(w) => {
                    self.ui.tree_panel_width = w;
                }
                UiAction::ResizeInspectorPanel(w) => {
                    self.ui.inspector_panel_width = w;
                }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn new_for_test() -> Self {
        let engine = PvEngine::new();
        let init_tab_uid = engine.current().map_or(0, |t| t.tab_uid);
        let init_rev = engine.current().map_or(0, |t| t.scene.revision);
        Self {
            engine,
            ui: WorkspaceUiState::new(init_tab_uid, init_rev),
            dialogs: DialogManager::default(),
            io: IoCoordinator::new(
                plugins::PluginRegistry::default(),
                Vec::new(),
                project_dialogs::ExportPreferences::default(),
                false,
            ),
            agent: AgentBridgeState {
                ai_modeling: ai_modeling_panel::AiModelingState::default(),
                control_bridge: None,
                agent_activity: control_bridge::AgentActivityState::default(),
                workspace_root: std::path::PathBuf::from("."),
                allow_ai_disk_write: true,
            },
            review: ReviewOverlayState::default(),
            diag: DiagnosticsRuntime::new_in_memory(),
        }
    }
}

impl eframe::App for PvStudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let frame_start = std::time::Instant::now();
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && !self.dialogs.allow_force_exit {
            let has_dirty = self.engine.tabs.iter().any(|t| t.doc.dirty);
            if has_dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialogs.pending_close_action = Some(PendingCloseAction::ExitApp);
            }
        }
        self.poll_background_pipeline(&ctx);
        self.poll_pending_plugin(&ctx);
        self.poll_native_picker(&ctx);
        let read_only_review =
            self.review.review_mode_active && self.review.ai_trial_preview.is_none();
        if let Some(bridge) = &self.agent.control_bridge
            && bridge.drain_and_execute(
                &mut self.engine,
                &mut self.agent.agent_activity,
                Some(&self.agent.workspace_root),
                read_only_review,
                self.agent.allow_ai_disk_write,
            )
        {
            ctx.request_repaint();
        }
        ai_modeling_panel::poll_ai_agent_events(self, &ctx);
        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);
        self.reconcile_ui_selection_state();

        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        if let Some(tab) = self.engine.current_mut()
            && tab.viewport.step_animation(dt)
        {
            ctx.request_repaint();
        }
        if self.io.auto_backup_enabled && self.io.last_auto_backup.elapsed().as_secs() >= 300 {
            self.perform_backup_now(false);
        }

        // 1. 顶部区：菜单栏 + Ribbon + 视口工具条
        egui::Panel::top("ghpv_top_chrome")
            .frame(egui::Frame::new().fill(theme::SURFACE_WHITE))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                show_top_chrome(self, ui);
                show_viewport_toolbar(self, ui);
            });

        if self.engine.status_message != self.ui.last_status_seen {
            let op = self.diag.next_op_id();
            self.diag
                .record_event(op, "INFO", "status", &self.engine.status_message);
        }
        self.ui.sync_status_toast(
            &self.engine.status_message,
            &self.io.export_prefs.output_dir,
            &mut self.io.last_export_dir,
        );

        let mut frame_actions: Vec<UiAction> = Vec::new();

        // 2. 底部状态栏（自由函数面板）
        workspace_chrome::show_status_bar_panel(
            ui,
            &self.engine,
            &mut self.ui,
            &self.io,
            &mut frame_actions,
        );

        // 3-5. 三栏手动布局（规避 egui 0.37 Panel 占宽收敛缺陷）
        let (tree_rect, insp_rect, central_rect) =
            workspace_chrome::compute_three_column_layout(ui, &ctx, &self.ui, &mut frame_actions);

        if self.ui.show_tree_panel {
            ui.painter()
                .rect_filled(tree_rect, 0.0, theme::SURFACE_WHITE);
            ui.painter().line_segment(
                [tree_rect.right_top(), tree_rect.right_bottom()],
                egui::Stroke::new(1.0, theme::BORDER_LIGHT),
            );
            let mut tree_ui =
                ui.new_child(egui::UiBuilder::new().id_salt("ghpv_tree_manual").max_rect(
                    egui::Rect::from_min_max(
                        tree_rect.left_top(),
                        egui::pos2(tree_rect.right() - 1.0, tree_rect.bottom()),
                    ),
                ));
            tree_ui.set_clip_rect(tree_rect);
            show_tree_panel(self, &mut tree_ui);
        }

        if self.ui.show_inspector_panel {
            ui.painter()
                .rect_filled(insp_rect, 0.0, theme::SURFACE_WHITE);
            ui.painter().line_segment(
                [insp_rect.left_top(), insp_rect.left_bottom()],
                egui::Stroke::new(1.0, theme::BORDER_LIGHT),
            );
            let mut insp_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("ghpv_inspector_manual")
                    .max_rect(egui::Rect::from_min_max(
                        egui::pos2(insp_rect.left() + 1.0, insp_rect.top()),
                        insp_rect.right_bottom(),
                    )),
            );
            insp_ui.set_clip_rect(insp_rect);
            show_inspector_panel(self, &mut insp_ui);
        }

        // 中央主区（自由函数面板 + 单帧动作收集）
        workspace_chrome::show_central_workspace_panel(
            ui,
            &mut self.engine,
            &mut self.ui,
            &self.dialogs,
            &self.agent,
            central_rect,
            &mut frame_actions,
        );

        // 统一结算本帧产生的 UI 动作
        self.settle_ui_actions(&ctx, frame_actions);

        // 6. 浮层：Esc 单层消费链（AI 设置弹窗 → 参数弹窗 → 项目弹窗 → 右键菜单 → 测距/选中）
        let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let top_modal_open = self.dialogs.pending_export_action.is_some()
            || self.dialogs.pending_delete_action.is_some()
            || self.dialogs.pending_close_action.is_some()
            || self.dialogs.confirm_discard_active_dialog
            || self.dialogs.confirm_discard_project_dialog
            || self.dialogs.confirm_review_quote_apply
            || self.dialogs.show_about_dialog
            || self.dialogs.show_palette
            || self.ui.viewport_context_menu.is_some();
        let active_esc = esc_pressed && !top_modal_open && !self.agent.ai_modeling.show_settings;
        let project_esc = active_esc && self.dialogs.active_dialog.is_none();
        self.show_viewport_context_menu(&ctx);
        show_active_dialog(self, &ctx, active_esc);
        ai_modeling_panel::show_detached_ai_window(self, &ctx);
        ai_settings_dialog::show_ai_settings_modal(self, &ctx, esc_pressed && !top_modal_open);
        step_import_dialog::show_step_import_modal(self, &ctx);
        ref_canvas_dialog::show_ref_canvas_window(self, &ctx);
        show_project_dialog(self, &ctx, project_esc);
        show_command_palette(self, &ctx);
        self.show_about_window(&ctx);
        self.show_pending_close_modal(&ctx);
        self.show_pending_delete_modal(&ctx);
        self.show_pending_export_modal(&ctx);
        self.show_status_toast(&ctx);

        let frame_ms = frame_start.elapsed().as_secs_f64() * 1000.0;
        self.diag.tick_frame_watchdog(frame_ms);
    }
}

fn parse_control_port() -> Option<u16> {
    let mut control_port: Option<u16> = Some(control_bridge::DEFAULT_CONTROL_PORT);
    if let Ok(raw_env) = std::env::var("PVSTUDIO_CONTROL_PORT") {
        let s = raw_env.trim();
        if s == "0" || s.eq_ignore_ascii_case("off") || s.eq_ignore_ascii_case("none") {
            control_port = None;
        } else if let Ok(p) = s.parse::<u16>() {
            control_port = Some(p);
        }
    }
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let mut arg_idx = 0_usize;
    while arg_idx < raw_args.len() {
        let a = &raw_args[arg_idx];
        if a == "--no-control" {
            control_port = None;
        } else if let Some(val) = a.strip_prefix("--control=") {
            if val == "0" || val.eq_ignore_ascii_case("off") {
                control_port = None;
            } else if let Ok(p) = val.parse::<u16>() {
                control_port = Some(p);
            }
        } else if a == "--control"
            && let Some(next) = raw_args.get(arg_idx + 1)
        {
            if next == "0" || next.eq_ignore_ascii_case("off") {
                control_port = None;
            } else if let Ok(p) = next.parse::<u16>() {
                control_port = Some(p);
            }
            arg_idx += 1;
        }
        arg_idx += 1;
    }
    control_port
}

fn main() -> eframe::Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!(
                "PVStudio v{version} — 压力容器三维参数化与数字化交付桌面端"
            ))
            .with_inner_size([1480.0, 920.0])
            .with_min_inner_size([1080.0, 680.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        &format!("PVStudio v{version}"),
        options,
        Box::new(|cc| Ok(Box::new(PvStudioApp::new(cc)))),
    )
}

/// 默认导出/落盘文件路径：统一走 AppPaths 标准导出目录（打包 .app 从启动器
/// 打开时 cwd=`/`，相对 `output/…` 会静默失败，全部默认值必须绝对化）。
/// `filename` 传空串时返回目录本身（不带尾随分隔符）。
pub(crate) fn default_output_file_path(filename: &str) -> String {
    let dir = pv_storage::app_paths::AppPaths::resolve().export_dir;
    if filename.is_empty() {
        dir.to_string_lossy().into_owned()
    } else {
        dir.join(filename).to_string_lossy().into_owned()
    }
}

/// 默认配置文件路径：统一走 AppPaths 标准配置目录
pub(crate) fn default_config_file_path(filename: &str) -> String {
    pv_storage::app_paths::AppPaths::resolve()
        .config_dir
        .join(filename)
        .to_string_lossy()
        .into_owned()
}

/// 启动时旧相对路径用户数据一次性迁移（架构解耦 Phase 1-2 / AppPaths 兼容层）
fn migrate_legacy_user_data(paths: &pv_storage::app_paths::AppPaths) {
    use std::path::PathBuf;
    if !paths.is_standard() {
        return;
    }
    let cwd = std::env::current_dir().ok();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(PathBuf::from));
    let candidates: Vec<(Vec<PathBuf>, PathBuf)> = vec![
        (
            vec![
                cwd.clone()
                    .map(|c| c.join("config").join("viewport_scheme.json")),
                exe_dir
                    .clone()
                    .map(|d| d.join("config").join("viewport_scheme.json")),
            ]
            .into_iter()
            .flatten()
            .collect(),
            paths.config_dir.join("viewport_scheme.json"),
        ),
        (
            cwd.map(|c| c.join("config").join("enterprise_profile.json"))
                .into_iter()
                .collect(),
            paths.config_dir.join("enterprise_profile.json"),
        ),
    ];
    let ts = pv_model::current_ymd_string();
    for (legacy_candidates, target) in candidates {
        if target.exists() {
            continue;
        }
        for legacy in legacy_candidates {
            if !legacy.exists() {
                continue;
            }
            let Ok(bytes) = std::fs::read(&legacy) else {
                continue;
            };
            if pv_storage::atomic_fs::write_atomic(&target, &bytes).is_ok() {
                let _ = std::fs::write(
                    legacy.with_file_name(format!(
                        "{}.migrated-{ts}",
                        legacy
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                    )),
                    format!("已迁移至 {}", target.display()),
                );
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_review_mode_blocks_ctrl_z_ai_tree_inspector_and_bridge() {
        let mut app = PvStudioApp::new_for_test();
        assert!(app.dispatch_core_command(EngineCommand::OpenPreset {
            key: "v1101".to_string(),
        }));
        assert!(app.dispatch_core_command(EngineCommand::SaveCheckpoint {
            label: "基线".to_string(),
        }));

        // 进入审图只读模式
        app.set_ui_work_mode(review_mode::UiWorkMode::Review);
        assert!(app.review.review_mode_active);
        assert!(app.review.ai_trial_preview.is_none());

        // 1. Ctrl+Z / QAT / 元件树 Undo/Redo 必须拦截
        assert!(!app.dispatch_core_command(EngineCommand::Undo));
        assert!(!app.dispatch_core_command(EngineCommand::Redo));

        // 2. 属性栏写模型命令（UpdateLining / SetMfgStage / RestoreCheckpoint / SetComponentStandard / DeleteNode）必须拦截
        assert!(!app.dispatch_core_command(EngineCommand::UpdateLining {
            lining: pv_model::LiningSpec::default(),
        }));
        assert!(!app.dispatch_core_command(EngineCommand::SetMfgStage {
            node_id: 1,
            stage: pv_model::MfgStage::Completed,
        }));
        assert!(!app.dispatch_core_command(EngineCommand::RestoreCheckpoint { index: 0 }));
        assert!(
            !app.dispatch_core_command(EngineCommand::SetComponentStandard {
                node_id: 1,
                standard: "GB/T 150.3-2024".to_string(),
            })
        );
        assert!(!app.dispatch_core_command(EngineCommand::DeleteNode { node_id: 1 }));
        assert!(
            !app.dispatch_core_command(EngineCommand::UpdatePricingProfile {
                profile: pv_engine::PricingProfile::default(),
            })
        );
        assert!(!app.dispatch_core_command(EngineCommand::BatchTransaction {
            label: "混合事务".to_string(),
            commands: vec![EngineCommand::ShowAllParts, EngineCommand::Undo],
        }));
        assert!(!app.dispatch_core_command(EngineCommand::ToggleStressTubeBundle));
        assert!(!app.dispatch_core_command(EngineCommand::DuplicateNode { node_id: 1 }));
        assert!(!app.dispatch_core_command(EngineCommand::AutoAssignColors));
        assert!(!app.dispatch_core_command(EngineCommand::ToggleOrientation { assembly_index: 0 }));

        // ApiAgent 底层工具执行入口在审图只读模式下同样强制拦截写工具
        let ws_ro = app.agent.workspace_root.clone();
        let (tool_reply, _, _, tool_mut) =
            ai_agent::run_tool_on_engine(&mut app.engine, "undo", &json!({}), &ws_ro, true, true);
        assert!(!tool_mut);
        assert!(tool_reply.contains("\"ok\":false"));

        // 3. 只读/批注/临时报价测算命令放行
        assert!(app.dispatch_core_command(EngineCommand::ShowAllParts));
        assert!(app.dispatch_core_command(EngineCommand::AddReviewNote {
            target_node: None,
            author: "审图员".to_string(),
            content: "核查壁厚".to_string(),
        }));
        assert!(app.dispatch_core_command(EngineCommand::ComputeQuote {
            profile_override: None,
        }));

        // 4. ControlBridge 在审图只读态拦截写模型工具，放行只读工具
        let blocked_req = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "undo", "arguments": {} }
        });
        let blocked_resp = control_bridge::execute_rpc_on_desktop(
            &mut app.engine,
            &mut app.agent.agent_activity,
            &blocked_req,
            None,
            true,
            true,
        );
        assert_eq!(
            blocked_resp
                .as_ref()
                .and_then(|v| v.get("error"))
                .and_then(|e| e.get("code"))
                .and_then(|c| c.as_i64()),
            Some(-32000)
        );
        let readonly_req = json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "inspect_tree", "arguments": {} }
        });
        let readonly_resp = control_bridge::execute_rpc_on_desktop(
            &mut app.engine,
            &mut app.agent.agent_activity,
            &readonly_req,
            None,
            true,
            true,
        );
        assert!(
            readonly_resp
                .as_ref()
                .and_then(|v| v.get("result"))
                .is_some()
        );

        // 5. AI 面板执行修改指令强制切入「AI 试改预览态」并允许在试改事务内修改
        ai_modeling_panel::execute_natural_language_prompt(&mut app, "把筒体壁厚改为 20");
        assert!(
            app.review.ai_trial_preview.is_some(),
            "审图模式下 AI 面板改模必须自动切入试改预览态"
        );
    }

    #[test]
    fn test_dialog_confirm_clears_dirty_and_x_triggers_confirm() {
        let mut app = PvStudioApp::new_for_test();
        let ctx = egui::Context::default();
        let raw = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        // 场景 A：编辑后点击确定提交，应清除 dirty，不触发放弃确认
        app.dialogs.active_dialog_dirty = true;
        app.dialogs.confirm_discard_active_dialog = false;
        app.dialogs.confirm_discard_project_dialog = false;
        let mut submit_state = dialogs::DialogFrameState {
            shell_mat: Some("Q345R".to_string()),
            design_p: 0.6,
            design_t: 100.0,
            corr_a: 2.0,
            weld_phi: 0.85,
            keep_open: true,
            close_clicked: true,
            submit_cmd: Some(EngineCommand::ShowAllParts),
            extra_cmds: Vec::new(),
            apply_bg: None,
            apply_scheme: None,
        };
        let mut out_a = ctx.run_ui(raw(), |ui| {
            dialogs::finalize_active_dialog_frame(
                &mut app,
                ui.ctx(),
                ActiveDialog::new_cylinder(1200.0),
                &mut submit_state,
            );
        });
        out_a.textures_delta.clear();
        assert!(!app.dialogs.active_dialog_dirty);
        assert!(!app.dialogs.confirm_discard_active_dialog);
        assert!(app.dialogs.active_dialog.is_none());

        // 场景 B：编辑后点击右上角 ×（keep_open = false），应触发放弃确认并复位 keep_open
        app.dialogs.active_dialog_dirty = true;
        app.dialogs.confirm_discard_active_dialog = false;
        let mut x_state = dialogs::DialogFrameState {
            shell_mat: Some("Q345R".to_string()),
            design_p: 0.6,
            design_t: 100.0,
            corr_a: 2.0,
            weld_phi: 0.85,
            keep_open: false,
            close_clicked: false,
            submit_cmd: None,
            extra_cmds: Vec::new(),
            apply_bg: None,
            apply_scheme: None,
        };
        let mut out_b = ctx.run_ui(raw(), |ui| {
            dialogs::finalize_active_dialog_frame(
                &mut app,
                ui.ctx(),
                ActiveDialog::new_cylinder(1200.0),
                &mut x_state,
            );
        });
        out_b.textures_delta.clear();
        assert!(app.dialogs.confirm_discard_active_dialog);
        assert!(!app.dialogs.confirm_discard_project_dialog);
        assert!(x_state.keep_open);
        assert!(app.dialogs.active_dialog.is_some());

        // 场景 C：确认框已打开期间，即使再次发生底层关闭请求（close_clicked=true, keep_open=false），
        // 也不得绕过确认静默丢弃编辑
        let mut second_close = dialogs::DialogFrameState {
            shell_mat: Some("Q345R".to_string()),
            design_p: 0.6,
            design_t: 100.0,
            corr_a: 2.0,
            weld_phi: 0.85,
            keep_open: false,
            close_clicked: true,
            submit_cmd: None,
            extra_cmds: Vec::new(),
            apply_bg: None,
            apply_scheme: None,
        };
        let mut out_c = ctx.run_ui(raw(), |ui| {
            dialogs::finalize_active_dialog_frame(
                &mut app,
                ui.ctx(),
                ActiveDialog::new_cylinder(1200.0),
                &mut second_close,
            );
        });
        out_c.textures_delta.clear();
        assert!(app.dialogs.confirm_discard_active_dialog);
        assert!(app.dialogs.active_dialog_dirty);
        assert!(second_close.keep_open);
        assert!(!second_close.close_clicked);
        assert!(app.dialogs.active_dialog.is_some());

        // 场景 D：确认框打开期间按 Esc，应取消确认框并留在编辑状态而不丢失修改
        let esc_raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut after_esc = dialogs::DialogFrameState {
            shell_mat: Some("Q345R".to_string()),
            design_p: 0.6,
            design_t: 100.0,
            corr_a: 2.0,
            weld_phi: 0.85,
            keep_open: true,
            close_clicked: false,
            submit_cmd: None,
            extra_cmds: Vec::new(),
            apply_bg: None,
            apply_scheme: None,
        };
        let mut out_d = ctx.run_ui(esc_raw.clone(), |ui| {
            dialogs::finalize_active_dialog_frame(
                &mut app,
                ui.ctx(),
                ActiveDialog::new_cylinder(1200.0),
                &mut after_esc,
            );
        });
        out_d.textures_delta.clear();
        assert!(!app.dialogs.confirm_discard_active_dialog);
        assert!(app.dialogs.active_dialog_dirty);
        assert!(app.dialogs.active_dialog.is_some());

        // 场景 E：项目弹窗（Quote14）脏状态下点关闭触发确认框；确认框期间再次关闭/按 Esc 不得丢弃
        app.dialogs.project_dialog_dirty = true;
        app.dialogs.confirm_discard_project_dialog = false;
        let quote_dlg = ProjectDialog::Quote14 {
            profile: pv_engine::PricingProfile::default(),
            show_profile_editor: false,
            cache: None,
        };
        let mut p_frame1 = project_dialogs::ProjectDialogFrameState {
            keep_open: false,
            close_clicked: true,
            ..Default::default()
        };
        let mut pout1 = ctx.run_ui(raw(), |ui| {
            project_dialogs::finalize_project_dialog_frame(
                &mut app,
                ui.ctx(),
                quote_dlg.clone(),
                &mut p_frame1,
            );
        });
        pout1.textures_delta.clear();
        assert!(app.dialogs.confirm_discard_project_dialog);
        assert!(app.dialogs.project_dialog_dirty);
        assert!(app.dialogs.project_dialog.is_some());

        let mut p_frame2 = project_dialogs::ProjectDialogFrameState {
            keep_open: false,
            close_clicked: true,
            ..Default::default()
        };
        let mut pout2 = ctx.run_ui(raw(), |ui| {
            project_dialogs::finalize_project_dialog_frame(
                &mut app,
                ui.ctx(),
                quote_dlg.clone(),
                &mut p_frame2,
            );
        });
        pout2.textures_delta.clear();
        assert!(app.dialogs.confirm_discard_project_dialog);
        assert!(app.dialogs.project_dialog_dirty);
        assert!(p_frame2.keep_open);
        assert!(!p_frame2.close_clicked);

        let mut p_frame3 = project_dialogs::ProjectDialogFrameState {
            keep_open: true,
            close_clicked: false,
            ..Default::default()
        };
        let mut pout3 = ctx.run_ui(esc_raw, |ui| {
            project_dialogs::finalize_project_dialog_frame(
                &mut app,
                ui.ctx(),
                quote_dlg.clone(),
                &mut p_frame3,
            );
        });
        pout3.textures_delta.clear();
        assert!(!app.dialogs.confirm_discard_project_dialog);
        assert!(app.dialogs.project_dialog_dirty);
        assert!(app.dialogs.project_dialog.is_some());
    }

    #[test]
    fn test_no_forbidden_brand_terms_in_desktop_ui() {
        fn collect_rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        collect_rs_files(&path, out);
                    } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
                        out.push(path);
                    }
                }
            }
        }

        let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        collect_rs_files(&src_dir, &mut files);
        files.sort();
        assert!(files.len() >= 20, "应覆盖全部桌面端源码文件");

        for path in files {
            let rel = path
                .strip_prefix(&src_dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let Ok(src) = std::fs::read_to_string(&path) else {
                continue;
            };
            let is_acp_client = rel == "acp_client.rs";
            for (idx, line) in src.lines().enumerate() {
                let trimmed = line.trim();
                // 测试区块开始即止（只审计非 #[cfg(test)] 生产代码）
                if trimmed == "#[cfg(test)]" {
                    break;
                }
                if trimmed.starts_with("//") {
                    continue;
                }
                assert!(
                    !trimmed.contains("pv-fab-quote"),
                    "{rel}:{} 不得暴露内部 crate 名 pv-fab-quote",
                    idx + 1
                );
                assert!(
                    !trimmed.contains("pv-export"),
                    "{rel}:{} 不得暴露内部 crate 名 pv-export",
                    idx + 1
                );
                assert!(
                    !trimmed.contains("HuyangPV"),
                    "{rel}:{} 不得保留内部品牌名",
                    idx + 1
                );
                assert!(
                    !trimmed.contains("vcad_tables"),
                    "{rel}:{} 不得保留内部表名",
                    idx + 1
                );
                assert!(
                    !trimmed.contains("高惠"),
                    "{rel}:{} 不得含品牌词高惠",
                    idx + 1
                );
                if trimmed.contains("GHPV") {
                    // 仅允许解析兼容旧文件字段键 `[GHPV:` / `GHPV.` / `.ghpv`
                    let is_compat_key = trimmed.contains("\"[GHPV:") || trimmed.contains("\"GHPV.");
                    assert!(
                        is_compat_key,
                        "{rel}:{} 非兼容解析路径不得保留 GHPV: {trimmed}",
                        idx + 1
                    );
                }
                if !is_acp_client {
                    assert!(
                        !trimmed.contains("huyang-pv"),
                        "{rel}:{} 不得暴露内部代号 huyang-pv: {trimmed}",
                        idx + 1
                    );
                }
            }
        }
        assert!(!include_str!("ribbon/tabs.rs").contains("\"保存快照\""));
        assert!(!include_str!("inspector_panel/tabs.rs").contains("\"保存快照\""));
    }
}
