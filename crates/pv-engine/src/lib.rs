//! L4 中央引擎与统一命令注册表（Everything is a Command）
//!
//! 所有来自 GUI Ribbon、三段式弹窗、左侧树右键、命令面板 (`S`) 及未来 CLI/MCP/Server 的操作
//! 均通过 `EngineCommand` 进入单一事务通道，自动获得无限步 Undo/Redo、检查点与日志审计。

#![allow(clippy::collapsible_if)]

pub mod nozzle_schedule;
pub mod spec_builder;
pub mod selfcheck;
pub mod planner;

pub use pv_calc::{
    ChamberPlotPoint, CoilNozzleConflict, ComponentStrengthCheck, FlangeMatGroup, FormulaReport,
    FormulaSection, FormulaStep, InsulationPaintEstimate, IssueSeverity, LiftingLugCalcInput,
    LiftingLugCalcResult, LiftingLugEngine, LiftingLugGeometry, LugHeadKind,
    MAX_SLING_ANGLE_DEG,
    MaterialPropertyQueryResult,
    MediumHazardGroup, MediumPhase, NozzleReinforcementCheck, PIPE_SCHEDULE_TABLE,
    PipeScheduleRecord, SiloDesignInput, SiloDetailedInput, SiloDetailedResult, SiloEngine,
    StrengthCalcReport, StrengthEstimator, StrengthReportEngine, TowerWindSeismicEngine,
    TowerWindSeismicInput, TowerWindSeismicResult, check_coil_nozzle_avoidance,
    estimate_document_insulation_paint, list_gb150_materials, lookup_flange_mawp_20592,
    lookup_gb150_material, lookup_pipe_schedule, recommend_nozzle_projection_mm,
};
use pv_calc::{
    DocumentValidator, LadderPlatformPlanner, LiquidLevelResult, PressureTestEngine,
    PressureTestResult, TowerPlatformBatchConfig, Tsg21ClassificationResult, Tsg21Classifier,
    ValidationIssue, build_document_lining_card, document_max_level_mm,
    evaluate_document_lining_area, liquid_level_for_document,
};
pub use pv_export::dxf::sheet::{DrawingSheet, Entity2D, TextAlign};
pub use pv_export::{
    DrawingLanguage, DxfExportOptions, DxfTextEncoding, FabricationDxfOptions, FeaExportOptions,
    HtmlDeliveryOptions, PaperSize, PdmsExportOptions, ShellWeldSeamEntry, ShellWeldSeamReport,
    StepExportMode, StepExportOptions, StepUpAxis, analyze_shell_weld_seams,
};
use pv_export::{ExportBomTable, ExportTechSummary};
pub use pv_fab_quote::{
    BomCategory, CappEngine, CappProcessCard, GrooveAreaBreakdown, GrooveParams, GrooveType,
    MaterialProcurementRow, NozzleGroupSummary, PricingProfile, QuoteEngine, QuoteReport,
    WeldClass, WeightSource, compute_groove_area, round_cent,
};
use pv_fab_quote::FabQuoteError;
use pv_storage::save_pvdoc;
pub use pv_kernel::{mesh_precision, set_mesh_precision};
use pv_kernel::{EvaluatedScene, GeometryCache, evaluate_document_cached};
use pv_lining::{LiningFabricationCard, VesselLiningAreaSummary};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, MainComponent, MainComponentKind, MfgStatus,
    NamedCheckpoint, NodeId, Orientation, PartVisual, PvDocument, ReviewNote, WorkMode, presets,
};
use pv_viewport::{DisplayMode, StandardView, ViewportState};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;

mod commands;
mod delivery_bundle;
mod dispatch_export;
mod registry;
mod wizard;

pub use commands::EngineCommand;
pub use delivery_bundle::DeliveryBundleSummary;
pub use registry::RegisteredCommand;
pub use wizard::{BatchNozzleSpec, EquipmentWizardSpec, WizardEquipmentType, parse_nozzle_csv_text};

/// 外部只读参考底模图层（如厂房钢结构、管道走廊 `.stl` / `.obj`）
#[derive(Debug, Clone)]
pub struct ReferenceMeshLayer {
    /// 显示名称（文件名）
    pub name: String,
    /// 源文件路径
    pub source_path: String,
    /// 原始网格（未缩放平移）
    pub raw_mesh: pv_geom::CadMesh,
    /// 缩放倍率（1.0 = mm，1000.0 = m→mm）
    pub scale: f32,
    /// 世界坐标偏移（mm）
    pub offset_mm: [f32; 3],
    /// 是否可见
    pub visible: bool,
    /// 不透明度（0..=255，默认半透明 135）
    pub alpha: u8,
}

/// 单个打开的文档会话（文档 + 缓存 3D 场景 + 报价缓存 + 视口状态 + 独立 Undo/Redo 栈）
#[derive(Debug, Clone)]
pub struct DocumentTab {
    /// 核心设备文档
    pub doc: PvDocument,
    /// 磁盘源文件路径（打开或保存后记录，用于重复打开去重与原位保存）
    pub source_path: Option<String>,
    /// 已求值的 3D 几何与物理属性缓存（Arc 共享，供视口零拷贝复用）
    pub scene: Arc<EvaluatedScene>,
    /// 该文档独立的 3D 视口状态与相机
    pub viewport: ViewportState,
    /// 当前选中节点 ID（树 ↔ 3D ↔ 右栏三向联动真源）
    pub selected_node: Option<NodeId>,
    /// 湖阳报价与焊材定额配置表（厂内单价默认 None+TBD，由用户或配置文件注入）
    pub pricing_profile: PricingProfile,
    /// 最近一次 14 列报价核算缓存（模型变更后自动失效，避免展示过期报价）
    pub quote_cache: Option<Arc<QuoteReport>>,
    /// 外部只读参考底模叠加层（不进入 PvDocument/BOM/强度计算）
    pub reference_meshes: Vec<ReferenceMeshLayer>,
    /// 构件节点级增量几何缓存（局部编辑时跳过未变更壳体与万管管束重建）
    geom_cache: GeometryCache,
    /// 撤销栈（Arc 共享快照 + VecDeque O(1) 淘汰，Undo/Redo 零深拷贝交换）
    undo_stack: VecDeque<Arc<PvDocument>>,
    /// 重做栈
    redo_stack: VecDeque<Arc<PvDocument>>,
}

fn normalize_doc_path_key(path: &str) -> String {
    let trimmed = path.trim();
    std::fs::canonicalize(trimmed)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| trimmed.to_string())
}

impl DocumentTab {
    /// 从 `PvDocument` 创建并求值文档标签页
    #[must_use]
    pub fn from_document(doc: PvDocument) -> Self {
        let mut geom_cache = GeometryCache::default();
        let scene = Arc::new(evaluate_document_cached(&doc, &mut geom_cache));
        let mut viewport = ViewportState::default();
        viewport.camera.fit_aabb(&scene.total_aabb);
        // 卧式换热器默认用高惠截图经典斜前方轴测角度
        if doc.title.starts_with("3E-128") {
            viewport.camera.yaw = -1.16;
            viewport.camera.pitch = 0.28;
            viewport.camera.distance *= 0.88;
        }
        let first_node = doc
            .assemblies
            .first()
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id);
        Self {
            doc,
            source_path: None,
            scene,
            viewport,
            selected_node: first_node,
            pricing_profile: PricingProfile::default(),
            quote_cache: None,
            reference_meshes: Vec::new(),
            geom_cache,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
        }
    }

    /// 重新求值几何与重量统计（使用节点级增量缓存，同时令旧报价缓存失效并重新叠加只读参考底模）
    pub fn rebuild_scene(&mut self) {
        let mut evaluated = evaluate_document_cached(&self.doc, &mut self.geom_cache);
        let snap_pairs: Vec<(NodeId, pv_model::ComponentComputedSnapshot)> = self
            .doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .filter_map(|mc| {
                evaluated.props_by_id.get(&mc.id).map(|p| {
                    (
                        mc.id,
                        pv_model::ComponentComputedSnapshot {
                            weight_kg: p.weight_kg,
                            internal_volume_m3: p.internal_volume_m3,
                            outer_area_m2: p.outer_area_m2,
                            inner_area_m2: p.inner_area_m2,
                            cg_offset_mm: p.cg_offset_mm,
                            unfold_length_mm: p.unfold_length_mm,
                        },
                    )
                })
            })
            .collect();
        for (id, snap) in snap_pairs {
            self.doc.set_computed_snapshot(id, &snap);
        }
        for (idx, layer) in self.reference_meshes.iter().enumerate() {
            let mesh = layer.raw_mesh.scaled_translated(layer.scale, layer.offset_mm);
            let part = pv_kernel::build_reference_render_part(
                idx,
                layer.name.clone(),
                mesh,
                layer.alpha,
                layer.visible,
            );
            if !evaluated.total_aabb.is_valid() {
                evaluated.total_aabb.union(&part.aabb);
            }
            evaluated.parts.push(part);
        }
        self.scene = Arc::new(evaluated);
        self.quote_cache = None;
    }

    /// 仅原地同步构件的颜色、透明度、显隐（含子零件级显隐）与制造报工阶段（跳过整机网格重建与 GPU 缓冲重传）
    pub fn sync_visuals_in_place(&mut self) {
        let scene = Arc::make_mut(&mut self.scene);
        for part in &mut scene.parts {
            let sub_vis = part
                .sub_part_key
                .as_deref()
                .is_none_or(|sk| self.doc.is_subpart_visible(part.node_id, sk));
            let keep_sub_rgb = matches!(
                part.sub_part_key.as_deref(),
                Some(
                    "管法兰"
                        | "垫片"
                        | "法兰盖(BL)"
                        | "螺柱/螺母组"
                        | "补强圈"
                        | "垫板"
                        | "腹板"
                        | "筋板"
                        | "底板"
                )
            );
            if let Some(mc) = self.doc.find_main(part.node_id) {
                if keep_sub_rgb {
                    part.visual.alpha = mc.visual.alpha;
                } else {
                    part.visual = mc.visual;
                }
                part.visual.visible = mc.visual.visible && sub_vis;
                part.mfg_stage = mc.mfg.stage;
            } else if let Some(att) = self.doc.find_attachment(part.node_id) {
                if keep_sub_rgb {
                    part.visual.alpha = att.visual.alpha;
                } else {
                    part.visual = att.visual;
                }
                part.visual.visible = att.visual.visible && sub_vis;
                part.mfg_stage = att.mfg.stage;
            }
        }
        for batch in &mut scene.instanced_batches {
            if let Some(att) = self.doc.find_attachment(batch.node_id) {
                batch.visible = att.visual.visible;
                batch.mfg_stage = att.mfg.stage;
            } else if let Some(mc) = self.doc.find_main(batch.node_id) {
                batch.visible = mc.visual.visible;
                batch.mfg_stage = mc.mfg.stage;
            }
        }
    }

    /// 按当前或覆写的报价配置表重算湖阳 14 列报价并刷新 `quote_cache`
    pub fn recompute_quote(
        &mut self,
        profile_override: Option<&PricingProfile>,
    ) -> Result<Arc<QuoteReport>, FabQuoteError> {
        let profile = profile_override.unwrap_or(&self.pricing_profile);
        let report = Arc::new(QuoteEngine::evaluate(&self.doc, &self.scene, profile)?);
        self.quote_cache = Some(Arc::clone(&report));
        Ok(report)
    }

    /// 记录撤销点
    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 64 {
            let _ = self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(Arc::new(self.doc.clone()));
        self.redo_stack.clear();
    }

    /// 是否可撤销
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// 是否可重做
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// 执行当前文档的工程与内衬制造门禁校验
    #[must_use]
    pub fn validate_engineering_gates(&self) -> Vec<ValidationIssue> {
        DocumentValidator::validate(&self.doc)
    }

    /// 根据介质名称、TSG 21 介质分组标记及高惠介质特性自动推断 TSG 21-2016 介质分组（委托给 `pv_calc::infer_medium_hazard_group` 唯一真源）
    #[must_use]
    pub fn infer_hazard_group(&self) -> MediumHazardGroup {
        pv_calc::infer_medium_hazard_group(&self.doc)
    }

    /// 提取主受压壳体（首段圆筒或球壳）在设计温度/常温下的许用应力 `([σ]^t, [σ]^20)`（MPa）
    #[must_use]
    pub fn primary_shell_stresses(&self) -> (f64, f64) {
        let temp_c = self.doc.meta.design_temp_a_c;
        for ap in &self.doc.assemblies {
            for mc in &ap.main_chain {
                let thk = match mc.kind {
                    MainComponentKind::Cylinder { thickness_mm, .. }
                    | MainComponentKind::SphereShell { thickness_mm, .. } => Some(thickness_mm),
                    _ => None,
                };
                if let Some(t) = thk {
                    let q = lookup_gb150_material(&mc.material, t, temp_c);
                    return (q.sigma_t_mpa, q.sigma_20_mpa);
                }
            }
        }
        (0.0, 0.0)
    }

    #[must_use]
    pub fn build_strength_report(&self) -> StrengthCalcReport {
        StrengthReportEngine::evaluate(&self.doc, self.infer_hazard_group(), false)
    }

    /// 执行当前文档的 TSG 21-2016 法定合规划类
    #[must_use]
    pub fn classify_tsg21(
        &self,
        working_pressure_mpa: f64,
        hazard_group: MediumHazardGroup,
        phase: MediumPhase,
    ) -> Tsg21ClassificationResult {
        Tsg21Classifier::classify_document(&self.doc, working_pressure_mpa, hazard_group, phase)
    }

    /// 核算当前文档的耐压试验压力（自动叠加设备总高液柱静压）
    #[must_use]
    pub fn compute_pressure_test(
        &self,
        allowed_stress_mpa: f64,
        base_stress_mpa: f64,
    ) -> PressureTestResult {
        let basis = PressureTestEngine::infer_basis(&self.doc.meta.equipment_name);
        let max_h_mm = document_max_level_mm(&self.doc);
        PressureTestEngine::calculate_with_static_head(
            self.doc.meta.design_pressure_a_mpa,
            allowed_stress_mpa,
            base_stress_mpa,
            basis,
            max_h_mm,
            1000.0,
        )
    }

    /// 返回当前文档的最大可充液高度（mm）
    #[must_use]
    pub fn max_liquid_level_mm(&self) -> f64 {
        document_max_level_mm(&self.doc)
    }

    /// 核算当前文档指定液位高度下的充液体积与质量
    #[must_use]
    pub fn compute_liquid_level(&self, level_mm: f64) -> LiquidLevelResult {
        liquid_level_for_document(&self.doc, level_mm, self.doc.meta.fluid_density_kg_m3)
    }

    /// 核算当前文档整机衬胶/衬氟内表面积与衬层重量
    #[must_use]
    pub fn evaluate_lining_area(&self) -> VesselLiningAreaSummary {
        evaluate_document_lining_area(&self.doc)
    }

    /// 生成当前文档的湖阳特种防腐内衬标准化制造工艺卡
    #[must_use]
    pub fn build_lining_card(&self) -> Option<LiningFabricationCard> {
        build_document_lining_card(&self.doc)
    }

    /// 生成用于桌面端所见即所得 2D 图纸实时预览的矢量 `DrawingSheet`
    pub fn build_dxf_preview_sheet(
        &self,
        options: &DxfExportOptions,
    ) -> Result<DrawingSheet, String> {
        let tsg = self.classify_tsg21(
            self.doc.meta.design_pressure_a_mpa,
            self.infer_hazard_group(),
            MediumPhase::GasOrLiquefiedGas,
        );
        let (st, s20) = self.primary_shell_stresses();
        let ptest = self.compute_pressure_test(st, s20);
        let tech = ExportTechSummary {
            tsg21_category: tsg.category_name,
            requires_gov_inspection: tsg.requires_gov_inspection,
            pressure_test_desc: ptest.describe(),
            ndt_requirement: format!("{:.0}% RT", tsg.recommended_ndt_ratio_pct),
            extra_tech_notes: Vec::new(),
        };
        let bom = ExportBomTable::from_document_and_scene(&self.doc, &self.scene);
        pv_export::dxf::layout::build_engineering_sheet(
            &self.doc,
            &self.scene,
            &bom,
            Some(&tech),
            options,
        )
        .map_err(|e| e.to_string())
    }

    /// 生成用于桌面端所见即所得 2D 制造排板与开孔下料图预览的矢量 `DrawingSheet`
    pub fn build_fabrication_dxf_preview_sheet(
        &self,
        options: &FabricationDxfOptions,
    ) -> Result<DrawingSheet, String> {
        pv_export::dxf::fabrication::build_fabrication_sheet(&self.doc, &self.scene, options)
            .map_err(|e| e.to_string())
    }

    /// 生成用于桌面端实时预览的「当前可见构件正交投影轮廓」矢量 `DrawingSheet`
    pub fn build_visible_projection_preview_sheet(&self) -> Result<DrawingSheet, String> {
        pv_export::dxf::build_visible_projection_sheet(&self.doc, &self.scene)
            .map_err(|e| e.to_string())
    }

    /// 分析当前 3D 设备的筒体环纵焊缝编号、长度与错缝校核报告
    #[must_use]
    pub fn analyze_shell_weld_seams(&self, options: &FabricationDxfOptions) -> ShellWeldSeamReport {
        analyze_shell_weld_seams(&self.doc, &self.scene, options)
    }

}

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

    /// 执行命令并返回结构化结果（供 CLI / MCP / Server 消费，替代对 `status_message` 的文本猜测）
    pub fn dispatch_with_outcome(&mut self, cmd: EngineCommand) -> CommandOutcome {
        self.dispatch(cmd);
        let msg = self.status_message.clone();
        let ok = !(msg.contains("失败")
            || msg.contains("无法")
            || msg.contains("不存在")
            || msg.contains("禁止签发")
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
                    self.status_message = format!("已更新主构件「{name}」，全链坐标与重量已实时刷新");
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
                            "已切换至「智能车间制造看板」：已折叠建模功能区，完工构件呈翠绿色".to_string()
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
                            format!("万管 GPU Instancing 压测已开启：当前实例化渲染 {count} 根换热管")
                        } else {
                            format!("已恢复标准管束密度：{count} 根换热管")
                        };
                    } else {
                        self.status_message = "当前文档不含换热管束（请切至 3E-128.pvdoc 体验万管渲染）".to_string();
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
                    self.status_message = format!("已保存命名检查点「{label}」");
                }
            }
            EngineCommand::RestoreCheckpoint { index } => {
                if let Some(tab) = self.current_mut()
                    && let Some(cp) = tab.doc.checkpoints.get(index).cloned()
                    && let Ok(restored) = serde_json::from_str::<Vec<AssemblyPoint>>(&cp.assemblies_json)
                {
                    tab.push_undo();
                    tab.doc.assemblies = restored;
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!("已恢复至检查点「{}」", cp.label);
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
                    self.status_message = format!("已单独显示子零件：{sub_key}（点击恢复全显可还原）");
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
            EngineCommand::ExportFabricationDxf { path, options } => {
                self.handle_export_fabrication_dxf(path, options);
            }
            EngineCommand::ExportVisibleProjectionDxf { path, encoding } => {
                self.handle_export_visible_projection_dxf(path, encoding);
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
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let plan = LadderPlatformPlanner::batch_generate_tower_platforms(
                        &TowerPlatformBatchConfig {
                            levels,
                            start_elevation_mm,
                            level_spacing_mm: spacing_mm,
                            platform_width_mm: width_mm,
                            ..Default::default()
                        },
                    );
                    let mut new_atts = Vec::with_capacity(plan.platforms.len() + plan.ladders.len());
                    for p in plan.platforms {
                        let id = tab.doc.alloc_id();
                        new_atts.push(Attachment {
                            id,
                            name: p.name,
                            material: "Q235B".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Platform {
                                elevation_mm: p.elevation_mm,
                                start_angle_deg: p.start_angle_deg,
                                sweep_angle_deg: p.sweep_angle_deg,
                                width_mm: p.width_mm,
                                guardrail_height_mm: p.guardrail_height_mm,
                                is_horizontal_vessel: false,
                            },
                            visual: PartVisual::rgb(172, 198, 56),
                            mfg: MfgStatus::default(),
                        });
                    }
                    for l in plan.ladders {
                        let id = tab.doc.alloc_id();
                        new_atts.push(Attachment {
                            id,
                            name: l.name,
                            material: "Q235B".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Ladder {
                                start_elevation_mm: l.start_elevation_mm,
                                end_elevation_mm: l.end_elevation_mm,
                                angle_deg: l.angle_deg,
                                width_mm: l.width_mm,
                                is_spiral: false,
                                has_safety_cage: l.has_safety_cage,
                            },
                            visual: PartVisual::rgb(232, 178, 48),
                            mfg: MfgStatus::default(),
                        });
                    }
                    let added = new_atts.len();
                    if let Some(mc) = tab.doc.find_main_mut(parent_main_id) {
                        mc.attachments.extend(new_atts);
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = format!(
                            "已按 HG/T 21543 批量挂载 {levels} 层塔器平台与交错直梯（共 {added} 件）"
                        );
                    } else {
                        self.status_message = "请先选中一个主筒体再批量生成梯子平台".to_string();
                    }
                }
            }
            EngineCommand::RunStorageTankCalc {
                diameter_mm,
                total_height_mm,
            } => self.handle_run_storage_tank_calc(diameter_mm, total_height_mm),
            EngineCommand::RunSphereTankCalc {
                inner_diameter_mm,
                design_pressure_mpa,
                band_count,
            } => self.handle_run_sphere_tank_calc(
                inner_diameter_mm,
                design_pressure_mpa,
                band_count,
            ),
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
                    self.status_message = format!("已在指定位置之前插入主构件「{name}」，后续构件已自动顺推");
                }
            }
            EngineCommand::MoveMainComponent { node_id, move_up } => {
                if let Some(tab) = self.current_mut() {
                    let loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                        ap.main_chain.iter().position(|m| m.id == node_id).and_then(|idx| {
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
                        self.status_message = format!("已将主构件「{moved_name}」{dir_lbl}一位并重算全链坐标");
                    }
                }
            }
            EngineCommand::DuplicateNode { node_id } => {
                if let Some(tab) = self.current_mut() {
                    let main_loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                        ap.main_chain
                            .iter()
                            .position(|m| m.id == node_id)
                            .map(|mi| (ai, mi, ap.main_chain[mi].clone()))
                    });
                    if let Some((ai, mi, mut cloned)) = main_loc {
                        tab.push_undo();
                        let new_id = tab.doc.alloc_id();
                        cloned.id = new_id;
                        cloned.name = next_unique_node_name(&tab.doc, &cloned.name);
                        for att in &mut cloned.attachments {
                            att.id = tab.doc.alloc_id();
                        }
                        let new_name = cloned.name.clone();
                        if let Some(ap) = tab.doc.assemblies.get_mut(ai) {
                            ap.main_chain.insert(mi + 1, cloned);
                        }
                        tab.doc.dirty = true;
                        tab.selected_node = Some(new_id);
                        tab.rebuild_scene();
                        self.status_message = format!("已复制主构件「{new_name}」并顺接至后方");
                    } else {
                        let att_loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                            ap.main_chain.iter().enumerate().find_map(|(mi, mc)| {
                                mc.attachments
                                    .iter()
                                    .find(|a| a.id == node_id)
                                    .map(|a| (ai, mi, a.clone()))
                            })
                        });
                        if let Some((ai, mi, mut cloned)) = att_loc {
                            tab.push_undo();
                            let new_id = tab.doc.alloc_id();
                            cloned.id = new_id;
                            cloned.name = next_unique_node_name(&tab.doc, &cloned.name);
                            match &mut cloned.kind {
                                AttachmentKind::Nozzle { axial_offset_mm, .. }
                                | AttachmentKind::Saddle { axial_offset_mm, .. }
                                | AttachmentKind::SupportLug { axial_offset_mm, .. }
                                | AttachmentKind::StiffeningRing { axial_offset_mm, .. }
                                | AttachmentKind::NameplateAndGround { axial_offset_mm, .. }
                                | AttachmentKind::LevelGauge { axial_offset_mm, .. }
                                | AttachmentKind::Handhole { axial_offset_mm, .. }
                                | AttachmentKind::InternalBaffleOrPipe { axial_offset_mm, .. }
                                | AttachmentKind::BracketSupport { axial_offset_mm, .. }
                                | AttachmentKind::SafetyReliefDevice { axial_offset_mm, .. }
                                | AttachmentKind::BreatherAndArrestor { axial_offset_mm, .. }
                                | AttachmentKind::DrainAndVentSet { axial_offset_mm, .. } => {
                                    *axial_offset_mm += 300.0;
                                }
                                AttachmentKind::InsulationSupportRing { axial_start_mm, .. }
                                | AttachmentKind::ExternalJacketOrCoil { axial_start_mm, .. }
                                | AttachmentKind::CathodicAnode { axial_start_mm, .. } => {
                                    *axial_start_mm += 300.0;
                                }
                                AttachmentKind::Platform { elevation_mm, .. } => {
                                    *elevation_mm += 1500.0;
                                }
                                _ => {}
                            }
                            let new_name = cloned.name.clone();
                            if let Some(mc) = tab
                                .doc
                                .assemblies
                                .get_mut(ai)
                                .and_then(|ap| ap.main_chain.get_mut(mi))
                            {
                                mc.attachments.push(cloned);
                            }
                            tab.doc.dirty = true;
                            tab.selected_node = Some(new_id);
                            tab.rebuild_scene();
                            self.status_message = format!("已复制附属件「{new_name}」（已自动错位 300mm）");
                        }
                    }
                }
            }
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
            } => {
                if let Some(tab) = self.current_mut() {
                    if nozzles.is_empty() {
                        self.status_message = "批量管口列表为空，未添加管口".to_string();
                    } else if tab.doc.find_main(parent_main_id).is_some() {
                        tab.push_undo();
                        let palette = [
                            (46, 198, 92),
                            (228, 134, 52),
                            (68, 198, 214),
                            (172, 102, 224),
                            (218, 86, 86),
                            (168, 212, 42),
                        ];
                        let mut added_atts = Vec::with_capacity(nozzles.len());
                        for (i, nz) in nozzles.into_iter().enumerate() {
                            let id = tab.doc.alloc_id();
                            let (r, g, b) = palette[i % palette.len()];
                            let mat_density =
                                lookup_gb150_material(&nz.material, nz.wall_thickness_mm, 20.0)
                                    .density_kg_m3;
                            added_atts.push(Attachment {
                                id,
                                name: nz.name,
                                material: nz.material,
                                density_kg_m3: mat_density,
                                kind: AttachmentKind::Nozzle {
                                    dn_mm: nz.dn_mm,
                                    projection_mm: nz.projection_mm,
                                    wall_thickness_mm: nz.wall_thickness_mm,
                                    axial_offset_mm: nz.axial_offset_mm,
                                    angle_deg: nz.angle_deg,
                                    has_repad: nz.has_repad,
                                    pn_mpa: nz.pn_mpa,
                                    is_manhole: nz.is_manhole,
                                    flange_spec: nz.flange_spec,
                                },
                                visual: PartVisual::rgb(r, g, b),
                                mfg: MfgStatus::default(),
                            });
                        }
                        let count = added_atts.len();
                        if let Some(mc) = tab.doc.find_main_mut(parent_main_id) {
                            mc.attachments.extend(added_atts);
                        }
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = format!("已一次性批量挂载 {count} 个工艺管口并完成干涉检查");
                    } else {
                        self.status_message = "请先选中一个主构件后再批量导入管口".to_string();
                    }
                }
            }
            EngineCommand::ApplyNozzleSchedule { rows } => {
                if let Some(tab) = self.current_mut() {
                    if rows.is_empty() {
                        self.status_message = "管口表为空，未执行回写".to_string();
                    } else {
                        // 先在克隆上试算：确认无拒绝/无未匹配且确有变更后，
                        // 才对真文档应用并推撤销栈。
                        // （push_undo 快照的是调用时的文档，若先改后推，撤销将退化为空操作）
                        let mut probe = tab.doc.clone();
                        let outcome =
                            nozzle_schedule::apply_nozzle_schedule(&mut probe, &rows);
                        if !outcome.rejected.is_empty() || !outcome.unmatched.is_empty() {
                            // 真文档未被触碰，不推撤销栈
                            self.status_message = outcome.summary();
                        } else if outcome.updated.is_empty() {
                            self.status_message =
                                "管口表回写完成：所有指定参数与模型一致，无变更".to_string();
                        } else {
                            tab.push_undo();
                            let applied =
                                nozzle_schedule::apply_nozzle_schedule(&mut tab.doc, &rows);
                            debug_assert_eq!(
                                applied.updated,
                                outcome.updated,
                                "试算与实盘结果必须一致"
                            );
                            tab.rebuild_scene();
                            self.status_message = applied.summary();
                        }
                    }
                }
            }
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
                    self.status_message = format!("已更新「{tag}」技术特性表并同步重算三态重量与划类");
                }
            }
            EngineCommand::UpdateMaterialPreset { preset } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let summary = format!(
                        "壳体 {} / 接管 {} / 锻件 {} / 支座 {}",
                        preset.shell_plate, preset.nozzle_pipe, preset.flange_forging, preset.support_steel
                    );
                    tab.doc.meta.material_preset = preset;
                    tab.doc.dirty = true;
                    self.status_message = format!("已更新设备主材预设（{summary}），后续新建元件将自动继承");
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
                    if saved_undo.len() >= 64 {
                        let _ = saved_undo.pop_front();
                    }
                    saved_undo.push_back(pre_doc);
                    tab.undo_stack = saved_undo;
                    tab.redo_stack.clear();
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
            EngineCommand::InsertReusableComponent { item, parent_main_id } => {
                if let Some(tab) = self.current_mut() {
                    match item.payload {
                        pv_model::ReusableComponentPayload::Main {
                            name,
                            material,
                            density_kg_m3,
                            kind,
                            visual,
                            clad,
                            design_cond,
                        } => {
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
                            let density = if density_kg_m3 > 0.0 {
                                density_kg_m3
                            } else {
                                7850.0
                            };
                            // 优先插入当前选中节点所在的装配点，未选中则顺接至首个装配点
                            let target_ap_idx = tab
                                .selected_node
                                .and_then(|sel| {
                                    tab.doc.assemblies.iter().position(|ap| {
                                        ap.main_chain.iter().any(|m| {
                                            m.id == sel
                                                || m.attachments.iter().any(|a| a.id == sel)
                                        })
                                    })
                                })
                                .unwrap_or(0);
                            if let Some(ap) = tab.doc.assemblies.get_mut(target_ap_idx) {
                                ap.main_chain.push(MainComponent {
                                    id,
                                    name: name.clone(),
                                    material,
                                    density_kg_m3: density,
                                    kind,
                                    visual,
                                    mfg: MfgStatus::default(),
                                    attachments: Vec::new(),
                                });
                            }
                            if let Some(c) = clad {
                                tab.doc.set_clad(id, &c);
                            }
                            if let Some(dc) = design_cond {
                                tab.doc.set_design_cond(id, &dc);
                            }
                            tab.doc.dirty = true;
                            tab.selected_node = Some(id);
                            tab.rebuild_scene();
                            self.status_message = format!(
                                "已从企业复用库插入主构件「{name}」（编码 {}）",
                                item.code
                            );
                        }
                        pv_model::ReusableComponentPayload::Attachment {
                            name,
                            material,
                            density_kg_m3,
                            kind,
                            visual,
                            platform_spec,
                        } => {
                            let resolved_parent = parent_main_id
                                .filter(|pid| tab.doc.find_main(*pid).is_some())
                                .or_else(|| {
                                    tab.selected_node
                                        .filter(|sid| tab.doc.find_main(*sid).is_some())
                                })
                                .or_else(|| {
                                    tab.doc.assemblies.first().and_then(|a| {
                                        a.main_chain
                                            .iter()
                                            .find(|m| {
                                                matches!(
                                                    m.kind,
                                                    MainComponentKind::Cylinder { .. }
                                                )
                                            })
                                            .or_else(|| a.main_chain.first())
                                            .map(|m| m.id)
                                    })
                                });
                            if let Some(pid) = resolved_parent {
                                tab.push_undo();
                                let id = tab.doc.alloc_id();
                                let density = if density_kg_m3 > 0.0 {
                                    density_kg_m3
                                } else {
                                    7850.0
                                };
                                if let Some(mc) = tab.doc.find_main_mut(pid) {
                                    mc.attachments.push(Attachment {
                                        id,
                                        name: name.clone(),
                                        material,
                                        density_kg_m3: density,
                                        kind,
                                        visual,
                                        mfg: MfgStatus::default(),
                                    });
                                }
                                if let Some(ps) = platform_spec {
                                    tab.doc.set_platform_spec(id, &ps);
                                }
                                tab.doc.dirty = true;
                                tab.selected_node = Some(id);
                                tab.rebuild_scene();
                                self.status_message = format!(
                                    "已从企业复用库挂载附属件「{name}」（编码 {}）",
                                    item.code
                                );
                            } else {
                                self.status_message =
                                    "当前设备无可用主构件，请先添加筒体后再插入附属件".to_string();
                            }
                        }
                    }
                }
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
                        self.status_message = format!("已将「{name}」材料更新为 {material}（ρ={density_kg_m3:.0}）");
                    }
                }
            }
            EngineCommand::ApplyMaterialToAllShells {
                material,
                density_kg_m3,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut count = 0_usize;
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            if matches!(
                                mc.kind,
                                MainComponentKind::Cylinder { .. }
                                    | MainComponentKind::EllipticalHead { .. }
                                    | MainComponentKind::SphericalDishedHead { .. }
                                    | MainComponentKind::Cone { .. }
                                    | MainComponentKind::SphereShell { .. }
                                    | MainComponentKind::ExpansionJoint { .. }
                            ) {
                                mc.material = material.clone();
                                mc.density_kg_m3 = density_kg_m3;
                                count += 1;
                            }
                        }
                    }
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!("已将全机 {count} 件主承压壳体统一换材为 {material}（ρ={density_kg_m3:.0}）");
                }
            }
            EngineCommand::LoadReferenceMesh { path, scale } => {
                let p = std::path::Path::new(&path);
                match pv_geom::load_reference_mesh_file(p) {
                    Ok(raw_mesh) => {
                        let tri_cnt = raw_mesh.indices.len() / 3;
                        let name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("参考底模")
                            .to_string();
                        if let Some(tab) = self.current_mut() {
                            let had_valid_aabb = tab.scene.total_aabb.is_valid();
                            tab.reference_meshes.push(ReferenceMeshLayer {
                                name: name.clone(),
                                source_path: path.clone(),
                                raw_mesh,
                                scale,
                                offset_mm: [0.0, 0.0, 0.0],
                                visible: true,
                                alpha: 135,
                            });
                            tab.rebuild_scene();
                            if !had_valid_aabb {
                                let aabb = tab.scene.total_aabb;
                                tab.viewport.camera.fit_aabb(&aabb);
                            }
                            self.status_message = format!(
                                "已叠加只读参考底模「{name}」（{tri_cnt} 三角面，比例 {scale}×，不计入设备重量与 BOM）"
                            );
                        }
                    }
                    Err(err) => {
                        self.status_message = format!("加载参考底模失败：{err}");
                    }
                }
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

/// 生成防重名的递增节点名称（例如：`筒体1` → `筒体2`，`N1` → `N2`，`鞍座` → `鞍座2`）
fn next_unique_node_name(doc: &PvDocument, current: &str) -> String {
    let mut existing = std::collections::HashSet::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            existing.insert(mc.name.as_str());
            for att in &mc.attachments {
                existing.insert(att.name.as_str());
            }
        }
    }
    let trimmed = current.trim();
    let prefix = trimmed.trim_end_matches(|c: char| c.is_ascii_digit());
    if !prefix.is_empty() && !prefix.contains('×') {
        let start_idx: u32 = trimmed[prefix.len()..].parse::<u32>().unwrap_or(1) + 1;
        let mut idx = start_idx;
        loop {
            let cand = format!("{prefix}{idx}");
            if !existing.contains(cand.as_str()) {
                return cand;
            }
            idx += 1;
        }
    }
    let mut idx = 2_u32;
    loop {
        let cand = format!("{trimmed}#{idx}");
        if !existing.contains(cand.as_str()) {
            return cand;
        }
        idx += 1;
    }
}


#[cfg(test)]
mod tests;
