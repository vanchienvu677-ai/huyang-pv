//! L2 参数化双表示几何内核
//!
//! 职责：
//! 1. 将 `PvDocument` 装配点链自动递推为世界空间高精度三角网格 + 黑色工程硬边轮廓线；
//! 2. 为换热管束生成 GPU Instancing 实例矩阵阵列（单次 DrawCall 支撑 20,000+ 根换热管）；
//! 3. 按核准国标公式精确计算单件与整机重量、体积、内外表面积、三态重量及 XYZ 重心；
//! 4. 提供 Möller–Trumbore 射线拾取（支持爆炸偏移与剖切面剔除）与包围盒安全净距检查。

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

mod attachments;
#[cfg(feature = "solidcore-brep")]
pub mod brep;
mod cache;
mod clearance_cache;
mod ghpv_brep;
pub mod heat_exchanger;
mod integrity;
mod main_parts;
mod mesh_builders;
mod raycast;
#[cfg(test)]
mod skirt_chair;
#[cfg(feature = "solidcore-brep")]
pub mod step_import;

pub use cache::{CacheEvalStats, GeometryCache};
pub use ghpv_brep::{GhpvBrepSlot, decode_ghpv_brep_v4};
pub use raycast::{
    PickFilter, RayHit, pick_ray, pick_ray_multi_clip, pick_ray_with_clip_equations,
    pick_ray_with_filter,
};

use attachments::build_attachment;
use cache::{
    CachedAttachmentNode, CachedMainNode, fingerprint_attachment_node, fingerprint_main_node,
    lookup_extra_param,
};
use clearance_cache::detect_nozzle_clearances_cached;
use glam::{Mat4, Vec3};
use main_parts::{
    TubesheetBoltContext, assembly_frame_quat, build_clad_inner_mesh,
    build_main_component_with_skip, build_skirt_chair_mesh, resolve_tubesheet_bolt_context,
};
use mesh_builders::{
    compute_equipment_flange_bolt_plan, equipment_flange_bolt_layout,
    infer_standard_metric_dia_from_hole_mm, make_standard_stud_bolt_assembly_with_len,
};
use pv_geom::{Aabb, CadMesh, InstanceRaw, PhysicalProps, SharedInstances, SharedMesh};
use pv_model::{
    AttachmentKind, LiningKind, MainComponentKind, MfgStage, NodeId, Orientation, PartVisual,
    PvDocument,
};
use raycast::classify_tsg21;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};

static NEXT_SCENE_REVISION: AtomicU64 = AtomicU64::new(1);

/// 分配单调递增的 3D 场景版本号（供缓存/导入模型刷新 GPU 缓冲）
#[must_use]
pub fn next_scene_revision() -> u64 {
    NEXT_SCENE_REVISION.fetch_add(1, Ordering::Relaxed)
}
static MESH_PRECISION_LEVEL: AtomicU8 = AtomicU8::new(3);
static BREP_VIEWPORT_MODE: AtomicBool = AtomicBool::new(false);
static SMART_BREP_AUTO_UPGRADE: AtomicBool = AtomicBool::new(true);

/// 设置是否全局启用 SolidCore 真 B-Rep 布尔实体视口与体积校准模式，返回状态是否变化
pub fn set_brep_viewport_mode(enabled: bool) -> bool {
    BREP_VIEWPORT_MODE.swap(enabled, Ordering::Relaxed) != enabled
}

/// 获取当前是否全局启用 SolidCore 真 B-Rep 布尔实体视口模式
#[must_use]
pub fn brep_viewport_mode() -> bool {
    BREP_VIEWPORT_MODE.load(Ordering::Relaxed)
}

/// 设置是否在检测到偏心/斜插接管时自动局部切换 SolidCore 真三维布尔裁剪（默认开启）
pub fn set_smart_brep_auto_upgrade(enabled: bool) -> bool {
    SMART_BREP_AUTO_UPGRADE.swap(enabled, Ordering::Relaxed) != enabled
}

/// 获取当前偏心/斜插接管的智能 B-Rep 局部升级开关
#[must_use]
pub fn smart_brep_auto_upgrade() -> bool {
    SMART_BREP_AUTO_UPGRADE.load(Ordering::Relaxed)
}

fn doc_requests_brep(doc: &PvDocument) -> bool {
    brep_viewport_mode()
        || doc
            .meta
            .extra_params
            .get("__kernel.brep_viewport")
            .is_some_and(|v| v == "true" || v == "1")
}

/// 设置全局 3D 曲面网格显示精度档位（1..=5，默认 3 档），返回档位是否发生变更
pub fn set_mesh_precision(level: u8) -> bool {
    let clamped = level.clamp(1, 5);
    MESH_PRECISION_LEVEL.swap(clamped, Ordering::Relaxed) != clamped
}

/// 获取当前全局 3D 曲面网格显示精度档位（1..=5）
#[must_use]
pub fn mesh_precision() -> u8 {
    MESH_PRECISION_LEVEL.load(Ordering::Relaxed).clamp(1, 5)
}

/// 按当前精度档位（1..=5）缩放环向分段数（对齐 4 的倍数以保持主正交轴母线对称）
#[must_use]
pub(crate) fn scale_radial_segs(base: usize) -> usize {
    let lvl = mesh_precision();
    if base <= 12 {
        // 螺栓杆与实例化换热管适度加密，兼顾万管实例化性能与圆柱圆滑度
        return match lvl {
            1 => base.max(8),
            2 => (base * 3 / 2).max(14),
            3 => (base * 2).max(20),
            4 => (base * 5 / 2).max(24),
            _ => (base * 3).max(32),
        };
    }
    let num = match lvl {
        1 => base.max(36),
        2 => (base * 3 / 2).max(64),
        3 => (base * 3).max(128), // 默认 3 档：base=48 -> 144 段；base=36 -> 128 段
        4 => (base * 4).max(176), // 4 档：base=48 -> 192 段；base=36 -> 176 段
        _ => (base * 5).max(240), // 5 档：base=48 -> 240 段；base=36 -> 240 段
    };
    num.max(16).div_ceil(4) * 4
}

/// 按当前精度档位（1..=5）缩放封头/球壳经向分段数
#[must_use]
pub(crate) fn scale_meridional_segs(base: usize) -> usize {
    match mesh_precision() {
        1 => base.max(16),
        2 => (base * 3 / 2).max(28),
        3 => (base * 3).max(48), // 默认 3 档：经向 48 段（消除封头弧度折角感）
        4 => (base * 4).max(64), // 4 档：64 段
        _ => (base * 5).max(80), // 5 档：80 段
    }
}

/// 按当前精度档位缩放壳体开孔局部相贯线加密段数
#[must_use]
pub(crate) fn scale_hole_refine(base: usize) -> usize {
    match mesh_precision() {
        1 => base.max(16),
        2 => (base * 3 / 2).max(24),
        3 => (base * 9 / 4).max(36), // 默认 3 档：开孔局部 36 段
        4 => (base * 3).max(48),     // 4 档：48 段
        _ => (base * 4).max(64),     // 5 档：64 段
    }
}

/// SEC-17 / HG/T 20592-2009 第 4.0.3 条：法兰（及地脚）螺栓孔跨正交轴最优基准偏角，单位**度**。
///
/// 化工设备配管强制规范要求螺栓孔中心严禁坐落于法兰投影截面的主对称正交轴
/// （即 `0°–180°` 水平轴与 `90°–270°` 铅垂轴）上。设节圆上均布 `n` 个孔（`n` 为正偶数），
/// 孔位角向集合为 `φ_m = θ₀ + m·(360°/n)`，则需对任意 `m` 与 `k ∈ {0,1,2,3}` 恒满足
/// `φ_m ≠ k·90°`。
///
/// # 解析解
///
/// * `n = 4p`（4 的倍数，如 4/8/12/16/20/24）：取 `θ₀* = 180°/n = 45°/p`。
///   此时离主正交轴的最小角裕度均为 `180°/n`。
/// * `n = 4p + 2`（非 4 倍数偶数孔，如 6/10/14/18）：**若套用 `180°/n`，则 `m = p` 时
///   必有 `φ_p = 90°` 精确命中铅垂正交轴**（由 `180 + 360m = 90n ⟺ n = 4m + 2` 可证）。
///   故改用最大对称避让相位偏角 `θ₀* = 90°/n = 45°/(2p+1)`。
///   验算：`n = 6` 时孔位 `{15°, 75°, 135°, 195°, 255°, 315°}`，距所有正交轴均为 `15°`；
///   `n = 10` 时孔位 `{9°, 45°, …}`，距所有正交轴均为 `9°`。
///
/// # 奇孔数
///
/// 奇孔数（如 5/7/9）不存在对称跨中解，返回 `0.0`，交由责任工程师人工指定基准面。
///
/// # 返回值边界
///
/// `n < 2` 时退化为 `0.0`，避免除零产生 `NaN`/`inf` 污染后续几何变换。
pub fn bolt_hole_straddle_offset_deg(n: u32) -> f64 {
    if n < 2 {
        return 0.0;
    }
    match n % 4 {
        0 => 180.0 / f64::from(n),
        2 => 90.0 / f64::from(n),
        _ => 0.0,
    }
}

/// SEC-17：节圆上第 `index`（0 起）个螺栓孔的角向位置，单位**度**，自基准水平轴逆时针计量。
///
/// 等价于 `bolt_hole_straddle_offset_deg(n) + index · (360°/n)`，可直接 `.to_radians()` 后
/// 用于二维 `cos/sin` 或三维 `Mat4::from_rotation_z`。
pub fn bolt_hole_angle_deg(n: u32, index: u32) -> f64 {
    if n < 2 {
        return 0.0;
    }
    bolt_hole_straddle_offset_deg(n) + f64::from(index) * 360.0 / f64::from(n)
}

/// 单个可渲染/可拾取构件单元
#[derive(Debug, Clone)]
pub struct RenderPart {
    /// 对应文档节点 ID
    pub node_id: NodeId,
    /// 子零件唯一键（用于模型树子零件级独立开关显隐，如 `管法兰`/`垫片`/`垫板`）
    pub sub_part_key: Option<String>,
    /// 构件名称（如 `筒体2`、`D1`）
    pub name: String,
    /// 类型中文名
    pub type_label: String,
    /// 规格摘要
    pub spec: String,
    /// 是否为主壳体（用于一键半透明透视模式）
    pub is_shell: bool,
    /// 视觉样式（RGBA + 显隐）
    pub visual: PartVisual,
    /// 制造报工阶段
    pub mfg_stage: MfgStage,
    /// 爆炸图位移方向与基准距离（mm）
    pub explode_offset_mm: Vec3,
    /// 换热器管束独立抽芯位移（mm，受 `bundle_pull_factor` 控制）
    pub bundle_pull_offset_mm: Vec3,
    /// 实体与硬边网格（Arc 零拷贝共享 + 惰性 BVH 加速索引）
    pub mesh: SharedMesh,
    /// 世界空间包围盒
    pub aabb: Aabb,
    /// 精确物理计算结果
    pub props: PhysicalProps,
    /// 可选管口 3D 浮标世界坐标与文字
    pub nozzle_label: Option<(Vec3, String)>,
}

/// GPU 实例化管束批次（2 万+ 换热管单 DrawCall）
#[derive(Debug, Clone)]
pub struct InstancedTubeBatch {
    /// 所属换热管束节点 ID
    pub node_id: NodeId,
    /// 单位管段模板网格（半径 1、长度 1 沿 +Z，Arc 共享）
    pub unit_mesh: SharedMesh,
    /// 全部实例矩阵与颜色（Arc 共享 + 惰性 per-instance 世界包围盒缓存）
    pub instances: SharedInstances,
    /// 爆炸抽芯偏移（mm）
    pub explode_offset_mm: Vec3,
    /// 换热器管束独立抽芯位移（mm，受 `bundle_pull_factor` 控制）
    pub bundle_pull_offset_mm: Vec3,
    /// 是否可见
    pub visible: bool,
    /// 制造状态
    pub mfg_stage: MfgStage,
    /// 包围盒
    pub aabb: Aabb,
}

/// GPU 实例化紧固件（设备/接管法兰螺柱与螺母）批次（同规格单圈螺栓单 DrawCall）
#[derive(Debug, Clone)]
pub struct InstancedFastenerBatch {
    /// 所属主构件或接管节点 ID
    pub node_id: NodeId,
    /// 子零件显隐键（例如 `"螺柱/螺母组"`）
    pub sub_part_key: Option<String>,
    /// 紧固件组名称
    pub name: String,
    /// 类型标签（`"法兰紧固件"` 或 `"紧固件"`）
    pub type_label: String,
    /// 国标规格描述
    pub spec: String,
    /// 装配动画阶段序号（0..=4，紧固件对应第 3 阶段）
    pub assembly_stage: u8,
    /// 单套螺柱与重型六角螺母原型网格（Arc 共享）
    pub unit_mesh: SharedMesh,
    /// 全部螺栓实例的世界空间刚体矩阵与各自颜色（Arc 共享）
    pub instances: SharedInstances,
    /// 爆炸图位移基准（mm）
    pub explode_offset_mm: Vec3,
    /// 是否可见
    pub visible: bool,
    /// 制造报工阶段
    pub mfg_stage: MfgStage,
    /// 全部紧固件联合世界空间包围盒
    pub aabb: Aabb,
}

/// 由局部网格包围盒与刚体变换估算变换后的世界空间保守包围盒
#[must_use]
pub(crate) fn transform_aabb(local: &Aabb, m: Mat4) -> Aabb {
    if !local.is_valid() {
        return Aabb::empty();
    }
    let mut out = Aabb::empty();
    for ix in 0..2 {
        let x = if ix == 0 { local.min[0] } else { local.max[0] };
        for iy in 0..2 {
            let y = if iy == 0 { local.min[1] } else { local.max[1] };
            for iz in 0..2 {
                let z = if iz == 0 { local.min[2] } else { local.max[2] };
                let p = m.transform_point3(Vec3::new(x, y, z));
                out.expand_point(p.to_array());
            }
        }
    }
    out
}

/// 建模几何告警严重级别
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelingWarningSeverity {
    /// 告警（如 B-Rep 退化回退、相邻构件口径错口、开孔边缘近焊缝、非水密薄片）
    Warning,
    /// 错误（如零/负/非有限尺寸、接管中心轴向越出父壳体范围）
    Error,
}

/// 建模阶段产出的几何完整性与 B-Rep 退化告警（杜绝静默吞错）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelingWarning {
    /// 关联构件节点 ID（用于 UI 与 DRC 门禁一键定位）
    pub node_id: Option<NodeId>,
    /// 关联构件名称
    pub part_name: String,
    /// 稳定机器可读告警码（如 `BREP_MAIN_DEGRADED`、`MAIN_CHAIN_DIAMETER_MISMATCH`、`NOZZLE_OUT_OF_BOUNDS`）
    pub code: &'static str,
    /// 面向工程师的中文诊断说明
    pub message: String,
    /// 严重级别
    pub severity: ModelingWarningSeverity,
}

/// 干涉或安全净距告警条目
#[derive(Debug, Clone)]
pub struct ClashAlert {
    /// 构件 A 名称
    pub part_a: String,
    /// 构件 B 名称
    pub part_b: String,
    /// 告警说明
    pub message: String,
    /// 是否为硬碰撞（否则为安全净距提醒）
    pub is_hard_clash: bool,
}

/// 整机实时工程统计（对应底部状态栏与右侧汇总）
#[derive(Debug, Clone, Default)]
pub struct VesselSummary {
    /// 金属总净重（kg）
    pub dry_weight_kg: f64,
    /// 湖阳特种内衬重量（kg）
    pub lining_weight_kg: f64,
    /// 操作总重（kg）
    pub operating_weight_kg: f64,
    /// 充水试压总重（kg）
    pub hydro_test_weight_kg: f64,
    /// 整机总内容积（m³）
    pub total_internal_vol_m3: f64,
    /// 整机总外表面积（m²）
    pub total_outer_area_m2: f64,
    /// 整机总内表面积（m²）
    pub total_inner_area_m2: f64,
    /// 整机质心世界坐标（mm）
    pub cg_world_mm: [f64; 3],
    /// 三角面总数
    pub triangle_count: usize,
    /// 实例化管子总数
    pub instance_count: usize,
    /// TSG 21 预估划类文字
    pub tsg21_category: String,
}

/// 文档完整几何求值结果
#[derive(Debug, Clone, Default)]
pub struct EvaluatedScene {
    /// 单调递增的场景几何版本号（供 GPU 渲染管线按需缓存顶点/实例缓冲）
    pub revision: u64,
    /// 全部普通构件渲染单元
    pub parts: Vec<RenderPart>,
    /// GPU 实例化管束批次
    pub instanced_batches: Vec<InstancedTubeBatch>,
    /// GPU 实例化法兰与设备紧固件批次
    pub instanced_fasteners: Vec<InstancedFastenerBatch>,
    /// 按节点 ID 快速索引物理属性
    pub props_by_id: HashMap<NodeId, PhysicalProps>,
    /// 整机总包围盒
    pub total_aabb: Aabb,
    /// 整机汇总统计
    pub summary: VesselSummary,
    /// 净距与干涉检查列表
    pub clash_alerts: Vec<ClashAlert>,
    /// 建模几何完整性与 B-Rep 退化告警列表（供 DRC 门禁与下游校验消费）
    pub modeling_warnings: Vec<ModelingWarning>,
}

/// 只读参考底模保留节点 ID 起始值（与文档正常自增 NodeId 彻底隔离）
pub const REFERENCE_NODE_ID_BASE: NodeId = u64::MAX - 10_000;

/// 构造从外部 B-Rep 工程包（如 SolidCraft `.sc`）解码得到的独立渲染单元
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn build_imported_brep_render_part(
    node_id: NodeId,
    name: String,
    type_label: String,
    spec: String,
    is_shell: bool,
    visual: PartVisual,
    mfg_stage: MfgStage,
    explode_offset_mm: [f32; 3],
    mesh: CadMesh,
    props: PhysicalProps,
) -> RenderPart {
    let aabb = mesh.compute_aabb();
    RenderPart {
        node_id,
        sub_part_key: None,
        name,
        type_label,
        spec,
        is_shell,
        visual,
        mfg_stage,
        explode_offset_mm: Vec3::from_array(explode_offset_mm),
        bundle_pull_offset_mm: Vec3::ZERO,
        mesh: mesh.into(),
        aabb,
        props,
        nozzle_label: None,
    }
}

/// 构造只读外部参考底模的渲染单元（不计入重量/BOM/干涉告警）
#[must_use]
pub fn build_reference_render_part(
    slot: usize,
    name: String,
    mesh: CadMesh,
    alpha: u8,
    visible: bool,
) -> RenderPart {
    let aabb = mesh.compute_aabb();
    let tri_cnt = mesh.indices.len() / 3;
    RenderPart {
        node_id: REFERENCE_NODE_ID_BASE.saturating_add(slot as u64),
        sub_part_key: None,
        name,
        type_label: "参考底模(只读)".to_string(),
        spec: format!("外部网格 ({tri_cnt} 三角面)"),
        is_shell: false,
        visual: PartVisual {
            r: 142,
            g: 158,
            b: 176,
            alpha,
            visible,
        },
        mfg_stage: MfgStage::NotStarted,
        explode_offset_mm: Vec3::ZERO,
        bundle_pull_offset_mm: Vec3::ZERO,
        mesh: mesh.into(),
        aabb,
        props: PhysicalProps::default(),
        nozzle_label: None,
    }
}

/// 将整个 `PvDocument` 实时求值为 3D 场景与精确物理数据（无缓存一次性求值）
#[must_use]
pub fn evaluate_document(doc: &PvDocument) -> EvaluatedScene {
    let mut cache = GeometryCache::default();
    evaluate_document_cached(doc, &mut cache)
}

/// 使用构件节点级增量缓存将 `PvDocument` 实时求值为 3D 场景与精确物理数据
///
/// 仅重建指纹发生变化的局部主构件或附属件（含万管 GPU Instancing 批次），
/// 未变更构件零三角化直接复用缓存网格与物理属性。
#[must_use]
pub fn evaluate_document_cached(doc: &PvDocument, cache: &mut GeometryCache) -> EvaluatedScene {
    let mut scene = EvaluatedScene {
        revision: 0,
        total_aabb: Aabb::empty(),
        ..Default::default()
    };

    let prev_main_count = cache.main_nodes.len();
    let prev_att_count = cache.attachment_nodes.len();
    let precision = mesh_precision();
    let doc_brep = doc_requests_brep(doc);
    #[cfg(not(feature = "solidcore-brep"))]
    let _ = doc_brep;
    let mut stats = CacheEvalStats::default();
    let mut live_main = HashSet::new();
    let mut live_att = HashSet::new();

    enum MainSlot {
        Hit(NodeId, Vec3),
        Miss {
            mc_id: NodeId,
            node: Box<CachedMainNode>,
        },
    }
    enum AttSlot {
        Hit(NodeId, Vec3),
        Miss {
            att_id: NodeId,
            node: Box<CachedAttachmentNode>,
        },
    }

    struct MainPlan {
        slot: Option<MainSlot>,
        att_slots: Vec<Option<AttSlot>>,
    }

    struct MainMissTask<'a> {
        plan_idx: usize,
        mc: &'a pv_model::MainComponent,
        axis_dir: Vec3,
        local_to_world: Mat4,
        explode_offset_mm: Vec3,
        end_radial_offset_mm: [f64; 2],
        extra_meta: pv_model::MainPartExtraMeta,
        skip_opening_ids: Vec<NodeId>,
        eq_bolt_plan: Option<(f32, f32)>,
        tubesheet_ctx: Option<TubesheetBoltContext>,
        #[cfg_attr(not(feature = "solidcore-brep"), allow(dead_code))]
        use_mc_brep: bool,
        main_fp: (u64, u64),
    }

    struct AttMissTask<'a> {
        plan_idx: usize,
        att_idx: usize,
        ap: &'a pv_model::AssemblyPoint,
        mc: &'a pv_model::MainComponent,
        att: &'a pv_model::Attachment,
        local_to_world: Mat4,
        parent_radius_mm: f64,
        explode_offset_mm: Vec3,
        att_fp: (u64, u64),
        use_att_brep: bool,
    }

    let mut main_plans: Vec<MainPlan> = Vec::new();
    let mut main_miss_tasks: Vec<MainMissTask<'_>> = Vec::new();
    let mut att_miss_tasks: Vec<AttMissTask<'_>> = Vec::new();

    for ap in &doc.assemblies {
        let base_rot = assembly_frame_quat(ap);
        let origin = Vec3::new(
            ap.origin_mm[0] as f32,
            ap.origin_mm[1] as f32,
            ap.origin_mm[2] as f32,
        );
        let axis_dir = base_rot * Vec3::Z;

        // 先计算总长度，排除套入裙座搭接焊的下封头重复高度，便于爆炸图围绕设备中心对称展开
        let total_len: f64 = ap
            .main_chain
            .iter()
            .enumerate()
            .map(|(idx, m)| {
                let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
                if pv_model::is_skirt_nested_bottom_head(prev, m) {
                    0.0
                } else {
                    m.kind.axial_advance_mm()
                }
            })
            .sum();
        let half_len = (total_len * 0.5) as f32;

        let eq_flange_bolt_plan = compute_equipment_flange_bolt_plan(doc, &ap.main_chain);
        let mut cursor_mm = 0.0_f64;

        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            live_main.insert(mc.id);
            let prev_mc = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev_mc, mc);
            let advance = mc.kind.axial_advance_mm();
            let placement = if lookup_extra_param(doc, b"__mc_place.", mc.id).is_some() {
                doc.get_main_placement(mc.id)
            } else {
                pv_model::MainPlacementOverride::default()
            };
            let seg_cursor_mm = if nested_in_skirt {
                cursor_mm - advance
            } else {
                cursor_mm + placement.axial_gap_mm
            };
            let x_axis = base_rot * Vec3::X;
            let y_axis = base_rot * Vec3::Y;
            let seg_origin = origin
                + x_axis * (placement.radial_offset_mm[0] as f32)
                + y_axis * (placement.radial_offset_mm[1] as f32)
                + axis_dir * (seg_cursor_mm as f32);
            let local_to_world = Mat4::from_translation(seg_origin) * Mat4::from_quat(base_rot);

            let seg_center_axial = (seg_cursor_mm + advance * 0.5) as f32;
            let explode_scale = (seg_center_axial - half_len) * 0.35;
            // 卧式釜式扩径壳体/管束外筒在爆炸视图中轻微上浮，露出内部彩色管束（对标高惠 PV 3E128 爆炸效果）
            let has_bundle = mc
                .attachments
                .iter()
                .any(|a| matches!(a.kind, AttachmentKind::TubeBundle { .. }));
            let is_shell_kind = matches!(
                mc.kind,
                MainComponentKind::Cylinder { .. }
                    | MainComponentKind::EllipticalHead { .. }
                    | MainComponentKind::SphericalDishedHead { .. }
                    | MainComponentKind::Cone { .. }
                    | MainComponentKind::SphereShell { .. }
                    | MainComponentKind::ExpansionJoint { .. }
            );
            let shell_lift = if is_shell_kind
                && ap.orientation == Orientation::Horizontal
                && (has_bundle || mc.kind.end_diameter_mm() >= 1400.0)
            {
                Vec3::Z * 260.0
            } else {
                Vec3::ZERO
            };
            let explode_offset_mm = axis_dir * explode_scale + shell_lift;

            #[cfg(feature = "solidcore-brep")]
            let mc_has_complex = smart_brep_auto_upgrade() && brep::mc_has_complex_nozzle(mc);
            #[cfg(feature = "solidcore-brep")]
            let use_mc_brep = doc_brep || mc_has_complex;
            #[cfg(not(feature = "solidcore-brep"))]
            let use_mc_brep = false;

            let plan_bolt = eq_flange_bolt_plan.get(mc_idx).copied().flatten();
            let tubesheet_ctx = resolve_tubesheet_bolt_context(doc, ap, mc_idx);
            let main_fp = fingerprint_main_node(
                doc,
                mc,
                local_to_world,
                precision,
                use_mc_brep,
                plan_bolt,
                tubesheet_ctx,
            );

            let plan_idx = main_plans.len();
            let main_slot = if cache
                .main_nodes
                .get(&mc.id)
                .is_some_and(|e| e.fingerprint == main_fp)
            {
                stats.main_hits += 1;
                Some(MainSlot::Hit(mc.id, explode_offset_mm))
            } else {
                stats.main_misses += 1;
                let extra_meta = doc.get_main_extra_meta(mc.id);
                // 偏心锥（未手工覆写三维偏置时）根据侧表偏心方位角自动计算一侧平齐的末端偏移
                let eff_end_radial_offset = if placement.end_radial_offset_mm[0].abs() > 0.5
                    || placement.end_radial_offset_mm[1].abs() > 0.5
                {
                    placement.end_radial_offset_mm
                } else if let MainComponentKind::Cone { d1_mm, d2_mm, .. } = &mc.kind
                    && (extra_meta.cone_kind.contains("偏心")
                        || extra_meta.cone_eccentric_azimuth_deg.is_some())
                {
                    let dr = 0.5 * (*d1_mm - *d2_mm);
                    let az = extra_meta
                        .cone_eccentric_azimuth_deg
                        .unwrap_or(0.0)
                        .to_radians();
                    [dr * az.cos(), dr * az.sin()]
                } else {
                    placement.end_radial_offset_mm
                };
                let skip_opening_ids = mc
                    .attachments
                    .iter()
                    .filter(|att| {
                        doc.get_attachment_extra(att.id)
                            .sub_mode
                            .eq_ignore_ascii_case("coil_nozzle")
                    })
                    .map(|att| att.id)
                    .collect();
                main_miss_tasks.push(MainMissTask {
                    plan_idx,
                    mc,
                    axis_dir,
                    local_to_world,
                    explode_offset_mm,
                    end_radial_offset_mm: eff_end_radial_offset,
                    extra_meta,
                    skip_opening_ids,
                    eq_bolt_plan: plan_bolt,
                    tubesheet_ctx,
                    use_mc_brep,
                    main_fp,
                });
                None
            };

            let parent_radius_mm = mc.kind.end_diameter_mm() * 0.5;
            let mut att_slots = Vec::with_capacity(mc.attachments.len());
            for (att_idx, att) in mc.attachments.iter().enumerate() {
                live_att.insert(att.id);
                #[cfg(feature = "solidcore-brep")]
                let use_att_brep = doc_brep
                    || mc_has_complex
                    || (smart_brep_auto_upgrade() && brep::attachment_is_complex_nozzle(att));
                #[cfg(not(feature = "solidcore-brep"))]
                let use_att_brep = false;

                let att_fp = fingerprint_attachment_node(
                    doc,
                    att,
                    ap,
                    mc,
                    local_to_world,
                    parent_radius_mm,
                    precision,
                    use_att_brep,
                );
                if cache
                    .attachment_nodes
                    .get(&att.id)
                    .is_some_and(|e| e.fingerprint == att_fp)
                {
                    stats.attachment_hits += 1;
                    att_slots.push(Some(AttSlot::Hit(att.id, explode_offset_mm)));
                } else {
                    stats.attachment_misses += 1;
                    att_slots.push(None);
                    att_miss_tasks.push(AttMissTask {
                        plan_idx,
                        att_idx,
                        ap,
                        mc,
                        att,
                        local_to_world,
                        parent_radius_mm,
                        explode_offset_mm,
                        att_fp,
                        use_att_brep,
                    });
                }
            }

            main_plans.push(MainPlan {
                slot: main_slot,
                att_slots,
            });

            if !nested_in_skirt {
                cursor_mm = seg_cursor_mm + advance;
            }
        }
    }

    let eval_one_main = |task: &MainMissTask<'_>| -> (usize, MainSlot) {
        let mc = task.mc;
        let has_eccentric_cone = matches!(mc.kind, MainComponentKind::Cone { .. })
            && (task.end_radial_offset_mm[0].abs() > 0.5
                || task.end_radial_offset_mm[1].abs() > 0.5);
        let (mut mesh, mut props, is_shell) = build_main_component_with_skip(
            mc,
            task.end_radial_offset_mm,
            &task.extra_meta,
            task.tubesheet_ctx,
            &task.skip_opening_ids,
        );
        #[cfg_attr(not(feature = "solidcore-brep"), allow(unused_mut))]
        let mut node_warnings: Vec<ModelingWarning> = Vec::new();
        #[cfg(feature = "solidcore-brep")]
        let cg_local_override: Option<[f64; 3]> = if task.use_mc_brep && !has_eccentric_cone {
            let (brep_mesh, brep_props, _cuts, brep_warns, brep_cg_local) =
                brep::build_main_component_brep_with_cg(
                    mc,
                    precision,
                    mesh,
                    props,
                    &task.skip_opening_ids,
                );
            mesh = brep_mesh;
            props = brep_props;
            for msg in brep_warns {
                node_warnings.push(ModelingWarning {
                    node_id: Some(mc.id),
                    part_name: mc.name.clone(),
                    code: "BREP_MAIN_DEGRADED",
                    message: msg,
                    severity: ModelingWarningSeverity::Warning,
                });
            }
            brep_cg_local
        } else {
            None
        };
        #[cfg(not(feature = "solidcore-brep"))]
        let cg_local_override: Option<[f64; 3]> = {
            let _ = has_eccentric_cone;
            None
        };
        let mut world_mesh = CadMesh::default();
        world_mesh.append_transformed(&mesh, task.local_to_world);
        mesh = world_mesh;

        let cg_local = match cg_local_override {
            Some(c) => Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32),
            None => Vec3::new(0.0, 0.0, props.cg_offset_mm as f32),
        };
        let cg_world = task.local_to_world.transform_point3(cg_local);
        props.cg_world_mm = [
            f64::from(cg_world.x),
            f64::from(cg_world.y),
            f64::from(cg_world.z),
        ];

        // 复合板/堆焊内复层双密度算重 + 3D 紫色内复层独立渲染件（对标高惠 PV 复层显示）
        let clad = doc.get_clad(mc.id);
        let clad_wt = clad.clad_weight_kg(props.inner_area_m2);
        if clad.is_active() && clad_wt > 0.0 {
            props.weight_kg += clad_wt;
            props.solid_volume_m3 += clad_wt / clad.clad_density_kg_m3.max(7000.0);
        }

        let aabb = mesh.compute_aabb();
        let mut node_aabb = aabb;
        let mut node_tris = mesh.indices.len() / 3;
        let mut node_instances = 0usize;
        let mut node_parts = Vec::new();
        let mut node_fasteners = Vec::new();

        let render_spec = if clad.is_active() {
            if let MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                min_formed_thickness_mm,
                straight_flange_mm,
                ..
            } = &mc.kind
            {
                clad.head_spec_description(
                    *inner_diameter_mm,
                    *thickness_mm,
                    *min_formed_thickness_mm,
                    *straight_flange_mm,
                )
            } else {
                format!(
                    "{} [{}+{} δc={:.0}]",
                    doc.main_component_spec_description(mc),
                    clad.clad_material,
                    mc.material,
                    clad.clad_thickness_mm
                )
            }
        } else {
            doc.main_component_spec_description(mc)
        };

        let main_sub_key: Option<String> = match &mc.kind {
            MainComponentKind::EquipmentFlange { .. } => Some("法兰本体".to_string()),
            MainComponentKind::Skirt { .. } => Some("裙座筒体".to_string()),
            _ => None,
        };
        let mut main_visual = mc.visual;
        if let Some(sk) = main_sub_key.as_deref() {
            main_visual.visible = mc.visual.visible && doc.is_subpart_visible(mc.id, sk);
        }
        node_parts.push(RenderPart {
            node_id: mc.id,
            sub_part_key: main_sub_key,
            name: mc.name.clone(),
            type_label: mc.kind.type_label().to_string(),
            spec: render_spec,
            is_shell,
            visual: main_visual,
            mfg_stage: mc.mfg.stage,
            explode_offset_mm: task.explode_offset_mm,
            bundle_pull_offset_mm: Vec3::ZERO,
            mesh: mesh.into(),
            aabb,
            props,
            nozzle_label: None,
        });

        // 裙座基础环 + 螺栓座 + 筋板作为独立子零件输出，支持子零件级独立显隐
        if let Some(chair_local) = build_skirt_chair_mesh(mc) {
            let mut chair_world = CadMesh::default();
            chair_world.append_transformed(&chair_local, task.local_to_world);
            let chair_aabb = chair_world.compute_aabb();
            node_aabb.union(&chair_aabb);
            node_tris += chair_world.indices.len() / 3;
            let chair_sub_key = "螺栓座（基础环/筋板/盖板）";
            let mut chair_visual = mc.visual;
            chair_visual.visible =
                mc.visual.visible && doc.is_subpart_visible(mc.id, chair_sub_key);
            node_parts.push(RenderPart {
                node_id: mc.id,
                sub_part_key: Some(chair_sub_key.to_string()),
                name: format!("{}-螺栓座", mc.name),
                type_label: "裙座螺栓座".to_string(),
                spec: doc.main_component_spec_description(mc),
                is_shell: false,
                visual: chair_visual,
                mfg_stage: mc.mfg.stage,
                explode_offset_mm: task.explode_offset_mm,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: chair_world.into(),
                aabb: chair_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
        }

        if clad.is_active()
            && let Some(clad_local) = build_clad_inner_mesh(mc, clad.clad_thickness_mm)
        {
            let mut clad_world = CadMesh::default();
            clad_world.append_transformed(&clad_local, task.local_to_world);
            let clad_aabb = clad_world.compute_aabb();
            node_tris += clad_world.indices.len() / 3;
            node_parts.push(RenderPart {
                node_id: mc.id,
                sub_part_key: None,
                name: format!("{}-复(覆)层", mc.name),
                type_label: clad.process_kind.clone(),
                spec: format!(
                    "{} δc={:.1}mm ({:.2}kg)",
                    clad.clad_material, clad.clad_thickness_mm, clad_wt
                ),
                is_shell: false,
                visual: PartVisual {
                    r: 112,
                    g: 42,
                    b: 168,
                    alpha: 255,
                    visible: mc.visual.visible,
                },
                mfg_stage: mc.mfg.stage,
                explode_offset_mm: task.explode_offset_mm,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: clad_world.into(),
                aabb: clad_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
        }

        // 高惠 2.1 对齐：设备法兰按 NB/T 47027-2012 生成重型六角螺母(H=d，无平垫圈) + 配对法兰贯通单套螺柱
        if let MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            bolt_count,
            pn_mpa,
            ..
        } = &mc.kind
            && let Some((grip_z0, grip_z1)) = task.eq_bolt_plan
        {
            let ri = (*inner_diameter_mm * 0.5) as f32;
            let ro = (*outer_diameter_mm * 0.5) as f32;
            let (n_bolts, default_bcd_r, hole_r) =
                equipment_flange_bolt_layout(ri, ro, *bolt_count);
            let bcd_r = if task.extra_meta.flange_bcd_mm > 0.0 {
                (task.extra_meta.flange_bcd_mm * 0.5) as f32
            } else {
                default_bcd_r
            };
            let pn_bar = (*pn_mpa * 10.0).round().max(2.0) as u32;
            let dn_u32 = inner_diameter_mm.round().max(100.0) as u32;
            let std_vf = pv_standards::StandardsCatalog::find_vessel_flange(
                pv_standards::VesselFlangeType::LongWeldNeck,
                pn_bar,
                dn_u32,
            )
            .or_else(|| {
                pv_standards::StandardsCatalog::find_vessel_flange(
                    pv_standards::VesselFlangeType::TypeBFlatWeld,
                    pn_bar,
                    dn_u32,
                )
            })
            .or_else(|| {
                pv_standards::StandardsCatalog::find_vessel_flange(
                    pv_standards::VesselFlangeType::TypeAFlatWeld,
                    pn_bar,
                    dn_u32,
                )
            });
            let hole_dia_mm = std_vf
                .map(|vf| vf.bolt_hole_dia as f32)
                .unwrap_or(hole_r * 2.0);
            let bolt_dia_mm = task
                .extra_meta
                .flange_bolt_dia_mm
                .filter(|v| *v > 0.0)
                .map(|v| v.round().clamp(12.0, 80.0) as u32)
                .unwrap_or_else(|| infer_standard_metric_dia_from_hole_mm(hole_dia_mm));
            let grip_span = (grip_z1 - grip_z0).abs().max(16.0);
            let lining_extra = if doc.lining.extend_bolts && doc.lining.kind != LiningKind::None {
                doc.lining.thickness_mm * 2.0
            } else {
                0.0
            };
            let stud_calc = pv_standards::StandardsCatalog::calc_nbt47027_stud(
                f64::from(bolt_dia_mm),
                f64::from(grip_span) * 0.5,
                0.0,
                lining_extra,
            );
            let eff_stud_len = task
                .extra_meta
                .flange_stud_length_mm
                .filter(|v| *v > 0.0)
                .map(|l| l + lining_extra)
                .unwrap_or(stud_calc.standard_length_mm);
            let bolt_unit = make_standard_stud_bolt_assembly_with_len(
                stud_calc.bolt_dia_mm,
                grip_z0,
                grip_z1,
                true,
                false,
                Some(eff_stud_len as f32),
            );
            let bolt_spec_label = format!(
                "{} M{}×{:.0} (重型六角螺母) ×{n_bolts}",
                stud_calc.standard, stud_calc.bolt_dia_mm, eff_stud_len
            );
            let radial_explode = (ro * 0.48).clamp(150.0, 420.0);
            let unit_aabb = bolt_unit.compute_aabb();
            let mut bolts_aabb = Aabb::empty();
            let mut bolt_instances = Vec::with_capacity(n_bolts as usize);
            let rgba = [
                224.0 / 255.0,
                196.0 / 255.0,
                66.0 / 255.0,
                f32::from(mc.visual.alpha) / 255.0,
            ];
            for bi in 0..n_bolts {
                let ang = bolt_hole_angle_deg(n_bolts, bi).to_radians() as f32;
                let local_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
                let bx = bcd_r * local_dir.x;
                let by = bcd_r * local_dir.y;
                let bolt_xform =
                    task.local_to_world * Mat4::from_translation(Vec3::new(bx, by, 0.0));
                bolts_aabb.union(&transform_aabb(&unit_aabb, bolt_xform));
                bolt_instances.push(InstanceRaw {
                    model: bolt_xform.to_cols_array_2d(),
                    color: rgba,
                });
            }
            let bolt_sub_key = "螺柱/螺母组";
            node_aabb.union(&bolts_aabb);
            node_instances += bolt_instances.len();
            let _ = radial_explode;
            node_fasteners.push(InstancedFastenerBatch {
                node_id: mc.id,
                sub_part_key: Some(bolt_sub_key.to_string()),
                name: format!("{}-螺栓组", mc.name),
                type_label: "法兰紧固件".to_string(),
                spec: bolt_spec_label,
                assembly_stage: 3,
                unit_mesh: bolt_unit.into(),
                instances: bolt_instances.into(),
                explode_offset_mm: task.explode_offset_mm + task.axis_dir * 95.0,
                visible: mc.visual.visible && doc.is_subpart_visible(mc.id, bolt_sub_key),
                mfg_stage: mc.mfg.stage,
                aabb: bolts_aabb,
            });
        }

        (
            task.plan_idx,
            MainSlot::Miss {
                mc_id: mc.id,
                node: Box::new(CachedMainNode {
                    fingerprint: task.main_fp,
                    explode_base_mm: task.explode_offset_mm,
                    parts: node_parts,
                    instanced_fasteners: node_fasteners,
                    modeling_warnings: node_warnings,
                    props,
                    aabb: node_aabb,
                    triangle_count: node_tris,
                    instance_count: node_instances,
                }),
            },
        )
    };

    let eval_one_att = |task: &AttMissTask<'_>| -> (usize, usize, AttSlot) {
        let mut scratch = EvaluatedScene {
            total_aabb: Aabb::empty(),
            ..Default::default()
        };
        let mut att_dry = 0.0_f64;
        let mut att_outer = 0.0_f64;
        let mut att_wcg = [0.0_f64; 3];
        build_attachment(
            doc,
            task.att,
            task.ap,
            task.mc,
            task.local_to_world,
            task.parent_radius_mm,
            task.explode_offset_mm,
            task.use_att_brep,
            &mut scratch,
            &mut att_dry,
            &mut att_outer,
            &mut att_wcg,
        );
        for p in &scratch.parts {
            scratch.total_aabb.union(&p.aabb);
        }
        for b in &scratch.instanced_batches {
            scratch.total_aabb.union(&b.aabb);
        }
        for f in &scratch.instanced_fasteners {
            scratch.total_aabb.union(&f.aabb);
        }
        let att_props = scratch.props_by_id.get(&task.att.id).copied();
        (
            task.plan_idx,
            task.att_idx,
            AttSlot::Miss {
                att_id: task.att.id,
                node: Box::new(CachedAttachmentNode {
                    fingerprint: task.att_fp,
                    follows_parent_explode: !matches!(
                        task.att.kind,
                        AttachmentKind::TubeBundle { .. } | AttachmentKind::SphereColumns { .. }
                    ),
                    explode_base_mm: task.explode_offset_mm,
                    parts: scratch.parts,
                    instanced_batches: scratch.instanced_batches,
                    instanced_fasteners: scratch.instanced_fasteners,
                    modeling_warnings: scratch.modeling_warnings,
                    props: att_props,
                    aabb: scratch.total_aabb,
                    dry_weight_delta: att_dry,
                    total_outer_delta: att_outer,
                    weighted_cg_delta: att_wcg,
                    triangle_count: scratch.summary.triangle_count,
                    instance_count: scratch.summary.instance_count,
                }),
            },
        )
    };

    // 全文档有界工作窃取池并行计算（并发数钳位至 1..=8），避免大型文档冷加载派生数百线程；
    // 若工作线程异常退出，告警并在主线程兜底补算未完成构件，杜绝静默丢件
    let total_tasks = main_miss_tasks.len() + att_miss_tasks.len();
    if total_tasks >= 2 {
        let workers = std::thread::available_parallelism()
            .map_or(4, std::num::NonZeroUsize::get)
            .min(total_tasks)
            .clamp(1, 8);
        let next_idx = AtomicUsize::new(0);
        let main_len = main_miss_tasks.len();
        let main_tasks_ref = &main_miss_tasks;
        let att_tasks_ref = &att_miss_tasks;

        let (built_mains, built_atts, any_worker_failed) = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    scope.spawn(|| {
                        let mut local_mains = Vec::new();
                        let mut local_atts = Vec::new();
                        loop {
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            if idx >= total_tasks {
                                break;
                            }
                            if let Some(task) = main_tasks_ref.get(idx) {
                                local_mains.push(eval_one_main(task));
                            } else if let Some(task) = att_tasks_ref.get(idx - main_len) {
                                local_atts.push(eval_one_att(task));
                            }
                        }
                        (local_mains, local_atts)
                    })
                })
                .collect();

            let mut all_mains = Vec::with_capacity(main_miss_tasks.len());
            let mut all_atts = Vec::with_capacity(att_miss_tasks.len());
            let mut worker_failed = false;
            for h in handles {
                match h.join() {
                    Ok((m, a)) => {
                        all_mains.extend(m);
                        all_atts.extend(a);
                    }
                    Err(_) => {
                        worker_failed = true;
                    }
                }
            }
            (all_mains, all_atts, worker_failed)
        });

        for (plan_idx, slot) in built_mains {
            if let Some(plan) = main_plans.get_mut(plan_idx) {
                plan.slot = Some(slot);
            }
        }
        for (plan_idx, att_idx, slot) in built_atts {
            if let Some(plan) = main_plans.get_mut(plan_idx)
                && let Some(target) = plan.att_slots.get_mut(att_idx)
            {
                *target = Some(slot);
            }
        }

        if any_worker_failed {
            eprintln!(
                "[pv-kernel] 警告: 并行几何重建工作线程异常退出，已在主线程兜底补算未完成构件"
            );
            for task in &main_miss_tasks {
                if main_plans
                    .get(task.plan_idx)
                    .is_some_and(|p| p.slot.is_none())
                {
                    let (plan_idx, slot) = eval_one_main(task);
                    if let Some(plan) = main_plans.get_mut(plan_idx) {
                        plan.slot = Some(slot);
                    }
                }
            }
            for task in &att_miss_tasks {
                if main_plans
                    .get(task.plan_idx)
                    .and_then(|p| p.att_slots.get(task.att_idx))
                    .is_some_and(Option::is_none)
                {
                    let (plan_idx, att_idx, slot) = eval_one_att(task);
                    if let Some(plan) = main_plans.get_mut(plan_idx)
                        && let Some(target) = plan.att_slots.get_mut(att_idx)
                    {
                        *target = Some(slot);
                    }
                }
            }
        }
    } else {
        for task in &main_miss_tasks {
            let (plan_idx, slot) = eval_one_main(task);
            if let Some(plan) = main_plans.get_mut(plan_idx) {
                plan.slot = Some(slot);
            }
        }
        for task in &att_miss_tasks {
            let (plan_idx, att_idx, slot) = eval_one_att(task);
            if let Some(plan) = main_plans.get_mut(plan_idx)
                && let Some(target) = plan.att_slots.get_mut(att_idx)
            {
                *target = Some(slot);
            }
        }
    }

    let mut weighted_cg = [0.0_f64; 3];
    let mut dry_weight = 0.0_f64;
    let mut total_vol = 0.0_f64;
    let mut total_outer = 0.0_f64;
    let mut total_inner = 0.0_f64;
    let mut any_explode_changed = false;

    for plan in main_plans {
        if let Some(main_slot) = plan.slot {
            match main_slot {
                MainSlot::Hit(mc_id, current_explode) => {
                    if let Some(cached) = cache.main_nodes.get_mut(&mc_id) {
                        let delta = current_explode - cached.explode_base_mm;
                        if delta.length_squared() > 1e-6 {
                            for p in &mut cached.parts {
                                p.explode_offset_mm += delta;
                            }
                            for f in &mut cached.instanced_fasteners {
                                f.explode_offset_mm += delta;
                            }
                            cached.explode_base_mm = current_explode;
                            any_explode_changed = true;
                        }
                        let props = cached.props;
                        scene.total_aabb.union(&cached.aabb);
                        dry_weight += props.weight_kg;
                        total_vol += props.internal_volume_m3;
                        total_outer += props.outer_area_m2;
                        total_inner += props.inner_area_m2;
                        for i in 0..3 {
                            weighted_cg[i] += props.cg_world_mm[i] * props.weight_kg;
                        }
                        scene.props_by_id.insert(mc_id, props);
                        scene.summary.triangle_count += cached.triangle_count;
                        scene.summary.instance_count += cached.instance_count;
                        scene.parts.extend(cached.parts.iter().cloned());
                        scene
                            .instanced_fasteners
                            .extend(cached.instanced_fasteners.iter().cloned());
                        scene
                            .modeling_warnings
                            .extend(cached.modeling_warnings.iter().cloned());
                    }
                }
                MainSlot::Miss { mc_id, node } => {
                    let props = node.props;
                    scene.total_aabb.union(&node.aabb);
                    dry_weight += props.weight_kg;
                    total_vol += props.internal_volume_m3;
                    total_outer += props.outer_area_m2;
                    total_inner += props.inner_area_m2;
                    for i in 0..3 {
                        weighted_cg[i] += props.cg_world_mm[i] * props.weight_kg;
                    }
                    scene.props_by_id.insert(mc_id, props);
                    scene.summary.triangle_count += node.triangle_count;
                    scene.summary.instance_count += node.instance_count;
                    scene.parts.extend(node.parts.iter().cloned());
                    scene
                        .instanced_fasteners
                        .extend(node.instanced_fasteners.iter().cloned());
                    scene
                        .modeling_warnings
                        .extend(node.modeling_warnings.iter().cloned());
                    cache.main_nodes.insert(mc_id, *node);
                }
            }
        }

        for slot in plan.att_slots.into_iter().flatten() {
            match slot {
                AttSlot::Hit(att_id, current_explode) => {
                    if let Some(cached) = cache.attachment_nodes.get_mut(&att_id) {
                        if cached.follows_parent_explode {
                            let delta = current_explode - cached.explode_base_mm;
                            if delta.length_squared() > 1e-6 {
                                for p in &mut cached.parts {
                                    p.explode_offset_mm += delta;
                                }
                                for b in &mut cached.instanced_batches {
                                    b.explode_offset_mm += delta;
                                }
                                for f in &mut cached.instanced_fasteners {
                                    f.explode_offset_mm += delta;
                                }
                                cached.explode_base_mm = current_explode;
                                any_explode_changed = true;
                            }
                        }
                        scene.total_aabb.union(&cached.aabb);
                        dry_weight += cached.dry_weight_delta;
                        total_outer += cached.total_outer_delta;
                        for i in 0..3 {
                            weighted_cg[i] += cached.weighted_cg_delta[i];
                        }
                        if let Some(p) = cached.props {
                            scene.props_by_id.insert(att_id, p);
                        }
                        scene.summary.triangle_count += cached.triangle_count;
                        scene.summary.instance_count += cached.instance_count;
                        scene.parts.extend(cached.parts.iter().cloned());
                        scene
                            .instanced_batches
                            .extend(cached.instanced_batches.iter().cloned());
                        scene
                            .instanced_fasteners
                            .extend(cached.instanced_fasteners.iter().cloned());
                        scene
                            .modeling_warnings
                            .extend(cached.modeling_warnings.iter().cloned());
                    }
                }
                AttSlot::Miss { att_id, node } => {
                    scene.total_aabb.union(&node.aabb);
                    dry_weight += node.dry_weight_delta;
                    total_outer += node.total_outer_delta;
                    for i in 0..3 {
                        weighted_cg[i] += node.weighted_cg_delta[i];
                    }
                    if let Some(p) = node.props {
                        scene.props_by_id.insert(att_id, p);
                    }
                    scene.summary.triangle_count += node.triangle_count;
                    scene.summary.instance_count += node.instance_count;
                    scene.parts.extend(node.parts.iter().cloned());
                    scene
                        .instanced_batches
                        .extend(node.instanced_batches.iter().cloned());
                    scene
                        .instanced_fasteners
                        .extend(node.instanced_fasteners.iter().cloned());
                    scene
                        .modeling_warnings
                        .extend(node.modeling_warnings.iter().cloned());
                    cache.attachment_nodes.insert(att_id, *node);
                }
            }
        }
    }

    cache.retain_live_nodes(&live_main, &live_att);
    cache.last_stats = stats;

    // 100% 命中且拓扑无增删、爆炸基准位移未变时复用既有 revision，消除显存抖动
    let topo_unchanged = stats.main_misses == 0
        && stats.attachment_misses == 0
        && cache.main_nodes.len() == prev_main_count
        && cache.attachment_nodes.len() == prev_att_count
        && !any_explode_changed
        && cache.last_revision != 0;
    scene.revision = if topo_unchanged {
        cache.last_revision
    } else {
        let rev = NEXT_SCENE_REVISION.fetch_add(1, Ordering::Relaxed);
        cache.last_revision = rev;
        rev
    };

    // 计算整机重心与三态重量
    if dry_weight > 1e-6 {
        for i in 0..3 {
            scene.summary.cg_world_mm[i] = weighted_cg[i] / dry_weight;
        }
    }

    let lining_weight = if doc.lining.kind != LiningKind::None && doc.lining.thickness_mm > 0.0 {
        total_inner * (doc.lining.thickness_mm / 1000.0) * doc.lining.kind.density_kg_m3()
    } else {
        0.0
    };

    let fluid_weight = total_vol * doc.meta.fluid_density_kg_m3;
    let water_weight = total_vol * 1000.0;

    scene.summary.dry_weight_kg = dry_weight;
    scene.summary.lining_weight_kg = lining_weight;
    scene.summary.operating_weight_kg = dry_weight + lining_weight + fluid_weight;
    scene.summary.hydro_test_weight_kg = dry_weight + lining_weight + water_weight;
    scene.summary.total_internal_vol_m3 = total_vol;
    scene.summary.total_outer_area_m2 = total_outer;
    scene.summary.total_inner_area_m2 = total_inner;
    scene.summary.tsg21_category = classify_tsg21(doc.meta.design_pressure_a_mpa, total_vol);

    // 执行管口与鞍座安全净距自检（基于 SharedMesh::uid 增量复用未变更零件对的精确净距结果）
    scene.clash_alerts = detect_nozzle_clearances_cached(&scene.parts, &mut cache.clearance_cache);

    // 执行建模几何完整性与主壳体水密性自检，确保模型真源缺陷显性暴露
    scene
        .modeling_warnings
        .extend(integrity::check_document_geometry_integrity(
            doc,
            &scene.parts,
        ));

    scene
}

/// 判断文件路径是否为 SolidCraft 原生工程包（`.sc`）
#[must_use]
pub fn is_solidcraft_sc_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sc"))
}

#[cfg(test)]
mod tests;
