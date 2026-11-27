//! 单个打开文档会话 (`DocumentTab`) 与只读参考底模图层 (`ReferenceMeshLayer`)
//!
//! 承载单标签页的 `PvDocument`、增量几何缓存 `GeometryCache`、3D 场景缓存、
//! 报价缓存、独立 Undo/Redo 栈及工程校核/图纸预览快捷方法。

#![allow(clippy::collapsible_if)]

use pv_calc::{
    DocumentValidator, LiquidLevelResult, MediumHazardGroup, MediumPhase, PressureTestEngine,
    PressureTestResult, StrengthCalcReport, StrengthReportEngine, Tsg21ClassificationResult,
    Tsg21Classifier, ValidationIssue, build_document_lining_card, document_max_level_mm,
    evaluate_document_lining_area, liquid_level_for_document, lookup_gb150_material,
};
use pv_export::dxf::sheet::DrawingSheet;
use pv_export::{
    DxfExportOptions, ExportBomTable, ExportTechSummary, FabricationDxfOptions,
    ShellWeldSeamReport, analyze_shell_weld_seams,
};
use pv_fab_quote::{FabQuoteError, PricingProfile, QuoteEngine, QuoteReport};
use pv_kernel::{EvaluatedScene, GeometryCache, evaluate_document_cached};
use pv_lining::{LiningFabricationCard, VesselLiningAreaSummary};
use pv_model::{MainComponentKind, NodeId, PvDocument};
use pv_viewport::ViewportState;
use std::collections::VecDeque;
use std::sync::Arc;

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
    pub(crate) undo_stack: VecDeque<Arc<PvDocument>>,
    /// 重做栈
    pub(crate) redo_stack: VecDeque<Arc<PvDocument>>,
}

pub(crate) fn normalize_doc_path_key(path: &str) -> String {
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
    pub(crate) fn push_undo(&mut self) {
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

    /// 生成用于桌面端实时预览的全部独立部件图 `(图号, 名称, 矢量图纸)` 列表
    #[must_use]
    pub fn build_part_drawing_preview_sheets(&self) -> Vec<(String, String, Arc<DrawingSheet>)> {
        pv_export::collect_part_drawings(&self.doc, &self.scene)
            .into_iter()
            .map(|e| (e.part_no, e.title, Arc::new(e.sheet)))
            .collect()
    }

    /// 分析当前 3D 设备的筒体环纵焊缝编号、长度与错缝校核报告
    #[must_use]
    pub fn analyze_shell_weld_seams(&self, options: &FabricationDxfOptions) -> ShellWeldSeamReport {
        analyze_shell_weld_seams(&self.doc, &self.scene, options)
    }

}
