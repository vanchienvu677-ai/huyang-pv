//! HuyangPV 1:1 高惠PV (GHPV V2.1 + GHPV View) 纯 Rust 原生桌面主程序

#![allow(clippy::collapsible_if)]

mod ai_file_ingest;
mod ai_modeling_panel;
mod app_commands;
mod app_overlays;
mod dialog_helpers;
mod dialogs;
mod drawing_2d_preview;
mod enterprise_db_dialog;
mod handbook_dialog;
mod inspector_panel;
mod plugins;
mod project_dialogs;
mod review_mode;
mod ribbon;
mod tree_panel;
mod tube_layout_dialog;

use dialogs::{ActiveDialog, show_active_dialog, show_command_palette};
use eframe::egui;
use inspector_panel::{InspectorTab, show_inspector_panel};
use project_dialogs::{ProjectDialog, show_project_dialog};
use pv_engine::{EngineCommand, PvEngine};
use pv_ui_kit::theme;
use pv_viewport_egui::show_cad_viewport;
use pv_viewport_gpu::GpuCadResources;
use ribbon::{RibbonTab, show_top_chrome, show_viewport_toolbar};
use std::sync::Arc;
use tree_panel::show_tree_panel;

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

/// 桌面端主应用状态
pub struct PvStudioApp {
    /// L4 统一引擎（多文档 + 命令注册表 + Undo/Redo）
    pub engine: PvEngine,
    /// 当前激活的 9 大 Ribbon 页签
    pub active_ribbon: RibbonTab,
    /// 左侧树搜索关键字
    pub tree_search: String,
    /// 右侧属性栏当前页签
    pub inspector_tab: InspectorTab,
    /// 当前打开的三段式参数弹窗
    pub active_dialog: Option<ActiveDialog>,
    /// 当前打开的项目/报价/BOM/CAPP 业务弹窗
    pub project_dialog: Option<ProjectDialog>,
    /// 3D 视口短右键弹出的上下文菜单状态（命中构件 ID + 屏幕坐标）
    pub viewport_context_menu: Option<(Option<pv_model::NodeId>, egui::Pos2)>,
    /// SolidCraft 风格快捷命令面板开关（按 S 呼出）
    pub show_palette: bool,
    /// 命令面板搜索词
    pub palette_query: String,
    /// 审图批注输入框草稿
    pub note_draft: String,
    /// 检查点名称草稿
    pub checkpoint_draft: String,
    /// 左侧元件树面板显隐开关
    pub show_tree_panel: bool,
    /// 右侧属性与数据面板显隐开关
    pub show_inspector_panel: bool,
    /// 左侧元件树一键全部展开/收起单帧指令
    pub tree_expand_override: Option<bool>,
    /// 本地 plugins/ 目录扫描到的双轨插件注册表
    pub plugins: plugins::PluginRegistry,
    /// 后台运行中的子进程命令插件句柄（每帧非阻塞轮询，不冻结 UI）
    pending_plugin: Option<plugins::PendingPluginJob>,
    /// 「关于 PVStudio / 软件说明」弹窗开关
    pub show_about_dialog: bool,
    /// 是否启用定时自动备份（对齐高惠手册 §3.11 `backups/` 目录）
    pub auto_backup_enabled: bool,
    /// 上次自动备份时间戳
    last_auto_backup: std::time::Instant,
    /// 底部状态栏 DRC 门禁统计缓存 `(active_tab, scene_revision, err_count, total_count)`
    drc_bar_cache: Option<(usize, u64, usize, usize)>,
    /// 右侧停靠「AI 工艺建模」会话与本地指令状态
    pub ai_modeling: ai_modeling_panel::AiModelingState,
    /// 未保存关闭拦截确认弹窗动作
    pub pending_close_action: Option<PendingCloseAction>,
    /// 另存为成功后需续执行的关闭/退出动作
    pub pending_after_save_close: Option<PendingCloseAction>,
    /// 破坏性删除二次确认动作
    pub pending_delete_action: Option<PendingDeleteAction>,
    /// 用户明确确认放弃更改或保存完毕后允许退出窗口
    pub allow_force_exit: bool,
    /// 左侧元件树用户自定义宽度（px，可拖拽调宽）
    pub tree_panel_width: f32,
    /// 右侧属性面板用户自定义宽度（px，可拖拽调宽）
    pub inspector_panel_width: f32,
    /// 最近一次导出的目标目录（供状态栏一键打开目录）
    pub last_export_dir: Option<std::path::PathBuf>,
    /// 右侧属性栏整机元数据输入草稿（失焦/松手时一次性提交 Undo 快照）
    pub inspector_meta_draft: Option<(usize, pv_model::ProjectMeta)>,
    /// 右侧属性栏装配点快速编辑草稿（失焦/松手时一次性提交 Undo 快照）
    pub inspector_assembly_draft: Option<(usize, usize, String, [f64; 3], pv_model::Orientation)>,
    /// 右侧属性栏换热管壁厚拖拽草稿（松手/失焦时提交）
    pub inspector_tube_wt_draft: Option<(pv_model::NodeId, f64)>,
    /// 左侧元件树当前选中的 4 级子零件 `(父构件ID, 子零件名, 规格摘要)`
    pub selected_sub_part: Option<(pv_model::NodeId, String, String)>,
    /// 左侧元件树当前选中的装配点索引（未选中具体单体时用于在右侧展示并编辑装配点属性）
    pub selected_assembly_idx: Option<usize>,
    /// 右侧属性栏底部工程释义条当前检视字段 `(字段名, 工程释义)`
    pub active_field_hint: Option<(String, String)>,
    /// 右侧「属性」页签三联子页签索引：`0 = 构件属性`、`1 = 整机参数`、`2 = DRC 门禁`
    pub prop_subtab: u8,
    /// 右下角短暂非阻塞分级提示 Toast（文案、是否错误、触发时刻）
    pub status_toast: Option<(String, bool, std::time::Instant)>,
    /// 上一帧状态栏文本（用于检测新消息触发 Toast）
    last_status_seen: String,
    /// 最近打开的本地文件历史（持久化至 config/recent_files.json）
    pub recent_files: Vec<String>,
    /// 会话级「审图批注只读模式」开关（不写入 .pvdoc 存档）
    pub review_mode_active: bool,
    /// 审图「AI 试改」受控预览态（未采纳前拦截 Ctrl+S 覆写源文件）
    pub ai_trial_preview: Option<review_mode::AiTrialPreviewState>,
    /// 双击 Ribbon 页签折叠/展开大图标区（保留 9 大页签条，释放约 72px 3D 视口高度）
    pub ribbon_collapsed: bool,
    /// 上一帧 UI 状态同步快照 `(active_tab, scene_revision, selected_node)`，用于自动清理失效选中与草稿
    last_ui_sync_state: (usize, u64, Option<pv_model::NodeId>),
}

impl PvStudioApp {
    /// 构造主程序并初始化 `wgpu` CAD 渲染管线与 GHPV 亮色主题
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_ghpv_light_theme(&cc.egui_ctx);

        if let Some(render_state) = &cc.wgpu_render_state {
            let gpu_res = GpuCadResources::new(&render_state.device, render_state.target_format);
            render_state
                .renderer
                .write()
                .callback_resources
                .insert(gpu_res);
        }

        let mut app = Self {
            engine: PvEngine::new(),
            active_ribbon: RibbonTab::MainParts,
            tree_search: String::new(),
            inspector_tab: InspectorTab::Properties,
            active_dialog: None,
            project_dialog: None,
            viewport_context_menu: None,
            show_palette: false,
            palette_query: String::new(),
            note_draft: String::new(),
            checkpoint_draft: "报价方案V1".to_string(),
            show_tree_panel: true,
            show_inspector_panel: true,
            tree_expand_override: None,
            plugins: plugins::PluginRegistry::discover_default(),
            pending_plugin: None,
            show_about_dialog: false,
            auto_backup_enabled: true,
            last_auto_backup: std::time::Instant::now(),
            drc_bar_cache: None,
            ai_modeling: ai_modeling_panel::AiModelingState::default(),
            pending_close_action: None,
            pending_after_save_close: None,
            pending_delete_action: None,
            allow_force_exit: false,
            tree_panel_width: 228.0,
            inspector_panel_width: 300.0,
            last_export_dir: None,
            inspector_meta_draft: None,
            inspector_assembly_draft: None,
            inspector_tube_wt_draft: None,
            selected_sub_part: None,
            selected_assembly_idx: None,
            active_field_hint: None,
            prop_subtab: 0,
            status_toast: None,
            last_status_seen: String::new(),
            recent_files: project_dialogs::load_recent_files(),
            review_mode_active: false,
            ai_trial_preview: None,
            ribbon_collapsed: false,
            last_ui_sync_state: (0, 0, None),
        };

        // 若存在本地持久化的视口配色方案，启动时自动应用至初始标签页
        if let Ok(raw) = std::fs::read_to_string("config/viewport_scheme.json")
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

        // 若命令行传入一个或多个文件/目录路径，启动时自动加载模型与参考底模并提示不存在路径
        let mut cli_models: Vec<String> = Vec::new();
        let mut cli_refs: Vec<String> = Vec::new();
        let mut cli_missing: Vec<String> = Vec::new();
        for arg in std::env::args().skip(1) {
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
            app.engine.dispatch(EngineCommand::LoadDocument { path: p });
        }
        for mp in cli_refs.into_iter().take(6) {
            app.engine.dispatch(EngineCommand::LoadReferenceMesh {
                path: mp,
                scale: 1.0,
            });
        }
        if !cli_missing.is_empty() {
            app.engine.status_message = format!("命令行指定路径不存在：{}", cli_missing.join("、"));
        }

        app
    }

    /// 执行当前文档备份至 `backups/` 目录（对齐高惠手册 §3.11 自动备份，最多保留最近 10 份）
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
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let safe_tag = if tag.is_empty() { "vessel".to_string() } else { tag };
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let path = format!("backups/{safe_tag}_{ts}.pvdoc");
        if let Ok(bytes) = self.engine.backup_current_to(&path) {
            self.last_auto_backup = std::time::Instant::now();
            if manual {
                self.engine.status_message = format!("已备份当前模型至 {path}（{bytes} 字节）");
            }
            if let Ok(entries) = std::fs::read_dir("backups") {
                let mut files: Vec<_> = entries
                    .flatten()
                    .filter_map(|e| {
                        let p = e.path();
                        if p.extension().and_then(|s| s.to_str()) != Some("pvdoc") {
                            return None;
                        }
                        let mtime = e
                            .metadata()
                            .and_then(|m| m.modified())
                            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                        Some((mtime, p))
                    })
                    .collect();
                files.sort_by_key(|(mtime, _)| *mtime);
                if files.len() > 10 {
                    for (_, old) in &files[..files.len() - 10] {
                        let _ = std::fs::remove_file(old);
                    }
                }
            }
        }
    }

    /// 打开或编辑选中构件（主构件或接管/人孔/鞍座附属件）的三段式弹窗
    pub fn open_edit_dialog_for_selected(&mut self) {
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
        if let Some(mc) = tab.doc.find_main(sel) {
            let mut dlg = ActiveDialog::from_main_component(mc);
            dlg.hydrate_from_doc(&tab.doc);
            self.active_dialog = Some(dlg);
        } else if let Some(att) = tab.doc.find_attachment(sel) {
            if let Some(mut dlg) = ActiveDialog::from_attachment(att) {
                dlg.hydrate_from_doc(&tab.doc);
                self.active_dialog = Some(dlg);
            } else {
                self.engine.status_message = "该类型附属件可在右侧属性栏直接修改颜色、显隐与制造报工".to_string();
            }
        }
    }

    /// 打开新建元件弹窗并自动向下继承当前文档的设备主材预设
    pub fn open_new_dialog(&mut self, mut dlg: ActiveDialog) {
        if !self.can_mutate_geometry("新建元件") {
            return;
        }
        if let Some(tab) = self.engine.current() {
            let has_main = tab.doc.assemblies.iter().any(|a| !a.main_chain.is_empty());
            if dlg.requires_parent_main() && !has_main {
                self.active_ribbon = RibbonTab::MainParts;
                self.engine.status_message =
                    "当前设备尚无主构件，已切至「主构件」页签，请先添加筒体或封头后再挂载附属件".to_string();
                return;
            }
            dlg.apply_material_preset(&tab.doc.meta.material_preset);
            dlg.hydrate_from_doc(&tab.doc);
        }
        self.active_dialog = Some(dlg);
    }

    /// 打开设备主材预设弹窗（借鉴 VCAD `mainmt`）
    pub fn open_material_preset_dialog(&mut self) {
        if let Some(tab) = self.engine.current() {
            self.project_dialog = Some(ProjectDialog::MaterialPresetEditor(
                tab.doc.meta.material_preset.clone(),
            ));
        }
    }

    /// 打开企业数据库管理中心（自定义 `.pvedb`：企业档案、焊评库、持证库、自定义元件复用与合规审计）
    pub fn open_enterprise_settings_dialog(&mut self) {
        let state = enterprise_db_dialog::EnterpriseDbDialogState::load_for_app(self);
        self.project_dialog = Some(ProjectDialog::EnterpriseDb(Box::new(state)));
    }

    /// 打开工程规范速查工具箱（GB/T 150.2 / SCH壁厚 / 法兰MAWP / 保温油漆与液位容积）
    pub fn open_code_handbook_dialog(&mut self) {
        let state = handbook_dialog::CodeHandbookState::from_app(self);
        self.project_dialog = Some(ProjectDialog::CodeHandbook(state));
    }

    /// 打开可编辑技术特性表 & GB/T 150 材料库弹窗
    pub fn open_tech_spec_dialog(&mut self) {
        if let Some(tab) = self.engine.current() {
            self.project_dialog = Some(ProjectDialog::TechSpecAndMaterial {
                meta: tab.doc.meta.clone(),
                mat_query: String::new(),
            });
        }
    }

    /// 打开完整 14 列报价单 & PricingProfile 在线配置弹窗
    pub fn open_quote14_dialog(&mut self) {
        if let Some(tab) = self.engine.current() {
            self.project_dialog = Some(ProjectDialog::Quote14 {
                profile: tab.pricing_profile.clone(),
                show_profile_editor: tab.pricing_profile.missing_tbd_fields().len() > 2,
                cache: None,
            });
        }
    }

    /// 打开高惠风格 BOM 零部件明细、材料汇总与管口成套弹窗
    pub fn open_bom_dialog(&mut self) {
        self.project_dialog = Some(ProjectDialog::BomTable {
            active_tab: project_dialogs::BomViewTab::DetailBySection,
            filter_text: String::new(),
            cache: None,
        });
    }

    /// 打开 CAPP 制造工艺过程卡 & 焊缝汇总弹窗
    pub fn open_capp_dialog(&mut self) {
        self.project_dialog = Some(ProjectDialog::CappAndWelds { cache: None });
    }

    pub fn open_strength_calc_dialog(&mut self) {
        let hazard_group = self
            .engine
            .current()
            .map(pv_engine::DocumentTab::infer_hazard_group)
            .unwrap_or(pv_engine::MediumHazardGroup::Group2General);
        self.project_dialog = Some(ProjectDialog::StrengthCalc {
            hazard_group,
            check_full_vacuum: false,
            cache: None,
        });
    }

    pub fn open_export_config_dialog(&mut self) {
        let (tag, high_hazard_medium) = self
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
        self.project_dialog = Some(ProjectDialog::ExportConfig {
            bundle_dir,
            high_hazard_medium,
            dxf_path,
            dxf_opts: pv_engine::DxfExportOptions::default(),
            step_path,
            step_opts: pv_engine::StepExportOptions::default(),
        });
    }

    /// 快捷保存当前文档：已有 `.pvdoc` 原路径时直接写盘，未落盘或导入自 `.ghpv` 时弹窗另存（防覆写原模型）
    pub fn quick_save_current_document(&mut self) -> bool {
        if self.ai_trial_preview.is_some() {
            self.engine.status_message =
                "AI 试改预览尚未确认：请先在顶部提示条点击「采纳并写入模型」或「一键还原改前」再保存".to_string();
            return false;
        }
        let direct_path = self.engine.current().and_then(|t| {
            t.source_path.as_ref().filter(|p| !p.to_ascii_lowercase().ends_with(".ghpv")).cloned()
        });
        if let Some(path) = direct_path {
            self.engine.dispatch(EngineCommand::SaveDocument { path });
            self.engine.current().is_some_and(|t| !t.doc.dirty)
        } else {
            self.open_project_file_io_dialog();
            false
        }
    }

    pub fn open_project_file_io_dialog(&mut self) {
        let (tag, existing_path) = self
            .engine
            .current()
            .map(|t| (t.doc.meta.equipment_tag.clone(), t.source_path.clone()))
            .unwrap_or_else(|| ("vessel".to_string(), None));
        let default_path = existing_path.unwrap_or_else(|| format!("projects/{tag}.pvdoc"));
        let scanned = project_dialogs::scan_local_pvdoc_files();
        self.project_dialog = Some(ProjectDialog::ProjectFileIo {
            save_path: default_path.clone(),
            load_path: default_path,
            scanned_files: scanned,
            folder_path: "projects".to_string(),
            folder_scanned_files: Vec::new(),
            folder_ref_meshes: Vec::new(),
            ref_mesh_scale: 1.0,
            picker: project_dialogs::AsyncNativePicker::default(),
        });
    }

    /// 处理从系统文件管理器拖入窗口的 `.pvdoc`/`.ghpv` 模型、`.stl`/`.obj` 参考底模或文件夹
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let (dropped, hovering) = ctx.input(|i| (
            i.raw.dropped_files.clone(),
            !i.raw.hovered_files.is_empty(),
        ));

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
                "松开鼠标即可导入 .pvdoc/.ghpv 模型、.stl/.obj 底模，或 .xlsx/.docx/.csv/.json/.dxf/.txt AI 工艺条件\n（拖入文件夹将自动递归扫描，单次最多打开 12 个模型 / 6 个底模）",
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
        let mut skipped_other = 0_usize;
        for file in dropped {
            let path = file.path();
            if path.is_dir() {
                model_paths.extend(project_dialogs::scan_model_files_in_dir(path, 6));
                ref_mesh_paths.extend(project_dialogs::scan_reference_mesh_files_in_dir(path, 6));
                for c in pv_engine::batch_build::collect_batch_spec_files(path, 4) {
                    ai_cond_paths.push(c.to_string_lossy().into_owned());
                }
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

        if !ai_cond_paths.is_empty() {
            self.show_inspector_panel = true;
            self.inspector_tab = InspectorTab::AiModeling;
            ai_file_ingest::ingest_batch_files_into_ai_chat(self, &ai_cond_paths);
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
                format!("拖入的 {skipped_other} 个文件暂不支持导入（支持 .pvdoc/.ghpv 模型、.stl/.obj 底模与 .xlsx/.docx/.csv/.json/.dxf/.txt 条件文件）")
            } else {
                "拖入的文件夹中未找到支持的模型、底模或工艺条件文件".to_string()
            };
            return;
        }

        const MAX_BATCH: usize = 12;
        const MAX_REF: usize = 6;
        let total_models = model_paths.len();
        let mut loaded_models = 0_usize;
        let mut failed_models = 0_usize;
        let mut first_load_err: Option<String> = None;
        for p in model_paths.into_iter().take(MAX_BATCH) {
            let outcome = self
                .engine
                .dispatch_with_outcome(EngineCommand::LoadDocument { path: p });
            if !outcome.ok {
                failed_models += 1;
                if first_load_err.is_none() {
                    first_load_err = Some(outcome.message);
                }
            } else {
                loaded_models += 1;
            }
        }
        let mut loaded_refs = 0_usize;
        for mp in ref_mesh_paths.into_iter().take(MAX_REF) {
            self.engine.dispatch(EngineCommand::LoadReferenceMesh {
                path: mp,
                scale: 1.0,
            });
            loaded_refs += 1;
        }
        if failed_models > 0 {
            let err_hint = first_load_err.as_deref().unwrap_or("文件解析失败");
            self.engine.status_message = format!(
                "拖放导入完成：成功 {loaded_models} 个模型 / {loaded_refs} 个底模，失败 {failed_models} 个（{err_hint}）"
            );
        } else if total_models > MAX_BATCH {
            self.engine.status_message = format!(
                "拖入目录共发现 {total_models} 个模型，已按上限打开前 {loaded_models} 个标签页（可在 文件→打开 中按需选择其余模型）"
            );
        } else if loaded_models > 0 && loaded_refs > 0 {
            self.engine.status_message = format!(
                "已通过拖放导入 {loaded_models} 个参数化模型并叠加 {loaded_refs} 个只读参考底模"
            );
        } else if skipped_other > 0 && loaded_models > 0 {
            self.engine.status_message = format!(
                "已通过拖放导入 {loaded_models} 个模型（忽略 {skipped_other} 个不支持格式的文件）"
            );
        }
    }

    pub fn open_dxf_preview_dialog(&mut self) {
        self.project_dialog = Some(ProjectDialog::Drawing2DPreview(Box::new(
            drawing_2d_preview::Drawing2DPreviewState::new(false),
        )));
    }

    /// 打开 3D 直出筒体环纵焊缝展开图（自动分带 + 错缝校核 + 开孔避让）实时预览弹窗
    pub fn open_fab_unfold_preview_dialog(&mut self) {
        self.project_dialog = Some(ProjectDialog::Drawing2DPreview(Box::new(
            drawing_2d_preview::Drawing2DPreviewState::new(true),
        )));
    }

    /// 打开 3D 当前可见构件正交消隐轮廓预览弹窗（支持缩放/平移与一键导出 DXF）
    pub fn open_visible_projection_preview_dialog(&mut self) {
        self.project_dialog = Some(ProjectDialog::Drawing2DPreview(Box::new(
            drawing_2d_preview::Drawing2DPreviewState::new_with_mode(
                drawing_2d_preview::PreviewMode::VisibleProjection,
            ),
        )));
    }

    /// 重新扫描本地 `plugins/` 目录刷新插件清单
    pub fn reload_plugins(&mut self) {
        self.plugins = plugins::PluginRegistry::discover_default();
        let cnt = self.plugins.plugins.len();
        let warn_cnt = self.plugins.load_warnings.len();
        self.engine.status_message = if warn_cnt > 0 {
            format!("已重新扫描 plugins/：加载 {cnt} 个插件（{warn_cnt} 个清单解析告警）")
        } else {
            format!("已重新扫描 plugins/：加载 {cnt} 个插件")
        };
    }

    /// 按索引运行指定本地插件（数据规则包或子进程命令插件）
    pub fn run_plugin_by_index(&mut self, idx: usize) {
        let Some(plugin) = self.plugins.plugins.get(idx).cloned() else {
            return;
        };
        match plugin.manifest.kind {
            plugins::PluginKind::PricingProfile => {
                match plugins::load_pricing_profile_plugin(&plugin) {
                    Ok(profile) => {
                        self.engine.dispatch(EngineCommand::UpdatePricingProfile {
                            profile: profile.clone(),
                        });
                        self.engine.dispatch(EngineCommand::ComputeQuote {
                            profile_override: Some(profile),
                        });
                    }
                    Err(err) => {
                        self.engine.status_message = err;
                    }
                }
            }
            plugins::PluginKind::Command => {
                if let Some(running) = &self.pending_plugin {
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
                self.pending_plugin = Some(plugins::start_command_plugin(plugin, doc));
                self.engine.status_message = format!(
                    "正在后台运行插件「{name}」（超时上限 {}s）...",
                    plugins::PLUGIN_TIMEOUT_SECS
                );
            }
        }
    }

    /// 解析统一导出文件路径（优先读取 `PVSTUDIO_EXPORT_DIR`，默认 `output/`）并记录最近导出目录
    pub fn export_file_path(&mut self, filename: &str) -> String {
        let base = std::env::var("PVSTUDIO_EXPORT_DIR")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("output"));
        let _ = std::fs::create_dir_all(&base);
        self.last_export_dir = Some(base.clone());
        base.join(filename).to_string_lossy().into_owned()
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

    /// 安全删除构件：若为主构件且下挂附属件则弹二次确认，否则直接删除并提示可撤销
    pub fn request_delete_node(&mut self, node_id: pv_model::NodeId) {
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
            self.pending_delete_action = Some(action);
        } else {
            self.engine.dispatch(EngineCommand::DeleteNode { node_id });
            if !self.engine.status_message.contains("Ctrl+Z") {
                self.engine.status_message.push_str("（Ctrl+Z 可撤销）");
            }
        }
    }

    /// 安全删除装配点：非空装配点弹二次确认
    pub fn request_delete_assembly(&mut self, index: usize) {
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
            self.pending_delete_action = Some(action);
        } else {
            self.engine
                .dispatch(EngineCommand::DeleteAssemblyPoint { assembly_index: index });
        }
    }

    /// 请求关闭指定文档标签（有未保存修改时弹确认框）
    pub fn request_close_tab(&mut self, idx: usize) {
        if self.engine.tabs.len() <= 1 {
            return;
        }
        if self.engine.tabs.get(idx).is_some_and(|t| t.doc.dirty) {
            self.pending_close_action = Some(PendingCloseAction::CloseTab(idx));
        } else {
            self.engine.close_tab(idx);
            self.active_dialog = None;
            self.project_dialog = None;
            self.viewport_context_menu = None;
            self.inspector_meta_draft = None;
            self.inspector_assembly_draft = None;
            self.inspector_tube_wt_draft = None;
            self.selected_sub_part = None;
            self.selected_assembly_idx = None;
            self.active_field_hint = None;
        }
    }

    /// 分类状态栏消息并按需触发右下角非阻塞 Toast
    fn classify_status_message(msg: &str) -> (egui::Color32, Option<bool>) {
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

    fn sync_status_toast(&mut self) {
        if self.engine.status_message != self.last_status_seen {
            self.last_status_seen = self.engine.status_message.clone();
            let (_, toast_kind) = Self::classify_status_message(&self.engine.status_message);
            if let Some(is_error) = toast_kind {
                self.status_toast = Some((
                    self.engine.status_message.clone(),
                    is_error,
                    std::time::Instant::now(),
                ));
            }
            if self.engine.status_message.contains("已导出") && self.last_export_dir.is_none() {
                self.last_export_dir = Some(std::path::PathBuf::from("output"));
            }
        }
    }

    /// 获取当前标签页推荐衔接内径（新增主构件自动继承前件直径）
    #[must_use]
    pub fn suggested_diameter_mm(&self) -> f64 {
        self.engine
            .current()
            .and_then(|t| t.doc.assemblies.first())
            .and_then(|a| a.main_chain.last())
            .map(|m| m.kind.end_diameter_mm())
            .unwrap_or(1200.0)
    }

    /// 每帧非阻塞轮询后台插件任务，完成后通过单事务派发返回命令
    fn poll_pending_plugin(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.pending_plugin else {
            return;
        };
        let Some(result) = job.try_poll() else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        };
        let plugin_name = job.plugin_name.clone();
        self.pending_plugin = None;
        match result {
            Ok(out) => {
                let cmd_count = out.commands.len();
                if cmd_count > 1 {
                    self.engine.dispatch(EngineCommand::BatchTransaction {
                        label: format!("插件「{plugin_name}」批量操作"),
                        commands: out.commands,
                    });
                } else if let Some(cmd) = out.commands.into_iter().next() {
                    self.engine.dispatch(cmd);
                }
                if let Some(msg) = out.status_message {
                    self.engine.status_message = msg;
                } else if !out.exported_files.is_empty() {
                    self.engine.status_message = format!(
                        "插件「{plugin_name}」已导出：{}",
                        out.exported_files.join(", ")
                    );
                } else {
                    self.engine.status_message = format!(
                        "插件「{plugin_name}」执行完成（已派发 {cmd_count} 条命令）"
                    );
                }
            }
            Err(err) => {
                self.engine.status_message = err;
            }
        }
    }

    /// 统一校准跨面板 UI 选中态与输入草稿，防止切换页签、撤销/重做或删除装配点后产生悬空引用与脏草稿
    pub(crate) fn reconcile_ui_selection_state(&mut self) {
        let active_tab = self.engine.active_tab;
        let Some(tab) = self.engine.current() else {
            self.selected_sub_part = None;
            self.selected_assembly_idx = None;
            self.active_field_hint = None;
            self.inspector_assembly_draft = None;
            self.inspector_meta_draft = None;
            self.inspector_tube_wt_draft = None;
            return;
        };
        let rev = tab.scene.revision;
        let sel_node = tab.selected_node;
        let ap_len = tab.doc.assemblies.len();
        let (prev_tab, prev_rev, prev_sel) = self.last_ui_sync_state;

        if active_tab != prev_tab {
            self.selected_sub_part = None;
            self.selected_assembly_idx = None;
            self.active_field_hint = None;
            self.inspector_assembly_draft = None;
            self.inspector_meta_draft = None;
            self.inspector_tube_wt_draft = None;
        } else {
            if rev != prev_rev {
                // 模型发生撤销/重做、删除、弹窗编辑或自动排布时，作废旧输入草稿避免覆盖新状态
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
            let parent_exists =
                tab.doc.find_main(*parent_id).is_some() || tab.doc.find_attachment(*parent_id).is_some();
            if !parent_exists || sel_node != Some(*parent_id) {
                self.selected_sub_part = None;
            }
        }

        self.last_ui_sync_state = (active_tab, rev, sel_node);
    }

    #[cfg(test)]
    pub(crate) fn new_for_test() -> Self {
        let engine = PvEngine::new();
        let init_rev = engine.current().map(|t| t.scene.revision).unwrap_or(0);
        Self {
            engine,
            active_ribbon: RibbonTab::MainParts,
            tree_search: String::new(),
            inspector_tab: InspectorTab::Properties,
            active_dialog: None,
            project_dialog: None,
            viewport_context_menu: None,
            show_palette: false,
            palette_query: String::new(),
            note_draft: String::new(),
            checkpoint_draft: "报价方案V1".to_string(),
            show_tree_panel: true,
            show_inspector_panel: true,
            tree_expand_override: None,
            plugins: plugins::PluginRegistry::default(),
            pending_plugin: None,
            show_about_dialog: false,
            auto_backup_enabled: false,
            last_auto_backup: std::time::Instant::now(),
            drc_bar_cache: None,
            ai_modeling: ai_modeling_panel::AiModelingState::default(),
            pending_close_action: None,
            pending_after_save_close: None,
            pending_delete_action: None,
            allow_force_exit: false,
            tree_panel_width: 228.0,
            inspector_panel_width: 300.0,
            last_export_dir: None,
            inspector_meta_draft: None,
            inspector_assembly_draft: None,
            inspector_tube_wt_draft: None,
            selected_sub_part: None,
            selected_assembly_idx: None,
            active_field_hint: None,
            prop_subtab: 0,
            status_toast: None,
            last_status_seen: String::new(),
            recent_files: Vec::new(),
            review_mode_active: false,
            ai_trial_preview: None,
            ribbon_collapsed: false,
            last_ui_sync_state: (0, init_rev, None),
        }
    }
}

impl eframe::App for PvStudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_force_exit {
            let has_dirty = self.engine.tabs.iter().any(|t| t.doc.dirty);
            if has_dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.pending_close_action = Some(PendingCloseAction::ExitApp);
            }
        }
        self.poll_pending_plugin(&ctx);
        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);
        self.reconcile_ui_selection_state();
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        if let Some(tab) = self.engine.current_mut()
            && tab.viewport.step_animation(dt)
        {
            ctx.request_repaint();
        }
        // 对齐高惠手册 §3.11：每 5 分钟自动备份有改动的工程文档至 backups/
        if self.auto_backup_enabled && self.last_auto_backup.elapsed().as_secs() >= 300 {
            self.perform_backup_now(false);
        }

        // 1. 顶部区：菜单栏 + 快速访问栏 + 模式胶囊 + 9 大 GHPV Ribbon + 视口快捷工具条
        egui::Panel::top("ghpv_top_chrome")
            .frame(egui::Frame::new().fill(theme::SURFACE_WHITE))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                show_top_chrome(self, ui);
                show_viewport_toolbar(self, ui);
            });

        self.sync_status_toast();

        // 2. 底部状态栏（分级着色提示 + 一键打开导出目录 + 整机三态重量、TSG 21 划类、估价与 DRC）
        let (status_color, _) = Self::classify_status_message(&self.engine.status_message);
        let export_dir_to_open = self.last_export_dir.clone();
        egui::Panel::bottom("ghpv_status_bar")
            .exact_size(25.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE_TOP)
                    .inner_margin(egui::Margin::symmetric(10, 3))
                    .stroke(egui::Stroke::new(1.0, theme::BORDER_LIGHT)),
            )
            .show(ui, |ui| {
                let status_w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&self.engine.status_message)
                                .size(11.5)
                                .color(status_color),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&self.engine.status_message);
                    if let Some(dir) = &export_dir_to_open
                        && ui
                            .small_button("打开导出目录")
                            .on_hover_text(format!("在系统文件管理器中打开 {}", dir.display()))
                            .clicked()
                    {
                        Self::open_directory_in_os(dir);
                    }
                    let mut trigger_quote = false;
                    let mut open_drc_inspector = false;
                    let active_tab_idx = self.engine.active_tab;
                    if let Some(tab) = self.engine.current() {
                        let s = &tab.scene.summary;
                        let rev = tab.scene.revision;
                        let (drc_err, drc_cnt) = match self.drc_bar_cache {
                            Some((t, r, err, cnt)) if t == active_tab_idx && r == rev => (err, cnt),
                            _ => {
                                let drc_issues = tab.validate_engineering_gates();
                                let err = drc_issues
                                    .iter()
                                    .filter(|i| i.severity == pv_engine::IssueSeverity::Error)
                                    .count();
                                let cnt = drc_issues.len();
                                self.drc_bar_cache = Some((active_tab_idx, rev, err, cnt));
                                (err, cnt)
                            }
                        };
                        let quote_label = if let Some(q) = &tab.quote_cache {
                            let total_cny = q.columns.col14_display_cents();
                            if q.missing_tbd_fields.is_empty() {
                                format!("14列含税总价: ¥{total_cny:.2}")
                            } else {
                                format!(
                                    "14列含税总价: ¥{total_cny:.2} ({}项TBD)",
                                    q.missing_tbd_fields.len()
                                )
                            }
                        } else {
                            format!("参考含税估价: ¥{:.1}万", s.estimated_quote_cny / 10_000.0)
                        };
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if drc_cnt == 0 {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("✓ DRC合规")
                                                .size(11.0)
                                                .color(egui::Color32::from_rgb(16, 132, 58)),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("实时工程与制造门禁全部通过（点击查看详情）")
                                    .clicked()
                                {
                                    open_drc_inspector = true;
                                }
                            } else {
                                let drc_col = if drc_err > 0 {
                                    egui::Color32::from_rgb(206, 42, 42)
                                } else {
                                    egui::Color32::from_rgb(186, 102, 16)
                                };
                                if ui
                                    .small_button(
                                        egui::RichText::new(format!("⚠ DRC: {drc_cnt}项告警"))
                                            .size(11.0)
                                            .strong()
                                            .color(drc_col),
                                    )
                                    .on_hover_text("点击展开右侧属性面板查看并一键定位/修复 DRC 门禁告警")
                                    .clicked()
                                {
                                    open_drc_inspector = true;
                                }
                            }
                            ui.separator();
                            if ui
                                .small_button("核算报价")
                                .on_hover_text("运行 pv-fab-quote 14列报价与焊材定额核算")
                                .clicked()
                            {
                                trigger_quote = true;
                            }
                            ui.label(
                                egui::RichText::new(quote_label)
                                    .size(11.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.separator();
                            let wt_txt = if status_w < 1220.0 {
                                format!("净重: {:.0}kg", s.dry_weight_kg)
                            } else {
                                format!(
                                    "净重: {:.0}kg | 操作重: {:.0}kg | 试压重: {:.0}kg",
                                    s.dry_weight_kg, s.operating_weight_kg, s.hydro_test_weight_kg
                                )
                            };
                            ui.label(
                                egui::RichText::new(wt_txt)
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            if status_w >= 1340.0 {
                                ui.separator();
                                ui.label(
                                    egui::RichText::new(format!(
                                        "面数: {} | 实例管: {} | {}",
                                        s.triangle_count, s.instance_count, s.tsg21_category
                                    ))
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                                );
                            }
                        });
                    }
                    if trigger_quote {
                        self.engine.dispatch(EngineCommand::ComputeQuote {
                            profile_override: None,
                        });
                    }
                    if open_drc_inspector {
                        self.show_inspector_panel = true;
                        self.inspector_tab = InspectorTab::Properties;
                        self.prop_subtab = 2;
                    }
                });
            });

        // 3-5. 三栏手动布局。egui 0.37 Panel 存在上游尺寸收敛 bug：default_size 被无视、
        //      面板对父级上报的占宽与自身内容宽度不一致（40 行最小复现 egui_panel_test 稳定触发，
        //      PANEL-DEBUG 实测中央面板 [255..1411.6] 覆盖检查器 [1177..1479] 内容），
        //      故左树 255 / 右检查器 305 / 中央自适应全部以显式矩形 new_child 分配，不走 Panel 状态机。
        let avail = ui.available_rect_before_wrap();
        let max_side = (avail.width() * 0.36).max(260.0);
        let tree_w = if self.show_tree_panel {
            self.tree_panel_width.clamp(180.0, max_side.min(380.0))
        } else {
            0.0
        };
        let insp_base = self.inspector_panel_width;
        let insp_w = if self.show_inspector_panel {
            insp_base.clamp(240.0, max_side.min(520.0))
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
        // 左右面板分界线拖拽调宽手柄（6px 命中带）
        if self.show_tree_panel {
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
                self.tree_panel_width =
                    (self.tree_panel_width + sep_resp.drag_delta().x).clamp(180.0, 380.0);
            }
        }
        if self.show_inspector_panel {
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
                self.inspector_panel_width =
                    (insp_base - sep_resp.drag_delta().x).clamp(240.0, 520.0);
            }
        }

        if self.show_tree_panel {
            ui.painter().rect_filled(tree_rect, 0.0, theme::SURFACE_WHITE);
            ui.painter().line_segment(
                [tree_rect.right_top(), tree_rect.right_bottom()],
                egui::Stroke::new(1.0, theme::BORDER_LIGHT),
            );
            let mut tree_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("ghpv_tree_manual")
                    .max_rect(egui::Rect::from_min_max(
                        tree_rect.left_top(),
                        egui::pos2(tree_rect.right() - 1.0, tree_rect.bottom()),
                    )),
            );
            show_tree_panel(self, &mut tree_ui);
        }

        if self.show_inspector_panel {
            ui.painter().rect_filled(insp_rect, 0.0, theme::SURFACE_WHITE);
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
            show_inspector_panel(self, &mut insp_ui);
        }

        // 5. 中央主区：多文档标签栏 + 原生 wgpu 3D 视口
        ui.painter().rect_filled(central_rect, 0.0, theme::SURFACE_TOP);
        let mut central_child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("ghpv_central_manual")
                .max_rect(central_rect),
        );
        egui::Frame::new()
            .fill(theme::SURFACE_TOP)
            .show(&mut central_child, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.expand_to_include_rect(central_rect);
                // 5.1 多文档标签页条（固定 28px 高度，与左右面板标题栏严格对齐）
                let mut active_doc_rect: Option<egui::Rect> = None;
                let doc_bar = egui::Frame::new()
                    .fill(theme::SURFACE_SUBHEADER)
                    .inner_margin(egui::Margin {
                        left: 6,
                        right: 6,
                        top: 3,
                        bottom: 0,
                    })
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.set_min_height(25.0);
                        ui.horizontal(|ui| {
                            if !self.show_tree_panel
                                && ui
                                    .small_button("» 元件树")
                                    .on_hover_text("展开左侧元件树面板")
                                    .clicked()
                            {
                                self.show_tree_panel = true;
                            }

                            let mut switch_to = None;
                            let mut close_idx = None;
                            let total_tabs = self.engine.tabs.len();
                            egui::ScrollArea::horizontal()
                                .id_salt("doc_tabs_scroll")
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for (i, tab) in self.engine.tabs.iter().enumerate() {
                                            let active = i == self.engine.active_tab;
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
                                                        let title = if tab.doc.dirty
                                                            && !tab.doc.title.ends_with('*')
                                                        {
                                                            format!("{}*", tab.doc.title)
                                                        } else {
                                                            tab.doc.title.clone()
                                                        };
                                                        let lbl = ui.selectable_label(
                                                            false,
                                                            egui::RichText::new(title).size(11.8).color(
                                                                if active {
                                                                    theme::ACCENT_DARK
                                                                } else {
                                                                    theme::TEXT_SECONDARY
                                                                },
                                                            ),
                                                        );
                                                        if lbl.clicked() {
                                                            switch_to = Some(i);
                                                        }
                                                        if total_tabs > 1
                                                            && ui
                                                                .add(
                                                                    egui::Button::new(
                                                                        egui::RichText::new("×")
                                                                            .size(12.0)
                                                                            .color(theme::TEXT_MUTED),
                                                                    )
                                                                    .frame(false),
                                                                )
                                                                .clicked()
                                                        {
                                                            close_idx = Some(i);
                                                        }
                                                    });
                                                });
                                            if active {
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
                                            .button(egui::RichText::new("＋").size(12.0))
                                            .on_hover_text("新建空白设备文档 (Ctrl+N)")
                                            .clicked()
                                        {
                                            self.engine.dispatch(EngineCommand::NewEmptyDocument);
                                        }
                                    });
                                });
                            if let Some(i) = switch_to
                                && i != self.engine.active_tab
                            {
                                self.engine.active_tab = i;
                                self.active_dialog = None;
                                self.project_dialog = None;
                                self.viewport_context_menu = None;
                                self.inspector_meta_draft = None;
                                self.inspector_assembly_draft = None;
                                self.inspector_tube_wt_draft = None;
                                self.selected_sub_part = None;
                                self.selected_assembly_idx = None;
                                self.active_field_hint = None;
                            }
                            if let Some(i) = close_idx {
                                self.request_close_tab(i);
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if !self.show_inspector_panel
                                    && ui
                                        .small_button("属性 «")
                                        .on_hover_text("展开右侧属性与数据面板")
                                        .clicked()
                                {
                                    self.show_inspector_panel = true;
                                }
                                // 借鉴 aistudio-x 视口提示细条（复用文档标签栏右侧空间，零额外高度损耗）
                                if let Some(tab) = self.engine.current() {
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
                                    } else if central_rect.width() >= 680.0 {
                                        (
                                            "左键旋转 · 滚轮缩放 · 中键平移 · 单击选中 · 双击编辑"
                                                .to_string(),
                                            theme::TEXT_MUTED,
                                        )
                                    } else {
                                        (String::new(), theme::TEXT_MUTED)
                                    };
                                    if !hint_text.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(hint_text)
                                                    .size(10.3)
                                                    .color(hint_color),
                                            )
                                            .truncate(),
                                        );
                                    }
                                }
                            });
                        });
                    });
                ui.painter().line_segment(
                    [doc_bar.response.rect.left_bottom(), doc_bar.response.rect.right_bottom()],
                    egui::Stroke::new(1.0, theme::BORDER_LIGHT),
                );
                if let Some(r) = active_doc_rect {
                    let y = doc_bar.response.rect.bottom();
                    ui.painter().line_segment(
                        [egui::pos2(r.left() + 1.0, y), egui::pos2(r.right() - 1.0, y)],
                        egui::Stroke::new(2.0, theme::SURFACE_WHITE),
                    );
                }

                // 5.2 原生 wgpu 3D 视口（含 ViewCube + 管口标注 + 拾取 + 测距）
                let events = if let Some(tab) = self.engine.current_mut() {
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

                if let Some(picked) = events.picked_node {
                    self.viewport_context_menu = None;
                    if picked >= pv_kernel::REFERENCE_NODE_ID_BASE {
                        self.engine.status_message =
                            "已点选只读参考底模（不计入设备重量与 BOM，可在 视图 菜单中显隐或清空）".to_string();
                    } else if let Some(tab) = self.engine.current_mut() {
                        tab.selected_node = Some(picked);
                        self.selected_sub_part = None;
                        self.selected_assembly_idx = None;
                        self.active_field_hint = None;
                        if self.inspector_tab == InspectorTab::Properties {
                            self.prop_subtab = 0;
                        }
                        if let Some(m) = tab.doc.find_main(picked) {
                            self.engine.status_message =
                                format!("3D 拾取主构件「{}」— {}", m.name, m.kind.spec_description());
                        } else if let Some(a) = tab.doc.find_attachment(picked) {
                            self.engine.status_message =
                                format!("3D 拾取附属件「{}」— {}", a.name, a.kind.spec_description());
                        }
                    }
                } else if events.clear_selection {
                    self.viewport_context_menu = None;
                    self.selected_sub_part = None;
                    self.selected_assembly_idx = None;
                    self.active_field_hint = None;
                    if let Some(tab) = self.engine.current_mut()
                        && tab.selected_node.take().is_some()
                    {
                        self.engine.status_message = "已取消构件选中".to_string();
                    }
                }
                if events.double_clicked_node.is_some() {
                    self.viewport_context_menu = None;
                    self.open_edit_dialog_for_selected();
                }
                if let Some(menu) = events.context_menu {
                    self.viewport_context_menu = Some(menu);
                }
                if let Some(toast) = events.measure_toast {
                    self.engine.status_message = toast;
                }
                if events.home_clicked {
                    self.engine
                        .apply_standard_view(pv_viewport::StandardView::Isometric);
                    self.engine.fit_current_view();
                } else if let Some(sv) = events.view_cube_clicked {
                    self.engine.apply_standard_view(sv);
                }
                if events.fit_clicked {
                    self.engine.fit_current_view();
                }
                if events.open_tri_clip {
                    self.active_dialog = Some(ActiveDialog::TriClip);
                }
                if events.show_all_clicked {
                    self.engine.dispatch(EngineCommand::ShowAllParts);
                }

                // 空白文档友好引导卡片（仅在无主构件且无弹窗遮挡时显示）
                let is_empty_doc = self
                    .engine
                    .current()
                    .is_some_and(|t| t.doc.assemblies.iter().all(|a| a.main_chain.is_empty()));
                if is_empty_doc
                    && self.active_dialog.is_none()
                    && self.project_dialog.is_none()
                    && !self.show_palette
                {
                    let mut start_wizard = false;
                    let mut start_cyl = false;
                    let mut start_open = false;
                    let center_pos = central_rect.center() - egui::vec2(190.0, 56.0);
                    #[allow(deprecated)]
                    egui::Area::new(egui::Id::new("pvstudio_empty_doc_onboarding"))
                        .fixed_pos(center_pos)
                        .order(egui::Order::Middle)
                        .show(&ctx, |ui| {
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
                                            "可通过整机向导快速建机、添加首节筒体，或直接拖入 .pvdoc / .ghpv 模型文件。",
                                        )
                                        .size(11.5)
                                        .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.add_space(10.0);
                                    ui.horizontal(|ui| {
                                        if ui.button("快速向导建机").clicked() {
                                            start_wizard = true;
                                        }
                                        if ui.button("添加首节筒体").clicked() {
                                            start_cyl = true;
                                        }
                                        if ui.button("打开 / 导入模型").clicked() {
                                            start_open = true;
                                        }
                                    });
                                });
                        });
                    if start_wizard {
                        self.trigger_registered_command("model.wizard");
                    } else if start_cyl {
                        self.trigger_registered_command("model.add_cylinder");
                    } else if start_open {
                        self.open_project_file_io_dialog();
                    }
                }
            });

        // 6. 浮层：3D 视口右键菜单、三段式参数弹窗、项目/报价/BOM/CAPP 业务弹窗、命令面板 (S)、确认框 & 分级提示
        self.show_viewport_context_menu(&ctx);
        show_active_dialog(self, &ctx);
        ai_modeling_panel::show_detached_ai_window(self, &ctx);
        show_project_dialog(self, &ctx);
        show_command_palette(self, &ctx);
        self.show_about_window(&ctx);
        self.show_pending_close_modal(&ctx);
        self.show_pending_delete_modal(&ctx);
        self.show_status_toast(&ctx);
    }
}

fn main() -> eframe::Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("PVStudio v{version} — 压力容器三维参数化与数字化交付桌面端"))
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
