//! HuyangPV 1:1 高惠PV (GHPV V2.1 + GHPV View) 纯 Rust 原生桌面主程序

#![allow(clippy::collapsible_if)]

mod ai_modeling_panel;
mod dialog_helpers;
mod dialogs;
mod drawing_2d_preview;
mod enterprise_db_dialog;
mod handbook_dialog;
mod inspector_panel;
mod plugins;
mod project_dialogs;
mod ribbon;
mod tree_panel;
mod tube_layout_dialog;

use dialogs::{ActiveDialog, show_active_dialog, show_command_palette};
use eframe::egui;
use inspector_panel::{InspectorTab, show_inspector_panel};
use project_dialogs::{ProjectDialog, show_project_dialog};
use pv_engine::{EngineCommand, PvEngine};
use pv_model::WorkMode;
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
    /// 用户明确确认放弃更改或保存完毕后允许退出窗口
    pub allow_force_exit: bool,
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
            allow_force_exit: false,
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

    /// 打开新建元件弹窗并自动向下继承当前文档的设备主材预设（借鉴 VCAD `mainmt`）
    pub fn open_new_dialog(&mut self, mut dlg: ActiveDialog) {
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
        self.project_dialog = Some(ProjectDialog::ExportConfig {
            bundle_dir: format!("output/{tag}_工程交付包"),
            high_hazard_medium,
            dxf_path: format!("output/{tag}.dxf"),
            dxf_opts: pv_engine::DxfExportOptions::default(),
            step_path: format!("output/{tag}.stp"),
            step_opts: pv_engine::StepExportOptions::default(),
        });
    }

    /// 快捷保存当前文档：已有 `.pvdoc` 原路径时直接写盘，未落盘或导入自 `.ghpv` 时弹窗另存（防覆写原模型）
    pub fn quick_save_current_document(&mut self) -> bool {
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
                "松开鼠标即可导入 .pvdoc / .ghpv 参数化模型 或 .stl / .obj 只读参考底模\n（若拖入文件夹将自动递归扫描，单次最多打开 12 个模型 / 6 个底模）",
                egui::FontId::proportional(12.8),
                theme::ACCENT_DARK,
            );
        }

        if dropped.is_empty() {
            return;
        }

        let mut model_paths: Vec<String> = Vec::new();
        let mut ref_mesh_paths: Vec<String> = Vec::new();
        let mut skipped_other = 0_usize;
        for file in dropped {
            let path = file.path();
            if path.is_dir() {
                model_paths.extend(project_dialogs::scan_model_files_in_dir(path, 6));
                ref_mesh_paths.extend(project_dialogs::scan_reference_mesh_files_in_dir(path, 6));
            } else if project_dialogs::is_supported_model_file(path) {
                model_paths.push(path.to_string_lossy().to_string());
            } else if project_dialogs::is_reference_mesh_file(path) {
                ref_mesh_paths.push(path.to_string_lossy().to_string());
            } else {
                skipped_other += 1;
            }
        }
        model_paths.sort();
        model_paths.dedup();
        ref_mesh_paths.sort();
        ref_mesh_paths.dedup();

        if model_paths.is_empty() && ref_mesh_paths.is_empty() {
            self.engine.status_message = if skipped_other > 0 {
                format!("拖入的 {skipped_other} 个文件暂不支持导入（支持 .pvdoc / .ghpv 模型与 .stl / .obj 参考底模）")
            } else {
                "拖入的文件夹中未找到 .pvdoc/.ghpv 模型或 .stl/.obj 参考底模".to_string()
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

    /// 渲染 3D 视口短右键上下文菜单（对齐高惠手册 3.7 & 4.2 节）
    #[allow(deprecated)]
    fn show_viewport_context_menu(&mut self, ctx: &egui::Context) {
        let Some((hit_id, pos)) = self.viewport_context_menu else {
            return;
        };
        let mut close_menu = false;
        let mut pending_cmd: Option<EngineCommand> = None;
        let mut open_edit = false;
        let mut open_insert: Option<(usize, usize, f64)> = None;
        let mut open_attach: Option<(pv_model::NodeId, ActiveDialog)> = None;
        let mut fit_view = false;

        let area_resp = egui::Area::new(egui::Id::new("ghpv_3d_context_menu"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(172.0);
                    if let Some(id) = hit_id {
                        let (title, flip_cmd, main_pos) = self
                            .engine
                            .current()
                            .map(|tab| {
                                if let Some(mc) = tab.doc.find_main(id) {
                                    let loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                                        ap.main_chain
                                            .iter()
                                            .position(|m| m.id == id)
                                            .map(|mi| (ai, mi, mc.kind.end_diameter_mm()))
                                    });
                                    let flip = if matches!(
                                        mc.kind,
                                        pv_model::MainComponentKind::EllipticalHead { .. }
                                    ) {
                                        Some(EngineCommand::FlipEllipticalHead { node_id: id })
                                    } else {
                                        mc.kind.with_flipped_head().map(|kind| {
                                            EngineCommand::UpdateMainComponent {
                                                node_id: id,
                                                name: mc.name.clone(),
                                                material: mc.material.clone(),
                                                kind,
                                            }
                                        })
                                    };
                                    (mc.name.clone(), flip, loc)
                                } else if let Some(att) = tab.doc.find_attachment(id) {
                                    (att.name.clone(), None, None)
                                } else {
                                    ("选中构件".to_string(), None, None)
                                }
                            })
                            .unwrap_or_else(|| ("选中构件".to_string(), None, None));

                        ui.label(egui::RichText::new(title).size(11.5).strong().color(theme::ACCENT_DARK));
                        ui.separator();
                        if ui.button("编辑详细参数...").clicked() {
                            open_edit = true;
                            close_menu = true;
                        }
                        if let Some((_, _, di)) = main_pos {
                            let mc_di = di.max(300.0);
                            ui.menu_button("在此构件上添加附属件", |ui| {
                                if ui.button("工艺接管...").clicked() {
                                    open_attach = Some((id, ActiveDialog::new_nozzle_smart(self, false)));
                                    close_menu = true;
                                    ui.close();
                                }
                                if ui.button("法兰人孔...").clicked() {
                                    open_attach = Some((id, ActiveDialog::new_nozzle_smart(self, true)));
                                    close_menu = true;
                                    ui.close();
                                }
                                if ui.button("批量管口表...").clicked() {
                                    open_attach = Some((id, ActiveDialog::new_batch_nozzles(mc_di)));
                                    close_menu = true;
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button("卧式鞍座...").clicked() {
                                    open_attach = Some((id, ActiveDialog::new_saddle(mc_di)));
                                    close_menu = true;
                                    ui.close();
                                }
                                if ui.button("A/C 型支腿...").clicked() {
                                    open_attach = Some((id, ActiveDialog::new_support_leg()));
                                    close_menu = true;
                                    ui.close();
                                }
                                if ui.button("吊耳/轴耳...").clicked() {
                                    open_attach = Some((id, ActiveDialog::new_lifting_lug()));
                                    close_menu = true;
                                    ui.close();
                                }
                                if ui.button("视镜...").clicked() {
                                    open_attach = Some((id, ActiveDialog::new_sight_glass(mc_di)));
                                    close_menu = true;
                                    ui.close();
                                }
                                if ui.button("塔盘/填料...").clicked() {
                                    open_attach = Some((id, ActiveDialog::new_tower_internal(mc_di)));
                                    close_menu = true;
                                    ui.close();
                                }
                            });
                        }
                        if let Some(loc) = main_pos
                            && ui.button("在此之前插入筒节...").clicked()
                        {
                            open_insert = Some(loc);
                            close_menu = true;
                        }
                        if ui.button("复制该构件").clicked() {
                            pending_cmd = Some(EngineCommand::DuplicateNode { node_id: id });
                            close_menu = true;
                        }
                        if let Some(cmd) = flip_cmd
                            && ui.button("翻转封头朝向").clicked()
                        {
                            pending_cmd = Some(cmd);
                            close_menu = true;
                        }
                        ui.separator();
                        if ui.button("隔离仅显示此构件").clicked() {
                            pending_cmd = Some(EngineCommand::IsolatePart { node_id: id });
                            close_menu = true;
                        }
                        if ui.button("标记制造完工（变绿）").clicked() {
                            pending_cmd = Some(EngineCommand::SetMfgStage {
                                node_id: id,
                                stage: pv_model::MfgStage::Completed,
                            });
                            close_menu = true;
                        }
                        if ui.button("删除该构件").clicked() {
                            pending_cmd = Some(EngineCommand::DeleteNode { node_id: id });
                            close_menu = true;
                        }
                        ui.separator();
                    }
                    if ui.button("显示全部构件").clicked() {
                        pending_cmd = Some(EngineCommand::ShowAllParts);
                        close_menu = true;
                    }
                    if ui.button("缩放适配全机 (F)").clicked() {
                        fit_view = true;
                        close_menu = true;
                    }
                });
            });

        if ctx.input(|i| {
            i.key_pressed(egui::Key::Escape)
                || (i.pointer.primary_clicked()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area_resp.response.rect.contains(p)))
        }) {
            close_menu = true;
        }

        if close_menu {
            self.viewport_context_menu = None;
        }
        if let Some(cmd) = pending_cmd {
            self.engine.dispatch(cmd);
        }
        if fit_view {
            self.engine.fit_current_view();
        }
        if let Some((parent_id, dlg)) = open_attach {
            if let Some(tab) = self.engine.current_mut() {
                tab.selected_node = Some(parent_id);
            }
            self.open_new_dialog(dlg);
        } else if let Some((ai, mi, di)) = open_insert {
            self.open_new_dialog(ActiveDialog::new_cylinder_insert_before(di, ai, mi));
        } else if open_edit {
            self.open_edit_dialog_for_selected();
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

    /// 供命令面板和 Ribbon 共用的命令 ID 触发分发
    pub fn trigger_registered_command(&mut self, id: &str) {
        let di = self.suggested_diameter_mm();
        match id {
            "file.new" => self.engine.dispatch(EngineCommand::NewEmptyDocument),
            "model.add_cylinder" => {
                self.open_new_dialog(ActiveDialog::new_cylinder(di));
            }
            "model.add_elliptical_head" => {
                self.open_new_dialog(ActiveDialog::new_elliptical_head(di));
            }
            "model.add_cone" => {
                self.open_new_dialog(ActiveDialog::new_cone(di));
            }
            "model.add_flange" => {
                self.open_new_dialog(ActiveDialog::new_flange(di));
            }
            "attach.add_nozzle" => {
                let dlg = ActiveDialog::new_nozzle_smart(self, false);
                self.open_new_dialog(dlg);
            }
            "attach.add_saddle" => {
                self.open_new_dialog(ActiveDialog::new_saddle(di));
            }
            "hx.stress_20k_tubes" => self.engine.dispatch(EngineCommand::ToggleStressTubeBundle),
            "lining.configure" => {
                self.show_inspector_panel = true;
                self.inspector_tab = InspectorTab::LiningQuote;
                self.engine.status_message = "已切换至右侧「内衬与报价」面板配置特种防腐内衬".to_string();
            }
            "view.fit" => self.engine.fit_current_view(),
            "view.xray" => self.engine.toggle_xray(),
            "view.config_bg" => {
                if let Some(tab) = self.engine.current() {
                    self.active_dialog = Some(ActiveDialog::ViewportConfig {
                        scheme: tab.viewport.export_color_scheme("当前视口方案"),
                        scheme_path: "config/viewport_scheme.json".to_string(),
                    });
                }
            }
            "mode.toggle_workshop" => {
                let next = self
                    .engine
                    .current()
                    .map(|t| match t.doc.work_mode {
                        WorkMode::Design => WorkMode::Workshop,
                        WorkMode::Workshop => WorkMode::Design,
                    })
                    .unwrap_or(WorkMode::Workshop);
                self.engine.dispatch(EngineCommand::SetWorkMode { mode: next });
            }
            "edit.checkpoint" => {
                let count = self
                    .engine
                    .current()
                    .map(|t| t.doc.checkpoints.len() + 1)
                    .unwrap_or(1);
                self.engine.dispatch(EngineCommand::SaveCheckpoint {
                    label: format!("方案快照 #{count}"),
                });
            }
            "edit.undo" => self.engine.dispatch(EngineCommand::Undo),
            "edit.redo" => self.engine.dispatch(EngineCommand::Redo),
            "inspect.clash" => {
                if let Some(tab) = self.engine.current_mut() {
                    tab.viewport.highlight_clashes = !tab.viewport.highlight_clashes;
                }
                self.active_dialog = Some(ActiveDialog::ClashReport);
            }
            "quote.compute" => {
                self.show_inspector_panel = true;
                self.inspector_tab = InspectorTab::LiningQuote;
                self.engine.dispatch(EngineCommand::ComputeQuote {
                    profile_override: None,
                });
            }
            "quote.update_profile" => {
                self.show_inspector_panel = true;
                self.inspector_tab = InspectorTab::LiningQuote;
                self.engine.status_message =
                    "请在报价配置中注入厂内单价与焊材定额后执行「快速报价」".to_string();
            }
            "quote.inspect_welds" => {
                self.engine.dispatch(EngineCommand::InspectWeldSummary);
            }
            "export.step" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::ExportStep {
                    path: format!("output/{tag}.stp"),
                    options: pv_engine::StepExportOptions::default(),
                });
            }
            "export.dxf" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::ExportDxf {
                    path: format!("output/{tag}.dxf"),
                    options: pv_engine::DxfExportOptions::default(),
                });
            }
            "fea.export_inp" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::ExportFeaInp {
                    path: format!("output/{tag}_midsurface.inp"),
                    options: pv_engine::FeaExportOptions::default(),
                });
            }
            "sphere.calc" => {
                let p = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.design_pressure_a_mpa.max(1.0))
                    .unwrap_or(2.16);
                self.engine.dispatch(EngineCommand::RunSphereTankCalc {
                    inner_diameter_mm: di.max(4000.0),
                    design_pressure_mpa: p,
                    band_count: 3,
                });
            }
            "silo.calc" => {
                let mut inp = pv_engine::SiloDetailedInput::default();
                inp.base.diameter_mm = di.max(3000.0);
                self.open_new_dialog(ActiveDialog::SiloCalc {
                    tab: 0,
                    input: inp,
                    synced_from_model: false,
                });
            }
            "pdms.export_mac" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::ExportPdmsMacro {
                    path: format!("output/{tag}.mac"),
                    options: pv_engine::PdmsExportOptions::default(),
                });
            }
            "export.html_delivery" => {
                let (tag, is_ws) = self
                    .engine
                    .current()
                    .map(|t| {
                        (
                            t.doc.meta.equipment_tag.clone(),
                            t.doc.work_mode == WorkMode::Workshop,
                        )
                    })
                    .unwrap_or_else(|| ("vessel".to_string(), false));
                self.engine.dispatch(EngineCommand::ExportHtmlDelivery {
                    path: format!("output/{tag}_View.html"),
                    options: pv_engine::HtmlDeliveryOptions {
                        default_workshop_mode: is_ws,
                        ..Default::default()
                    },
                });
            }
            "export.delivery_bundle" => {
                let (tag, high_hazard_medium) = self
                    .engine
                    .current()
                    .map(|t| {
                        (
                            t.doc.meta.equipment_tag.clone(),
                            t.infer_hazard_group()
                                == pv_engine::MediumHazardGroup::Group1ToxicOrExplosive,
                        )
                    })
                    .unwrap_or_else(|| ("vessel".to_string(), false));
                self.engine.dispatch(EngineCommand::ExportDeliveryBundle {
                    output_dir: format!("output/{tag}_工程交付包"),
                    dxf_opts: pv_engine::DxfExportOptions::default(),
                    step_opts: pv_engine::StepExportOptions::default(),
                    high_hazard_medium,
                    check_full_vacuum: false,
                });
            }
            "capp.generate" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::GenerateCappCard {
                    output_md_path: Some(format!("output/{tag}_CAPP.md")),
                });
            }
            "hx.wound_calc" => {
                self.engine.dispatch(EngineCommand::RunWoundTubeCalc {
                    shell_inner_diameter_mm: di.max(1200.0),
                    bundle_height_mm: 6500.0,
                });
            }
            "model.wizard" => {
                self.active_dialog = Some(ActiveDialog::EquipmentWizard(
                    pv_engine::EquipmentWizardSpec::default(),
                ));
            }
            "attach.batch_nozzles" => {
                self.open_new_dialog(ActiveDialog::new_batch_nozzles(di));
            }
            "assembly.duplicate" => {
                self.engine.dispatch(EngineCommand::DuplicateAssemblyPoint {
                    assembly_index: 0,
                    offset_mm: [0.0, 0.0, 2600.0],
                });
            }
            "project.edit_meta" => self.open_tech_spec_dialog(),
            "project.material_preset" => self.open_material_preset_dialog(),
            "project.enterprise_profile" => self.open_enterprise_settings_dialog(),
            "calc.code_handbook" => self.open_code_handbook_dialog(),
            "quote.open_dialog" => self.open_quote14_dialog(),
            "bom.open_dialog" => self.open_bom_dialog(),
            "capp.open_dialog" => self.open_capp_dialog(),
            "calc.strength_report" => self.open_strength_calc_dialog(),
            "export.config_dialog" => self.open_export_config_dialog(),
            "export.dxf_preview" => self.open_dxf_preview_dialog(),
            "export.fabrication_dxf" => self.open_fab_unfold_preview_dialog(),
            "export.visible_projection_dxf" => self.open_visible_projection_preview_dialog(),
            "export.nozzle_data_csv" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::ExportNozzleDataCsv {
                    path: format!("output/{tag}_管口提资表.csv"),
                });
            }
            "file.save" => {
                let _ = self.quick_save_current_document();
            }
            "file.open" => self.open_project_file_io_dialog(),
            "hx.floating_head" => self.engine.dispatch(EngineCommand::OpenPreset {
                key: "aes".to_string(),
            }),
            "model.add_skirt" => {
                self.open_new_dialog(ActiveDialog::new_skirt(di));
            }
            "attach.nozzle_schedule" => {
                if let Some(tab) = self.engine.current() {
                    let dlg = ActiveDialog::new_nozzle_schedule_editor(&tab.doc);
                    self.active_dialog = Some(dlg);
                }
            }
            "ai.modeling_panel" => {
                self.show_inspector_panel = true;
                self.inspector_tab = InspectorTab::AiModeling;
            }
            "edit.batch_material" => {
                let default_mat = dialog_helpers::primary_shell_material(self)
                    .unwrap_or_else(|| "Q345R".to_string());
                self.active_dialog = Some(ActiveDialog::BatchMaterialEdit {
                    scope: 1,
                    target_material: default_mat,
                    last_result: String::new(),
                });
            }
            "edit.batch_liquid_insulation" => {
                let cur_liq = self
                    .engine
                    .current()
                    .map(|t| t.viewport.liquid_level)
                    .unwrap_or(0.0);
                self.active_dialog = Some(ActiveDialog::BatchLiquidInsulation {
                    liquid_ratio: cur_liq,
                    insulation_thk_mm: 80.0,
                    insulation_density_kg_m3: 120.0,
                });
            }
            "calc.custom_formula" => {
                let (p, c, phi, shell_st) = self
                    .engine
                    .current()
                    .map(|t| {
                        let (st, _) = t.primary_shell_stresses();
                        (
                            t.doc.meta.design_pressure_a_mpa.max(0.6),
                            t.doc.meta.corr_allow_a_mm + 0.8,
                            t.doc.meta.weld_joint_efficiency,
                            st,
                        )
                    })
                    .unwrap_or((1.6, 2.8, 0.85, 0.0));
                let s_t = if shell_st > 0.0 { shell_st } else { 170.0 };
                let di = self.suggested_diameter_mm();
                self.active_dialog = Some(ActiveDialog::CustomCalc {
                    title: "圆筒内压计算厚度".to_string(),
                    formula_expr: "P * D / (2 * S * phi - P) + C".to_string(),
                    unit: "mm".to_string(),
                    vars: vec![
                        ("P".to_string(), p),
                        ("D".to_string(), di),
                        ("S".to_string(), s_t),
                        ("phi".to_string(), phi),
                        ("C".to_string(), c),
                    ],
                });
            }
            _ => {}
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let modal_open = self.active_dialog.is_some()
            || self.project_dialog.is_some()
            || self.show_about_dialog
            || self.pending_close_action.is_some();
        if modal_open || ctx.egui_wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(egui::Key::S) && !i.modifiers.command {
                self.show_palette = !self.show_palette;
                self.palette_query.clear();
            }
            if i.key_pressed(egui::Key::F) && !i.modifiers.command {
                self.engine.fit_current_view();
            }
            if i.key_pressed(egui::Key::X) && !i.modifiers.command {
                self.engine.toggle_xray();
            }
            if i.key_pressed(egui::Key::W) && !i.modifiers.command {
                let next = self
                    .engine
                    .current()
                    .map(|t| match t.doc.work_mode {
                        WorkMode::Design => WorkMode::Workshop,
                        WorkMode::Workshop => WorkMode::Design,
                    })
                    .unwrap_or(WorkMode::Workshop);
                self.engine.dispatch(EngineCommand::SetWorkMode { mode: next });
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Z) {
                self.engine.dispatch(EngineCommand::Undo);
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Y) {
                self.engine.dispatch(EngineCommand::Redo);
            }
            if i.modifiers.command && i.key_pressed(egui::Key::N) {
                self.engine.dispatch(EngineCommand::NewEmptyDocument);
            }
            if i.modifiers.command && i.key_pressed(egui::Key::S) {
                let _ = self.quick_save_current_document();
            }
            if i.modifiers.command && i.key_pressed(egui::Key::O) {
                self.open_project_file_io_dialog();
            }
        });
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

        // 2. 底部状态栏（整机三态重量、重心、TSG 21 划类、设备估价、万管统计与操作提示）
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
                                .color(theme::TEXT_PRIMARY),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&self.engine.status_message);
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
                    }
                });
            });

        // 3-5. 三栏手动布局。egui 0.37 Panel 存在上游尺寸收敛 bug：default_size 被无视、
        //      面板对父级上报的占宽与自身内容宽度不一致（40 行最小复现 egui_panel_test 稳定触发，
        //      PANEL-DEBUG 实测中央面板 [255..1411.6] 覆盖检查器 [1177..1479] 内容），
        //      故左树 255 / 右检查器 305 / 中央自适应全部以显式矩形 new_child 分配，不走 Panel 状态机。
        let avail = ui.available_rect_before_wrap();
        let tree_w = if self.show_tree_panel {
            (avail.width() * 0.17).clamp(215.0, 232.0)
        } else {
            0.0
        };
        let insp_w = if self.show_inspector_panel {
            (avail.width() * 0.20).clamp(256.0, 276.0)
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
                            }
                            if let Some(i) = close_idx {
                                if self.engine.tabs.get(i).is_some_and(|t| t.doc.dirty) {
                                    self.pending_close_action = Some(PendingCloseAction::CloseTab(i));
                                } else {
                                    self.engine.close_tab(i);
                                    self.active_dialog = None;
                                    self.project_dialog = None;
                                    self.viewport_context_menu = None;
                                }
                            }

                            if !self.show_inspector_panel {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .small_button("属性 «")
                                        .on_hover_text("展开右侧属性与数据面板")
                                        .clicked()
                                    {
                                        self.show_inspector_panel = true;
                                    }
                                });
                            }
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
                        if let Some(m) = tab.doc.find_main(picked) {
                            self.engine.status_message =
                                format!("3D 拾取主构件「{}」— {}", m.name, m.kind.spec_description());
                        } else if let Some(a) = tab.doc.find_attachment(picked) {
                            self.engine.status_message =
                                format!("3D 拾取附属件「{}」— {}", a.name, a.kind.spec_description());
                        }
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
            });

        // 6. 浮层：3D 视口右键菜单、三段式参数弹窗、项目/报价/BOM/CAPP 业务弹窗、命令面板 (S) & 软件说明
        self.show_viewport_context_menu(&ctx);
        show_active_dialog(self, &ctx);
        ai_modeling_panel::show_detached_ai_window(self, &ctx);
        show_project_dialog(self, &ctx);
        show_command_palette(self, &ctx);
        self.show_about_window(&ctx);
        self.show_pending_close_modal(&ctx);
    }
}

impl PvStudioApp {
    /// 渲染未保存修改关闭标签/退出软件的二次确认保护弹窗
    fn show_pending_close_modal(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending_close_action else {
            return;
        };
        let mut keep_dialog = true;
        let mut clear_action = false;
        let title_str = match action {
            PendingCloseAction::CloseTab(_) => "关闭未保存文档确认",
            PendingCloseAction::ExitApp => "退出软件 — 未保存文档确认",
        };
        egui::Window::new(title_str)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([430.0, 185.0])
            .open(&mut keep_dialog)
            .show(ctx, |ui| {
                match action {
                    PendingCloseAction::CloseTab(idx) => {
                        let doc_title = self
                            .engine
                            .tabs
                            .get(idx)
                            .map(|t| t.doc.title.as_str())
                            .unwrap_or("当前文档");
                        ui.label(
                            egui::RichText::new(format!(
                                "文档「{doc_title}」存在尚未保存的修改，直接关闭将丢失本次编辑内容。"
                            ))
                            .size(12.5),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("保存并关闭").clicked() {
                                self.engine.active_tab = idx.min(self.engine.tabs.len().saturating_sub(1));
                                if self.quick_save_current_document() {
                                    self.engine.close_tab(idx);
                                    self.active_dialog = None;
                                    self.project_dialog = None;
                                    self.viewport_context_menu = None;
                                }
                                clear_action = true;
                            }
                            if ui.button("放弃更改并关闭").clicked() {
                                self.engine.close_tab(idx);
                                self.active_dialog = None;
                                self.project_dialog = None;
                                self.viewport_context_menu = None;
                                clear_action = true;
                            }
                            if ui.button("取消").clicked() {
                                clear_action = true;
                            }
                        });
                    }
                    PendingCloseAction::ExitApp => {
                        let dirty_titles: Vec<String> = self
                            .engine
                            .tabs
                            .iter()
                            .filter(|t| t.doc.dirty)
                            .map(|t| format!("• {}", t.doc.title))
                            .collect();
                        ui.label(
                            egui::RichText::new("以下文档存在尚未保存的修改，是否确定退出软件？")
                                .size(12.5),
                        );
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(70.0).show(ui, |ui| {
                            for line in &dirty_titles {
                                ui.label(
                                    egui::RichText::new(line)
                                        .size(11.5)
                                        .color(theme::ACCENT_DARK),
                                );
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("前往保存").clicked() {
                                if let Some(first_dirty) =
                                    self.engine.tabs.iter().position(|t| t.doc.dirty)
                                {
                                    self.engine.active_tab = first_dirty;
                                }
                                if !self.quick_save_current_document() {
                                    clear_action = true;
                                } else if !self.engine.tabs.iter().any(|t| t.doc.dirty) {
                                    self.allow_force_exit = true;
                                    clear_action = true;
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                            if ui.button("放弃更改并退出").clicked() {
                                self.allow_force_exit = true;
                                clear_action = true;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            if ui.button("取消").clicked() {
                                clear_action = true;
                            }
                        });
                    }
                }
            });
        if !keep_dialog || clear_action || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.pending_close_action = None;
        }
    }

    /// 渲染「关于 PVStudio / 软件说明」弹窗
    fn show_about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about_dialog {
            return;
        }
        let mut open = self.show_about_dialog;
        let version = env!("CARGO_PKG_VERSION");
        egui::Window::new(format!("关于 PVStudio v{version} — 软件说明"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([540.0, 410.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("PVStudio v{version}"))
                            .size(18.0)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.label(
                        egui::RichText::new("压力容器三维参数化与数字化交付平台")
                            .size(12.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
                ui.label(
                    egui::RichText::new("版权所有 © 2026 PVStudio Software. 保留所有权利。（专有商业许可）")
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                );
                ui.separator();

                ui.label(egui::RichText::new("一、核心功能模块").size(12.5).strong().color(theme::ACCENT_DARK));
                for line in [
                    "• 三维参数化建模：筒体、封头、锥壳、设备法兰、接管人孔、鞍座/裙座/支腿、换热器管束（2 万管 GPU 实例化渲染）与梯子平台",
                    "• 2D 工程图与制造排板：自动图幅/比例、主视图、管口方位图、环纵焊缝错缝排板与马鞍开孔展开实时矢量预览及 AC1009 DXF 导出",
                    "• 工程校核与特种防腐：GB/T 150-2024 强度初算、TSG 21 划类、开孔等面积补强与工业特种防腐内衬门禁",
                    "• 报价与制造协同：14 列精细报价、标准化三视图 BOM、CAPP 工艺过程卡、STEP AP214 / FEA / PDMS / 离线 HTML 交付包与双轨插件扩展",
                ] {
                    ui.label(egui::RichText::new(line).size(11.5));
                }

                ui.add_space(6.0);
                ui.label(egui::RichText::new("二、常用操作与快捷键").size(12.5).strong().color(theme::ACCENT_DARK));
                ui.label(
                    egui::RichText::new(
                        "鼠标：左键旋转 | 右键上下拖/滚轮缩放 | 中键或 Shift+左键平移 | 单击拾取 | 双击编辑参数\n触摸板：双指捏合缩放 | 双指滑旋转（或 Option+双指）| Shift+双指平移 | Cmd/Ctrl+双指缩放\n快捷键：S 命令面板 | F 适配全机 | X 透视 | W 车间模式 | Ctrl+Z/Y 撤销重做 | Ctrl+S/O 打开/文件夹导入（亦支持直接拖入）",
                    )
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
                );

                ui.add_space(8.0);
                egui::Frame::new()
                    .fill(theme::SURFACE_TOP)
                    .stroke(egui::Stroke::new(0.8, theme::BORDER_LIGHT))
                    .corner_radius(egui::CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(
                                "工程免责声明：本软件生成的强度计算书、报价测算与 2D 排板图供前期方案设计与成本估算参考；正式压力容器设计及制造须由具备相应特种设备设计资质的单位依据现行国家标准及法定审图程序复核签章。",
                            )
                            .size(10.8)
                            .color(theme::TEXT_MUTED),
                        );
                    });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        self.show_about_dialog = open;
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
