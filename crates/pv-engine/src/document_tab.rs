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
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DOCUMENT_TAB_UID: AtomicU64 = AtomicU64::new(1);

fn next_document_tab_uid() -> u64 {
    NEXT_DOCUMENT_TAB_UID.fetch_add(1, Ordering::Relaxed)
}

/// 外部导入（如 SolidCraft `.sc`）解码后的高保真 B-Rep 零件渲染与物性记录
#[derive(Debug, Clone)]
pub struct ImportedBrepPart {
    /// 离散后的精确三维网格与特征硬边
    pub mesh: pv_geom::CadMesh,
    /// 精确 B-Rep 积分得到的物理属性
    pub props: pv_geom::PhysicalProps,
    /// 节点类型显示标签
    pub type_label: String,
    /// 规格简述
    pub spec: String,
    /// 是否为主壳体/主封头（支持 X-Ray 透视）
    pub is_shell: bool,
    /// 爆炸视图单位飞散方向 `[dx, dy, dz]`
    pub explode_dir: [f32; 3],
}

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
    /// 标签页全局单调递增标识（避免关闭/替换标签页后同索引 + 同修订号引发 UI 缓存碰撞）
    pub tab_uid: u64,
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
    /// 外部只读参考底模叠加层（不进入 PvDocument/BOM/强度计算；Arc 共享，后台快照零深拷贝）
    pub reference_meshes: Arc<Vec<ReferenceMeshLayer>>,
    /// 外部高保真 B-Rep 工程包（如 `.sc`）解码缓存，非空时优先直出精确网格并保留完整树/视口交互（Arc 共享，后台快照零深拷贝）
    pub imported_brep_parts: Arc<HashMap<NodeId, ImportedBrepPart>>,
    /// SEC-27：最近一次 SW6-2011 计算书核对单（随文档标签隔离，供图样附件与特检院提资复用）
    pub last_sw6_sheet: Option<pv_calc::sw6_bridge::CrossCheckSheet>,
    /// 构件节点级增量几何缓存（局部编辑时跳过未变更壳体与万管管束重建）
    geom_cache: GeometryCache,
    /// 撤销栈（Arc 共享快照 + VecDeque O(1) 淘汰，Undo/Redo 零深拷贝交换）
    pub(crate) undo_stack: VecDeque<Arc<PvDocument>>,
    /// 重做栈
    pub(crate) redo_stack: VecDeque<Arc<PvDocument>>,
    /// 建模操作步骤流水（与 `undo_stack` 严格等长同步）
    pub(crate) undo_labels: VecDeque<crate::history::OperationHistoryEntry>,
    /// 已撤销步骤标签（与 `redo_stack` 严格等长同步）
    pub(crate) redo_labels: VecDeque<crate::history::OperationHistoryEntry>,
    /// 单文档递增步骤序号生成器
    history_seq_next: u64,
    /// 实际执行了 `push_undo` 入栈的次数（区分滑动合并或只读命令）
    pub(crate) undo_push_epoch: u64,
    /// CoW 批量事务 staged 期间的场景重建挂起计数（>0 时 `rebuild_scene` 直接返回）
    rebuild_suspend: u32,
    /// 滑块微调撤销合并（Coalescing）状态：`(key, 窗口起点, 窗口毫秒)`；
    /// 窗口起点为 `None` 表示已武装待首次入栈
    pub(crate) undo_coalesce: Option<(String, Option<std::time::Instant>, u64)>,
    /// 撤销栈触顶淘汰标记：push_undo 因 64 步上限丢弃最早撤销步时置位，
    /// 由 `PvEngine::try_dispatch` 统一转成用户可见状态栏提示后复位
    pub(crate) undo_cap_dropped: bool,
    /// 参考底模图层状态指纹（避免 `GeometryCache` 命中稳态 revision 时遗漏底模位姿/显隐变化）
    last_ref_mesh_sig: u64,
    /// 已变换并包装为 `SharedMesh` 的参考底模缓存（底模未变时 `rebuild_scene` 零拷贝复用）
    cached_ref_parts: Vec<pv_kernel::RenderPart>,
}

pub(crate) fn normalize_doc_path_key(path: &str) -> String {
    let trimmed = path.trim();
    std::fs::canonicalize(trimmed)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| trimmed.to_string())
}

fn compute_reference_mesh_signature(layers: &[ReferenceMeshLayer]) -> u64 {
    use std::hash::{Hash, Hasher};
    if layers.is_empty() {
        return 0;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    layers.len().hash(&mut hasher);
    for layer in layers {
        layer.name.hash(&mut hasher);
        layer.source_path.hash(&mut hasher);
        layer.scale.to_bits().hash(&mut hasher);
        for v in layer.offset_mm {
            v.to_bits().hash(&mut hasher);
        }
        layer.visible.hash(&mut hasher);
        layer.alpha.hash(&mut hasher);
        layer.raw_mesh.vertices.len().hash(&mut hasher);
        layer.raw_mesh.indices.len().hash(&mut hasher);
    }
    hasher.finish() | 1
}

/// 将已求值 3D 场景中的全部主构件与附属件物理属性回写至 `PvDocument` 计算快照（供 `pv-calc` 等下游单一真源消费）
fn sync_computed_snapshots_from_scene(doc: &mut PvDocument, scene: &EvaluatedScene) {
    let snap_pairs: Vec<(NodeId, pv_model::ComponentComputedSnapshot)> = doc
        .assemblies
        .iter()
        .flat_map(|ap| ap.main_chain.iter())
        .flat_map(|mc| std::iter::once(mc.id).chain(mc.attachments.iter().map(|att| att.id)))
        .filter_map(|id| {
            scene.props_by_id.get(&id).map(|p| {
                (
                    id,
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
        doc.set_computed_snapshot(id, &snap);
    }
}

impl DocumentTab {
    /// 从 `PvDocument` 创建并求值文档标签页
    #[must_use]
    pub fn from_document(mut doc: PvDocument) -> Self {
        let mut geom_cache = GeometryCache::default();
        let evaluated = evaluate_document_cached(&doc, &mut geom_cache);
        sync_computed_snapshots_from_scene(&mut doc, &evaluated);
        let scene = Arc::new(evaluated);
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
            tab_uid: next_document_tab_uid(),
            doc,
            source_path: None,
            scene,
            viewport,
            selected_node: first_node,
            pricing_profile: PricingProfile::default(),
            quote_cache: None,
            reference_meshes: Arc::new(Vec::new()),
            imported_brep_parts: Arc::new(HashMap::new()),
            last_sw6_sheet: None,
            geom_cache,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            undo_labels: VecDeque::new(),
            redo_labels: VecDeque::new(),
            history_seq_next: 1,
            undo_push_epoch: 0,
            rebuild_suspend: 0,
            undo_coalesce: None,
            undo_cap_dropped: false,
            last_ref_mesh_sig: 0,
            cached_ref_parts: Vec::new(),
        }
    }

    /// 以当前程序标准快照构造标签页（新建工程 / 打开预设 / 向导建模专用：
    /// 写入标准目录与公式锁定指纹；磁盘加载走 `from_document`，原样保留
    /// 工程既有快照，不擅自重算改数）
    #[must_use]
    pub fn from_document_with_current_snapshot(doc: PvDocument) -> Self {
        let mut tab = Self::from_document(doc);
        if tab.doc.standard_snapshot.is_none() {
            tab.doc.standard_snapshot =
                Some(pv_model::standard_snapshot::StandardSnapshotLock::capture_current(true));
        }
        tab
    }

    /// 构造后台求值/导出专用轻量不可变快照（第 2C-B 批返修：显式剥离编辑态字段）
    ///
    /// 参考底模、导入 B-Rep 网格容器、3D 场景与报价缓存均以 `Arc` 引用计数
    /// 共享，快照构造仅提升引用计数零深拷贝；文档本体为参数级数据按需克隆。
    /// 导出与后台求值全程只消费 `doc` / `scene` / `pricing_profile` /
    /// `selected_node` 等参数级字段，从不读取视口状态、节点级增量几何缓存
    /// （`geom_cache`）、参考底模渲染缓存（`cached_ref_parts`）与撤销/重做
    /// 历史，故这些字段一律置默认值——既杜绝 UI 主线程派发时的无谓深拷贝，
    /// 也避免快照在后台线程白带整份编辑历史。
    #[must_use]
    pub fn background_snapshot(&self) -> Self {
        Self {
            tab_uid: self.tab_uid,
            doc: self.doc.clone(),
            source_path: self.source_path.clone(),
            scene: Arc::clone(&self.scene),
            viewport: ViewportState::default(),
            selected_node: self.selected_node,
            pricing_profile: self.pricing_profile.clone(),
            quote_cache: self.quote_cache.clone(),
            reference_meshes: Arc::clone(&self.reference_meshes),
            imported_brep_parts: Arc::clone(&self.imported_brep_parts),
            last_sw6_sheet: self.last_sw6_sheet.clone(),
            geom_cache: GeometryCache::default(),
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            undo_labels: VecDeque::new(),
            redo_labels: VecDeque::new(),
            history_seq_next: 1,
            undo_push_epoch: 0,
            rebuild_suspend: 0,
            undo_coalesce: None,
            undo_cap_dropped: false,
            last_ref_mesh_sig: 0,
            cached_ref_parts: Vec::new(),
        }
    }

    /// Attach imported GHPV shape slots to their document nodes as read-only mesh geometry.
    pub fn attach_ghpv_geometry(
        &mut self,
        geometry: pv_storage::GhpvImportGeometry,
    ) -> Result<usize, String> {
        let slots = pv_kernel::decode_ghpv_brep_v4(&geometry.brep_payload)?;
        if slots.len() != geometry.shape_count as usize {
            return Err(format!(
                "GHPV 槽位数量不匹配，声明 {} 个，实际读取 {} 个",
                geometry.shape_count,
                slots.len()
            ));
        }

        let mut aggregates: HashMap<NodeId, (pv_geom::CadMesh, pv_geom::PhysicalProps)> =
            HashMap::new();
        for slot in slots {
            let node_id = geometry
                .slot_nodes
                .get(&slot.slot)
                .copied()
                .ok_or_else(|| format!("GHPV shapeSlot {} 未映射到构件节点", slot.slot))?;
            let (mesh, props) = aggregates.entry(node_id).or_default();
            let vertex_offset = u32::try_from(mesh.vertices.len())
                .map_err(|_| "导入几何顶点数量超出 32 位索引范围".to_string())?;
            mesh.vertices.extend_from_slice(&slot.mesh.vertices);
            for index in &slot.mesh.indices {
                mesh.indices.push(
                    vertex_offset
                        .checked_add(*index)
                        .ok_or_else(|| "导入几何索引超出 32 位范围".to_string())?,
                );
            }
            mesh.edge_positions
                .extend_from_slice(&slot.mesh.edge_positions);
            let previous_volume = props.solid_volume_m3;
            let combined_volume = previous_volume + slot.props.solid_volume_m3;
            if combined_volume > 0.0 {
                for axis in 0..3 {
                    props.cg_world_mm[axis] = (props.cg_world_mm[axis] * previous_volume
                        + slot.props.cg_world_mm[axis] * slot.props.solid_volume_m3)
                        / combined_volume;
                }
            }
            props.solid_volume_m3 = combined_volume;
            props.outer_area_m2 += slot.props.outer_area_m2;
        }

        let mut node_metadata = HashMap::new();
        for assembly in &self.doc.assemblies {
            for component in &assembly.main_chain {
                node_metadata.insert(
                    component.id,
                    (
                        component.name.clone(),
                        component.material.clone(),
                        component.density_kg_m3,
                        true,
                    ),
                );
                for attachment in &component.attachments {
                    node_metadata.insert(
                        attachment.id,
                        (
                            attachment.name.clone(),
                            attachment.material.clone(),
                            attachment.density_kg_m3,
                            false,
                        ),
                    );
                }
            }
        }

        let mut all_mesh_bounds = pv_geom::Aabb::empty();
        for (mesh, _) in aggregates.values() {
            all_mesh_bounds.union(&mesh.compute_aabb());
        }
        let assembly_center = all_mesh_bounds.center();
        let mut imported_parts = HashMap::with_capacity(aggregates.len());
        for (node_id, (mesh, mut props)) in aggregates {
            let Some((name, material, density, is_shell)) = node_metadata.get(&node_id) else {
                return Err(format!("GHPV shapeSlot 对应的节点 {node_id} 不在装配树中"));
            };
            props.weight_kg = props.solid_volume_m3 * density;
            let bounds = mesh.compute_aabb();
            let offset = bounds.center() - assembly_center;
            let length = offset.length();
            let explode_dir = if length > 1.0 && length.is_finite() {
                [offset.x / length, offset.y / length, offset.z / length]
            } else {
                [0.0, 0.0, 1.0]
            };
            imported_parts.insert(
                node_id,
                ImportedBrepPart {
                    mesh,
                    props,
                    type_label: "导入几何".to_string(),
                    spec: format!("{name} | {material} | {:.1} kg", props.weight_kg),
                    is_shell: *is_shell,
                    explode_dir,
                },
            );
        }
        let count = imported_parts.len();
        self.imported_brep_parts = Arc::new(imported_parts);
        self.rebuild_scene();
        self.viewport.camera.fit_aabb(&self.scene.total_aabb);
        Ok(count)
    }

    /// 从 SolidCraft `.sc` 解析结果构造可交互三维设备文档标签页
    #[cfg(feature = "solidcore-brep")]
    #[must_use]
    pub fn from_solidcraft_import(
        import: pv_kernel::brep::solidcraft::SolidcraftImport,
        source_path: String,
    ) -> Self {
        use pv_geom::Aabb;
        use pv_model::{
            AssemblyPoint, Attachment, AttachmentKind, CustomPartShape, LiningSpec, MainComponent,
            MfgStatus, Orientation, PartVisual, ProjectMeta, WorkMode,
        };

        let meta = ProjectMeta {
            equipment_tag: import.title.clone(),
            equipment_name: import.title.clone(),
            ..Default::default()
        };
        let mut doc = PvDocument {
            schema_version: 1,
            title: import.title.clone(),
            dirty: false,
            work_mode: WorkMode::Design,
            meta,
            lining: LiningSpec::default(),
            assemblies: Vec::new(),
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 1,
            standard_snapshot: None,
        };

        let mut overall_aabb = Aabb::empty();
        for pt in &import.parts {
            overall_aabb.union(&pt.mesh.compute_aabb());
        }
        let global_center = overall_aabb.center();
        let calc_explode_dir = |mesh: &pv_geom::CadMesh| -> [f32; 3] {
            let d = mesh.compute_aabb().center() - global_center;
            let len = d.length();
            if len > 1.0 && len.is_finite() {
                [d.x / len, d.y / len, d.z / len]
            } else {
                [0.0, 0.0, 1.0]
            }
        };

        let mut imported_brep_parts = HashMap::with_capacity(import.parts.len());
        let ap_id = doc.alloc_id();

        if import.parts.is_empty() {
            let main_id = doc.alloc_id();
            doc.assemblies.push(AssemblyPoint {
                id: ap_id,
                name: "外部 CAD 装配体".to_string(),
                origin_mm: [0.0; 3],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: main_id,
                    name: import.title,
                    material: "Steel".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: 1000.0,
                        thickness_mm: 12.0,
                        length_mm: 1000.0,
                    },
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                    attachments: Vec::new(),
                }],
            });
        } else {
            let main_idx = import.parts.iter().position(|p| p.is_shell).unwrap_or(0);
            let main_pt = &import.parts[main_idx];
            let main_ab = main_pt.mesh.compute_aabb();
            let main_dx = f64::from((main_ab.max[0] - main_ab.min[0]).abs().max(100.0));
            let main_dy = f64::from((main_ab.max[1] - main_ab.min[1]).abs().max(100.0));
            let main_dz = f64::from((main_ab.max[2] - main_ab.min[2]).abs().max(100.0));
            let main_id = doc.alloc_id();
            let main_vis = PartVisual {
                r: main_pt.color_rgb[0],
                g: main_pt.color_rgb[1],
                b: main_pt.color_rgb[2],
                alpha: main_pt.alpha,
                visible: true,
            };
            imported_brep_parts.insert(
                main_id,
                ImportedBrepPart {
                    mesh: main_pt.mesh.clone(),
                    props: main_pt.props,
                    type_label: "外部 CAD 主实体".to_string(),
                    spec: format!(
                        "{} | {:.1} kg ({} 面)",
                        main_pt.material,
                        main_pt.props.weight_kg,
                        main_pt.mesh.indices.len() / 3
                    ),
                    is_shell: main_pt.is_shell,
                    explode_dir: calc_explode_dir(&main_pt.mesh),
                },
            );

            let mut attachments = Vec::with_capacity(import.parts.len().saturating_sub(1));
            for (idx, pt) in import.parts.iter().enumerate() {
                if idx == main_idx {
                    continue;
                }
                let att_id = doc.alloc_id();
                let ab = pt.mesh.compute_aabb();
                let lx = f64::from((ab.max[0] - ab.min[0]).abs().max(10.0));
                let ly = f64::from((ab.max[1] - ab.min[1]).abs().max(10.0));
                let lz = f64::from((ab.max[2] - ab.min[2]).abs().max(10.0));
                imported_brep_parts.insert(
                    att_id,
                    ImportedBrepPart {
                        mesh: pt.mesh.clone(),
                        props: pt.props,
                        type_label: "外部 CAD 零件".to_string(),
                        spec: format!(
                            "{} | {:.1} kg ({} 面)",
                            pt.material,
                            pt.props.weight_kg,
                            pt.mesh.indices.len() / 3
                        ),
                        is_shell: pt.is_shell,
                        explode_dir: calc_explode_dir(&pt.mesh),
                    },
                );
                attachments.push(Attachment {
                    id: att_id,
                    name: pt.name.clone(),
                    kind: AttachmentKind::CustomPart {
                        part_no: pt.name.clone(),
                        shape: CustomPartShape::Box {
                            length_mm: lx,
                            width_mm: ly,
                            height_mm: lz,
                        },
                        axial_offset_mm: 0.0,
                        angle_deg: 0.0,
                        radial_offset_mm: 0.0,
                        rot_deg: [0.0; 3],
                        override_weight_kg: Some(pt.props.weight_kg),
                        is_purchased: false,
                        remark: format!("外部 CAD B-Rep 导入（原单位 {}）", import.units),
                    },
                    material: pt.material.clone(),
                    density_kg_m3: pt.density_kg_m3,
                    visual: PartVisual {
                        r: pt.color_rgb[0],
                        g: pt.color_rgb[1],
                        b: pt.color_rgb[2],
                        alpha: pt.alpha,
                        visible: true,
                    },
                    mfg: MfgStatus::default(),
                });
            }

            doc.assemblies.push(AssemblyPoint {
                id: ap_id,
                name: "外部 CAD 装配体".to_string(),
                origin_mm: [0.0; 3],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: main_id,
                    name: main_pt.name.clone(),
                    material: main_pt.material.clone(),
                    density_kg_m3: main_pt.density_kg_m3,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: main_dx.max(main_dy),
                        thickness_mm: 12.0,
                        length_mm: main_dz,
                    },
                    visual: main_vis,
                    mfg: MfgStatus::default(),
                    attachments,
                }],
            });
        }

        let first_node = doc
            .assemblies
            .first()
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id);
        let mut tab = Self {
            tab_uid: next_document_tab_uid(),
            doc,
            source_path: Some(source_path),
            scene: Arc::new(EvaluatedScene::default()),
            viewport: ViewportState::default(),
            selected_node: first_node,
            pricing_profile: PricingProfile::default(),
            quote_cache: None,
            reference_meshes: Arc::new(Vec::new()),
            imported_brep_parts: Arc::new(imported_brep_parts),
            last_sw6_sheet: None,
            geom_cache: GeometryCache::default(),
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            undo_labels: VecDeque::new(),
            redo_labels: VecDeque::new(),
            history_seq_next: 1,
            undo_push_epoch: 0,
            rebuild_suspend: 0,
            undo_coalesce: None,
            undo_cap_dropped: false,
            last_ref_mesh_sig: 0,
            cached_ref_parts: Vec::new(),
        };
        tab.rebuild_scene();
        tab.viewport.camera.fit_aabb(&tab.scene.total_aabb);
        tab
    }

    /// 按节点粒度混合求值：未编辑的导入 B-Rep 节点直出精确 B-Rep 网格，已编辑或新增节点走参数化求值
    fn evaluate_hybrid_brep_scene(&mut self) -> EvaluatedScene {
        let mut scene = evaluate_document_cached(&self.doc, &mut self.geom_cache);
        let brep_ids: std::collections::HashSet<NodeId> =
            self.imported_brep_parts.keys().copied().collect();

        scene.parts.retain(|p| !brep_ids.contains(&p.node_id));
        scene
            .instanced_batches
            .retain(|b| !brep_ids.contains(&b.node_id));

        for ap in &self.doc.assemblies {
            for mc in &ap.main_chain {
                if let Some(data) = self.imported_brep_parts.get(&mc.id) {
                    let explode_offset = [
                        data.explode_dir[0] * 350.0,
                        data.explode_dir[1] * 350.0,
                        data.explode_dir[2] * 350.0,
                    ];
                    let rp = pv_kernel::build_imported_brep_render_part(
                        mc.id,
                        mc.name.clone(),
                        data.type_label.clone(),
                        data.spec.clone(),
                        data.is_shell,
                        mc.visual,
                        mc.mfg.stage,
                        explode_offset,
                        data.mesh.clone(),
                        data.props,
                    );
                    scene.props_by_id.insert(mc.id, data.props);
                    scene.parts.push(rp);
                }
                for att in &mc.attachments {
                    if let Some(data) = self.imported_brep_parts.get(&att.id) {
                        let explode_offset = [
                            data.explode_dir[0] * 350.0,
                            data.explode_dir[1] * 350.0,
                            data.explode_dir[2] * 350.0,
                        ];
                        let rp = pv_kernel::build_imported_brep_render_part(
                            att.id,
                            att.name.clone(),
                            data.type_label.clone(),
                            data.spec.clone(),
                            data.is_shell,
                            att.visual,
                            att.mfg.stage,
                            explode_offset,
                            data.mesh.clone(),
                            data.props,
                        );
                        scene.props_by_id.insert(att.id, data.props);
                        scene.parts.push(rp);
                    }
                }
            }
        }

        // 重新按合并后的节点汇总整机物理指标与 AABB
        let mut total_aabb = pv_geom::Aabb::empty();
        let mut tri_count = 0_usize;
        for rp in &scene.parts {
            total_aabb.union(&rp.aabb);
            tri_count += rp.mesh.indices.len() / 3;
        }
        let mut dry_weight = 0.0_f64;
        let mut total_outer = 0.0_f64;
        let mut total_inner = 0.0_f64;
        let mut total_vol = 0.0_f64;
        let mut weighted_cg = [0.0_f64; 3];
        for ap in &self.doc.assemblies {
            for mc in &ap.main_chain {
                if let Some(p) = scene.props_by_id.get(&mc.id) {
                    dry_weight += p.weight_kg;
                    total_outer += p.outer_area_m2;
                    total_inner += p.inner_area_m2;
                    total_vol += p.internal_volume_m3;
                    for i in 0..3 {
                        weighted_cg[i] += p.cg_world_mm[i] * p.weight_kg;
                    }
                }
                for att in &mc.attachments {
                    if let Some(p) = scene.props_by_id.get(&att.id) {
                        dry_weight += p.weight_kg;
                        total_outer += p.outer_area_m2;
                        total_inner += p.inner_area_m2;
                        total_vol += p.internal_volume_m3;
                        for i in 0..3 {
                            weighted_cg[i] += p.cg_world_mm[i] * p.weight_kg;
                        }
                    }
                }
            }
        }
        scene.total_aabb = total_aabb;
        scene.summary.triangle_count = tri_count;
        scene.summary.dry_weight_kg = dry_weight;
        scene.summary.operating_weight_kg = dry_weight;
        scene.summary.hydro_test_weight_kg = dry_weight;
        scene.summary.total_outer_area_m2 = total_outer;
        scene.summary.total_inner_area_m2 = total_inner;
        scene.summary.total_internal_vol_m3 = total_vol;
        if dry_weight > 1e-6 {
            scene.summary.cg_world_mm = [
                weighted_cg[0] / dry_weight,
                weighted_cg[1] / dry_weight,
                weighted_cg[2] / dry_weight,
            ];
        }
        scene
    }

    /// CoW 批量事务 staged 期间挂起场景重建（`resume_rebuild` 前所有调用直接返回）
    pub(crate) fn suspend_rebuild(&mut self) {
        self.rebuild_suspend = self.rebuild_suspend.saturating_add(1);
    }

    /// 恢复场景重建
    pub(crate) fn resume_rebuild(&mut self) {
        self.rebuild_suspend = self.rebuild_suspend.saturating_sub(1);
    }

    /// 重新求值几何与重量统计（使用节点级增量缓存，同时令旧报价缓存失效并重新叠加只读参考底模）
    pub fn rebuild_scene(&mut self) {
        if self.rebuild_suspend > 0 {
            return;
        }
        let mut evaluated = if !self.imported_brep_parts.is_empty() {
            self.evaluate_hybrid_brep_scene()
        } else {
            evaluate_document_cached(&self.doc, &mut self.geom_cache)
        };
        sync_computed_snapshots_from_scene(&mut self.doc, &evaluated);
        let ref_sig = compute_reference_mesh_signature(&self.reference_meshes);
        let ref_changed = ref_sig != self.last_ref_mesh_sig
            || self.cached_ref_parts.len() != self.reference_meshes.len();
        if ref_changed {
            self.cached_ref_parts.clear();
            self.cached_ref_parts.reserve(self.reference_meshes.len());
            for (idx, layer) in self.reference_meshes.iter().enumerate() {
                let mesh = layer
                    .raw_mesh
                    .scaled_translated(layer.scale, layer.offset_mm);
                let part = pv_kernel::build_reference_render_part(
                    idx,
                    layer.name.clone(),
                    mesh,
                    layer.alpha,
                    layer.visible,
                );
                self.cached_ref_parts.push(part);
            }
            if ref_sig != self.last_ref_mesh_sig {
                if evaluated.revision <= self.scene.revision {
                    evaluated.revision = pv_kernel::next_scene_revision();
                }
                self.last_ref_mesh_sig = ref_sig;
            }
        }
        for part in &self.cached_ref_parts {
            if !evaluated.total_aabb.is_valid() {
                evaluated.total_aabb.union(&part.aabb);
            }
            evaluated.parts.push(part.clone());
        }
        self.scene = Arc::new(evaluated);
        self.quote_cache = None;
    }

    /// 仅原地同步构件的颜色、透明度、显隐（含子零件级显隐）与制造报工阶段（跳过整机网格重建与 GPU 缓冲重传）
    pub fn sync_visuals_in_place(&mut self) {
        let mut main_meta: HashMap<NodeId, (pv_model::PartVisual, pv_model::MfgStage)> =
            HashMap::new();
        let mut att_meta: HashMap<NodeId, (pv_model::PartVisual, pv_model::MfgStage)> =
            HashMap::new();
        for ap in &self.doc.assemblies {
            for mc in &ap.main_chain {
                main_meta.insert(mc.id, (mc.visual, mc.mfg.stage));
                for att in &mc.attachments {
                    att_meta.insert(att.id, (att.visual, att.mfg.stage));
                }
            }
        }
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
            if let Some(&(visual, stage)) = main_meta
                .get(&part.node_id)
                .or_else(|| att_meta.get(&part.node_id))
            {
                if keep_sub_rgb {
                    part.visual.alpha = visual.alpha;
                } else {
                    part.visual = visual;
                }
                part.visual.visible = visual.visible && sub_vis;
                part.mfg_stage = stage;
            }
        }
        for batch in &mut scene.instanced_batches {
            if let Some(&(visual, stage)) = att_meta
                .get(&batch.node_id)
                .or_else(|| main_meta.get(&batch.node_id))
            {
                batch.visible = visual.visible;
                batch.mfg_stage = stage;
            }
        }
        for batch in &mut scene.instanced_fasteners {
            let sub_vis = batch
                .sub_part_key
                .as_deref()
                .is_none_or(|sk| self.doc.is_subpart_visible(batch.node_id, sk));
            if let Some(&(visual, stage)) = att_meta
                .get(&batch.node_id)
                .or_else(|| main_meta.get(&batch.node_id))
            {
                batch.visible = visual.visible && sub_vis;
                batch.mfg_stage = stage;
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
    ///
    /// 滑块微调撤销合并（Coalescing）：合并窗口生效期内同一 `key` 的连续推送
    /// 并入既有撤销步（跳过入栈），窗口过期后开启新的撤销步并重置窗口计时。
    pub(crate) fn push_undo(&mut self) {
        if let Some((_, first_at, window_ms)) = &mut self.undo_coalesce {
            let within_window = match first_at {
                Some(t0) => t0.elapsed().as_millis() < u128::from(*window_ms),
                None => false,
            };
            if within_window {
                return;
            }
            *first_at = Some(std::time::Instant::now());
        }
        if self.undo_stack.len() >= 64 {
            let _ = self.undo_stack.pop_front();
            self.undo_cap_dropped = true;
        }
        self.undo_stack.push_back(Arc::new(self.doc.clone()));
        self.undo_push_epoch = self.undo_push_epoch.wrapping_add(1);
        self.redo_stack.clear();
        self.redo_labels.clear();
    }

    /// 武装滑块微调撤销合并窗口（同一 key 在 window_ms 内的连续 push_undo 合并为一次撤销）
    ///
    /// 幂等：同一 `key` 重复武装不重置窗口计时，故调用方可每帧重复调用。
    pub(crate) fn set_undo_coalescing(&mut self, key: &str, window_ms: u64) {
        if self
            .undo_coalesce
            .as_ref()
            .is_some_and(|(k, _, _)| k == key)
        {
            return;
        }
        self.undo_coalesce = Some((key.to_string(), None, window_ms.max(1)));
    }

    /// 关闭撤销合并窗口
    pub(crate) fn clear_undo_coalescing(&mut self) {
        self.undo_coalesce = None;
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

    /// 当前撤销历史栈深度
    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    /// 当前重做历史栈深度
    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.redo_stack.len()
    }

    /// 分配下一条步骤流水序号
    pub(crate) fn next_history_seq(&mut self) -> u64 {
        let s = self.history_seq_next.max(1);
        self.history_seq_next = s.wrapping_add(1);
        s
    }

    /// 记录一条同步步骤流水
    pub(crate) fn push_history_entry(
        &mut self,
        label: &str,
        summary: String,
        source: &str,
        touched_node: Option<NodeId>,
    ) {
        if self.undo_labels.len() >= 64 {
            let _ = self.undo_labels.pop_front();
        }
        let seq = self.next_history_seq();
        self.undo_labels
            .push_back(crate::history::OperationHistoryEntry {
                seq,
                label: label.to_string(),
                summary,
                source: source.to_string(),
                touched_node,
            });
    }

    /// 按从早到晚顺序迭代可撤销操作步骤流水
    pub fn operation_history(
        &self,
    ) -> impl DoubleEndedIterator<Item = &crate::history::OperationHistoryEntry> {
        self.undo_labels.iter()
    }

    /// 按时间顺序列出可重做操作步骤流水
    pub fn redo_history(
        &self,
    ) -> impl DoubleEndedIterator<Item = &crate::history::OperationHistoryEntry> {
        self.redo_labels.iter()
    }

    /// 可撤销步骤条数
    #[must_use]
    pub fn history_count(&self) -> usize {
        self.undo_labels.len()
    }

    /// 最近一步可撤销操作名称（供撤销按钮悬停展示）
    #[must_use]
    pub fn last_undo_label(&self) -> Option<&str> {
        self.undo_labels.back().map(|e| e.label.as_str())
    }

    /// 最近一步可重做操作名称（供重做按钮悬停展示）
    #[must_use]
    pub fn last_redo_label(&self) -> Option<&str> {
        self.redo_labels.back().map(|e| e.label.as_str())
    }

    /// 执行当前文档的工程、内衬制造与 3D 建模几何完整性门禁校验
    #[must_use]
    pub fn validate_engineering_gates(&self) -> Vec<ValidationIssue> {
        let mut issues = DocumentValidator::validate(&self.doc);
        for w in &self.scene.modeling_warnings {
            let severity = match w.severity {
                pv_kernel::ModelingWarningSeverity::Error => pv_calc::IssueSeverity::Error,
                pv_kernel::ModelingWarningSeverity::Warning => pv_calc::IssueSeverity::Warning,
            };
            issues.push(ValidationIssue {
                node_id: w.node_id,
                severity,
                component_tag: w.part_name.clone(),
                title: format!("建模几何门禁 [{}]", w.code),
                message: w.message.clone(),
            });
        }
        issues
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

    /// 按技术特性表单一真源（真实工作压力 + 介质相态）生成导出与交付包共用的技术摘要
    pub(crate) fn build_export_tech_summary(
        &self,
    ) -> (Tsg21ClassificationResult, ExportTechSummary) {
        let tsg = Tsg21Classifier::classify_document_from_meta(&self.doc);
        let (st, s20) = self.primary_shell_stresses();
        let ptest = self.compute_pressure_test(st, s20);
        let ndt_requirement = if tsg.classification_tbd {
            "TBD".to_string()
        } else {
            format!("{:.0}% RT", tsg.recommended_ndt_ratio_pct)
        };
        let summary = ExportTechSummary {
            tsg21_category: tsg.category_name.clone(),
            requires_gov_inspection: tsg.requires_gov_inspection,
            pressure_test_desc: ptest.describe(),
            ndt_requirement,
            extra_tech_notes: Vec::new(),
        };
        (tsg, summary)
    }

    /// 生成用于桌面端所见即所得 2D 图纸实时预览的矢量 `DrawingSheet`
    ///
    /// 第 2A 批统一：优先消费 `quote_cache` 的单一 BOM 快照（件号/位号与明细 CSV、
    /// Excel、交付包四路唯一同值，气泡按 NodeId 反查）；无缓存时回退轻量重建
    /// （保留旧行为，仅件号语义由上游统一）。
    pub fn build_dxf_preview_sheet(
        &self,
        options: &DxfExportOptions,
    ) -> Result<DrawingSheet, String> {
        let (_, tech) = self.build_export_tech_summary();
        let bom = match &self.quote_cache {
            Some(report) => crate::delivery_bundle::build_unified_export_bom_table(report),
            None => ExportBomTable::from_document_and_scene(&self.doc, &self.scene),
        };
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

    /// 生成带类别信息的独立部件图预览列表 `(图号, 名称, 部件类别, 矢量图纸)`
    #[must_use]
    pub fn build_part_drawing_preview_entries(
        &self,
    ) -> Vec<(
        String,
        String,
        pv_export::PartDrawingKind,
        Arc<DrawingSheet>,
    )> {
        pv_export::collect_part_drawings(&self.doc, &self.scene)
            .into_iter()
            .map(|e| (e.part_no, e.title, e.kind, Arc::new(e.sheet)))
            .collect()
    }

    /// 分析当前 3D 设备的筒体环纵焊缝编号、长度与错缝校核报告
    #[must_use]
    pub fn analyze_shell_weld_seams(&self, options: &FabricationDxfOptions) -> ShellWeldSeamReport {
        analyze_shell_weld_seams(&self.doc, &self.scene, options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_snapshot_shares_heavy_state_and_strips_editing_caches() {
        let mut tab =
            DocumentTab::from_document(pv_model::presets::preset_v1101_vertical_ptfe_tank());
        // 模拟真实编辑过的标签页：预热增量几何缓存并压入撤销历史
        tab.rebuild_scene();
        tab.push_undo();
        assert!(tab.can_undo(), "前置条件：原标签页应有可撤销历史");
        assert!(
            tab.geom_cache.cached_entry_count() > 0,
            "前置条件：原标签页几何缓存应已预热"
        );

        let snap = tab.background_snapshot();

        // 参数级字段逐一保真：后台求值/导出所需的输入一个不能少
        assert_eq!(snap.tab_uid, tab.tab_uid);
        assert_eq!(snap.doc, tab.doc);
        assert_eq!(snap.source_path, tab.source_path);
        assert_eq!(snap.selected_node, tab.selected_node);
        assert_eq!(snap.pricing_profile, tab.pricing_profile);
        assert_eq!(snap.quote_cache, tab.quote_cache);
        assert_eq!(snap.last_sw6_sheet, tab.last_sw6_sheet);

        // 重型容器 Arc 引用计数共享（零深拷贝）
        assert!(Arc::ptr_eq(&snap.scene, &tab.scene));
        assert!(Arc::ptr_eq(&snap.reference_meshes, &tab.reference_meshes));
        assert!(Arc::ptr_eq(
            &snap.imported_brep_parts,
            &tab.imported_brep_parts
        ));

        // 编辑态字段剥离：快照不带几何缓存、参考底模渲染缓存与撤销/重做历史
        assert_eq!(
            snap.geom_cache.cached_entry_count(),
            0,
            "快照不得携带节点级增量几何缓存"
        );
        assert!(
            snap.cached_ref_parts.is_empty(),
            "快照不得携带参考底模渲染缓存"
        );
        assert!(
            !snap.can_undo() && !snap.can_redo(),
            "快照不得携带撤销/重做历史"
        );
        assert_eq!(snap.undo_push_epoch, 0);
        assert!(!snap.undo_cap_dropped);

        // 剥离只作用于快照：原标签页的缓存与历史必须原封不动
        assert!(tab.can_undo(), "原标签页撤销历史不得被快照剥离影响");
        assert!(
            tab.geom_cache.cached_entry_count() > 0,
            "原标签页几何缓存不得被快照剥离影响"
        );
    }

    #[test]
    fn export_tech_summary_uses_meta_working_pressure_and_tbd_ndt() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.8;
        doc.meta.set_working_pressure_mpa(None);
        doc.meta.set_medium_phase(None);
        let tab = DocumentTab::from_document(doc);

        let (tsg, tbd_summary) = tab.build_export_tech_summary();
        assert!(tsg.classification_tbd);
        assert_eq!(tbd_summary.ndt_requirement, "TBD");
        assert!(!tbd_summary.requires_gov_inspection);

        let mut non_sup_doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        non_sup_doc.meta.design_pressure_a_mpa = 0.8;
        non_sup_doc.meta.set_working_pressure_mpa(Some(0.05));
        non_sup_doc
            .meta
            .set_medium_phase(Some(pv_model::TechSpecMediumPhase::GasOrLiquefiedGas));
        let non_sup_tab = DocumentTab::from_document(non_sup_doc);
        let (tsg2, summary2) = non_sup_tab.build_export_tech_summary();
        assert!(!tsg2.classification_tbd);
        assert!(!summary2.requires_gov_inspection);
        assert_eq!(summary2.ndt_requirement, "0% RT");
    }
}
