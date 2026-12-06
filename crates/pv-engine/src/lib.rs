//! L4 中央引擎与统一命令注册表（Everything is a Command · 解耦四定稿）
//!
//! 所有来自 GUI Ribbon、三段式弹窗、左侧树右键、命令面板 (`S`) 及 CLI/MCP/Server 的
//! 纯内存文档变更经 `EngineCommand` 进入单一事务通道（`try_dispatch` 强类型
//! `Result<CommandOutcome, EngineError>`，废除中文子串判错），自动获得无限步
//! Undo/Redo、检查点与日志审计；导出与文档文件 I/O 走 [`ExportCommand`] 命令域，
//! 三大命令域由 [`AppCommand`] 统一路由。

#![recursion_limit = "256"]
#![allow(clippy::collapsible_if)]

pub mod history;
pub mod nozzle_schedule;
pub mod selfcheck;
pub mod spec_builder;
pub mod step_adopt;

mod commands;
mod delivery_bundle;
mod dispatch_export;
mod dispatch_modeling;
mod document_tab;
mod engine_error;
mod export_commands;
pub mod ref_mesh_loader;
mod registry;
mod wizard;

pub use commands::{AiCommand, AppCommand, EngineCommand};
pub use delivery_bundle::DeliveryBundleSummary;
pub use dispatch_export::load_document_tab_from_path;
use document_tab::normalize_doc_path_key;
pub use document_tab::{DocumentTab, ReferenceMeshLayer};
pub use engine_error::EngineError;
pub use export_commands::{
    ExportCommand, apply_export_command_target, command_path_fields, export_command_path_fields,
};
pub use history::{OperationHistoryEntry, UndoTransactionToken};
pub use registry::{
    RegisteredCommand, SHORTCUT_NEW, SHORTCUT_OPEN, SHORTCUT_REDO, SHORTCUT_SAVE, SHORTCUT_SAVE_AS,
    SHORTCUT_UNDO, format_shortcut_for_platform, platform_shortcut,
};
pub use wizard::{
    BatchNozzleParseOutcome, BatchNozzleRowAnnotations, BatchNozzleRowParsed,
    BatchNozzleSkippedLine, BatchNozzleSpec, EquipmentWizardSpec, WIZARD_FIELD_LIMITS,
    WizardEquipmentType, WizardTechSpec, effective_wizard_dimensions,
    infer_nozzle_wall_thickness_mm, parse_nozzle_csv_text, parse_nozzle_csv_text_outcome,
    wizard_clamp_warnings,
};

pub use pv_calc::{
    BoltTorqueEstimate, ChamberPlotPoint, CoilNozzleConflict, ComponentStrengthCheck,
    FlangeMatGroup, FlangeMawpAuditItem, FormulaReport, FormulaSection, FormulaStep,
    InsulationPaintEstimate, IssueSeverity, LiftingLugCalcInput, LiftingLugCalcResult,
    LiftingLugEngine, LiftingLugGeometry, LugHeadKind, MAX_SLING_ANGLE_DEG,
    MaterialPropertyQueryResult, MediumHazardGroup, MediumPhase, NozzleReinforcementCheck,
    PIPE_SCHEDULE_TABLE, PipeScheduleRecord, SiloDesignInput, SiloDetailedInput,
    SiloDetailedResult, SiloEngine, StrengthCalcReport, StrengthEstimator, StrengthReportEngine,
    TechReqCategory, TechReqClause, TechReqOptions, TowerPlatformBatchConfig,
    TowerWindSeismicEngine, TowerWindSeismicInput, TowerWindSeismicResult,
    Tsg21ClassificationResult, ValidationIssue, VesselCategory, assemble_document_tech_reqs,
    audit_document_flange_mawp, calc_flange_bolt_torque_nm, check_coil_nozzle_avoidance,
    default_ladder_width_for_standard, estimate_document_insulation_paint,
    format_tech_reqs_numbered, guardrail_height_for_standard, list_gb150_materials,
    lookup_flange_mawp_20592, lookup_flange_mawp_asme_class, lookup_gb150_material,
    lookup_pipe_schedule, recommend_nozzle_projection_mm,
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
    NamedCheckpoint, Orientation, PartVisual, ReviewNote, WorkMode, presets,
};
pub use pv_storage::{
    XlsxSheetRows, extract_doc_plain_text, extract_docx_plain_text, extract_image_plain_text,
    extract_pdf_plain_text, extract_xls_sheets, extract_xlsx_plain_text, extract_xlsx_sheets,
    format_xlsx_sheets_as_text, is_supported_image_ext, save_pvdoc,
};

#[cfg(feature = "solidcore-brep")]
fn persist_custom_part_step(mut kind: AttachmentKind) -> Result<AttachmentKind, String> {
    let AttachmentKind::CustomPart { shape, .. } = &mut kind else {
        return Ok(kind);
    };
    let pv_model::CustomPartShape::ExternalMesh { mesh_path, scale } = shape else {
        return Ok(kind);
    };
    let source_file = mesh_path.trim().to_string();
    let extension = std::path::Path::new(&source_file)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "step" | "stp") {
        return Ok(kind);
    }
    let (mut solids, failures) =
        pv_kernel::step_import::import_step_file(std::path::Path::new(&source_file))?;
    if solids.len() != 1 || !failures.is_empty() {
        return Err(format!(
            "当前 STEP 可编辑导入要求文件恰含一个完整实体。读取到 {} 个实体，拒绝 {} 个。{}",
            solids.len(),
            failures.len(),
            failures.join("；")
        ));
    }
    let imported = solids
        .pop()
        .ok_or_else(|| "STEP 文件没有可编辑实体".to_string())?;
    let brep_record_json = serde_json::to_string(&imported.brep)
        .map_err(|error| format!("保存 STEP B-Rep 记录失败：{error}"))?;
    *shape = pv_model::CustomPartShape::ImportedBrep {
        source_file,
        brep_record_json,
        scale: *scale,
        features: Vec::new(),
    };
    Ok(kind)
}

#[cfg(not(feature = "solidcore-brep"))]
fn persist_custom_part_step(kind: AttachmentKind) -> Result<AttachmentKind, String> {
    Ok(kind)
}

/// 附属件实际名义厚度（mm，用于材质变更时按 GB/T 150.2 厚度分组查表）
///
/// 仅对模型带明确壁厚字段的型别给出真值（接管壁厚、换热管壁厚、管束管壁），
/// 其余型别返回 `None`，由调用方回退缺省查表厚度。
fn attachment_nominal_thickness_mm(kind: &AttachmentKind) -> Option<f64> {
    match kind {
        AttachmentKind::Nozzle {
            wall_thickness_mm, ..
        } if *wall_thickness_mm > 0.0 => Some(*wall_thickness_mm),
        AttachmentKind::TubeBundle {
            tube_wall_thickness_mm,
            ..
        } if *tube_wall_thickness_mm > 0.0 => Some(*tube_wall_thickness_mm),
        _ => None,
    }
}
use pv_viewport::{DisplayMode, StandardView};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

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
    /// 新建未命名文档自增计数
    untitled_counter: usize,
    /// 批量事务子命令派发嵌套深度（>0 时触顶提示只在最外层统一结算）
    batch_dispatch_depth: usize,
    /// AI 来源历史标记嵌套深度（>0 时记为 `[AI]`，否则记为 `[手工]`）
    ai_history_depth: usize,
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
            untitled_counter: 1,
            batch_dispatch_depth: 0,
            ai_history_depth: 0,
        }
    }

    /// 设定后续引擎命令的建模步骤历史来源标记（`true` = `AI`，`false` = `手工`）
    pub fn set_ai_history_scope(&mut self, active: bool) {
        if active {
            self.ai_history_depth += 1;
        } else {
            self.ai_history_depth = self.ai_history_depth.saturating_sub(1);
        }
    }

    /// 当前是否处于 AI 操作来源作用域
    #[must_use]
    pub fn is_ai_history_active(&self) -> bool {
        self.ai_history_depth > 0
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
        if idx < self.active_tab {
            self.active_tab -= 1;
        } else if self.active_tab >= self.tabs.len() {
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
        history::begin_tx_impl(&mut self.tabs, self.active_tab)
    }

    /// 提交原子撤销事务：仅在 `mutated` 为真且文档有变更时入栈一次，否则恢复原撤销与重做历史。
    pub fn commit_undo_transaction(&mut self, token: UndoTransactionToken, mutated: bool) {
        let source = if self.ai_history_depth > 0 {
            "AI"
        } else {
            "手工"
        };
        history::commit_tx_impl(
            &mut self.tabs,
            token,
            mutated,
            source,
            self.status_message.clone(),
        );
    }

    /// 回滚原子撤销事务：恢复文档至事务开启前快照并重建场景（供 `batch` 回滚与 `check_parameters` 试算使用）
    pub fn rollback_undo_transaction(&mut self, token: UndoTransactionToken) -> bool {
        if let Some(msg) = history::rollback_tx_impl(&mut self.tabs, token) {
            self.status_message = msg.to_string();
            true
        } else {
            false
        }
    }

    /// 开启滑块微调撤销合并窗口（Coalescing）：窗口期内同一 `key` 的连续
    /// `push_undo` 并入既有撤销步（不再新增撤销栈条目），整段拖动一次 Ctrl+Z 还原。
    pub fn begin_undo_coalescing(&mut self, key: &str, window_ms: u64) {
        if let Some(tab) = self.current_mut() {
            tab.set_undo_coalescing(key, window_ms);
        }
    }

    /// 关闭滑块微调撤销合并窗口（事务边界与弹窗确认后必须调用）
    pub fn end_undo_coalescing(&mut self) {
        if let Some(tab) = self.current_mut() {
            tab.clear_undo_coalescing();
        }
    }

    /// 构造成功 `CommandOutcome`（统一快照 active_tab 与 scene_revision）
    fn ok_outcome(&self, message: String) -> CommandOutcome {
        CommandOutcome {
            ok: true,
            message,
            active_tab: self.active_tab,
            scene_revision: self.current().map(|t| t.scene.revision).unwrap_or(0),
        }
    }

    /// 统一命令执行入口：强类型 `Result`（解耦四第 1 条）
    ///
    /// 成功返回 [`CommandOutcome`]；失败返回 [`EngineError`] 变体并同时把与旧版
    /// 一致的失败文案写入 `status_message`。调用方按错误变体分流，**不得**再以
    /// 中文子串猜测失败原因。
    pub fn try_dispatch(&mut self, cmd: EngineCommand) -> Result<CommandOutcome, EngineError> {
        let (label, summary, touched) = history::command_history_meta(&cmd);
        let tab_idx_before = self.active_tab;
        let epoch_before = self
            .tabs
            .get(tab_idx_before)
            .map_or(0, |t| t.undo_push_epoch);
        let result = self.try_dispatch_inner(cmd);
        if result.is_ok()
            && self.batch_dispatch_depth == 0
            && let Some(tab) = self.tabs.get_mut(tab_idx_before)
        {
            let source = if self.ai_history_depth > 0 {
                "AI"
            } else {
                "手工"
            };
            history::sync_after_dispatch(tab, epoch_before, label, summary, source, touched);
        }
        if self.batch_dispatch_depth == 0 {
            self.report_undo_cap_hint();
        }
        result
    }

    /// 撤销栈触顶（64 步）的用户可见提示：本轮命令曾因触顶淘汰最早撤销步时，
    /// 改写状态栏告知用户（票4 杂项：撤销 64 步触顶无提示）
    fn report_undo_cap_hint(&mut self) {
        if let Some(tab) = self.current_mut()
            && tab.undo_cap_dropped
        {
            tab.undo_cap_dropped = false;
            self.status_message =
                "撤销历史已达 64 步上限：最早的撤销步已自动移出；如需长期回溯请先保存「方案快照」"
                    .to_string();
        }
    }

    /// `try_dispatch` 的命令分派主体（触顶提示由外层包装统一结算）
    fn try_dispatch_inner(&mut self, cmd: EngineCommand) -> Result<CommandOutcome, EngineError> {
        match cmd {
            EngineCommand::NewEmptyDocument => {
                let doc = presets::empty_document(self.untitled_counter);
                self.untitled_counter += 1;
                let title = doc.title.clone();
                self.tabs.push(DocumentTab::from_document(doc));
                self.active_tab = self.tabs.len().saturating_sub(1);
                let msg = format!("已新建文档「{title}」");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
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
                let msg = format!("已打开模板「{title}」");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::AddAssemblyPoint {
                origin_mm,
                orientation,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = format!("已新增装配点{idx}");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::ToggleOrientation { assembly_index } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if assembly_index >= tab.doc.assemblies.len() {
                    return Err(EngineError::NotFound {
                        message: format!("未找到装配点索引 {assembly_index}"),
                    });
                }
                tab.push_undo();
                if let Some(ap) = tab.doc.assemblies.get_mut(assembly_index) {
                    ap.orientation = match ap.orientation {
                        Orientation::Vertical => Orientation::Horizontal,
                        Orientation::Horizontal => Orientation::Vertical,
                        Orientation::Tilted { .. } => Orientation::Horizontal,
                    };
                    ap.custom_frame = None;
                    for mc in &ap.main_chain {
                        tab.imported_brep_parts.remove(&mc.id);
                        for att in &mc.attachments {
                            tab.imported_brep_parts.remove(&att.id);
                        }
                    }
                    tab.doc.dirty = true;
                }
                tab.rebuild_scene();
                let aabb = tab.scene.total_aabb;
                tab.viewport.camera.fit_aabb(&aabb);
                let msg = "已切换设备立/卧姿态并重算坐标系".to_string();
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::AppendMainComponent {
                assembly_index,
                name,
                material,
                kind,
                visual,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = format!("已顺接添加主构件「{name}」");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::UpdateMainComponent {
                node_id,
                name,
                material,
                kind,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                // E1：材质未变时保留既有密度（用户可能经 ApplyMaterialToNode 设过自定义密度）；
                // 材质变更时按该构件实际壁厚与项目设计温度查 GB/T 150.2，不再写死 16mm/20℃
                let (prev_material, prev_density, prev_thickness, design_temp) = {
                    let doc = &tab.doc;
                    match doc.find_main(node_id) {
                        Some(mc) => (
                            Some(mc.material.clone()),
                            Some(mc.density_kg_m3),
                            mc.kind.nominal_thickness_mm(),
                            doc.meta.design_temp_a_c,
                        ),
                        None => (None, None, None, doc.meta.design_temp_a_c),
                    }
                };
                let mat_density = if prev_material.as_deref() == Some(material.as_str()) {
                    prev_density.unwrap_or_else(|| {
                        lookup_gb150_material(&material, 16.0, 20.0).density_kg_m3
                    })
                } else {
                    let thk = prev_thickness.unwrap_or(16.0);
                    lookup_gb150_material(&material, thk, design_temp).density_kg_m3
                };
                if tab.doc.find_main(node_id).is_none() {
                    return Err(EngineError::NotFound {
                        message: format!("未找到主构件节点 {node_id}，主构件参数未更新"),
                    });
                }
                tab.push_undo();
                let Some(mc) = tab.doc.find_main_mut(node_id) else {
                    return Err(EngineError::NotFound {
                        message: format!("未找到主构件节点 {node_id}，主构件参数未更新"),
                    });
                };
                mc.name = name.clone();
                mc.material = material;
                mc.density_kg_m3 = mat_density;
                mc.kind = kind;
                tab.imported_brep_parts.remove(&node_id);
                tab.doc.dirty = true;
                tab.rebuild_scene();
                let msg = format!("已更新主构件「{name}」，全链坐标与重量已实时刷新");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::AttachToMain {
                parent_main_id,
                name,
                material,
                kind,
                visual,
            } => {
                let kind = persist_custom_part_step(kind)
                    .map_err(|message| EngineError::ValidationFailed { message })?;
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let mat_density = lookup_gb150_material(&material, 12.0, 20.0).density_kg_m3;
                if tab.doc.find_main(parent_main_id).is_none() {
                    let msg = "请先在元件树或 3D 视口中选中一个主构件".to_string();
                    self.status_message = msg.clone();
                    return Err(EngineError::ValidationFailed { message: msg });
                }
                tab.push_undo();
                let id = tab.doc.alloc_id();
                let Some(mc) = tab.doc.find_main_mut(parent_main_id) else {
                    return Err(EngineError::ValidationFailed {
                        message: "请先在元件树或 3D 视口中选中一个主构件".to_string(),
                    });
                };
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
                let msg = format!("已挂载附属件「{name}」");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::DeleteNode { node_id } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let child_ids: Vec<pv_model::NodeId> = tab
                    .doc
                    .find_main(node_id)
                    .map(|mc| mc.attachments.iter().map(|a| a.id).collect())
                    .unwrap_or_default();
                let exists = !child_ids.is_empty()
                    || tab.doc.find_main(node_id).is_some()
                    || tab.doc.find_attachment(node_id).is_some();
                if !exists {
                    return Err(EngineError::NotFound {
                        message: format!("未找到可删除的节点 {node_id}"),
                    });
                }
                tab.push_undo();
                if tab.doc.delete_node(node_id) {
                    tab.imported_brep_parts.remove(&node_id);
                    for cid in child_ids {
                        tab.imported_brep_parts.remove(&cid);
                    }
                    if tab.selected_node == Some(node_id) {
                        tab.selected_node = None;
                    }
                    tab.rebuild_scene();
                    let msg = "已删除选中构件并更新装配链".to_string();
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                } else {
                    Err(EngineError::NotFound {
                        message: format!("未找到可删除的节点 {node_id}"),
                    })
                }
            }
            EngineCommand::FlipEllipticalHead { node_id } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let is_flippable = tab
                    .doc
                    .find_main(node_id)
                    .is_some_and(|mc| matches!(mc.kind, MainComponentKind::EllipticalHead { .. }));
                if !is_flippable {
                    return Err(EngineError::NotFound {
                        message: format!("未找到可翻转的椭圆封头节点 {node_id}"),
                    });
                }
                tab.push_undo();
                let Some(mc) = tab.doc.find_main_mut(node_id) else {
                    return Err(EngineError::NotFound {
                        message: format!("未找到可翻转的椭圆封头节点 {node_id}"),
                    });
                };
                if let MainComponentKind::EllipticalHead { flipped, .. } = &mut mc.kind {
                    *flipped = !*flipped;
                }
                tab.imported_brep_parts.remove(&node_id);
                tab.doc.dirty = true;
                tab.rebuild_scene();
                let msg = "已翻转椭圆封头朝向".to_string();
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::SetPartVisual { node_id, visual } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if tab.doc.find_main(node_id).is_none()
                    && tab.doc.find_attachment(node_id).is_none()
                {
                    return Err(EngineError::NotFound {
                        message: format!("未找到可更新外观的节点 {node_id}"),
                    });
                }
                // 票1 E3：改色/显隐同样入撤销栈；滑杆高频派发由撤销合并（Coalescing）
                // 窗口收敛，窗口期内连续 push_undo 并入既有撤销步（拖动一次 Ctrl+Z 还原）
                tab.push_undo();
                let _ = tab.doc.set_visual(node_id, visual);
                tab.sync_visuals_in_place();
                Ok(self.ok_outcome(format!("已更新构件 {node_id} 显隐/配色")))
            }
            EngineCommand::SetMfgStage { node_id, stage } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if tab.doc.find_main(node_id).is_none()
                    && tab.doc.find_attachment(node_id).is_none()
                {
                    return Err(EngineError::NotFound {
                        message: format!("未找到可更新报工工序的节点 {node_id}"),
                    });
                }
                tab.push_undo();
                if tab.doc.set_mfg_stage(node_id, stage) {
                    tab.sync_visuals_in_place();
                    let msg = format!("已更新报工工序为「{}」", stage.label());
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                } else {
                    Err(EngineError::NotFound {
                        message: format!("未找到可更新报工工序的节点 {node_id}"),
                    })
                }
            }
            EngineCommand::UpdateMfgStatus { node_id, mfg } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if tab.doc.find_main(node_id).is_none()
                    && tab.doc.find_attachment(node_id).is_none()
                {
                    return Err(EngineError::NotFound {
                        message: format!("未找到可更新制造报工的节点 {node_id}"),
                    });
                }
                tab.clear_undo_coalescing();
                tab.push_undo();
                if let Some(mc) = tab.doc.find_main_mut(node_id) {
                    mc.mfg = mfg;
                } else if let Some(att) = tab.doc.find_attachment_mut(node_id) {
                    att.mfg = mfg;
                }
                tab.doc.dirty = true;
                tab.rebuild_scene();
                let msg = "已更新构件制造班组/炉批号与检验追溯信息".to_string();
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::SetWorkMode { mode } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                tab.doc.work_mode = mode;
                let msg = match mode {
                    WorkMode::Design => "已切换至「三维建模设计模式」".to_string(),
                    WorkMode::Workshop => {
                        "已切换至「智能车间制造看板」：已折叠建模功能区，完工构件呈翠绿色"
                            .to_string()
                    }
                };
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::UpdateLining { lining } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                tab.push_undo();
                let mut fixed = lining;
                // 严格遵守湖阳工程红线：玻璃鳞片严禁开通过气孔
                if fixed.kind == pv_model::LiningKind::GlassFlake {
                    fixed.vent_hole = false;
                }
                tab.doc.lining = fixed;
                tab.doc.dirty = true;
                tab.rebuild_scene();
                let msg = format!(
                    "已更新特种防腐内衬为「{}」，重量与估算报价已同步刷新",
                    tab.doc.lining.kind.label()
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::ToggleStressTubeBundle => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let has_bundle = tab.doc.assemblies.iter().any(|ap| {
                    ap.main_chain.iter().any(|mc| {
                        mc.attachments
                            .iter()
                            .any(|att| matches!(att.kind, AttachmentKind::TubeBundle { .. }))
                    })
                });
                if !has_bundle {
                    let msg =
                        "当前文档不含换热管束（请切至 3E-128.pvdoc 体验万管渲染）".to_string();
                    self.status_message = msg.clone();
                    return Ok(self.ok_outcome(msg));
                }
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
                    let msg = if high_density {
                        format!("万管 GPU Instancing 压测已开启：当前实例化渲染 {count} 根换热管")
                    } else {
                        format!("已恢复标准管束密度：{count} 根换热管")
                    };
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                } else {
                    let msg =
                        "当前文档不含换热管束（请切至 3E-128.pvdoc 体验万管渲染）".to_string();
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                }
            }
            EngineCommand::AddReviewNote {
                target_node,
                author,
                content,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = "已添加 3D 审图批注".to_string();
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::ToggleNoteResolved { note_id } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if tab.doc.notes.iter().any(|n| n.id == note_id) {
                    tab.push_undo();
                    if let Some(n) = tab.doc.notes.iter_mut().find(|n| n.id == note_id) {
                        n.resolved = !n.resolved;
                        tab.doc.dirty = true;
                    }
                    Ok(self.ok_outcome(format!("已切换批注 {note_id} 销项状态")))
                } else {
                    Err(EngineError::NotFound {
                        message: format!("未找到批注 {note_id}"),
                    })
                }
            }
            EngineCommand::SaveCheckpoint { label } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                match serde_json::to_string(&tab.doc.assemblies) {
                    Ok(json) => {
                        // P0 回归：保存方案快照会改写文档（追加 checkpoints），必须先入撤销栈并置脏，
                        // 否则关闭文档时不提示保存、快照静默丢失，且只读权限可经 execute 旁路写入。
                        tab.push_undo();
                        tab.doc.checkpoints.push(NamedCheckpoint {
                            label: label.clone(),
                            assemblies_json: json,
                        });
                        tab.doc.dirty = true;
                        let msg = format!("已保存方案快照「{label}」");
                        self.status_message = msg.clone();
                        Ok(self.ok_outcome(msg))
                    }
                    Err(err) => {
                        let msg = format!("方案快照序列化失败：{err}");
                        self.status_message = msg.clone();
                        Err(EngineError::ValidationFailed { message: msg })
                    }
                }
            }
            EngineCommand::RestoreCheckpoint { index } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let Some(cp) = tab.doc.checkpoints.get(index).cloned() else {
                    return Err(EngineError::NotFound {
                        message: format!("未找到索引 {index} 对应的方案快照"),
                    });
                };
                match serde_json::from_str::<Vec<AssemblyPoint>>(&cp.assemblies_json) {
                    Ok(restored) => {
                        tab.push_undo();
                        tab.doc.assemblies = restored;
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        let msg = format!("已恢复至方案快照「{}」", cp.label);
                        self.status_message = msg.clone();
                        Ok(self.ok_outcome(msg))
                    }
                    Err(err) => {
                        let msg = format!("方案快照「{}」反序列化失败：{err}", cp.label);
                        self.status_message = msg.clone();
                        Err(EngineError::ValidationFailed { message: msg })
                    }
                }
            }
            EngineCommand::ShowAllParts => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = "已恢复全部构件及子零件显示".to_string();
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::IsolatePart { node_id } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = "已单独显示选中构件（点击恢复全显可还原）".to_string();
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::ToggleSubPartVisible { node_id, sub_key } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = if next_vis {
                    format!("已显示子零件：{sub_key}")
                } else {
                    format!("已隐藏子零件：{sub_key}")
                };
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::IsolateSubPart {
                node_id,
                sub_key,
                all_sub_keys,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = format!("已单独显示子零件：{sub_key}（点击恢复全显可还原）");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::SetComponentStandard { node_id, standard } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                // 先快照再变更（撤销语义：快照必须是变更前状态）
                let prev_doc = Arc::new(tab.doc.clone());
                if tab.doc.set_component_standard(node_id, &standard) {
                    if tab.undo_stack.len() >= 64 {
                        let _ = tab.undo_stack.pop_front();
                    }
                    tab.undo_stack.push_back(prev_doc);
                    tab.redo_stack.clear();
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    let msg = format!("已更新执行标准：{standard}");
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                } else {
                    Err(EngineError::NotFound {
                        message: format!("未找到可更新执行标准的节点 {node_id}"),
                    })
                }
            }
            EngineCommand::AutoAssignColors => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = "已一键自动配色全部构件".to_string();
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::ComputeQuote { profile_override } => {
                self.handle_compute_quote(profile_override)
            }
            EngineCommand::UpdatePricingProfile { profile } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let name = profile.profile_name.clone();
                tab.pricing_profile = profile;
                tab.quote_cache = None;
                let msg = format!("已更新报价配置表「{name}」，请重新核算报价");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::InspectWeldSummary => self.handle_inspect_weld_summary(),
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
            EngineCommand::CrossCheckSw6 { sw6_json_path } => {
                self.handle_cross_check_sw6(sw6_json_path)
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
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = format!("已在指定位置之前插入主构件「{name}」，后续构件已自动顺推");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::MoveMainComponent { node_id, move_up } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                        for mc in &ap.main_chain {
                            tab.imported_brep_parts.remove(&mc.id);
                            for att in &mc.attachments {
                                tab.imported_brep_parts.remove(&att.id);
                            }
                        }
                    }
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    let dir_lbl = if move_up { "前移" } else { "后移" };
                    let msg = format!("已将主构件「{moved_name}」{dir_lbl}一位并重算全链坐标");
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                } else {
                    Err(EngineError::NotFound {
                        message: format!("未找到可移动的主构件节点 {node_id}"),
                    })
                }
            }
            EngineCommand::DuplicateNode { node_id } => self.handle_duplicate_node(node_id),
            EngineCommand::UpdateAttachment {
                node_id,
                name,
                material,
                kind,
            } => {
                let kind = persist_custom_part_step(kind)
                    .map_err(|message| EngineError::ValidationFailed { message })?;
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let Some(existing) = tab.doc.find_attachment(node_id) else {
                    return Err(EngineError::NotFound {
                        message: format!("未找到附属件节点 {node_id}，附属件参数未更新"),
                    });
                };
                // 材质未变：保留原密度（保护人工调定的密度与库外牌号不被查表覆写）；
                // 材质变更：按新附属件实际名义厚度（接管取壁厚，其余缺省 12）与项目设计温度查 GB/T 150.2 表
                let mat_density = if existing.material.trim() == material.trim() {
                    existing.density_kg_m3
                } else {
                    let thk = attachment_nominal_thickness_mm(&kind).unwrap_or(12.0);
                    let temp = tab.doc.meta.design_temp_a_c;
                    lookup_gb150_material(&material, thk, temp).density_kg_m3
                };
                tab.push_undo();
                let Some(att) = tab.doc.find_attachment_mut(node_id) else {
                    return Err(EngineError::NotFound {
                        message: format!("未找到附属件节点 {node_id}，附属件参数未更新"),
                    });
                };
                att.name = name.clone();
                att.material = material;
                att.density_kg_m3 = mat_density;
                att.kind = kind.clone();
                if let AttachmentKind::Ladder { standard_code, .. } = &kind
                    && !standard_code.trim().is_empty()
                {
                    tab.doc.set_component_standard(node_id, standard_code);
                }
                tab.imported_brep_parts.remove(&node_id);
                tab.doc.dirty = true;
                tab.rebuild_scene();
                let msg = format!("已更新附属件「{name}」参数与三维定位");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::UpdateAssemblyPoint {
                assembly_index,
                name,
                origin_mm,
                orientation,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if assembly_index >= tab.doc.assemblies.len() {
                    return Err(EngineError::NotFound {
                        message: format!("未找到装配点索引 {assembly_index}"),
                    });
                }
                tab.push_undo();
                if let Some(ap) = tab.doc.assemblies.get_mut(assembly_index) {
                    ap.name = name.clone();
                    ap.origin_mm = origin_mm;
                    if ap.orientation != orientation {
                        ap.custom_frame = None;
                    }
                    ap.orientation = orientation;
                    for mc in &ap.main_chain {
                        tab.imported_brep_parts.remove(&mc.id);
                        for att in &mc.attachments {
                            tab.imported_brep_parts.remove(&att.id);
                        }
                    }
                    tab.doc.dirty = true;
                }
                tab.rebuild_scene();
                let msg = format!(
                    "已更新装配点「{name}」坐标 ({:.0}, {:.0}, {:.0})",
                    origin_mm[0], origin_mm[1], origin_mm[2]
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::DuplicateAssemblyPoint {
                assembly_index,
                offset_mm,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let Some(mut cloned_ap) = tab.doc.assemblies.get(assembly_index).cloned() else {
                    return Err(EngineError::NotFound {
                        message: format!("未找到装配点索引 {assembly_index}，复制已取消"),
                    });
                };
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
                let msg = format!("已复制组合装配点「{ap_name}」并居中适配视口");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::DeleteAssemblyPoint { assembly_index } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if tab.doc.assemblies.len() <= 1 {
                    let msg = "至少保留 1 个装配点，无法删除".to_string();
                    self.status_message = msg.clone();
                    return Err(EngineError::ValidationFailed { message: msg });
                }
                if assembly_index >= tab.doc.assemblies.len() {
                    return Err(EngineError::NotFound {
                        message: format!("未找到装配点索引 {assembly_index}，删除已取消"),
                    });
                }
                tab.push_undo();
                let removed = tab.doc.assemblies.remove(assembly_index);
                tab.doc.dirty = true;
                tab.selected_node = None;
                tab.rebuild_scene();
                let msg = format!("已删除装配点「{}」", removed.name);
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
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
                // 票1 P4：完成提示按实际生成值（收敛后的 Di/L/δn），超限参数显式提示不再静默
                let (di, len, _thk) = effective_wizard_dimensions(&spec);
                let mut msg = format!(
                    "向导式建模完成：已生成「{title}」（{}，DN{di:.0}×L{len:.0}）",
                    spec.equipment_type.label(),
                );
                let warnings = wizard_clamp_warnings(&spec);
                if !warnings.is_empty() {
                    msg.push_str("；超限参数已按限值收敛：");
                    msg.push_str(&warnings.join("；"));
                }
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::UpdateProjectMeta { meta } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                tab.push_undo();
                let tag = meta.equipment_tag.clone();
                tab.doc.meta = meta;
                tab.doc.dirty = true;
                tab.rebuild_scene();
                let msg = format!("已更新「{tag}」技术特性表并同步重算三态重量与划类");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::UpdateMaterialPreset { preset } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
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
                let msg = format!("已更新设备主材预设（{summary}），后续新建元件将自动继承");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::SetNodeCladAndDesignCond {
                node_id,
                clad,
                design_cond,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let target_id = if node_id == 0 {
                    tab.selected_node
                } else {
                    Some(node_id)
                };
                let Some(nid) = target_id else {
                    return Err(EngineError::ValidationFailed {
                        message: "请先选中一个构件再设置复层与设计条件".to_string(),
                    });
                };
                tab.push_undo();
                tab.doc.set_clad(nid, &clad);
                tab.doc.set_design_cond(nid, &design_cond);
                tab.rebuild_scene();
                let msg = if clad.is_active() {
                    format!(
                        "已同步复(覆)层配置（{}+{} δc={:.1}mm）与构件设计条件",
                        clad.clad_material, clad.process_kind, clad.clad_thickness_mm
                    )
                } else {
                    format!("已更新构件 {nid} 设计条件")
                };
                if clad.is_active() {
                    self.status_message = msg.clone();
                }
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::SetMainPartExtraMeta { node_id, meta } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let target_id = if node_id == 0 {
                    tab.selected_node
                } else {
                    Some(node_id)
                };
                let Some(nid) = target_id else {
                    return Err(EngineError::ValidationFailed {
                        message: "请先选中一个构件再保存主构件工艺扩展参数".to_string(),
                    });
                };
                tab.push_undo();
                tab.doc.set_main_extra_meta(nid, &meta);
                let msg = "已保存主构件工艺扩展参数".to_string();
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::SetMainPlacementOverride { node_id, placement } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let target_id = if node_id == 0 {
                    tab.selected_node
                } else {
                    Some(node_id)
                };
                let Some(nid) = target_id else {
                    return Err(EngineError::ValidationFailed {
                        message: "请先选中一个主构件再设置三维偏心定位覆写".to_string(),
                    });
                };
                if tab.doc.find_main(nid).is_none() {
                    return Err(EngineError::NotFound {
                        message: format!("节点 {nid} 不是主构件，无法设置三维偏心定位覆写"),
                    });
                }
                tab.push_undo();
                tab.doc.set_main_placement(nid, &placement);
                // 偏心/跳变参与内核装配链定位，须整机重建场景
                tab.rebuild_scene();
                let msg = if placement.is_empty() {
                    "已清除主构件三维偏心定位覆写".to_string()
                } else {
                    format!(
                        "已设置主构件三维偏心覆写：径向 ({:.1}, {:.1}) mm，轴向间隙 {:.1} mm",
                        placement.radial_offset_mm[0],
                        placement.radial_offset_mm[1],
                        placement.axial_gap_mm
                    )
                };
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::SetPlatformDetailSpec { node_id, spec } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let nid = if node_id == 0 {
                    tab.selected_node
                } else {
                    Some(node_id)
                }
                .ok_or_else(|| EngineError::ValidationFailed {
                    message: "请先选中一个平台节点再保存平台细部规格".to_string(),
                })?;
                tab.push_undo();
                tab.doc.set_platform_spec(nid, &spec);
                let msg = format!(
                    "已保存 HG/T 21543 平台细部（{}，{}）",
                    spec.platform_kind, spec.deck_type
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::SetAttachmentExtraSpec { node_id, extra } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let nid = if node_id == 0 {
                    tab.selected_node
                } else {
                    Some(node_id)
                }
                .ok_or_else(|| EngineError::ValidationFailed {
                    message: "请先选中一个附属件节点再设置国标扩展参数".to_string(),
                })?;
                if tab.doc.find_attachment(nid).is_none() {
                    return Err(EngineError::NotFound {
                        message: format!("节点 {nid} 不是已存在的附属件，未写入扩展参数"),
                    });
                }
                tab.push_undo();
                tab.doc.set_attachment_extra(nid, &extra);
                tab.rebuild_scene();
                let msg = format!("已保存附属件细部参数 (#{nid})");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::BatchTransaction { label, commands } => {
                self.handle_batch_transaction_cow(label, commands)
            }
            EngineCommand::UpdateEnterpriseProfile { profile } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                tab.push_undo();
                let co = profile.company_name.clone();
                tab.doc.set_enterprise_profile(&profile);
                let msg = format!("已更新企业数据与图纸/BOM 表头配置（{co}）");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::InsertReusableComponent {
                item,
                parent_main_id,
            } => self.handle_insert_reusable_component(item, parent_main_id),
            EngineCommand::ApplyMaterialToNode {
                node_id,
                material,
                density_kg_m3,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let target_name = if let Some(mc) = tab.doc.find_main(node_id) {
                    Some(mc.name.clone())
                } else {
                    tab.doc.find_attachment(node_id).map(|att| att.name.clone())
                };
                let Some(name) = target_name else {
                    return Err(EngineError::NotFound {
                        message: format!("未找到可应用材料的节点 {node_id}"),
                    });
                };
                tab.push_undo();
                if let Some(mc) = tab.doc.find_main_mut(node_id) {
                    mc.material = material.clone();
                    mc.density_kg_m3 = density_kg_m3;
                } else if let Some(att) = tab.doc.find_attachment_mut(node_id) {
                    att.material = material.clone();
                    att.density_kg_m3 = density_kg_m3;
                }
                tab.doc.dirty = true;
                tab.rebuild_scene();
                let msg = format!("已将「{name}」材料更新为 {material}（ρ={density_kg_m3:.0}）");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::ApplyMaterialToAllShells {
                material,
                density_kg_m3,
            } => self.handle_apply_material_to_all_shells(material, density_kg_m3),
            EngineCommand::LoadReferenceMesh { path, scale } => {
                self.handle_load_reference_mesh(path, scale)
            }
            EngineCommand::ToggleReferenceMeshesVisible => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if tab.reference_meshes.is_empty() {
                    let msg = "当前文档未加载参考底模".to_string();
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                } else {
                    let next = !tab.reference_meshes.iter().any(|r| r.visible);
                    for r in &mut tab.reference_meshes {
                        r.visible = next;
                    }
                    tab.rebuild_scene();
                    let msg = if next {
                        format!("已显示 {} 个只读参考底模", tab.reference_meshes.len())
                    } else {
                        "已隐藏全部只读参考底模".to_string()
                    };
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                }
            }
            EngineCommand::UpdateReferenceMeshPose {
                index,
                offset_mm,
                scale,
            } => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                // 票1 E4②：参考底模是引擎侧 tab.reference_meshes 图层（非 PvDocument 节点），
                // 不进撤销栈；位姿调整仅影响比对显示层，不影响设备重量/BOM/强度计算
                let (name, applied_scale) = {
                    let Some(layer) = tab.reference_meshes.get_mut(index) else {
                        return Err(EngineError::NotFound {
                            message: format!("未找到索引 {index} 对应的参考底模图层"),
                        });
                    };
                    layer.offset_mm = offset_mm;
                    layer.scale = if scale.is_finite() && scale > 0.0 {
                        scale
                    } else {
                        1.0
                    };
                    (layer.name.clone(), layer.scale)
                };
                tab.rebuild_scene();
                let msg = format!(
                    "已调整参考底模「{name}」位姿：偏移 ({:.0}, {:.0}, {:.0}) mm，缩放 {:.2}×",
                    offset_mm[0], offset_mm[1], offset_mm[2], applied_scale
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::ClearReferenceMeshes => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                let cnt = tab.reference_meshes.len();
                tab.reference_meshes.clear();
                tab.rebuild_scene();
                let msg = format!("已清空 {cnt} 个只读参考底模");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            EngineCommand::Undo => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if let Some(prev) = tab.undo_stack.pop_back() {
                    let prev_doc = Arc::unwrap_or_clone(prev);
                    let cur_doc = std::mem::replace(&mut tab.doc, prev_doc);
                    tab.redo_stack.push_back(Arc::new(cur_doc));
                    history::sync_on_undo(tab);
                    tab.rebuild_scene();
                    let msg = "已撤销上一步操作".to_string();
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                } else {
                    Ok(self.ok_outcome("已无可撤销操作".to_string()))
                }
            }
            EngineCommand::Redo => {
                let Some(tab) = self.current_mut() else {
                    return Err(EngineError::NoActiveDocument);
                };
                if let Some(next) = tab.redo_stack.pop_back() {
                    let next_doc = Arc::unwrap_or_clone(next);
                    let cur_doc = std::mem::replace(&mut tab.doc, next_doc);
                    tab.undo_stack.push_back(Arc::new(cur_doc));
                    history::sync_on_redo(tab);
                    tab.rebuild_scene();
                    let msg = "已重做操作".to_string();
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                } else {
                    Ok(self.ok_outcome("已无可重做操作".to_string()))
                }
            }
        }
    }

    /// ME-01：穷举校验事务子命令，禁止跨标签页与独立撤销历史操作。
    /// 新增命令变体时必须显式选择是否允许进入事务，避免默许越界。
    fn validate_batch_transaction_subcommand(command: &EngineCommand) -> Result<(), &'static str> {
        match command {
            EngineCommand::NewEmptyDocument => Err("NewEmptyDocument 会新增并切换标签页"),
            EngineCommand::OpenPreset { .. } => Err("OpenPreset 会新增并切换标签页"),
            EngineCommand::GenerateFromWizard { .. } => {
                Err("GenerateFromWizard 会新增并切换标签页")
            }
            EngineCommand::Undo | EngineCommand::Redo => Err("Undo/Redo 会独立改变撤销历史"),
            EngineCommand::BatchTransaction { .. } => Err("BatchTransaction 不允许嵌套"),
            EngineCommand::AddAssemblyPoint { .. }
            | EngineCommand::ToggleOrientation { .. }
            | EngineCommand::AppendMainComponent { .. }
            | EngineCommand::UpdateMainComponent { .. }
            | EngineCommand::AttachToMain { .. }
            | EngineCommand::DeleteNode { .. }
            | EngineCommand::FlipEllipticalHead { .. }
            | EngineCommand::SetPartVisual { .. }
            | EngineCommand::SetMfgStage { .. }
            | EngineCommand::UpdateMfgStatus { .. }
            | EngineCommand::SetWorkMode { .. }
            | EngineCommand::UpdateLining { .. }
            | EngineCommand::ToggleStressTubeBundle
            | EngineCommand::AddReviewNote { .. }
            | EngineCommand::ToggleNoteResolved { .. }
            | EngineCommand::SaveCheckpoint { .. }
            | EngineCommand::RestoreCheckpoint { .. }
            | EngineCommand::ShowAllParts
            | EngineCommand::IsolatePart { .. }
            | EngineCommand::ToggleSubPartVisible { .. }
            | EngineCommand::IsolateSubPart { .. }
            | EngineCommand::SetComponentStandard { .. }
            | EngineCommand::AutoAssignColors
            | EngineCommand::ComputeQuote { .. }
            | EngineCommand::UpdatePricingProfile { .. }
            | EngineCommand::InspectWeldSummary
            | EngineCommand::BatchAddTowerPlatforms { .. }
            | EngineCommand::RunStorageTankCalc { .. }
            | EngineCommand::RunSphereTankCalc { .. }
            | EngineCommand::RunSiloCalc { .. }
            | EngineCommand::CrossCheckSw6 { .. }
            | EngineCommand::RunWoundTubeCalc { .. }
            | EngineCommand::InsertMainComponent { .. }
            | EngineCommand::MoveMainComponent { .. }
            | EngineCommand::DuplicateNode { .. }
            | EngineCommand::UpdateAttachment { .. }
            | EngineCommand::UpdateAssemblyPoint { .. }
            | EngineCommand::DuplicateAssemblyPoint { .. }
            | EngineCommand::DeleteAssemblyPoint { .. }
            | EngineCommand::BatchAttachNozzles { .. }
            | EngineCommand::ApplyNozzleSchedule { .. }
            | EngineCommand::UpdateProjectMeta { .. }
            | EngineCommand::UpdateMaterialPreset { .. }
            | EngineCommand::SetNodeCladAndDesignCond { .. }
            | EngineCommand::SetMainPartExtraMeta { .. }
            | EngineCommand::SetMainPlacementOverride { .. }
            | EngineCommand::SetPlatformDetailSpec { .. }
            | EngineCommand::SetAttachmentExtraSpec { .. }
            | EngineCommand::UpdateEnterpriseProfile { .. }
            | EngineCommand::InsertReusableComponent { .. }
            | EngineCommand::ApplyMaterialToNode { .. }
            | EngineCommand::ApplyMaterialToAllShells { .. }
            | EngineCommand::LoadReferenceMesh { .. }
            | EngineCommand::ToggleReferenceMeshesVisible
            | EngineCommand::UpdateReferenceMeshPose { .. }
            | EngineCommand::ClearReferenceMeshes => Ok(()),
        }
    }

    /// Copy-on-Write 批量原子事务（解耦四第 2 条）
    ///
    /// 语义：固定事务开始时的标签页身份与 active_tab，在隔离 `staged` 状态上顺序
    /// 执行纯内存变更（staged 期间 `rebuild_scene` 被挂起），全部成功后一次性提交
    /// 并仅触发 1 次 `rebuild_scene`；任一步失败整体丢弃 staged（原标签页的文档/
    /// 场景/报价缓存/撤销重做栈原样还原），其他标签页不受影响。
    fn handle_batch_transaction_cow(
        &mut self,
        label: String,
        commands: Vec<EngineCommand>,
    ) -> Result<CommandOutcome, EngineError> {
        if commands.is_empty() {
            return Ok(self.ok_outcome(self.status_message.clone()));
        }
        // 先穷举校验整个命令列表，禁止命令即使在有效修改之后也不得产生任何副作用。
        for (idx, sub) in commands.iter().enumerate() {
            if let Err(reason) = Self::validate_batch_transaction_subcommand(sub) {
                let msg = format!("批量事务第 {} 步被拒绝：{reason}", idx + 1);
                self.status_message = msg.clone();
                return Err(EngineError::ValidationFailed { message: msg });
            }
        }
        let tab_index = self.active_tab;
        let active_tab_before = self.active_tab;
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return Err(EngineError::NoActiveDocument);
        };
        let saved = history::begin_batch_cow(tab);
        let tab_uid = saved.tab_uid;
        let mut first_failure: Option<(usize, EngineError)> = None;
        // 嵌套派发期间不结算触顶提示（由最外层 try_dispatch 统一提示一次）
        self.batch_dispatch_depth += 1;
        for (idx, sub) in commands.iter().enumerate() {
            if let Err(err) = self.try_dispatch(sub.clone()) {
                first_failure = Some((idx, err));
                break;
            }
        }
        self.batch_dispatch_depth -= 1;
        self.active_tab = active_tab_before;
        let Some(tab) = self
            .tabs
            .get_mut(tab_index)
            .filter(|t| t.tab_uid == tab_uid)
        else {
            if let Some(t) = self.tabs.get_mut(tab_index) {
                t.undo_cap_dropped = false;
            }
            let msg = "批量事务执行期间标签页身份发生变化，已拒绝提交".to_string();
            self.status_message = msg.clone();
            return Err(EngineError::ValidationFailed { message: msg });
        };
        tab.undo_cap_dropped = false;
        tab.resume_rebuild();
        if let Some((idx, err)) = first_failure {
            history::restore_batch_cow(tab, saved);
            let msg = format!("批量事务第 {} 步失败已整体丢弃：{err}", idx + 1);
            self.status_message = msg.clone();
            return Err(EngineError::ValidationFailed { message: msg });
        }
        let source = if self.ai_history_depth > 0 {
            "AI"
        } else {
            "手工"
        };
        let count = commands.len();
        history::commit_batch_cow(tab, saved, &label, source, count);
        let msg = if label.trim().is_empty() {
            format!("已原子执行 {count} 项批量操作（支持单次 Ctrl+Z 撤销）")
        } else {
            format!("{label}（共 {count} 项，支持单次 Ctrl+Z 撤销）")
        };
        self.status_message = msg.clone();
        Ok(self.ok_outcome(msg))
    }

    /// 统一应用命令路由（解耦四第 3 条）：三域薄枚举编译期穷尽分派
    ///
    /// - [`AppCommand::Core`] → [`PvEngine::try_dispatch`]（纯文档变更原语）
    /// - [`AppCommand::Export`] → [`PvEngine::try_dispatch_export`]（导出/文件 I/O）
    /// - [`AppCommand::Ai`] → [`AiCommand`] 当前无变体，编译期穷尽臂直接拒绝
    pub fn dispatch_app(&mut self, cmd: AppCommand) -> Result<CommandOutcome, EngineError> {
        match cmd {
            AppCommand::Core(core) => self.try_dispatch(core),
            AppCommand::Export(export) => self.try_dispatch_export(export),
            AppCommand::Ai(ai) => match ai {},
        }
    }

    /// 执行命令并返回结构化结果（旧签名兼容薄包装，内部走 `try_dispatch`）
    ///
    /// **已废弃**：请改用 [`PvEngine::try_dispatch`] 并按 [`EngineError`] 变体
    /// 分流；本包装保留旧「中文子串判错」的等价产出（失败时 `ok=false` 且
    /// `message` 与旧状态栏文案一致），供过渡期调用方平滑迁移。
    #[deprecated(
        since = "2.4.0",
        note = "改用 try_dispatch（强类型 Result<CommandOutcome, EngineError>），废除中文子串判错"
    )]
    pub fn dispatch_with_outcome(&mut self, cmd: EngineCommand) -> CommandOutcome {
        match self.try_dispatch(cmd) {
            Ok(outcome) => outcome,
            Err(err) => CommandOutcome {
                ok: false,
                message: err.to_string(),
                active_tab: self.active_tab,
                scene_revision: self.current().map(|t| t.scene.revision).unwrap_or(0),
            },
        }
    }

    /// 统一命令执行入口（旧签名薄包装，内部走 `try_dispatch`，行为不变）
    ///
    /// 供桌面端即发即忘 UI 调用继续使用；需要可靠判定结果时改用
    /// [`PvEngine::try_dispatch`]（强类型 `Result`）或 L5 统一路由
    /// [`PvEngine::dispatch_app`]。待 `xtask` 旧 API 棘轮门禁落地后再统一
    /// 标注 `#[deprecated]` 并机械迁移剩余调用点（本阶段避免一次性改动
    /// 约 120 处桌面 UI 调用引入回归）。
    pub fn dispatch(&mut self, cmd: EngineCommand) {
        let _ = self.try_dispatch(cmd);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_p0_audit;
