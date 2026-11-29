//! L4 中央引擎与统一命令注册表（Everything is a Command）
//!
//! 所有来自 GUI Ribbon、三段式弹窗、左侧树右键、命令面板 (`S`) 及未来 CLI/MCP/Server 的操作
//! 均通过 `EngineCommand` 进入单一事务通道，自动获得无限步 Undo/Redo、检查点与日志审计。

#![recursion_limit = "256"]
#![allow(clippy::collapsible_if)]

pub mod ai_tools;
pub mod batch_build;
pub mod nozzle_schedule;
pub mod planner;
pub mod selfcheck;
pub mod spec_builder;

pub use pv_calc::{
    ChamberPlotPoint, CoilNozzleConflict, ComponentStrengthCheck, FlangeMatGroup, FormulaReport,
    FormulaSection, FormulaStep, InsulationPaintEstimate, IssueSeverity, LiftingLugCalcInput,
    LiftingLugCalcResult, LiftingLugEngine, LiftingLugGeometry, LugHeadKind, MAX_SLING_ANGLE_DEG,
    MaterialPropertyQueryResult, MediumHazardGroup, MediumPhase, NozzleReinforcementCheck,
    PIPE_SCHEDULE_TABLE, PipeScheduleRecord, SiloDesignInput, SiloDetailedInput,
    SiloDetailedResult, SiloEngine, StrengthCalcReport, StrengthEstimator, StrengthReportEngine,
    TowerPlatformBatchConfig, TowerWindSeismicEngine, TowerWindSeismicInput,
    TowerWindSeismicResult, ValidationIssue, check_coil_nozzle_avoidance,
    default_ladder_width_for_standard, estimate_document_insulation_paint,
    guardrail_height_for_standard, list_gb150_materials, lookup_flange_mawp_20592,
    lookup_gb150_material, lookup_pipe_schedule, recommend_nozzle_projection_mm,
};
pub use pv_export::dxf::sheet::{DrawingSheet, Entity2D, TextAlign};
pub use pv_export::{
    DrawingLanguage, DwgExportOptions, DwgVersion, DxfExportOptions, DxfTextEncoding,
    ExternalDwgSummary, FabricationDxfOptions, FeaExportOptions, HlrDxfOptions, HlrViewPreset,
    HtmlDeliveryOptions, MeshExportFormat, MeshExportOptions, MeshExportQuality, PaperSize,
    PartDrawingBundleReport, PartDrawingFileItem, PartDrawingKind, PdmsExportOptions,
    ShellWeldSeamEntry, ShellWeldSeamReport, StepExportMode, StepExportOptions, StepUpAxis,
    analyze_shell_weld_seams, inspect_external_dwg,
};
pub use pv_fab_quote::{
    BomCategory, CappEngine, CappProcessCard, GrooveAreaBreakdown, GrooveParams, GrooveType,
    MaterialProcurementRow, NozzleGroupSummary, PricingProfile, QuoteEngine, QuoteReport,
    WeightSource, WeldClass, compute_groove_area, round_cent,
};
pub use pv_kernel::{
    brep_viewport_mode, mesh_precision, set_brep_viewport_mode, set_mesh_precision,
    set_smart_brep_auto_upgrade, smart_brep_auto_upgrade,
};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, MainComponent, MainComponentKind, MfgStatus,
    NamedCheckpoint, Orientation, PartVisual, PvDocument, ReviewNote, WorkMode, presets,
};
use pv_storage::save_pvdoc;
pub use pv_storage::{
    XlsxSheetRows, extract_docx_plain_text, extract_xlsx_plain_text, extract_xlsx_sheets,
    format_xlsx_sheets_as_text,
};
use pv_viewport::{DisplayMode, StandardView};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;

mod commands;
mod delivery_bundle;
mod dispatch_export;
mod dispatch_modeling;
mod document_tab;
mod registry;
mod wizard;

pub use ai_tools::command_path_fields;
pub use commands::EngineCommand;
pub use delivery_bundle::DeliveryBundleSummary;
use document_tab::normalize_doc_path_key;
pub use document_tab::{DocumentTab, ReferenceMeshLayer};
pub use registry::RegisteredCommand;
pub use wizard::{
    BatchNozzleSpec, EquipmentWizardSpec, WizardEquipmentType, parse_nozzle_csv_text,
};

/// 多步顺序修改的原子撤销事务令牌（由 `PvEngine::begin_undo_transaction` 创建并交由 `commit_undo_transaction` 提交）
pub struct UndoTransactionToken {
    tab_index: usize,
    pre_doc: Arc<PvDocument>,
    saved_undo: VecDeque<Arc<PvDocument>>,
}

/// 结构化命令执行结果（供 CLI / MCP / Server 可靠判断执行状态与场景版本）
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CommandOutcome {
    /// 本次命令是否成功执行
    pub ok: bool,
    /// 引擎状态摘要文案
    pub message: String,
    /// 执行后的当前激活标签页索引
    pub active_tab: usize,
    /// 当前激活标签页的场景几何版本号（无文档时为 0）
    pub scene_revision: u64,
}

/// 全局应用引擎状态（多文档 + 外观刷剪贴板 + 通知流）
pub struct PvEngine {
    /// 打开的多文档标签页列表
    pub tabs: Vec<DocumentTab>,
    /// 当前激活标签索引
    pub active_tab: usize,
    /// 外观格式刷剪贴板（借鉴 SolidCraft `appearance.copy/paste`）
    pub copied_visual: Option<PartVisual>,
    /// 最近状态提示文案
    pub status_message: String,
    /// SEC-27：最近一次 SW6-2011 计算书核对单（供图样附件与特检院提资复用）
    pub last_sw6_sheet: Option<pv_calc::sw6_bridge::CrossCheckSheet>,
    /// 新建未命名文档自增计数
    untitled_counter: usize,
}

impl Default for PvEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl PvEngine {
    /// 初始化引擎并预加载 4 套高惠/湖阳经典演示文档（对应多文档标签）
    #[must_use]
    pub fn new() -> Self {
        let tabs = vec![
            DocumentTab::from_document(presets::preset_3e_128_kettle_exchanger()),
            DocumentTab::from_document(presets::preset_v1101_vertical_ptfe_tank()),
            DocumentTab::from_document(presets::preset_spherical_tank()),
            DocumentTab::from_document(presets::preset_y101_spray_tower()),
        ];
        Self {
            tabs,
            active_tab: 0,
            copied_visual: None,
            status_message:
                "就绪：左键旋转 | 右键缩放 | 中键/Shift+左键平移 | 滚轮缩放 | 按 S 呼出命令面板"
                    .to_string(),
            last_sw6_sheet: None,
            untitled_counter: 1,
        }
    }

    /// 列出全部已注册命令（供命令面板搜索与未来 MCP `list_commands`）
    #[must_use]
    pub fn registered_commands() -> &'static [RegisteredCommand] {
        registry::registered_commands()
    }

    /// 获取当前激活文档标签（不可变）
    #[must_use]
    pub fn current(&self) -> Option<&DocumentTab> {
        self.tabs.get(self.active_tab)
    }

    /// 获取当前激活文档标签（可变）
    pub fn current_mut(&mut self) -> Option<&mut DocumentTab> {
        self.tabs.get_mut(self.active_tab)
    }

    /// 将当前激活文档静默备份为 `.pvdoc` 文件（不修改 dirty 标志，供自动备份目录使用）
    pub fn backup_current_to(&self, path: &str) -> Result<usize, String> {
        let tab = self.current().ok_or_else(|| "无激活文档".to_string())?;
        save_pvdoc(path, &tab.doc).map_err(|e| e.to_string())
    }

    /// 关闭标签页（至少保留 1 个标签）
    pub fn close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 || idx >= self.tabs.len() {
            return;
        }
        self.tabs.remove(idx);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len().saturating_sub(1);
        }
    }

    /// 快捷切换视角
    pub fn apply_standard_view(&mut self, view: StandardView) {
        if let Some(tab) = self.current_mut() {
            tab.viewport.camera.set_standard_view(view);
            self.status_message = format!("已切换至「{}」", view.label());
        }
    }

    /// 快捷缩放适配全机
    pub fn fit_current_view(&mut self) {
        if let Some(tab) = self.current_mut() {
            let aabb = tab.scene.total_aabb;
            tab.viewport.camera.fit_aabb(&aabb);
            self.status_message = "已居中适配整机视口".to_string();
        }
    }

    /// 缩放到当前选中构件（合并其全部普通网格与实例化管束包围盒；无选中或无几何时回退提示）
    pub fn fit_selected_node(&mut self) -> bool {
        let Some(tab) = self.current_mut() else {
            return false;
        };
        let Some(target_id) = tab.selected_node else {
            self.status_message = "请先选中一个构件再执行缩放到选中构件".to_string();
            return false;
        };
        let mut combined: Option<pv_geom::Aabb> = None;
        for part in &tab.scene.parts {
            if part.node_id == target_id && part.aabb.is_valid() {
                if let Some(acc) = &mut combined {
                    acc.union(&part.aabb);
                } else {
                    combined = Some(part.aabb);
                }
            }
        }
        for batch in &tab.scene.instanced_batches {
            if batch.node_id == target_id && batch.aabb.is_valid() {
                if let Some(acc) = &mut combined {
                    acc.union(&batch.aabb);
                } else {
                    combined = Some(batch.aabb);
                }
            }
        }
        for batch in &tab.scene.instanced_fasteners {
            if batch.node_id == target_id && batch.aabb.is_valid() {
                if let Some(acc) = &mut combined {
                    acc.union(&batch.aabb);
                } else {
                    combined = Some(batch.aabb);
                }
            }
        }
        let Some(aabb) = combined else {
            self.status_message = "当前选中构件无可聚焦的三维几何，请先确认其未被隐藏".to_string();
            return false;
        };
        tab.viewport.camera.fit_aabb(&aabb);
        let label = tab
            .doc
            .find_main(target_id)
            .map(|m| m.name.as_str())
            .or_else(|| tab.doc.find_attachment(target_id).map(|a| a.name.as_str()))
            .unwrap_or("选中构件");
        self.status_message = format!("已缩放到选中构件「{label}」");
        true
    }

    /// 切换壳体半透明
    pub fn toggle_xray(&mut self) {
        if let Some(tab) = self.current_mut() {
            tab.viewport.display_mode = if tab.viewport.display_mode == DisplayMode::XrayShell {
                DisplayMode::ShadedWithEdges
            } else {
                DisplayMode::XrayShell
            };
            self.status_message = if tab.viewport.display_mode == DisplayMode::XrayShell {
                "已开启壳体半透明透视模式".to_string()
            } else {
                "已恢复实体边线着色模式".to_string()
            };
        }
    }

    /// 开启多步顺序修改的原子撤销事务（供多行 AI 指令等需逐行读取最新模型状态的场景使用）
    #[must_use]
    pub fn begin_undo_transaction(&mut self) -> Option<UndoTransactionToken> {
        let tab_index = self.active_tab;
        let tab = self.tabs.get_mut(tab_index)?;
        let pre_doc = Arc::new(tab.doc.clone());
        let saved_undo = std::mem::take(&mut tab.undo_stack);
        Some(UndoTransactionToken {
            tab_index,
            pre_doc,
            saved_undo,
        })
    }

    /// 提交原子撤销事务：仅在 `mutated == true` 时将事务前快照入栈 1 次，否则原样恢复历史撤销栈
    pub fn commit_undo_transaction(&mut self, token: UndoTransactionToken, mutated: bool) {
        let UndoTransactionToken {
            tab_index,
            pre_doc,
            mut saved_undo,
        } = token;
        if let Some(tab) = self.tabs.get_mut(tab_index) {
            if mutated {
                if saved_undo.len() >= 64 {
                    let _ = saved_undo.pop_front();
                }
                saved_undo.push_back(pre_doc);
                tab.redo_stack.clear();
            }
            tab.undo_stack = saved_undo;
        }
    }

    /// 回滚原子撤销事务：恢复文档至事务开启前快照并重建场景（供 `batch` 回滚与 `check_parameters` 试算使用）
    pub fn rollback_undo_transaction(&mut self, token: UndoTransactionToken) -> bool {
        let UndoTransactionToken {
            tab_index,
            pre_doc,
            saved_undo,
        } = token;
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return false;
        };
        tab.doc = (*pre_doc).clone();
        tab.undo_stack = saved_undo;
        tab.rebuild_scene();
        self.status_message = "已回滚事务，模型已恢复至操作前状态".to_string();
        true
    }

    /// 执行命令并返回结构化结果（供 CLI / MCP / Server 消费，替代对 `status_message` 的文本猜测）
    pub fn dispatch_with_outcome(&mut self, cmd: EngineCommand) -> CommandOutcome {
        self.dispatch(cmd);
        let msg = self.status_message.clone();
        let ok = !(msg.contains("失败")
            || msg.contains("无法")
            || msg.contains("不存在")
            || msg.contains("禁止签发")
            || msg.contains("错误")
            || msg.contains("越界")
            || msg.contains("超时")
            || msg.contains("非法")
            || msg.contains("未找到")
            || msg.starts_with("请先"));
        let scene_revision = self.current().map(|t| t.scene.revision).unwrap_or(0);
        CommandOutcome {
            ok,
            message: msg,
            active_tab: self.active_tab,
            scene_revision,
        }
    }

    /// 统一命令执行入口
    pub fn dispatch(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::NewEmptyDocument => {
                let doc = presets::empty_document(self.untitled_counter);
                self.untitled_counter += 1;
                let title = doc.title.clone();
                self.tabs.push(DocumentTab::from_document(doc));
                self.active_tab = self.tabs.len().saturating_sub(1);
                self.status_message = format!("已新建文档「{title}」");
            }
            EngineCommand::OpenPreset { key } => {
                let doc = match key.as_str() {
                    "3e128" => presets::preset_3e_128_kettle_exchanger(),
                    "e205" => presets::preset_u_tube_exchanger(),
                    "aes" | "floating" => presets::preset_aes_floating_head_exchanger(),
                    "y101" | "spray_tower" => presets::preset_y101_spray_tower(),
                    "v1101" => presets::preset_v1101_vertical_ptfe_tank(),
                    "ydt10" | "yasongtong" => presets::preset_pressure_transfer_drum_10m3(),
                    "tank" => presets::preset_t301_atmospheric_storage_tank(),
                    "silo" => presets::preset_s401_industrial_silo(),
                    "wound" => presets::preset_e301_spiral_wound_exchanger(),
                    _ => presets::preset_spherical_tank(),
                };
                let title = doc.title.clone();
                self.tabs.push(DocumentTab::from_document(doc));
                self.active_tab = self.tabs.len().saturating_sub(1);
                self.status_message = format!("已打开模板「{title}」");
            }
            EngineCommand::AddAssemblyPoint {
                origin_mm,
                orientation,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let id = tab.doc.alloc_id();
                    let idx = tab.doc.assemblies.len() + 1;
                    tab.doc.assemblies.push(AssemblyPoint {
                        id,
                        name: format!("装配点{idx}"),
                        origin_mm,
                        orientation,
                        custom_frame: None,
                        main_chain: Vec::new(),
                    });
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!("已新增装配点{idx}");
                }
            }
            EngineCommand::ToggleOrientation { assembly_index } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if let Some(ap) = tab.doc.assemblies.get_mut(assembly_index) {
                        ap.orientation = match ap.orientation {
                            Orientation::Vertical => Orientation::Horizontal,
                            Orientation::Horizontal => Orientation::Vertical,
                            Orientation::Tilted { .. } => Orientation::Horizontal,
                        };
                        ap.custom_frame = None;
                        tab.doc.dirty = true;
                    }
                    tab.rebuild_scene();
                    let aabb = tab.scene.total_aabb;
                    tab.viewport.camera.fit_aabb(&aabb);
                    self.status_message = "已切换设备立/卧姿态并重算坐标系".to_string();
                }
            }
            EngineCommand::AppendMainComponent {
                assembly_index,
                name,
                material,
                kind,
                visual,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let id = tab.doc.alloc_id();
                    if tab.doc.assemblies.is_empty() {
                        let ap_id = tab.doc.alloc_id();
                        tab.doc.assemblies.push(AssemblyPoint {
                            id: ap_id,
                            name: "装配点1".to_string(),
                            origin_mm: [0.0; 3],
                            orientation: Orientation::Vertical,
                            custom_frame: None,
                            main_chain: Vec::new(),
                        });
                    }
                    let mat_density = lookup_gb150_material(&material, 16.0, 20.0).density_kg_m3;
                    let target_idx = assembly_index.min(tab.doc.assemblies.len().saturating_sub(1));
                    if let Some(ap) = tab.doc.assemblies.get_mut(target_idx) {
                        ap.main_chain.push(MainComponent {
                            id,
                            name: name.clone(),
                            material,
                            density_kg_m3: mat_density,
                            kind,
                            visual,
                            mfg: MfgStatus::default(),
                            attachments: Vec::new(),
                        });
                    }
                    tab.doc.dirty = true;
                    tab.selected_node = Some(id);
                    tab.rebuild_scene();
                    self.status_message = format!("已顺接添加主构件「{name}」");
                }
            }
            EngineCommand::UpdateMainComponent {
                node_id,
                name,
                material,
                kind,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mat_density = lookup_gb150_material(&material, 16.0, 20.0).density_kg_m3;
                    if let Some(mc) = tab.doc.find_main_mut(node_id) {
                        mc.name = name.clone();
                        mc.material = material;
                        mc.density_kg_m3 = mat_density;
                        mc.kind = kind;
                        tab.doc.dirty = true;
                    }
                    tab.rebuild_scene();
                    self.status_message =
                        format!("已更新主构件「{name}」，全链坐标与重量已实时刷新");
                }
            }
            EngineCommand::AttachToMain {
                parent_main_id,
                name,
                material,
                kind,
                visual,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let id = tab.doc.alloc_id();
                    let mat_density = lookup_gb150_material(&material, 12.0, 20.0).density_kg_m3;
                    if let Some(mc) = tab.doc.find_main_mut(parent_main_id) {
                        mc.attachments.push(Attachment {
                            id,
                            name: name.clone(),
                            material,
                            density_kg_m3: mat_density,
                            kind,
                            visual,
                            mfg: MfgStatus::default(),
                        });
                        tab.doc.dirty = true;
                        tab.selected_node = Some(id);
                        tab.rebuild_scene();
                        self.status_message = format!("已挂载附属件「{name}」");
                    } else {
                        self.status_message = "请先在元件树或 3D 视口中选中一个主构件".to_string();
                    }
                }
            }
            EngineCommand::DeleteNode { node_id } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if tab.doc.delete_node(node_id) {
                        if tab.selected_node == Some(node_id) {
                            tab.selected_node = None;
                        }
                        tab.rebuild_scene();
                        self.status_message = "已删除选中构件并更新装配链".to_string();
                    }
                }
            }
            EngineCommand::FlipEllipticalHead { node_id } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if let Some(mc) = tab.doc.find_main_mut(node_id)
                        && let MainComponentKind::EllipticalHead { flipped, .. } = &mut mc.kind
                    {
                        *flipped = !*flipped;
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = "已翻转椭圆封头朝向".to_string();
                    }
                }
            }
            EngineCommand::SetPartVisual { node_id, visual } => {
                if let Some(tab) = self.current_mut() {
                    if tab.doc.set_visual(node_id, visual) {
                        tab.sync_visuals_in_place();
                    }
                }
            }
            EngineCommand::SetMfgStage { node_id, stage } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if tab.doc.set_mfg_stage(node_id, stage) {
                        tab.sync_visuals_in_place();
                        self.status_message = format!("已更新报工工序为「{}」", stage.label());
                    }
                }
            }
            EngineCommand::UpdateMfgStatus { node_id, mfg } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut updated = false;
                    if let Some(mc) = tab.doc.find_main_mut(node_id) {
                        mc.mfg = mfg;
                        updated = true;
                    } else if let Some(att) = tab.doc.find_attachment_mut(node_id) {
                        att.mfg = mfg;
                        updated = true;
                    }
                    if updated {
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = "已更新构件制造班组/炉批号与检验追溯信息".to_string();
                    }
                }
            }
            EngineCommand::SetWorkMode { mode } => {
                if let Some(tab) = self.current_mut() {
                    tab.doc.work_mode = mode;
                    self.status_message = match mode {
                        WorkMode::Design => "已切换至「三维建模设计模式」".to_string(),
                        WorkMode::Workshop => {
                            "已切换至「智能车间制造看板」：已折叠建模功能区，完工构件呈翠绿色"
                                .to_string()
                        }
                    };
                }
            }
            EngineCommand::UpdateLining { lining } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut fixed = lining;
                    // 严格遵守湖阳工程红线：玻璃鳞片严禁开通过气孔
                    if fixed.kind == pv_model::LiningKind::GlassFlake {
                        fixed.vent_hole = false;
                    }
                    tab.doc.lining = fixed;
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!(
                        "已更新特种防腐内衬为「{}」，重量与估算报价已同步刷新",
                        tab.doc.lining.kind.label()
                    );
                }
            }
            EngineCommand::ToggleStressTubeBundle => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut toggled = false;
                    let mut high_density = false;
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            for att in &mut mc.attachments {
                                if let AttachmentKind::TubeBundle {
                                    tube_od_mm,
                                    pitch_mm,
                                    ..
                                } = &mut att.kind
                                {
                                    if *pitch_mm > 20.0 {
                                        *tube_od_mm = 7.0;
                                        *pitch_mm = 8.4; // 约 18,000 ~ 20,000 根！
                                        high_density = true;
                                    } else {
                                        *tube_od_mm = 25.0;
                                        *pitch_mm = 44.0;
                                        high_density = false;
                                    }
                                    toggled = true;
                                }
                            }
                        }
                    }
                    if toggled {
                        tab.rebuild_scene();
                        let count = tab.scene.summary.instance_count;
                        self.status_message = if high_density {
                            format!(
                                "万管 GPU Instancing 压测已开启：当前实例化渲染 {count} 根换热管"
                            )
                        } else {
                            format!("已恢复标准管束密度：{count} 根换热管")
                        };
                    } else {
                        self.status_message =
                            "当前文档不含换热管束（请切至 3E-128.pvdoc 体验万管渲染）".to_string();
                    }
                }
            }
            EngineCommand::AddReviewNote {
                target_node,
                author,
                content,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let next_id = tab.doc.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                    tab.doc.notes.push(ReviewNote {
                        id: next_id,
                        target_node,
                        author,
                        content,
                        resolved: false,
                    });
                    tab.doc.dirty = true;
                    self.status_message = "已添加 3D 审图批注".to_string();
                }
            }
            EngineCommand::ToggleNoteResolved { note_id } => {
                if let Some(tab) = self.current_mut()
                    && tab.doc.notes.iter().any(|n| n.id == note_id)
                {
                    tab.push_undo();
                    if let Some(n) = tab.doc.notes.iter_mut().find(|n| n.id == note_id) {
                        n.resolved = !n.resolved;
                        tab.doc.dirty = true;
                    }
                }
            }
            EngineCommand::SaveCheckpoint { label } => {
                if let Some(tab) = self.current_mut()
                    && let Ok(json) = serde_json::to_string(&tab.doc.assemblies)
                {
                    tab.doc.checkpoints.push(NamedCheckpoint {
                        label: label.clone(),
                        assemblies_json: json,
                    });
                    self.status_message = format!("已保存方案快照「{label}」");
                }
            }
            EngineCommand::RestoreCheckpoint { index } => {
                if let Some(tab) = self.current_mut()
                    && let Some(cp) = tab.doc.checkpoints.get(index).cloned()
                    && let Ok(restored) =
                        serde_json::from_str::<Vec<AssemblyPoint>>(&cp.assemblies_json)
                {
                    tab.push_undo();
                    tab.doc.assemblies = restored;
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!("已恢复至方案快照「{}」", cp.label);
                }
            }
            EngineCommand::ShowAllParts => {
                if let Some(tab) = self.current_mut() {
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            mc.visual.visible = true;
                            for att in &mut mc.attachments {
                                att.visual.visible = true;
                            }
                        }
                    }
                    tab.doc.clear_all_hidden_subparts();
                    tab.sync_visuals_in_place();
                    self.status_message = "已恢复全部构件及子零件显示".to_string();
                }
            }
            EngineCommand::IsolatePart { node_id } => {
                if let Some(tab) = self.current_mut() {
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            mc.visual.visible = mc.id == node_id;
                            for att in &mut mc.attachments {
                                att.visual.visible = att.id == node_id;
                            }
                        }
                    }
                    tab.doc.clear_hidden_subparts_for(node_id);
                    tab.sync_visuals_in_place();
                    self.status_message = "已单独显示选中构件（点击恢复全显可还原）".to_string();
                }
            }
            EngineCommand::ToggleSubPartVisible { node_id, sub_key } => {
                if let Some(tab) = self.current_mut() {
                    let parent_visible = tab
                        .doc
                        .find_main(node_id)
                        .map(|m| m.visual.visible)
                        .or_else(|| tab.doc.find_attachment(node_id).map(|a| a.visual.visible))
                        .unwrap_or(true);
                    let next_vis = if !parent_visible {
                        tab.doc.set_subpart_visible(node_id, &sub_key, true);
                        true
                    } else {
                        tab.doc.toggle_subpart_visible(node_id, &sub_key)
                    };
                    if next_vis {
                        for ap in &mut tab.doc.assemblies {
                            for mc in &mut ap.main_chain {
                                if mc.id == node_id {
                                    mc.visual.visible = true;
                                }
                                for att in &mut mc.attachments {
                                    if att.id == node_id {
                                        att.visual.visible = true;
                                    }
                                }
                            }
                        }
                    }
                    tab.sync_visuals_in_place();
                    self.status_message = if next_vis {
                        format!("已显示子零件：{sub_key}")
                    } else {
                        format!("已隐藏子零件：{sub_key}")
                    };
                }
            }
            EngineCommand::IsolateSubPart {
                node_id,
                sub_key,
                all_sub_keys,
            } => {
                if let Some(tab) = self.current_mut() {
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            mc.visual.visible = mc.id == node_id;
                            for att in &mut mc.attachments {
                                att.visual.visible = att.id == node_id;
                            }
                        }
                    }
                    tab.doc.clear_hidden_subparts_for(node_id);
                    for k in &all_sub_keys {
                        if k != &sub_key {
                            tab.doc.set_subpart_visible(node_id, k, false);
                        }
                    }
                    tab.sync_visuals_in_place();
                    self.status_message =
                        format!("已单独显示子零件：{sub_key}（点击恢复全显可还原）");
                }
            }
            EngineCommand::SetComponentStandard { node_id, standard } => {
                if let Some(tab) = self.current_mut() {
                    let prev_doc = Arc::new(tab.doc.clone());
                    if tab.doc.set_component_standard(node_id, &standard) {
                        if tab.undo_stack.len() >= 64 {
                            let _ = tab.undo_stack.pop_front();
                        }
                        tab.undo_stack.push_back(prev_doc);
                        tab.redo_stack.clear();
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = format!("已更新执行标准：{standard}");
                    }
                }
            }
            EngineCommand::AutoAssignColors => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let palette = [
                        (78, 156, 218),
                        (226, 74, 152),
                        (64, 198, 146),
                        (186, 206, 52),
                        (156, 86, 214),
                        (232, 142, 54),
                        (68, 202, 216),
                    ];
                    let mut idx = 0usize;
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            let (r, g, b) = palette[idx % palette.len()];
                            mc.visual.r = r;
                            mc.visual.g = g;
                            mc.visual.b = b;
                            idx += 1;
                            for att in &mut mc.attachments {
                                let (ar, ag, ab) = palette[idx % palette.len()];
                                att.visual.r = ar;
                                att.visual.g = ag;
                                att.visual.b = ab;
                                idx += 1;
                            }
                        }
                    }
                    tab.sync_visuals_in_place();
                    self.status_message = "已一键自动配色全部构件".to_string();
                }
            }
            EngineCommand::ComputeQuote { profile_override } => {
                self.handle_compute_quote(profile_override);
            }
            EngineCommand::UpdatePricingProfile { profile } => {
                if let Some(tab) = self.current_mut() {
                    let name = profile.profile_name.clone();
                    tab.pricing_profile = profile;
                    tab.quote_cache = None;
                    self.status_message = format!("已更新报价配置表「{name}」，请重新核算报价");
                }
            }
            EngineCommand::InspectWeldSummary => self.handle_inspect_weld_summary(),
            EngineCommand::ExportStep { path, options } => self.handle_export_step(path, options),
            EngineCommand::ExportDxf { path, options } => self.handle_export_dxf(path, options),
            EngineCommand::ExportDwg { path, options } => self.handle_export_dwg(path, options),
            EngineCommand::ExportPartDrawings {
                output_dir,
                encoding,
                also_export_dwg,
                dwg_version,
                selected_part_nos,
            } => self.handle_export_part_drawings(
                output_dir,
                encoding,
                also_export_dwg,
                dwg_version,
                selected_part_nos,
            ),
            EngineCommand::ExportFabricationDxf { path, options } => {
                self.handle_export_fabrication_dxf(path, options);
            }
            EngineCommand::ExportVisibleProjectionDxf { path, encoding } => {
                self.handle_export_visible_projection_dxf(path, encoding);
            }
            EngineCommand::ExportMesh { path, options } => self.handle_export_mesh(path, options),
            EngineCommand::ExportHlrIsometricDxf { path, options } => {
                self.handle_export_hlr_isometric_dxf(path, options);
            }
            EngineCommand::ExportFoundationPackage {
                dxf_path,
                csv_path,
                encoding,
            } => {
                self.handle_export_foundation_package(dxf_path, csv_path, encoding);
            }
            EngineCommand::SaveDocument { path } => self.handle_save_document(path),
            EngineCommand::ExportGhpv { path } => self.handle_export_ghpv(path),
            EngineCommand::LoadDocument { path } => self.handle_load_document(path),
            EngineCommand::BatchAddTowerPlatforms {
                parent_main_id,
                levels,
                start_elevation_mm,
                spacing_mm,
                width_mm,
                standard_code,
            } => self.handle_batch_add_tower_platforms(
                parent_main_id,
                levels,
                start_elevation_mm,
                spacing_mm,
                width_mm,
                &standard_code,
            ),
            EngineCommand::RunStorageTankCalc {
                diameter_mm,
                total_height_mm,
            } => self.handle_run_storage_tank_calc(diameter_mm, total_height_mm),
            EngineCommand::RunSphereTankCalc {
                inner_diameter_mm,
                design_pressure_mpa,
                band_count,
            } => {
                self.handle_run_sphere_tank_calc(inner_diameter_mm, design_pressure_mpa, band_count)
            }
            EngineCommand::RunSiloCalc {
                diameter_mm,
                cylinder_height_mm,
                hopper_height_mm,
            } => self.handle_run_silo_calc(diameter_mm, cylinder_height_mm, hopper_height_mm),
            EngineCommand::ExportSw6Transfer { path } => self.handle_export_sw6_transfer(path),
            EngineCommand::CrossCheckSw6 { sw6_json_path } => {
                self.handle_cross_check_sw6(sw6_json_path);
            }
            EngineCommand::ExportFeaInp { path, options } => {
                self.handle_export_fea_inp(path, options);
            }
            EngineCommand::ExportPdmsMacro { path, options } => {
                self.handle_export_pdms_macro(path, options);
            }
            EngineCommand::ExportNozzleDataCsv { path } => self.handle_export_nozzle_data_csv(path),
            EngineCommand::ExportHtmlDelivery { path, options } => {
                self.handle_export_html_delivery(path, options);
            }
            EngineCommand::ExportDeliveryBundle {
                output_dir,
                dxf_opts,
                step_opts,
                high_hazard_medium,
                check_full_vacuum,
            } => self.handle_export_delivery_bundle(
                output_dir,
                dxf_opts,
                step_opts,
                high_hazard_medium,
                check_full_vacuum,
            ),
            EngineCommand::GenerateCappCard { output_md_path } => {
                self.handle_generate_capp_card(output_md_path);
            }
            EngineCommand::RunWoundTubeCalc {
                shell_inner_diameter_mm,
                bundle_height_mm,
            } => self.handle_run_wound_tube_calc(shell_inner_diameter_mm, bundle_height_mm),
            EngineCommand::InsertMainComponent {
                assembly_index,
                insert_index,
                name,
                material,
                kind,
                visual,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let id = tab.doc.alloc_id();
                    if tab.doc.assemblies.is_empty() {
                        let ap_id = tab.doc.alloc_id();
                        tab.doc.assemblies.push(AssemblyPoint {
                            id: ap_id,
                            name: "装配点1".to_string(),
                            origin_mm: [0.0; 3],
                            orientation: Orientation::Vertical,
                            custom_frame: None,
                            main_chain: Vec::new(),
                        });
                    }
                    let mat_density = lookup_gb150_material(&material, 16.0, 20.0).density_kg_m3;
                    let target_idx = assembly_index.min(tab.doc.assemblies.len().saturating_sub(1));
                    if let Some(ap) = tab.doc.assemblies.get_mut(target_idx) {
                        let pos = insert_index.min(ap.main_chain.len());
                        ap.main_chain.insert(
                            pos,
                            MainComponent {
                                id,
                                name: name.clone(),
                                material,
                                density_kg_m3: mat_density,
                                kind,
                                visual,
                                mfg: MfgStatus::default(),
                                attachments: Vec::new(),
                            },
                        );
                    }
                    tab.doc.dirty = true;
                    tab.selected_node = Some(id);
                    tab.rebuild_scene();
                    self.status_message =
                        format!("已在指定位置之前插入主构件「{name}」，后续构件已自动顺推");
                }
            }
            EngineCommand::MoveMainComponent { node_id, move_up } => {
                if let Some(tab) = self.current_mut() {
                    let loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                        ap.main_chain
                            .iter()
                            .position(|m| m.id == node_id)
                            .and_then(|idx| {
                                let dst = if move_up {
                                    idx.checked_sub(1)
                                } else if idx + 1 < ap.main_chain.len() {
                                    Some(idx + 1)
                                } else {
                                    None
                                };
                                dst.map(|d| (ai, idx, d))
                            })
                    });
                    if let Some((ai, src, dst)) = loc {
                        tab.push_undo();
                        let mut moved_name = String::new();
                        if let Some(ap) = tab.doc.assemblies.get_mut(ai) {
                            ap.main_chain.swap(src, dst);
                            moved_name = ap.main_chain[dst].name.clone();
                        }
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        let dir_lbl = if move_up { "前移" } else { "后移" };
                        self.status_message =
                            format!("已将主构件「{moved_name}」{dir_lbl}一位并重算全链坐标");
                    }
                }
            }
            EngineCommand::DuplicateNode { node_id } => self.handle_duplicate_node(node_id),
            EngineCommand::UpdateAttachment {
                node_id,
                name,
                material,
                kind,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mat_density = lookup_gb150_material(&material, 12.0, 20.0).density_kg_m3;
                    if let Some(att) = tab.doc.find_attachment_mut(node_id) {
                        att.name = name.clone();
                        att.material = material;
                        att.density_kg_m3 = mat_density;
                        att.kind = kind;
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = format!("已更新附属件「{name}」参数与三维定位");
                    }
                }
            }
            EngineCommand::UpdateAssemblyPoint {
                assembly_index,
                name,
                origin_mm,
                orientation,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if let Some(ap) = tab.doc.assemblies.get_mut(assembly_index) {
                        ap.name = name.clone();
                        ap.origin_mm = origin_mm;
                        if ap.orientation != orientation {
                            ap.custom_frame = None;
                        }
                        ap.orientation = orientation;
                        tab.doc.dirty = true;
                    }
                    tab.rebuild_scene();
                    self.status_message = format!(
                        "已更新装配点「{name}」坐标 ({:.0}, {:.0}, {:.0})",
                        origin_mm[0], origin_mm[1], origin_mm[2]
                    );
                }
            }
            EngineCommand::DuplicateAssemblyPoint {
                assembly_index,
                offset_mm,
            } => {
                if let Some(tab) = self.current_mut()
                    && let Some(mut cloned_ap) = tab.doc.assemblies.get(assembly_index).cloned()
                {
                    tab.push_undo();
                    let idx = tab.doc.assemblies.len() + 1;
                    cloned_ap.id = tab.doc.alloc_id();
                    cloned_ap.name = format!("装配点{idx}(组合副本)");
                    cloned_ap.origin_mm[0] += offset_mm[0];
                    cloned_ap.origin_mm[1] += offset_mm[1];
                    cloned_ap.origin_mm[2] += offset_mm[2];
                    for mc in &mut cloned_ap.main_chain {
                        mc.id = tab.doc.alloc_id();
                        for att in &mut mc.attachments {
                            att.id = tab.doc.alloc_id();
                        }
                    }
                    let ap_name = cloned_ap.name.clone();
                    tab.doc.assemblies.push(cloned_ap);
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    let aabb = tab.scene.total_aabb;
                    tab.viewport.camera.fit_aabb(&aabb);
                    self.status_message = format!("已复制组合装配点「{ap_name}」并居中适配视口");
                }
            }
            EngineCommand::DeleteAssemblyPoint { assembly_index } => {
                if let Some(tab) = self.current_mut() {
                    if tab.doc.assemblies.len() <= 1 {
                        self.status_message = "至少保留 1 个装配点，无法删除".to_string();
                    } else if assembly_index < tab.doc.assemblies.len() {
                        tab.push_undo();
                        let removed = tab.doc.assemblies.remove(assembly_index);
                        tab.doc.dirty = true;
                        tab.selected_node = None;
                        tab.rebuild_scene();
                        self.status_message = format!("已删除装配点「{}」", removed.name);
                    }
                }
            }
            EngineCommand::BatchAttachNozzles {
                parent_main_id,
                nozzles,
            } => self.handle_batch_attach_nozzles(parent_main_id, nozzles),
            EngineCommand::ApplyNozzleSchedule { rows } => self.handle_apply_nozzle_schedule(rows),
            EngineCommand::GenerateFromWizard { spec } => {
                let doc = wizard::build_wizard_document(&spec);
                let title = doc.title.clone();
                self.tabs.push(DocumentTab::from_document(doc));
                self.active_tab = self.tabs.len().saturating_sub(1);
                self.status_message = format!(
                    "向导式建模完成：已生成「{title}」（{}，DN{:.0}×L{:.0}）",
                    spec.equipment_type.label(),
                    spec.inner_diameter_mm,
                    spec.shell_length_mm
                );
            }
            EngineCommand::UpdateProjectMeta { meta } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let tag = meta.equipment_tag.clone();
                    tab.doc.meta = meta;
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message =
                        format!("已更新「{tag}」技术特性表并同步重算三态重量与划类");
                }
            }
            EngineCommand::UpdateMaterialPreset { preset } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let summary = format!(
                        "壳体 {} / 接管 {} / 锻件 {} / 支座 {}",
                        preset.shell_plate,
                        preset.nozzle_pipe,
                        preset.flange_forging,
                        preset.support_steel
                    );
                    tab.doc.meta.material_preset = preset;
                    tab.doc.dirty = true;
                    self.status_message =
                        format!("已更新设备主材预设（{summary}），后续新建元件将自动继承");
                }
            }
            EngineCommand::SetNodeCladAndDesignCond {
                node_id,
                clad,
                design_cond,
            } => {
                if let Some(tab) = self.current_mut() {
                    let target_id = if node_id == 0 {
                        tab.selected_node
                    } else {
                        Some(node_id)
                    };
                    if let Some(nid) = target_id {
                        tab.push_undo();
                        tab.doc.set_clad(nid, &clad);
                        tab.doc.set_design_cond(nid, &design_cond);
                        tab.rebuild_scene();
                        if clad.is_active() {
                            self.status_message = format!(
                                "已同步复(覆)层配置（{}+{} δc={:.1}mm）与构件设计条件",
                                clad.clad_material, clad.process_kind, clad.clad_thickness_mm
                            );
                        }
                    }
                }
            }
            EngineCommand::SetMainPartExtraMeta { node_id, meta } => {
                if let Some(tab) = self.current_mut() {
                    let target_id = if node_id == 0 {
                        tab.selected_node
                    } else {
                        Some(node_id)
                    };
                    if let Some(nid) = target_id {
                        tab.push_undo();
                        tab.doc.set_main_extra_meta(nid, &meta);
                        self.status_message = "已保存主构件工艺扩展参数".to_string();
                    }
                }
            }
            EngineCommand::SetPlatformDetailSpec { node_id, spec } => {
                if let Some(tab) = self.current_mut() {
                    let target_id = if node_id == 0 {
                        tab.selected_node
                    } else {
                        Some(node_id)
                    };
                    if let Some(nid) = target_id {
                        tab.push_undo();
                        tab.doc.set_platform_spec(nid, &spec);
                        self.status_message = format!(
                            "已保存 HG/T 21543 平台细部（{}，{}）",
                            spec.platform_kind, spec.deck_type
                        );
                    }
                }
            }
            EngineCommand::BatchTransaction { label, commands } => {
                if commands.is_empty() {
                    return;
                }
                let saved = self.current_mut().map(|tab| {
                    let pre_doc = Arc::new(tab.doc.clone());
                    let saved_undo = std::mem::take(&mut tab.undo_stack);
                    (pre_doc, saved_undo)
                });
                let count = commands.len();
                for sub in commands {
                    self.dispatch(sub);
                }
                if let (Some(tab), Some((pre_doc, mut saved_undo))) = (self.current_mut(), saved) {
                    if tab.doc != *pre_doc {
                        if saved_undo.len() >= 64 {
                            let _ = saved_undo.pop_front();
                        }
                        saved_undo.push_back(pre_doc);
                        tab.redo_stack.clear();
                    }
                    tab.undo_stack = saved_undo;
                }
                self.status_message = if label.trim().is_empty() {
                    format!("已原子执行 {count} 项批量操作（支持单次 Ctrl+Z 撤销）")
                } else {
                    format!("{label}（共 {count} 项，支持单次 Ctrl+Z 撤销）")
                };
            }
            EngineCommand::UpdateEnterpriseProfile { profile } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let co = profile.company_name.clone();
                    tab.doc.set_enterprise_profile(&profile);
                    self.status_message = format!("已更新企业数据与图纸/BOM 表头配置（{co}）");
                }
            }
            EngineCommand::InsertReusableComponent {
                item,
                parent_main_id,
            } => {
                self.handle_insert_reusable_component(item, parent_main_id);
            }
            EngineCommand::ApplyMaterialToNode {
                node_id,
                material,
                density_kg_m3,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut updated = None;
                    if let Some(mc) = tab.doc.find_main_mut(node_id) {
                        mc.material = material.clone();
                        mc.density_kg_m3 = density_kg_m3;
                        updated = Some(mc.name.clone());
                    } else if let Some(att) = tab.doc.find_attachment_mut(node_id) {
                        att.material = material.clone();
                        att.density_kg_m3 = density_kg_m3;
                        updated = Some(att.name.clone());
                    }
                    if let Some(name) = updated {
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message =
                            format!("已将「{name}」材料更新为 {material}（ρ={density_kg_m3:.0}）");
                    }
                }
            }
            EngineCommand::ApplyMaterialToAllShells {
                material,
                density_kg_m3,
            } => self.handle_apply_material_to_all_shells(material, density_kg_m3),
            EngineCommand::LoadReferenceMesh { path, scale } => {
                self.handle_load_reference_mesh(path, scale);
            }
            EngineCommand::ToggleReferenceMeshesVisible => {
                if let Some(tab) = self.current_mut() {
                    if tab.reference_meshes.is_empty() {
                        self.status_message = "当前文档未加载参考底模".to_string();
                    } else {
                        let next = !tab.reference_meshes.iter().any(|r| r.visible);
                        for r in &mut tab.reference_meshes {
                            r.visible = next;
                        }
                        tab.rebuild_scene();
                        self.status_message = if next {
                            format!("已显示 {} 个只读参考底模", tab.reference_meshes.len())
                        } else {
                            "已隐藏全部只读参考底模".to_string()
                        };
                    }
                }
            }
            EngineCommand::ClearReferenceMeshes => {
                if let Some(tab) = self.current_mut() {
                    let cnt = tab.reference_meshes.len();
                    tab.reference_meshes.clear();
                    tab.rebuild_scene();
                    self.status_message = format!("已清空 {cnt} 个只读参考底模");
                }
            }
            EngineCommand::Undo => {
                if let Some(tab) = self.current_mut()
                    && let Some(prev) = tab.undo_stack.pop_back()
                {
                    let prev_doc = Arc::unwrap_or_clone(prev);
                    let cur_doc = std::mem::replace(&mut tab.doc, prev_doc);
                    tab.redo_stack.push_back(Arc::new(cur_doc));
                    tab.rebuild_scene();
                    self.status_message = "已撤销上一步操作".to_string();
                }
            }
            EngineCommand::Redo => {
                if let Some(tab) = self.current_mut()
                    && let Some(next) = tab.redo_stack.pop_back()
                {
                    let next_doc = Arc::unwrap_or_clone(next);
                    let cur_doc = std::mem::replace(&mut tab.doc, next_doc);
                    tab.undo_stack.push_back(Arc::new(cur_doc));
                    tab.rebuild_scene();
                    self.status_message = "已重做操作".to_string();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
