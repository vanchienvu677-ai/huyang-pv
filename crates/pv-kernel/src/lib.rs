//! L2 参数化双表示几何内核
//!
//! 职责：
//! 1. 将 `PvDocument` 装配点链自动递推为世界空间高精度三角网格 + 黑色工程硬边轮廓线；
//! 2. 为换热管束生成 GPU Instancing 实例矩阵阵列（单次 DrawCall 支撑 20,000+ 根换热管）；
//! 3. 按核准国标公式精确计算单件与整机重量、体积、内外表面积、三态重量及 XYZ 重心；
//! 4. 提供 Möller–Trumbore 射线拾取（支持爆炸偏移与剖切面剔除）与包围盒安全净距检查。

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

pub mod heat_exchanger;
#[cfg(test)]
mod skirt_chair;

use glam::{Mat4, Quat, Vec3};
use heat_exchanger::{
    TubeBundleSpec, TubeLayoutOverrides, build_tube_bundle_assembly_with_overrides,
};
use pv_geom::formulas;
use pv_geom::{Aabb, CadMesh, InstanceRaw, MeshVertex, PhysicalProps};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, InternalBaffleKind, JacketKind, LegType,
    LiftingLugKind, LiningKind, MainComponent, MainComponentKind, MfgStage, NodeId, Orientation,
    PartVisual, PvDocument, SafetyReliefKind, SightGlassKind, SphericalHeadKind,
    TowerInternalKind, spherical_head_dome_height_mm,
};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

static NEXT_SCENE_REVISION: AtomicU64 = AtomicU64::new(1);
static MESH_PRECISION_LEVEL: AtomicU8 = AtomicU8::new(3);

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
fn scale_radial_segs(base: usize) -> usize {
    let lvl = mesh_precision();
    if base <= 12 {
        // 螺栓杆与实例化换热管适度加密，兼顾万管实例化性能与圆柱圆滑度
        return match lvl {
            1 => base.max(8),
            2 => (base * 3 / 2).max(12),
            3 => (base * 2).max(16),
            4 => (base * 5 / 2).max(20),
            _ => (base * 3).max(24),
        };
    }
    let num = match lvl {
        1 => base.max(32),
        2 => (base * 3 / 2).max(48),
        3 => (base * 5 / 2).max(96),    // 默认 3 档：base=48 -> 120 段；base=28 -> 72 段
        4 => (base * 7 / 2).max(144),   // 4 档：base=48 -> 168 段；base=28 -> 100 段
        _ => (base * 5).max(192),       // 5 档：base=48 -> 240 段；base=28 -> 140 段
    };
    num.max(16).div_ceil(4) * 4
}

/// 按当前精度档位（1..=5）缩放封头/球壳经向分段数
#[must_use]
fn scale_meridional_segs(base: usize) -> usize {
    match mesh_precision() {
        1 => base.max(16),
        2 => (base * 3 / 2).max(24),
        3 => (base * 5 / 2).max(40),  // 默认 3 档：经向 40 段（消除封头弧度折角感）
        4 => (base * 7 / 2).max(56),  // 4 档：56 段
        _ => (base * 5).max(72),      // 5 档：72 段
    }
}

/// 按当前精度档位缩放壳体开孔局部相贯线加密段数
#[must_use]
fn scale_hole_refine(base: usize) -> usize {
    match mesh_precision() {
        1 => base.max(16),
        2 => (base * 3 / 2).max(24),
        3 => (base * 9 / 4).max(36),  // 默认 3 档：开孔局部 36 段
        4 => (base * 3).max(48),      // 4 档：48 段
        _ => (base * 4).max(64),      // 5 档：64 段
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
    /// 实体与硬边网格
    pub mesh: CadMesh,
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
    /// 单位管段模板网格（半径 1、长度 1 沿 +Z）
    pub unit_mesh: CadMesh,
    /// 全部实例矩阵与颜色
    pub instances: Vec<InstanceRaw>,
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
    /// 湖阳 14 列快速估算含税报价（元）
    pub estimated_quote_cny: f64,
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
    /// 按节点 ID 快速索引物理属性
    pub props_by_id: HashMap<NodeId, PhysicalProps>,
    /// 整机总包围盒
    pub total_aabb: Aabb,
    /// 整机汇总统计
    pub summary: VesselSummary,
    /// 净距与干涉检查列表
    pub clash_alerts: Vec<ClashAlert>,
}

/// 只读参考底模保留节点 ID 起始值（与文档正常自增 NodeId 彻底隔离）
pub const REFERENCE_NODE_ID_BASE: NodeId = u64::MAX - 10_000;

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
        mesh,
        aabb,
        props: PhysicalProps::default(),
        nozzle_label: None,
    }
}

/// 射线拾取命中结果
#[derive(Debug, Clone, Copy)]
pub struct RayHit {
    /// 命中的构件节点 ID
    pub node_id: NodeId,
    /// 射线距离参数 t（mm）
    pub distance_mm: f32,
    /// 世界空间精确命中点（mm，供两点测量）
    pub point_mm: Vec3,
}

/// 将整个 `PvDocument` 实时求值为 3D 场景与精确物理数据
#[must_use]
pub fn evaluate_document(doc: &PvDocument) -> EvaluatedScene {
    let mut scene = EvaluatedScene {
        revision: NEXT_SCENE_REVISION.fetch_add(1, Ordering::Relaxed),
        total_aabb: Aabb::empty(),
        ..Default::default()
    };

    let mut weighted_cg = [0.0_f64; 3];
    let mut dry_weight = 0.0_f64;
    let mut total_vol = 0.0_f64;
    let mut total_outer = 0.0_f64;
    let mut total_inner = 0.0_f64;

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

        let mut cursor_mm = 0.0_f64;

        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let prev_mc = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev_mc, mc);
            let advance = mc.kind.axial_advance_mm();
            let seg_cursor_mm = if nested_in_skirt {
                cursor_mm - advance
            } else {
                cursor_mm
            };
            let seg_origin = origin + axis_dir * (seg_cursor_mm as f32);
            let local_to_world = Mat4::from_translation(seg_origin) * Mat4::from_quat(base_rot);

            let (mut mesh, mut props, is_shell) = build_main_component(mc);
            // 将网格变换到世界坐标系
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&mesh, local_to_world);
            mesh = world_mesh;

            let cg_local = Vec3::new(0.0, 0.0, props.cg_offset_mm as f32);
            let cg_world = local_to_world.transform_point3(cg_local);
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
            scene.total_aabb.union(&aabb);

            let seg_center_axial = (seg_cursor_mm + advance * 0.5) as f32;
            let explode_scale = (seg_center_axial - half_len) * 0.35;
            // 卧式釜式扩径壳体/管束外筒在爆炸视图中轻微上浮，露出内部彩色管束（对标高惠 PV 3E128 爆炸效果）
            let has_bundle = mc
                .attachments
                .iter()
                .any(|a| matches!(a.kind, AttachmentKind::TubeBundle { .. }));
            let shell_lift = if is_shell
                && ap.orientation == Orientation::Horizontal
                && (has_bundle || mc.kind.end_diameter_mm() >= 1400.0)
            {
                Vec3::Z * 260.0
            } else {
                Vec3::ZERO
            };
            let explode_offset_mm = axis_dir * explode_scale + shell_lift;

            dry_weight += props.weight_kg;
            total_vol += props.internal_volume_m3;
            total_outer += props.outer_area_m2;
            total_inner += props.inner_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * props.weight_kg;
            }

            scene.props_by_id.insert(mc.id, props);
            scene.summary.triangle_count += mesh.indices.len() / 3;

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
                        mc.kind.spec_description(),
                        clad.clad_material,
                        mc.material,
                        clad.clad_thickness_mm
                    )
                }
            } else {
                mc.kind.spec_description()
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
            scene.parts.push(RenderPart {
                node_id: mc.id,
                sub_part_key: main_sub_key,
                name: mc.name.clone(),
                type_label: mc.kind.type_label().to_string(),
                spec: render_spec,
                is_shell,
                visual: main_visual,
                mfg_stage: mc.mfg.stage,
                explode_offset_mm,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh,
                aabb,
                props,
                nozzle_label: None,
            });

            // 裙座基础环 + 螺栓座 + 筋板作为独立子零件输出，支持子零件级独立显隐
            if let Some(chair_local) = build_skirt_chair_mesh(mc) {
                let mut chair_world = CadMesh::default();
                chair_world.append_transformed(&chair_local, local_to_world);
                let chair_aabb = chair_world.compute_aabb();
                scene.total_aabb.union(&chair_aabb);
                scene.summary.triangle_count += chair_world.indices.len() / 3;
                let chair_sub_key = "螺栓座（基础环/筋板/盖板）";
                let mut chair_visual = mc.visual;
                chair_visual.visible =
                    mc.visual.visible && doc.is_subpart_visible(mc.id, chair_sub_key);
                scene.parts.push(RenderPart {
                    node_id: mc.id,
                    sub_part_key: Some(chair_sub_key.to_string()),
                    name: format!("{}-螺栓座", mc.name),
                    type_label: "裙座螺栓座".to_string(),
                    spec: mc.kind.spec_description(),
                    is_shell: false,
                    visual: chair_visual,
                    mfg_stage: mc.mfg.stage,
                    explode_offset_mm,
                    bundle_pull_offset_mm: Vec3::ZERO,
                    mesh: chair_world,
                    aabb: chair_aabb,
                    props: PhysicalProps::default(),
                    nozzle_label: None,
                });
            }

            if clad.is_active()
                && let Some(clad_local) = build_clad_inner_mesh(mc, clad.clad_thickness_mm)
            {
                let mut clad_world = CadMesh::default();
                clad_world.append_transformed(&clad_local, local_to_world);
                let clad_aabb = clad_world.compute_aabb();
                scene.summary.triangle_count += clad_world.indices.len() / 3;
                scene.parts.push(RenderPart {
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
                    explode_offset_mm,
                    bundle_pull_offset_mm: Vec3::ZERO,
                    mesh: clad_world,
                    aabb: clad_aabb,
                    props: PhysicalProps::default(),
                    nozzle_label: None,
                });
            }

            // 高惠 PV 风格：设备法兰螺栓圈独立成套分色并沿径向炸开成环（螺柱半径小于法兰孔半径以露出孔壁与间隙）
            if let MainComponentKind::EquipmentFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                height_mm,
                bolt_count,
                flipped,
                ..
            } = &mc.kind
            {
                let ri = (*inner_diameter_mm * 0.5) as f32;
                let ro = (*outer_diameter_mm * 0.5) as f32;
                let h = *height_mm as f32;
                let (n_bolts, bcd_r, hole_r) = equipment_flange_bolt_layout(ri, ro, *bolt_count);
                let bolt_r = (hole_r * 0.78).max(5.5);
                let bolt_unit = make_solid_cylinder(bolt_r, h * 1.15, 12);
                let radial_explode = (ro * 0.48).clamp(150.0, 420.0);
                let bolt_palette: [(u8, u8, u8); 4] = [
                    (228, 198, 56),
                    (214, 92, 186),
                    (68, 196, 214),
                    (98, 206, 128),
                ];
                let bz = if *flipped { h * 0.10 } else { -h * 0.25 };
                for bi in 0..n_bolts {
                    // SEC-17 / HG/T 20592-2009 4.0.3：设备法兰螺栓孔严格跨对称轴均布
                    let ang = bolt_hole_angle_deg(n_bolts, bi).to_radians() as f32;
                    let local_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
                    let bx = bcd_r * local_dir.x;
                    let by = bcd_r * local_dir.y;
                    let bolt_xform = local_to_world * Mat4::from_translation(Vec3::new(bx, by, bz));
                    let mut bolt_world = CadMesh::default();
                    bolt_world.append_transformed(&bolt_unit, bolt_xform);
                    let bolt_aabb = bolt_world.compute_aabb();
                    scene.summary.triangle_count += bolt_world.indices.len() / 3;
                    let world_radial = local_to_world.transform_vector3(local_dir).normalize_or_zero();
                    let (br, bg, bb) = bolt_palette[(bi as usize) % bolt_palette.len()];
                    let bolt_sub_key = "螺柱/螺母组";
                    scene.parts.push(RenderPart {
                        node_id: mc.id,
                        sub_part_key: Some(bolt_sub_key.to_string()),
                        name: format!("{}-螺栓{}", mc.name, bi + 1),
                        type_label: "法兰紧固件".to_string(),
                        spec: format!("M{:.0}×{n_bolts}", bolt_r * 2.0),
                        is_shell: false,
                        visual: PartVisual {
                            r: br,
                            g: bg,
                            b: bb,
                            alpha: 255,
                            visible: mc.visual.visible
                                && doc.is_subpart_visible(mc.id, bolt_sub_key),
                        },
                        mfg_stage: mc.mfg.stage,
                        explode_offset_mm: explode_offset_mm + world_radial * radial_explode,
                        bundle_pull_offset_mm: Vec3::ZERO,
                        mesh: bolt_world,
                        aabb: bolt_aabb,
                        props: PhysicalProps::default(),
                        nozzle_label: None,
                    });
                }
            }

            // 构建寄生在此主构件上的全部附属件
            let parent_radius_mm = mc.kind.end_diameter_mm() * 0.5;
            for att in &mc.attachments {
                build_attachment(
                    doc,
                    att,
                    ap,
                    mc,
                    local_to_world,
                    parent_radius_mm,
                    explode_offset_mm,
                    &mut scene,
                    &mut dry_weight,
                    &mut total_outer,
                    &mut weighted_cg,
                );
            }

            if !nested_in_skirt {
                cursor_mm += advance;
            }
        }
    }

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

    // 湖阳 14 列快速联动估价（主材+加工+特种内衬+油漆+包运+管理费15%+增值税13%）
    let steel_cost = (dry_weight / 0.85) * 6.8;
    let labor_rate = if doc.meta.design_pressure_a_mpa >= 0.1 {
        5000.0
    } else {
        3500.0
    };
    let labor_cost = (dry_weight / 1000.0) * labor_rate;
    let lining_cost = total_inner * doc.lining.kind.default_price_cny_m2();
    let paint_cost = total_outer * 50.0;
    let subtotal = steel_cost * 1.08 + labor_cost + lining_cost + paint_cost + 2500.0;
    scene.summary.estimated_quote_cny = subtotal * 1.15 * 1.13;

    // 执行管口与鞍座安全净距自检（借鉴 SolidCraft `inspect.clearance` 与高惠第 24 篇）
    scene.clash_alerts = detect_nozzle_clearances(&scene.parts);

    scene
}


/// 计算装配点局部坐标系到世界空间的旋转四元数（统一承接标准立/卧/斜及自定义 `AssemblyFrame`）
fn assembly_frame_quat(ap: &AssemblyPoint) -> Quat {
    let (x, y, z) = ap.world_axes();
    let mat = Mat4::from_cols(
        glam::Vec4::new(x[0] as f32, x[1] as f32, x[2] as f32, 0.0),
        glam::Vec4::new(y[0] as f32, y[1] as f32, y[2] as f32, 0.0),
        glam::Vec4::new(z[0] as f32, z[1] as f32, z[2] as f32, 0.0),
        glam::Vec4::new(0.0, 0.0, 0.0, 1.0),
    );
    Quat::from_mat4(&mat)
}

/// 为启用复合板/堆焊的主承压壳体生成内表面复层实体网格（局部坐标，同步执行真实接管开孔）
fn build_clad_inner_mesh(mc: &MainComponent, clad_thk_mm: f64) -> Option<CadMesh> {
    let ct = (clad_thk_mm as f32).clamp(1.5, 25.0);
    match &mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            length_mm,
            ..
        } => {
            let ro = (*inner_diameter_mm * 0.5) as f32;
            let ri = (ro - ct).max(5.0);
            let openings = collect_shell_openings(mc, ri);
            Some(make_hollow_frustum_with_openings(
                ri,
                ro,
                ri,
                ro,
                0.0,
                *length_mm as f32,
                48,
                false,
                &openings,
            ))
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ri = ((*inner_diameter_mm * 0.5) as f32 - ct).max(10.0);
            let polar_hole_r = collect_polar_head_opening_radius(mc);
            let radial_openings = collect_head_radial_openings(mc, ri);
            Some(make_elliptical_head(
                ri,
                ct,
                *straight_flange_mm as f32,
                *flipped,
                48,
                16,
                polar_hole_r,
                &radial_openings,
            ))
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            length_mm,
            ..
        } => {
            let r1o = (*d1_mm * 0.5) as f32;
            let r2o = (*d2_mm * 0.5) as f32;
            let r1i = (r1o - ct).max(5.0);
            let r2i = (r2o - ct).max(5.0);
            let openings = collect_shell_openings(mc, 0.5 * (r1i + r2i));
            Some(make_hollow_frustum_with_openings(
                r1i,
                r1o,
                r2i,
                r2o,
                0.0,
                *length_mm as f32,
                48,
                false,
                &openings,
            ))
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let dome_h = spherical_head_dome_height_mm(
                *head_kind,
                *inner_diameter_mm,
                *crown_radius_mm,
                *knuckle_radius_mm,
            );
            let ri = ((*inner_diameter_mm * 0.5) as f32 - ct).max(10.0);
            let polar_hole_r = collect_polar_head_opening_radius(mc);
            let radial_openings = collect_head_radial_openings(mc, ri);
            Some(make_spherical_dished_head(
                *head_kind,
                ri,
                ct,
                (dome_h as f32 - ct).max(10.0),
                *straight_flange_mm as f32,
                *flipped,
                48,
                16,
                polar_hole_r,
                &radial_openings,
            ))
        }
        _ => None,
    }
}

/// 生成主构件网格与精确物理属性
fn build_main_component(mc: &MainComponent) -> (CadMesh, PhysicalProps, bool) {
    let rho = mc.density_kg_m3;
    match &mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => {
            let ri = (*inner_diameter_mm * 0.5) as f32;
            let ro = ri + (*thickness_mm as f32);
            let len = *length_mm as f32;
            let openings = collect_shell_openings(mc, ri);
            let mesh = make_hollow_frustum_with_openings(ri, ro, ri, ro, 0.0, len, 48, true, &openings);

            let solid_vol =
                formulas::cylinder_solid_volume_m3(*inner_diameter_mm, *thickness_mm, *length_mm);
            let inner_vol = formulas::cylinder_internal_volume_m3(*inner_diameter_mm, *length_mm);
            let outer_area =
                PI * ((*inner_diameter_mm + 2.0 * *thickness_mm) / 1000.0) * (*length_mm / 1000.0);
            let inner_area = PI * (*inner_diameter_mm / 1000.0) * (*length_mm / 1000.0);
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: inner_vol,
                outer_area_m2: outer_area,
                inner_area_m2: inner_area,
                cg_offset_mm: *length_mm * 0.5,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: PI * (*inner_diameter_mm + *thickness_mm),
            };
            (mesh, props, true)
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ri = (*inner_diameter_mm * 0.5) as f32;
            let polar_hole_r = collect_polar_head_opening_radius(mc);
            let radial_openings = collect_head_radial_openings(mc, ri);
            let mesh = make_elliptical_head(
                ri,
                *thickness_mm as f32,
                *straight_flange_mm as f32,
                *flipped,
                48,
                16,
                polar_hole_r,
                &radial_openings,
            );
            let inner_area =
                formulas::elliptical_head_2to1_surface_area_m2(*inner_diameter_mm, *straight_flange_mm);
            let outer_area = formulas::elliptical_head_2to1_surface_area_m2(
                *inner_diameter_mm + 2.0 * *thickness_mm,
                *straight_flange_mm,
            );
            let solid_vol = 0.5 * (inner_area + outer_area) * (*thickness_mm / 1000.0);
            let inner_vol =
                formulas::elliptical_head_2to1_volume_m3(*inner_diameter_mm, *straight_flange_mm);
            let total_h = *inner_diameter_mm * 0.25 + *straight_flange_mm;
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: inner_vol,
                outer_area_m2: outer_area,
                inner_area_m2: inner_area,
                cg_offset_mm: total_h * 0.55,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: formulas::elliptical_head_blank_diameter_mm(
                    *inner_diameter_mm,
                    *straight_flange_mm,
                    *thickness_mm,
                ),
            };
            (mesh, props, true)
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let r1i = (*d1_mm * 0.5) as f32;
            let r2i = (*d2_mm * 0.5) as f32;
            let t = *thickness_mm as f32;
            let openings = collect_shell_openings(mc, 0.5 * (r1i + r2i));
            let mesh = make_hollow_frustum_with_openings(
                r1i,
                r1i + t,
                r2i,
                r2i + t,
                0.0,
                *length_mm as f32,
                48,
                true,
                &openings,
            );
            let (solid_vol, inner_vol, outer_area, inner_area) =
                formulas::cone_props(*d1_mm, *d2_mm, *thickness_mm, *length_mm);
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: inner_vol,
                outer_area_m2: outer_area,
                inner_area_m2: inner_area,
                cg_offset_mm: *length_mm * 0.5,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: PI * ((*d1_mm + *d2_mm) * 0.5 + *thickness_mm),
            };
            (mesh, props, true)
        }
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            bolt_count,
            flipped,
            ..
        } => {
            let ri = (*inner_diameter_mm * 0.5) as f32;
            let ro = (*outer_diameter_mm * 0.5) as f32;
            let h = *height_mm as f32;
            let (n_bolts, bcd_r, hole_r) = equipment_flange_bolt_layout(ri, ro, *bolt_count);
            let mesh = if *flipped {
                let mut neck = make_hollow_frustum(
                    ri,
                    ri + (ro - ri) * 0.22,
                    ri,
                    ri + (ro - ri) * 0.35,
                    0.0,
                    h * 0.45,
                    40,
                    true,
                );
                let ring = make_perforated_flange_ring(
                    ri,
                    ro,
                    h * 0.45,
                    h,
                    bcd_r,
                    hole_r,
                    n_bolts,
                    true,
                );
                neck.append_transformed(&ring, Mat4::IDENTITY);
                neck
            } else {
                let mut ring = make_perforated_flange_ring(
                    ri,
                    ro,
                    0.0,
                    h * 0.55,
                    bcd_r,
                    hole_r,
                    n_bolts,
                    true,
                );
                let neck = make_hollow_frustum(
                    ri,
                    ri + (ro - ri) * 0.35,
                    ri,
                    ri + (ro - ri) * 0.22,
                    h * 0.55,
                    h,
                    40,
                    false,
                );
                ring.append_transformed(&neck, Mat4::IDENTITY);
                ring
            };

            let solid_vol = PI
                * (((*outer_diameter_mm / 2000.0).powi(2) - (*inner_diameter_mm / 2000.0).powi(2))
                    * (*height_mm / 1000.0)
                    * 0.65);
            let outer_area = PI * (*outer_diameter_mm / 1000.0) * (*height_mm / 1000.0)
                + 0.5
                    * PI
                    * ((*outer_diameter_mm / 1000.0).powi(2)
                        - (*inner_diameter_mm / 1000.0).powi(2));
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: formulas::cylinder_internal_volume_m3(
                    *inner_diameter_mm,
                    *height_mm,
                ),
                outer_area_m2: outer_area,
                inner_area_m2: PI * (*inner_diameter_mm / 1000.0) * (*height_mm / 1000.0),
                cg_offset_mm: if *flipped { *height_mm * 0.55 } else { *height_mm * 0.45 },
                cg_world_mm: [0.0; 3],
                unfold_length_mm: *outer_diameter_mm,
            };
            (mesh, props, false)
        }
        MainComponentKind::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
        } => {
            let mesh = make_hollow_frustum(
                (*inner_diameter_mm * 0.5) as f32,
                (*outer_diameter_mm * 0.5) as f32,
                (*inner_diameter_mm * 0.5) as f32,
                (*outer_diameter_mm * 0.5) as f32,
                0.0,
                *thickness_mm as f32,
                40,
                true,
            );
            let solid_vol = PI
                * (((*outer_diameter_mm / 2000.0).powi(2) - (*inner_diameter_mm / 2000.0).powi(2))
                    * (*thickness_mm / 1000.0));
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: PI * (*outer_diameter_mm / 1000.0) * (*thickness_mm / 1000.0),
                inner_area_m2: 0.0,
                cg_offset_mm: *thickness_mm * 0.5,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: *outer_diameter_mm,
            };
            (mesh, props, false)
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            hole_count,
            ..
        } => {
            let r = (*outer_diameter_mm * 0.5) as f32;
            let mesh = make_solid_cylinder(r, *thickness_mm as f32, 48);
            // 精确扣除钻孔体积（高惠第 33 篇《重量计算的 N 种方式》）
            let gross_vol = PI * (*outer_diameter_mm / 2000.0).powi(2) * (*thickness_mm / 1000.0);
            let holes_vol = f64::from(*hole_count)
                * PI
                * (*tube_od_mm / 2000.0).powi(2)
                * (*thickness_mm / 1000.0);
            let solid_vol = (gross_vol - holes_vol).max(gross_vol * 0.25);
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: PI * (*outer_diameter_mm / 1000.0) * (*thickness_mm / 1000.0),
                inner_area_m2: 0.0,
                cg_offset_mm: *thickness_mm * 0.5,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: *outer_diameter_mm,
            };
            (mesh, props, false)
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => {
            let r_in = (*inner_diameter_mm * 0.5) as f32;
            let t = *thickness_mm as f32;
            let r_outer = r_in + t;
            let center = Vec3::new(0.0, 0.0, r_outer);
            let openings = collect_sphere_openings(mc, r_in, center);
            let mesh = make_uv_sphere_with_openings(r_in, t, center, 40, 24, &openings);
            let ri = *inner_diameter_mm / 2000.0;
            let ro = ri + *thickness_mm / 1000.0;
            let solid_vol = (4.0 / 3.0) * PI * (ro.powi(3) - ri.powi(3));
            let inner_vol = (4.0 / 3.0) * PI * ri.powi(3);
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: inner_vol,
                outer_area_m2: 4.0 * PI * ro * ro,
                inner_area_m2: 4.0 * PI * ri * ri,
                cg_offset_mm: *inner_diameter_mm * 0.5,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: PI * *inner_diameter_mm,
            };
            (mesh, props, true)
        }
        MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => {
            let r = (*outer_diameter_mm * 0.5) as f32;
            let holes = collect_disc_openings(mc, r);
            let mesh = make_perforated_disc_with_openings(r, *thickness_mm as f32, &holes, 40);
            let solid_vol = PI * (*outer_diameter_mm / 2000.0).powi(2) * (*thickness_mm / 1000.0);
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 2.0 * PI * (*outer_diameter_mm / 2000.0).powi(2),
                inner_area_m2: PI * (*outer_diameter_mm / 2000.0).powi(2),
                cg_offset_mm: *thickness_mm * 0.5,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: *outer_diameter_mm,
            };
            (mesh, props, false)
        }
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            base_ring_od_mm,
            base_ring_thickness_mm,
            anchor_bolt_count,
            anchor_bolt_circle_mm,
            chair_spec,
            ..
        } => {
            let r1 = (*bottom_diameter_mm * 0.5) as f32;
            let r2 = (*top_diameter_mm * 0.5) as f32;
            let t = *thickness_mm as f32;
            let openings = collect_shell_openings(mc, 0.5 * (r1 + r2));
            let mesh = make_hollow_frustum_with_openings(
                r1,
                r1 + t,
                r2,
                r2 + t,
                0.0,
                *height_mm as f32,
                48,
                true,
                &openings,
            );
            let (mut solid_vol, _, mut outer_area, inner_area) =
                formulas::cone_props(*bottom_diameter_mm, *top_diameter_mm, *thickness_mm, *height_mm);

            // 基础环 + 地脚螺栓座 + 径向筋板（NB/T 47041-2014，几何由 build_skirt_chair_mesh 独立输出以支持子件显隐，物理算量保持同源累加）
            let skirt_od = *bottom_diameter_mm + 2.0 * *thickness_mm;
            if *base_ring_od_mm > skirt_od && *base_ring_thickness_mm > 0.0 {
                let br_ro = (*base_ring_od_mm * 0.5) as f32;
                let radial_out = (br_ro - (r1 + t)).max(35.0);
                let br_ri = (r1 - radial_out.clamp(40.0, 140.0)).max(r1 * 0.85);
                let br_t = (*base_ring_thickness_mm as f32).clamp(12.0, 80.0);
                let br_area_m2 = PI
                    * ((f64::from(br_ro) / 1000.0).powi(2) - (f64::from(br_ri) / 1000.0).powi(2));
                let br_side_m2 = 2.0 * PI
                    * ((f64::from(br_ro) + f64::from(br_ri)) / 1000.0)
                    * (f64::from(br_t) / 1000.0);
                solid_vol += br_area_m2 * (f64::from(br_t) / 1000.0);
                outer_area += br_area_m2 * 2.0 + br_side_m2;

                if let Some(chair) = pv_model::skirt_chair_steel(
                    *bottom_diameter_mm,
                    skirt_od,
                    *base_ring_od_mm,
                    *base_ring_thickness_mm,
                    *anchor_bolt_count,
                    *anchor_bolt_circle_mm,
                    chair_spec,
                ) {
                    solid_vol += chair.total_volume_m3();
                    outer_area += chair.coat_area_m2;
                }
            }

            // 裙座为敞口非承压支座：油漆/防火面积包含裙座内外壁 + 基础环 + 螺栓座盖板与筋板，且不计入容器介质内衬面积
            let total_coat_area = outer_area + inner_area;
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: total_coat_area,
                inner_area_m2: 0.0,
                cg_offset_mm: *height_mm * 0.45,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: PI * *bottom_diameter_mm,
            };
            (mesh, props, false)
        }
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            ..
        } => {
            let r = (*diameter_mm * 0.5) as f32;
            let t = (*plate_thickness_mm).max(*annular_ring_thickness_mm) as f32;
            let holes = collect_disc_openings(mc, r);
            let mesh = make_perforated_disc_with_openings(r, t.max(6.0), &holes, 48);
            let area_m2 = PI * (*diameter_mm / 2000.0).powi(2);
            let avg_t_m = 0.5 * (*plate_thickness_mm + *annular_ring_thickness_mm) / 1000.0;
            let solid_vol = area_m2 * avg_t_m;
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: area_m2,
                inner_area_m2: area_m2,
                cg_offset_mm: *plate_thickness_mm * 0.5,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: *diameter_mm,
            };
            (mesh, props, false)
        }
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            ..
        } => {
            let r_base = (*diameter_mm * 0.5) as f32;
            let h = (*rise_height_mm as f32).max(100.0);
            let t = (*thickness_mm as f32).max(5.0);
            let polar_r = collect_polar_head_opening_radius(mc);
            let r_top_in = polar_r.max(12.0).min((r_base - t - 20.0).max(12.0));
            let radial_openings = collect_head_radial_openings(mc, r_base * 0.5);
            let mut mesh = make_hollow_frustum_with_openings(
                r_base - t,
                r_base,
                r_top_in,
                r_top_in + t,
                0.0,
                h,
                48,
                true,
                &radial_openings,
            );
            // 放射状径向加强筋与顶环（对标高惠料仓/储罐拱顶结构）
            let rib_count = if *diameter_mm >= 4000.0 { 16usize } else { 12usize };
            let slant_len = (r_base * r_base + h * h).sqrt();
            let slope_ang = h.atan2(r_base);
            let rib_box = make_box(slant_len * 0.92, (t * 1.4).max(10.0), (t * 4.5).clamp(32.0, 80.0));
            for i in 0..rib_count {
                let yaw = (i as f32) * TAU / (rib_count as f32);
                let xf = Mat4::from_rotation_z(yaw)
                    * Mat4::from_translation(Vec3::new(r_base * 0.5, 0.0, h * 0.5 + t * 1.6))
                    * Mat4::from_rotation_y(slope_ang);
                mesh.append_transformed(&rib_box, xf);
            }
            let (solid_vol, inner_vol, outer_area, inner_area) =
                formulas::cone_props(*diameter_mm, 24.0, *thickness_mm, *rise_height_mm);
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: inner_vol,
                outer_area_m2: outer_area,
                inner_area_m2: inner_area,
                cg_offset_mm: *rise_height_mm * 0.35,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: PI * *diameter_mm,
            };
            (mesh, props, true)
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let dome_h = spherical_head_dome_height_mm(
                *head_kind,
                *inner_diameter_mm,
                *crown_radius_mm,
                *knuckle_radius_mm,
            );
            let ri = (*inner_diameter_mm * 0.5) as f32;
            let polar_hole_r = collect_polar_head_opening_radius(mc);
            let radial_openings = collect_head_radial_openings(mc, ri);
            let mesh = make_spherical_dished_head(
                *head_kind,
                ri,
                *thickness_mm as f32,
                dome_h as f32,
                *straight_flange_mm as f32,
                *flipped,
                48,
                16,
                polar_hole_r,
                &radial_openings,
            );
            let r_in_m = *inner_diameter_mm / 2000.0;
            let r_out_m = r_in_m + *thickness_mm / 1000.0;
            let h_m = dome_h / 1000.0;
            let sf_m = *straight_flange_mm / 1000.0;
            let inner_dome_area = PI * (r_in_m * r_in_m + h_m * h_m);
            let outer_dome_area = PI * (r_out_m * r_out_m + (h_m + *thickness_mm / 1000.0).powi(2));
            let inner_area = inner_dome_area + 2.0 * PI * r_in_m * sf_m;
            let outer_area = outer_dome_area + 2.0 * PI * r_out_m * sf_m;
            let solid_vol = 0.5 * (inner_area + outer_area) * (*thickness_mm / 1000.0);
            let inner_vol =
                (PI * h_m / 6.0) * (3.0 * r_in_m * r_in_m + h_m * h_m) + PI * r_in_m * r_in_m * sf_m;
            let total_h = dome_h + *straight_flange_mm;
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: inner_vol,
                outer_area_m2: outer_area,
                inner_area_m2: inner_area,
                cg_offset_mm: total_h * 0.52,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: (2.0 * (r_in_m * r_in_m + h_m * h_m).sqrt() + 2.0 * sf_m) * 1000.0,
            };
            (mesh, props, true)
        }
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
            wave_count,
            wave_height_mm,
            wave_pitch_mm,
            ply_count,
            ..
        } => {
            let ri = (*inner_diameter_mm * 0.5) as f32;
            let t = (*thickness_mm as f32).max(2.0);
            let len = (*length_mm as f32).max(120.0);
            let waves = (*wave_count).clamp(1, 16);
            let wh = (*wave_height_mm as f32).clamp(15.0, 180.0);
            let wp = (*wave_pitch_mm as f32).max(20.0);
            let mesh = make_expansion_joint_mesh(ri, t, len, waves, wh, wp, 44);
            let bellows_thk_mm = (f64::from((*ply_count).max(1)) * 1.5).max(1.5);
            let end_len_mm = (*length_mm - f64::from(waves) * *wave_pitch_mm).max(60.0);
            let end_vol = formulas::cylinder_solid_volume_m3(*inner_diameter_mm, *thickness_mm, end_len_mm);
            let developed_bellows_len_mm =
                f64::from(waves) * (PI * *wave_height_mm + (*wave_pitch_mm * 0.5));
            let d_mean_mm = *inner_diameter_mm + *wave_height_mm;
            let bellows_vol =
                PI * (d_mean_mm / 1000.0) * (bellows_thk_mm / 1000.0) * (developed_bellows_len_mm / 1000.0);
            let solid_vol = end_vol + bellows_vol;
            let inner_vol = formulas::cylinder_internal_volume_m3(*inner_diameter_mm, *length_mm);
            let outer_area =
                PI * ((d_mean_mm + *wave_height_mm) / 1000.0) * (developed_bellows_len_mm / 1000.0)
                    + PI * ((*inner_diameter_mm + 2.0 * *thickness_mm) / 1000.0) * (end_len_mm / 1000.0);
            let inner_area = PI * (*inner_diameter_mm / 1000.0) * (*length_mm / 1000.0);
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: inner_vol,
                outer_area_m2: outer_area,
                inner_area_m2: inner_area,
                cg_offset_mm: *length_mm * 0.5,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: PI * d_mean_mm,
            };
            (mesh, props, true)
        }
    }
}

/// 计算变径主壳体在给定轴向偏移处的局部内半径（mm）
fn shell_local_inner_radius_mm(
    kind: &MainComponentKind,
    axial_offset_mm: f64,
    fallback_r: f64,
) -> f64 {
    match kind {
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            length_mm,
            ..
        } => {
            let t = (axial_offset_mm / length_mm.max(1.0)).clamp(0.0, 1.0);
            0.5 * (d1_mm + (d2_mm - d1_mm) * t)
        }
        MainComponentKind::Skirt {
            bottom_diameter_mm,
            top_diameter_mm,
            height_mm,
            ..
        } => {
            let t = (axial_offset_mm / height_mm.max(1.0)).clamp(0.0, 1.0);
            0.5 * (bottom_diameter_mm + (top_diameter_mm - bottom_diameter_mm) * t)
        }
        _ => fallback_r,
    }
}

/// 返回端盖/封头外表面在给定径向偏心半径处的局部轴向高度、全长及是否反向朝向（供极轴与偏心接管贴合及外法向拉伸）
fn axial_head_outer_surface_z_mm(
    kind: &MainComponentKind,
    ecc_r_mm: f64,
) -> Option<(f32, f32, bool)> {
    let ecc_r = ecc_r_mm.abs();
    match kind {
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ro = inner_diameter_mm * 0.5 + thickness_mm;
            let ho = ro * 0.5;
            let ratio = (ecc_r / ro.max(1.0)).clamp(0.0, 0.94);
            let surf_z = (*straight_flange_mm + ho * (1.0 - ratio * ratio).sqrt()) as f32;
            Some((surf_z, kind.axial_advance_mm() as f32, *flipped))
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ro = inner_diameter_mm * 0.5 + thickness_mm;
            let dome_h = spherical_head_dome_height_mm(
                *head_kind,
                *inner_diameter_mm,
                *crown_radius_mm,
                *knuckle_radius_mm,
            );
            let ratio = (ecc_r / ro.max(1.0)).clamp(0.0, 0.94);
            let surf_z =
                (*straight_flange_mm + (dome_h + *thickness_mm) * (1.0 - ratio * ratio).sqrt())
                    as f32;
            Some((surf_z, kind.axial_advance_mm() as f32, *flipped))
        }
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            roof_kind,
        } => {
            let ro = diameter_mm * 0.5;
            let ratio = (ecc_r / ro.max(1.0)).clamp(0.0, 0.94);
            let factor = match roof_kind {
                pv_model::TankRoofKind::Cone => 1.0 - ratio,
                pv_model::TankRoofKind::Dome => (1.0 - ratio * ratio).sqrt(),
            };
            let surf_z = ((*rise_height_mm + *thickness_mm) * factor) as f32;
            Some((surf_z, kind.axial_advance_mm() as f32, false))
        }
        MainComponentKind::FlatCover { thickness_mm, .. } => {
            Some((*thickness_mm as f32, *thickness_mm as f32, false))
        }
        _ => None,
    }
}

/// 单独构建裙座基础环 + 螺栓座 + 筋板 + 地脚螺栓网格（用于子零件级独立显隐）
fn build_skirt_chair_mesh(mc: &MainComponent) -> Option<CadMesh> {
    let MainComponentKind::Skirt {
        bottom_diameter_mm,
        thickness_mm,
        base_ring_od_mm,
        base_ring_thickness_mm,
        anchor_bolt_count,
        anchor_bolt_circle_mm,
        chair_spec,
        ..
    } = &mc.kind
    else {
        return None;
    };
    let skirt_od = *bottom_diameter_mm + 2.0 * *thickness_mm;
    if !(*base_ring_od_mm > skirt_od && *base_ring_thickness_mm > 0.0) {
        return None;
    }
    let r1 = (*bottom_diameter_mm * 0.5) as f32;
    let t = *thickness_mm as f32;
    let br_ro = (*base_ring_od_mm * 0.5) as f32;
    let radial_out = (br_ro - (r1 + t)).max(35.0);
    let br_ri = (r1 - radial_out.clamp(40.0, 140.0)).max(r1 * 0.85);
    let br_t = (*base_ring_thickness_mm as f32).clamp(12.0, 80.0);
    let mut mesh = make_hollow_frustum(br_ri, br_ro, br_ri, br_ro, 0.0, br_t, 48, true);
    if let Some(chair) = pv_model::skirt_chair_steel(
        *bottom_diameter_mm,
        skirt_od,
        *base_ring_od_mm,
        *base_ring_thickness_mm,
        *anchor_bolt_count,
        *anchor_bolt_circle_mm,
        chair_spec,
    ) {
        let n_bolts = chair.bolt_count;
        let bcd_r = chair.bolt_circle_radius_mm as f32;
        let chair_kind = chair_spec.chair_type.trim();
        let chair_h = chair.rib_height_mm as f32;
        let rib_w = chair.rib_width_mm as f32;
        let rib_t = chair.rib_thickness_mm as f32;
        let cap_t = chair.cap_thickness_mm as f32;
        let rib_span_y = chair.rib_half_span_mm as f32;
        let bolt_r = (rib_span_y * 0.24).clamp(12.0, 26.0);
        let bolt_len = if chair_kind == "单环板" {
            br_t * 3.5
        } else {
            chair_h + cap_t + br_t * 2.0
        };
        let bolt_mesh = make_solid_cylinder(bolt_r, bolt_len, 16);
        let rib_mesh = make_box(rib_w, rib_t, chair_h);
        let cap_mesh = make_box(rib_w, rib_span_y * 2.0 + rib_t, cap_t);
        if chair_kind == "圈座" {
            let cap_ring = make_hollow_frustum(
                r1 + t,
                br_ro,
                r1 + t,
                br_ro,
                br_t + chair_h,
                br_t + chair_h + cap_t,
                48,
                true,
            );
            mesh.append_transformed(&cap_ring, Mat4::IDENTITY);
        }
        for i in 0..n_bolts {
            let ang = bolt_hole_angle_deg(n_bolts, i).to_radians() as f32;
            let rot = Mat4::from_rotation_z(ang);
            let r_mid = r1 + t + rib_w * 0.5;
            if chair_kind != "单环板" {
                for dy in [-rib_span_y, rib_span_y] {
                    mesh.append_transformed(
                        &rib_mesh,
                        rot * Mat4::from_translation(Vec3::new(r_mid, dy, br_t + chair_h * 0.5)),
                    );
                }
                if chair_kind != "圈座" {
                    mesh.append_transformed(
                        &cap_mesh,
                        rot * Mat4::from_translation(Vec3::new(
                            r_mid,
                            0.0,
                            br_t + chair_h + cap_t * 0.5,
                        )),
                    );
                }
            }
            mesh.append_transformed(
                &bolt_mesh,
                rot * Mat4::from_translation(Vec3::new(bcd_r, 0.0, 0.0)),
            );
        }
    }
    Some(mesh)
}

/// 生成寄生附属件并汇入场景
#[allow(clippy::too_many_arguments)]
fn build_attachment(
    doc: &PvDocument,
    att: &Attachment,
    ap: &AssemblyPoint,
    parent: &MainComponent,
    parent_to_world: Mat4,
    parent_radius_mm: f64,
    parent_explode: Vec3,
    scene: &mut EvaluatedScene,
    dry_weight: &mut f64,
    total_outer: &mut f64,
    weighted_cg: &mut [f64; 3],
) {
    let rho = att.density_kg_m3;
    match &att.kind {
        AttachmentKind::Nozzle {
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            axial_offset_mm,
            angle_deg,
            has_repad,
            pn_mpa,
            flange_spec,
            is_manhole,
            ..
        } => {
            let r_in = (*dn_mm * 0.5) as f32;
            let r_out = r_in + (*wall_thickness_mm as f32);
            let has_flange = *pn_mpa > 0.0 || flange_spec.is_class_series();

            // 方位判定：封头/罐顶/平盖极轴或带偏心平行接管按轴向伸出，其余按母壳局部外半径径向发射
            let ang_norm = angle_deg.rem_euclid(360.0);
            let is_polar_angle =
                ang_norm < 1.0 || (360.0 - ang_norm) < 1.0 || (ang_norm - 180.0).abs() < 1.0;
            let ecc_max = (parent_radius_mm * 0.90).max(0.0);
            let ecc_signed = flange_spec.eccentricity_mm.clamp(-ecc_max, ecc_max);
            let ecc_r = ecc_signed.abs();
            let is_flat_cover = matches!(parent.kind, MainComponentKind::FlatCover { .. });
            let head_axial = if axial_offset_mm.abs() <= 80.0
                && (is_polar_angle || flange_spec.eccentricity_mm.abs() > 1.0 || is_flat_cover)
            {
                axial_head_outer_surface_z_mm(&parent.kind, ecc_r)
            } else {
                None
            };
            let is_sphere_axial =
                matches!(parent.kind, MainComponentKind::SphereShell { .. }) && is_polar_angle;
            let is_axial_head_nozzle = head_axial.is_some() || is_sphere_axial;
            let is_radial_cyl_shell = !is_axial_head_nozzle
                && matches!(
                    parent.kind,
                    MainComponentKind::Cylinder { .. } | MainComponentKind::Skirt { .. }
                );
            let shell_thk = match &parent.kind {
                MainComponentKind::Cylinder { thickness_mm, .. }
                | MainComponentKind::Skirt { thickness_mm, .. }
                | MainComponentKind::Cone { thickness_mm, .. }
                | MainComponentKind::EllipticalHead { thickness_mm, .. }
                | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                | MainComponentKind::SphereShell { thickness_mm, .. } => *thickness_mm as f32,
                _ => 10.0,
            };
            let local_parent_r =
                shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm);
            let shell_r_in = local_parent_r as f32;
            let shell_r_out = shell_r_in + shell_thk;

            let (proj, start_r, repad_z0, _repad_z1, repad_ref_r, pipe_len) =
                if let Some((head_surf_z, _, _)) = head_axial {
                    let p = (*projection_mm as f32).max(head_surf_z + 100.0);
                    let sr = (head_surf_z - 45.0).max(0.0);
                    let len = (f64::from(p) - f64::from(head_surf_z) + 25.0).max(100.0);
                    (
                        p,
                        sr,
                        head_surf_z,
                        head_surf_z + shell_thk.clamp(8.0, 20.0),
                        parent_radius_mm as f32 + shell_thk,
                        len,
                    )
                } else if is_sphere_axial {
                    let sphere_r_out = parent_radius_mm as f32 + shell_thk;
                    let p = (*projection_mm as f32).max(sphere_r_out + 120.0);
                    let sr = (parent_radius_mm as f32 * 0.92).max(10.0);
                    let len = (f64::from(p) - parent_radius_mm).max(120.0);
                    (
                        p,
                        sr,
                        sphere_r_out,
                        sphere_r_out + shell_thk.clamp(8.0, 20.0),
                        sphere_r_out,
                        len,
                    )
                } else {
                    let p = (*projection_mm as f32).max(shell_r_in + 120.0);
                    let sr = (shell_r_in * 0.85).max(10.0);
                    let saddle_extra = if is_radial_cyl_shell {
                        let r_clamped = (*dn_mm * 0.5).min(local_parent_r * 0.95);
                        (local_parent_r
                            - (local_parent_r * local_parent_r - r_clamped * r_clamped)
                                .max(0.0)
                                .sqrt())
                            * 0.5
                    } else {
                        0.0
                    };
                    let len = (f64::from(p) - local_parent_r + saddle_extra).max(120.0);
                    (
                        p,
                        sr,
                        shell_r_out,
                        shell_r_out + shell_thk.clamp(8.0, 20.0),
                        shell_r_out,
                        len,
                    )
                };

            // 仅当公称压力 > 0 或 Class 磅级体系时，按真实管法兰国标表（pv-standards）驱动 3D 法兰外径/厚度/螺栓孔圆与螺栓数
            let std_flange = if has_flange {
                let fstd = if flange_spec.standard.contains("20623B") {
                    pv_standards::FlangeStandard::Hgt20623B_2009
                } else if flange_spec.standard.contains("20623A") {
                    pv_standards::FlangeStandard::Hgt20623A_2009
                } else if flange_spec.is_class_series() {
                    pv_standards::FlangeStandard::Hgt20615_2009
                } else {
                    pv_standards::FlangeStandard::Hgt20592_2009
                };
                let ftype = match flange_spec.flange_type.as_str() {
                    "SO" => pv_standards::FlangeType::SlipOn,
                    "PL" => pv_standards::FlangeType::PlateWeld,
                    "BL" => pv_standards::FlangeType::Blind,
                    "IF" => pv_standards::FlangeType::Integral,
                    "SW" => pv_standards::FlangeType::SocketWeld,
                    "LWN" => pv_standards::FlangeType::LongWeldNeck,
                    _ => pv_standards::FlangeType::WeldNeck,
                };
                let p_val = if flange_spec.is_class_series() {
                    f64::from(flange_spec.class_rating.unwrap_or(150))
                } else {
                    (*pn_mpa * 10.0).max(2.5)
                };
                pv_standards::StandardsCatalog::find_flange(fstd, ftype, p_val, *dn_mm)
                    .or_else(|| pv_standards::StandardsCatalog::find_flange(fstd, pv_standards::FlangeType::WeldNeck, p_val, *dn_mm))
            } else {
                None
            };
            let flg_ro = std_flange
                .map(|r| (r.flange_od as f32 * 0.5).max(r_out + 18.0))
                .unwrap_or_else(|| r_out + (r_out * 0.42).clamp(38.0, 120.0));
            let flg_thk = std_flange
                .map(|r| (r.flange_thickness as f32).clamp(12.0, 120.0))
                .unwrap_or_else(|| (r_out * 0.22).clamp(22.0, 46.0));
            // 解决法兰与接管颜色串色（Z-fighting）：配置法兰时接管管身精确截止于法兰背面，平齐对接绝无重叠
            let pipe_end = if has_flange {
                (proj - flg_thk).max(start_r)
            } else {
                proj
            };

            // 径向圆筒/裙座接管采用精确柱-柱相贯线马鞍口（含偏心距与斜交角修正）；若指定内伸长度 L2 > 0 则伸入壳体内腔
            let l2_mm = flange_spec.internal_projection_mm.max(0.0);
            let pipe_len = pipe_len + l2_mm;
            let segs = if *dn_mm >= 600.0 { 40 } else { 28 };
            let saddle_ecc = (flange_spec.eccentricity_mm as f32).clamp(-shell_r_in * 0.85, shell_r_in * 0.85);
            let saddle_tilt_delta = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
            let saddle_tilt_rad = if saddle_tilt_delta.abs() > 0.5 {
                (saddle_tilt_delta as f32).to_radians()
            } else {
                0.0
            };
            let pipe_local = if l2_mm > 1.0 {
                let inner_base = if is_axial_head_nozzle {
                    (repad_z0 - shell_thk).max(0.0)
                } else {
                    shell_r_in
                };
                let inner_start = (inner_base - l2_mm as f32).max(0.0);
                make_hollow_frustum(r_in, r_out, r_in, r_out, inner_start, pipe_end, segs, true)
            } else if is_radial_cyl_shell {
                make_saddle_cut_nozzle_pipe(
                    r_in,
                    r_out,
                    shell_r_in,
                    pipe_end,
                    saddle_ecc,
                    saddle_tilt_rad,
                    segs,
                    true,
                )
            } else {
                make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, pipe_end, segs, true)
            };
            // 若配对 90° 弯头（GB/T 12459-2017），拆分独立子件以支持子零件级独立显隐
            let (elbow_local, elbow_len_mm) = if flange_spec.has_elbow {
                let elbow_r = pv_standards::elbow_bend_radius_mm(
                    *dn_mm,
                    &flange_spec.elbow_radius_kind,
                ) as f32;
                let elbow_seg = make_hollow_elbow_90(r_in, r_out, elbow_r, 16, 20, true);
                let orient_rad = (flange_spec.elbow_orient_deg as f32).to_radians();
                let elbow_xform = Mat4::from_translation(Vec3::new(0.0, 0.0, proj))
                    * Mat4::from_rotation_z(orient_rad);
                let mut em = CadMesh::default();
                em.append_transformed(&elbow_seg, elbow_xform);
                (Some(em), std::f64::consts::FRAC_PI_2 * f64::from(elbow_r))
            } else {
                (None, 0.0)
            };
            let (flange_local, gasket_local, blind_local, bolts_local) = if has_flange {
                let n_bolts = std_flange.map(|r| r.bolt_count).filter(|&n| n >= 4).unwrap_or({
                    if *dn_mm >= 1200.0 {
                        36
                    } else if *dn_mm >= 800.0 {
                        28
                    } else if *dn_mm >= 500.0 {
                        20
                    } else if *dn_mm >= 300.0 {
                        16
                    } else if *dn_mm >= 150.0 {
                        12
                    } else {
                        8
                    }
                });
                let hole_r = std_flange
                    .map(|r| (r.bolt_hole_dia as f32 * 0.5).clamp(5.0, 26.0))
                    .unwrap_or_else(|| ((flg_ro - r_out) * 0.16).clamp(5.5, 16.0));
                let bcd_lo = r_out + hole_r + 2.0;
                let bcd_hi = (flg_ro - hole_r - 2.0).max(bcd_lo);
                let bcd = std_flange
                    .map(|r| (r.bolt_circle as f32 * 0.5).clamp(bcd_lo, bcd_hi))
                    .unwrap_or_else(|| ((r_out + flg_ro) * 0.52).clamp(bcd_lo, bcd_hi));
                // 真实打孔管法兰盘：按 SEC-17 跨中角向开设圆形通孔及内壁轮廓边（起始于接管端 pipe_end，终止于 proj）
                let flg = make_perforated_flange_ring(
                    r_in,
                    flg_ro,
                    pipe_end,
                    proj,
                    bcd,
                    hole_r,
                    n_bolts,
                    true,
                );
                // 独立垫片环（缠绕垫/非金属平垫，位于法兰密封面外侧 3mm）
                let gasket_ro = (bcd - hole_r - 1.5).max(r_out + 6.0);
                let gasket_mesh = make_hollow_frustum(
                    r_in + 1.0,
                    gasket_ro,
                    r_in + 1.0,
                    gasket_ro,
                    proj + 0.15,
                    proj + 2.85,
                    segs,
                    true,
                );
                // 盲板法兰盖 (BL) 与 穿孔紧固螺柱/螺母组分别拆分独立子件
                let (blind_opt, bolts_opt) = if flange_spec.has_blind_flange {
                    let blind_mesh = make_perforated_blind_flange(
                        flg_ro,
                        proj + 3.0,
                        proj + 3.0 + flg_thk,
                        bcd,
                        hole_r,
                        n_bolts,
                        true,
                    );
                    let stud_r = (hole_r * 0.78).max(4.5);
                    let stud_len = flg_thk * 2.45 + 3.0;
                    let bolt_mesh = make_solid_cylinder(stud_r, stud_len, 12);
                    let mut bolts = CadMesh::default();
                    for i in 0..n_bolts {
                        let a = bolt_hole_angle_deg(n_bolts, i).to_radians() as f32;
                        let bxform = Mat4::from_translation(Vec3::new(
                            bcd * a.cos(),
                            bcd * a.sin(),
                            proj - flg_thk * 1.2,
                        ));
                        bolts.append_transformed(&bolt_mesh, bxform);
                    }
                    (Some(blind_mesh), Some(bolts))
                } else {
                    (None, None)
                };
                (Some(flg), Some(gasket_mesh), blind_opt, bolts_opt)
            } else {
                (None, None, None, None)
            };
            // 可选补强圈：独立子件分色（天蓝）并贴合母壳曲率，爆炸时位于壳体与短节之间
            // 解决补强圈与接管/壳体串色（Z-fighting）：
            // 1. 依据 JB/T 4736 标准，内孔预留 1.5mm 装配焊接间隙，杜绝补强圈内孔壁与接管外壁在 r_out 绝对共面
            // 2. 贴合外表面时底面外浮 0.35mm 偏置，杜绝补强圈底面与母壳外表面三角面绝对共面
            let repad_local = if *has_repad {
                let repad_ri = r_out + 1.5;
                let repad_ro = (repad_ri * 1.48)
                    .min((repad_ref_r * 0.96).max(repad_ri + 45.0))
                    .max(repad_ri + 45.0);
                let repad_thk = shell_thk.clamp(8.0, 20.0);
                let repad = if is_radial_cyl_shell {
                    make_saddle_cut_repad(repad_ri, repad_ro, shell_r_out, repad_thk, segs)
                } else {
                    let rz0 = repad_z0.max(start_r) + 0.35;
                    let rz1 = rz0 + repad_thk;
                    make_hollow_frustum(
                        repad_ri,
                        repad_ro,
                        repad_ri,
                        repad_ro,
                        rz0,
                        rz1,
                        segs,
                        true,
                    )
                };
                Some(repad)
            } else {
                None
            };

            let local_xform = if let Some((_, total_adv, head_flipped)) = head_axial {
                let ang_rad = (*angle_deg as f32).to_radians();
                let (ex, ey) = if ecc_r > 1.0 {
                    (
                        ecc_signed as f32 * ang_rad.cos(),
                        ecc_signed as f32 * ang_rad.sin(),
                    )
                } else {
                    (0.0, 0.0)
                };
                if head_flipped {
                    Mat4::from_translation(Vec3::new(ex, ey, total_adv))
                        * Mat4::from_rotation_x(std::f32::consts::PI)
                } else {
                    Mat4::from_translation(Vec3::new(ex, ey, 0.0))
                }
            } else if is_sphere_axial {
                let sphere_center_z = parent_radius_mm as f32 + shell_thk;
                if (ang_norm - 180.0).abs() < 1.0 {
                    Mat4::from_translation(Vec3::new(0.0, 0.0, sphere_center_z))
                        * Mat4::from_rotation_x(std::f32::consts::PI)
                } else {
                    Mat4::from_translation(Vec3::new(0.0, 0.0, sphere_center_z))
                }
            } else {
                let ang = (*angle_deg as f32).to_radians();
                let (ca, sa) = (ang.cos(), ang.sin());
                let ecc = (flange_spec.eccentricity_mm as f32).clamp(-shell_r_in * 0.85, shell_r_in * 0.85);
                // 显式右手正交基：局部 X = 母壳切向 (-sin, cos, 0)，局部 Y = 母壳轴向 (0, 0, 1)，局部 Z = 径向 (cos, sin, 0)
                // 偏心距 E 沿切向局部 X 偏移，斜接管夹角 α 绕切向局部 X 偏转
                let base_frame = Mat4::from_cols(
                    glam::Vec4::new(-sa, ca, 0.0, 0.0),
                    glam::Vec4::new(0.0, 0.0, 1.0, 0.0),
                    glam::Vec4::new(ca, sa, 0.0, 0.0),
                    glam::Vec4::new(-sa * ecc, ca * ecc, *axial_offset_mm as f32, 1.0),
                );
                let tilt_delta = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
                if tilt_delta.abs() > 0.5 {
                    base_frame * Mat4::from_rotation_x((tilt_delta as f32).to_radians())
                } else {
                    base_frame
                }
            };

            let xform = parent_to_world * local_xform;
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&pipe_local, xform);
            let mut aabb = world_mesh.compute_aabb();
            let radial_unit = xform.transform_vector3(Vec3::Z).normalize_or_zero();
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 85.0));
            let explode_pipe = parent_explode + radial_unit * 260.0;

            let pipe_vol = formulas::cylinder_solid_volume_m3(*dn_mm, *wall_thickness_mm, pipe_len + elbow_len_mm);
            let flg_vol = if has_flange {
                PI * ((f64::from(flg_ro) / 1000.0).powi(2) - (*dn_mm / 2000.0).powi(2))
                    * (f64::from(flg_thk) / 1000.0)
            } else {
                0.0
            };
            let solid_vol = pipe_vol + flg_vol;
            let weight = solid_vol * rho;
            let outer_area = PI * ((*dn_mm + 2.0 * *wall_thickness_mm) / 1000.0) * (pipe_len / 1000.0);
            let cg = aabb.center();

            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: formulas::cylinder_internal_volume_m3(*dn_mm, pipe_len),
                outer_area_m2: outer_area,
                inner_area_m2: PI * (*dn_mm / 1000.0) * (pipe_len / 1000.0),
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * (*dn_mm + *wall_thickness_mm),
            };
            *dry_weight += weight;
            *total_outer += outer_area;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;

            if let Some(flg) = flange_local {
                let mut flg_world = CadMesh::default();
                flg_world.append_transformed(&flg, xform);
                let flg_aabb = flg_world.compute_aabb();
                aabb.union(&flg_aabb);
                scene.summary.triangle_count += flg_world.indices.len() / 3;
                let sk = "管法兰";
                scene.parts.push(RenderPart {
                    node_id: att.id,
                    sub_part_key: Some(sk.to_string()),
                    name: format!("{}-管法兰", att.name),
                    type_label: "接管法兰".to_string(),
                    spec: format!("DN{dn_mm:.0} PN{pn_mpa:.1}"),
                    is_shell: false,
                    visual: PartVisual {
                        r: 78,
                        g: 188,
                        b: 118,
                        alpha: att.visual.alpha,
                        visible: att.visual.visible && doc.is_subpart_visible(att.id, sk),
                    },
                    mfg_stage: att.mfg.stage,
                    explode_offset_mm: parent_explode + radial_unit * 430.0,
                    bundle_pull_offset_mm: Vec3::ZERO,
                    mesh: flg_world,
                    aabb: flg_aabb,
                    props: PhysicalProps::default(),
                    nozzle_label: None,
                });
            }

            if let Some(gasket) = gasket_local {
                let mut gasket_world = CadMesh::default();
                gasket_world.append_transformed(&gasket, xform);
                let gasket_aabb = gasket_world.compute_aabb();
                aabb.union(&gasket_aabb);
                scene.summary.triangle_count += gasket_world.indices.len() / 3;
                let sk = "垫片";
                scene.parts.push(RenderPart {
                    node_id: att.id,
                    sub_part_key: Some(sk.to_string()),
                    name: format!("{}-垫片", att.name),
                    type_label: "密封垫片".to_string(),
                    spec: format!("DN{dn_mm:.0} 密封垫片"),
                    is_shell: false,
                    visual: PartVisual {
                        r: 226,
                        g: 174,
                        b: 58,
                        alpha: att.visual.alpha,
                        visible: att.visual.visible && doc.is_subpart_visible(att.id, sk),
                    },
                    mfg_stage: att.mfg.stage,
                    explode_offset_mm: parent_explode + radial_unit * 485.0,
                    bundle_pull_offset_mm: Vec3::ZERO,
                    mesh: gasket_world,
                    aabb: gasket_aabb,
                    props: PhysicalProps::default(),
                    nozzle_label: None,
                });
            }

            if let Some(blind) = blind_local {
                let mut blind_world = CadMesh::default();
                blind_world.append_transformed(&blind, xform);
                let blind_aabb = blind_world.compute_aabb();
                aabb.union(&blind_aabb);
                scene.summary.triangle_count += blind_world.indices.len() / 3;
                let sk = "法兰盖(BL)";
                scene.parts.push(RenderPart {
                    node_id: att.id,
                    sub_part_key: Some(sk.to_string()),
                    name: format!("{}-法兰盖(BL)", att.name),
                    type_label: "法兰盖".to_string(),
                    spec: format!("BL DN{dn_mm:.0} PN{pn_mpa:.1}"),
                    is_shell: false,
                    visual: PartVisual {
                        r: 96,
                        g: 162,
                        b: 204,
                        alpha: att.visual.alpha,
                        visible: att.visual.visible && doc.is_subpart_visible(att.id, sk),
                    },
                    mfg_stage: att.mfg.stage,
                    explode_offset_mm: parent_explode + radial_unit * 540.0,
                    bundle_pull_offset_mm: Vec3::ZERO,
                    mesh: blind_world,
                    aabb: blind_aabb,
                    props: PhysicalProps::default(),
                    nozzle_label: None,
                });
            }

            if let Some(bolts) = bolts_local {
                let mut bolts_world = CadMesh::default();
                bolts_world.append_transformed(&bolts, xform);
                let bolts_aabb = bolts_world.compute_aabb();
                aabb.union(&bolts_aabb);
                scene.summary.triangle_count += bolts_world.indices.len() / 3;
                let sk = "螺柱/螺母组";
                scene.parts.push(RenderPart {
                    node_id: att.id,
                    sub_part_key: Some(sk.to_string()),
                    name: format!("{}-螺柱/螺母组", att.name),
                    type_label: "紧固件".to_string(),
                    spec: format!("DN{dn_mm:.0} 紧固件"),
                    is_shell: false,
                    visual: PartVisual {
                        r: 224,
                        g: 196,
                        b: 66,
                        alpha: att.visual.alpha,
                        visible: att.visual.visible && doc.is_subpart_visible(att.id, sk),
                    },
                    mfg_stage: att.mfg.stage,
                    explode_offset_mm: parent_explode + radial_unit * 595.0,
                    bundle_pull_offset_mm: Vec3::ZERO,
                    mesh: bolts_world,
                    aabb: bolts_aabb,
                    props: PhysicalProps::default(),
                    nozzle_label: None,
                });
            }

            if let Some(elbow) = elbow_local {
                let mut elbow_world = CadMesh::default();
                elbow_world.append_transformed(&elbow, xform);
                let elbow_aabb = elbow_world.compute_aabb();
                aabb.union(&elbow_aabb);
                scene.summary.triangle_count += elbow_world.indices.len() / 3;
                let sk = "90°弯头";
                scene.parts.push(RenderPart {
                    node_id: att.id,
                    sub_part_key: Some(sk.to_string()),
                    name: format!("{}-90°弯头", att.name),
                    type_label: "90°弯头".to_string(),
                    spec: format!("DN{dn_mm:.0} {}", flange_spec.elbow_radius_kind),
                    is_shell: false,
                    visual: PartVisual {
                        r: att.visual.r,
                        g: att.visual.g,
                        b: att.visual.b,
                        alpha: att.visual.alpha,
                        visible: att.visual.visible && doc.is_subpart_visible(att.id, sk),
                    },
                    mfg_stage: att.mfg.stage,
                    explode_offset_mm: parent_explode + radial_unit * 380.0,
                    bundle_pull_offset_mm: Vec3::ZERO,
                    mesh: elbow_world,
                    aabb: elbow_aabb,
                    props: PhysicalProps::default(),
                    nozzle_label: None,
                });
            }

            if let Some(repad) = repad_local {
                let mut repad_world = CadMesh::default();
                repad_world.append_transformed(&repad, xform);
                let repad_aabb = repad_world.compute_aabb();
                aabb.union(&repad_aabb);
                scene.summary.triangle_count += repad_world.indices.len() / 3;
                let sk = "补强圈";
                scene.parts.push(RenderPart {
                    node_id: att.id,
                    sub_part_key: Some(sk.to_string()),
                    name: format!("{}-补强圈", att.name),
                    type_label: "补强圈".to_string(),
                    spec: format!("NB/T 11025-2022 DN{dn_mm:.0}"),
                    is_shell: false,
                    visual: PartVisual {
                        r: 72,
                        g: 168,
                        b: 232,
                        alpha: att.visual.alpha,
                        visible: att.visual.visible && doc.is_subpart_visible(att.id, sk),
                    },
                    mfg_stage: att.mfg.stage,
                    explode_offset_mm: parent_explode + radial_unit * 135.0,
                    bundle_pull_offset_mm: Vec3::ZERO,
                    mesh: repad_world,
                    aabb: repad_aabb,
                    props: PhysicalProps::default(),
                    nozzle_label: None,
                });
            }

            scene.total_aabb.union(&aabb);
            let pipe_sk = if *is_manhole { "人孔筒节" } else { "接管" };
            let mut pipe_vis = att.visual;
            pipe_vis.visible = att.visual.visible && doc.is_subpart_visible(att.id, pipe_sk);
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some(pipe_sk.to_string()),
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: pipe_vis,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: explode_pipe,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::Saddle {
            axial_offset_mm,
            center_height_mm,
            width_mm,
            wrap_angle_deg,
            spec,
        } => {
            let r = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm)
                as f32;
            let h = (*center_height_mm as f32).max(r + 120.0);
            let w = *width_mm as f32;
            let span_y = r * 1.72;
            let web_h = h - r * 0.52;
            let z_ax = *axial_offset_mm as f32;
            let wrap_rad = (*wrap_angle_deg as f32).clamp(90.0, 150.0).to_radians();
            // 按鞍座真实方位角旋转（默认 180° 底部承重；双层叠放容器顶部鞍座 0° 自动转至顶侧）
            let saddle_rot = Mat4::from_rotation_z(((spec.angle_deg - 180.0) as f32).to_radians());
            let saddle_to_world = parent_to_world * saddle_rot;

            // 高惠 PV 风格：鞍座按「弧形包角垫板 / 腹板 / 4筋板 / 底板」四子件独立分色并分级向下爆炸
            // 1. 弧形包角垫板（紫色，连续光滑圆弧壳体贴合筒体下弧面）
            let pad_segs = scale_radial_segs(28).clamp(24, 96);
            let pad_r = r + 10.0;
            let mut pad_local = CadMesh::default();
            let seg_arc = (wrap_rad * pad_r / pad_segs as f32) * 1.06;
            let pad_seg_box = make_box(16.0, seg_arc, w * 1.15);
            for si in 0..pad_segs {
                let frac = (si as f32 + 0.5) / pad_segs as f32 - 0.5;
                let theta = frac * wrap_rad;
                let seg_xf = Mat4::from_rotation_z(theta)
                    * Mat4::from_translation(Vec3::new(-pad_r, 0.0, z_ax));
                pad_local.append_transformed(&pad_seg_box, seg_xf);
            }

            // 2. 腹板主体（暖橙色）
            let mut web_local = CadMesh::default();
            let web = make_box(web_h, span_y * 0.92, 22.0);
            web_local.append_transformed(
                &web,
                Mat4::from_translation(Vec3::new(-h + 28.0 + web_h * 0.5, 0.0, z_ax)),
            );

            // 3. 左右 4 道筋板（青绿色）
            let mut ribs_local = CadMesh::default();
            for side in [-1.0_f32, -0.35, 0.35, 1.0] {
                let rib = make_box(web_h * 0.92, 18.0, w * 1.05);
                ribs_local.append_transformed(
                    &rib,
                    Mat4::from_translation(Vec3::new(
                        -h + 28.0 + web_h * 0.46,
                        side * span_y * 0.42,
                        z_ax,
                    )),
                );
            }

            // 4. 底板（亮草绿色）
            let mut base_local = CadMesh::default();
            let base_plate = make_box(28.0, span_y, w * 1.25);
            base_local.append_transformed(
                &base_plate,
                Mat4::from_translation(Vec3::new(-h + 14.0, 0.0, z_ax)),
            );

            let mut pad_world = CadMesh::default();
            pad_world.append_transformed(&pad_local, saddle_to_world);
            let mut web_world = CadMesh::default();
            web_world.append_transformed(&web_local, saddle_to_world);
            let mut ribs_world = CadMesh::default();
            ribs_world.append_transformed(&ribs_local, saddle_to_world);
            let mut base_world = CadMesh::default();
            base_world.append_transformed(&base_local, saddle_to_world);

            let pad_aabb = pad_world.compute_aabb();
            let web_aabb = web_world.compute_aabb();
            let ribs_aabb = ribs_world.compute_aabb();
            let base_aabb = base_world.compute_aabb();
            let mut aabb = pad_aabb;
            aabb.union(&web_aabb);
            aabb.union(&ribs_aabb);
            aabb.union(&base_aabb);
            scene.total_aabb.union(&aabb);

            let pad_arc_mm = f64::from(pad_r) * f64::from(wrap_rad);
            let pad_w_mm = f64::from(w) * 1.15;
            let base_w_mm = f64::from(w) * 1.25;
            let span_f = f64::from(span_y);
            let web_h_f = f64::from(web_h);
            let rib_count = if r >= 1200.0 { 6.0_f64 } else { 4.0_f64 };
            // 按垫板 + 底板 + 腹板 + 全部内外筋板逐件精确累加体积与外表面积（对标 NB/T 47065.1 / 高惠鞍座算量）
            let pad_vol = pad_arc_mm * pad_w_mm * 16.0 / 1e9;
            let base_vol = span_f * base_w_mm * 28.0 / 1e9;
            let web_vol = span_f * 0.92 * web_h_f * 0.85 * 22.0 / 1e9;
            let ribs_vol = rib_count * (web_h_f * 0.88) * (f64::from(w) * 1.05) * 18.0 / 1e9;
            let solid_vol = pad_vol + base_vol + web_vol + ribs_vol;
            let pad_area_m2 = (pad_arc_mm * pad_w_mm + 2.0 * (pad_arc_mm + pad_w_mm) * 16.0) / 1e6;
            let base_area_m2 = (2.0 * span_f * base_w_mm + 2.0 * (span_f + base_w_mm) * 28.0) / 1e6;
            let web_area_m2 = (2.0 * span_f * 0.92 * web_h_f * 0.85) / 1e6;
            let ribs_area_m2 = (rib_count * 2.0 * (web_h_f * 0.88) * (f64::from(w) * 1.05)) / 1e6;
            let saddle_outer_area_m2 = pad_area_m2 + base_area_m2 + web_area_m2 + ribs_area_m2;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: saddle_outer_area_m2,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: span_f,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += (pad_world.indices.len()
                + web_world.indices.len()
                + ribs_world.indices.len()
                + base_world.indices.len())
                / 3;

            let down = saddle_to_world.transform_vector3(-Vec3::X).normalize_or_zero();
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some("垫板".to_string()),
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: PartVisual {
                    r: 132,
                    g: 74,
                    b: 152,
                    alpha: att.visual.alpha,
                    visible: att.visual.visible && doc.is_subpart_visible(att.id, "垫板"),
                },
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + down * 170.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: pad_world,
                aabb: pad_aabb,
                props,
                nozzle_label: None,
            });
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some("腹板".to_string()),
                name: format!("{}-腹板", att.name),
                type_label: "鞍座腹板".to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: PartVisual {
                    r: 228,
                    g: 146,
                    b: 68,
                    alpha: att.visual.alpha,
                    visible: att.visual.visible && doc.is_subpart_visible(att.id, "腹板"),
                },
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + down * 330.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: web_world,
                aabb: web_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some("筋板".to_string()),
                name: format!("{}-筋板", att.name),
                type_label: "鞍座筋板".to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: PartVisual {
                    r: 86,
                    g: 192,
                    b: 148,
                    alpha: att.visual.alpha,
                    visible: att.visual.visible && doc.is_subpart_visible(att.id, "筋板"),
                },
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + down * 390.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: ribs_world,
                aabb: ribs_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some("底板".to_string()),
                name: format!("{}-底板", att.name),
                type_label: "鞍座底板".to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: PartVisual {
                    r: 176,
                    g: 212,
                    b: 78,
                    alpha: att.visual.alpha,
                    visible: att.visual.visible && doc.is_subpart_visible(att.id, "底板"),
                },
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + down * 510.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: base_world,
                aabb: base_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
        }
        AttachmentKind::SupportLug {
            axial_offset_mm,
            count,
            start_angle_deg,
            ..
        } => {
            let r = parent_radius_mm as f32;
            let n = (*count).clamp(2, 8);
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
                let rot = Mat4::from_rotation_z(ang);
                // 底板 + 双侧筋板
                let base = make_box(220.0, 190.0, 22.0);
                local_mesh.append_transformed(
                    &base,
                    rot * Mat4::from_translation(Vec3::new(
                        r + 100.0,
                        0.0,
                        *axial_offset_mm as f32,
                    )),
                );
                for dy in [-72.0_f32, 72.0] {
                    let rib = make_box(195.0, 16.0, 260.0);
                    local_mesh.append_transformed(
                        &rib,
                        rot * Mat4::from_translation(Vec3::new(
                            r + 92.0,
                            dy,
                            *axial_offset_mm as f32 + 130.0,
                        )),
                    );
                }
            }

            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let solid_vol = f64::from(n) * 0.0042;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * 0.36,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: 260.0,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;

            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::StiffeningRing {
            axial_offset_mm,
            height_mm,
            thickness_mm,
            section,
        } => {
            let shell_ri =
                shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm) as f32;
            let (ri, ro) = if section.on_inside {
                let inner_r = (shell_ri - *height_mm as f32).max(20.0);
                (inner_r, shell_ri)
            } else {
                let outer_base = shell_ri + 10.0;
                (outer_base, outer_base + *height_mm as f32)
            };
            let local_mesh = make_hollow_frustum(
                ri,
                ro,
                ri,
                ro,
                *axial_offset_mm as f32 - (*thickness_mm as f32 * 0.5),
                *axial_offset_mm as f32 + (*thickness_mm as f32 * 0.5),
                48,
                true,
            );
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let parent_di_mm = f64::from(shell_ri) * 2.0;
            let weight = section.ring_weight_kg(parent_di_mm, *height_mm, *thickness_mm, rho);
            let solid_vol = if rho > 0.0 { weight / rho } else { 0.0 };
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 2.0
                    * PI
                    * ((f64::from(ro) / 1000.0).powi(2) - (f64::from(ri) / 1000.0).powi(2)).abs(),
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * f64::from(ri + ro),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;

            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::TubeBundle {
            bundle_kind,
            layout_pattern,
            tube_od_mm,
            tube_wall_thickness_mm,
            pitch_mm,
            length_mm,
            outer_limit_dia_mm,
            baffle_count,
            baffle_cut_ratio,
            tie_rod_count,
            tie_rod_dia_mm,
            pass_partition_lanes,
            u_bend_min_radius_mm,
            axial_start_mm,
            center_exclude_dia_mm,
            disabled_tube_indices,
            tie_rod_tube_indices,
        } => {
            let spec = TubeBundleSpec {
                bundle_kind: *bundle_kind,
                layout_pattern: *layout_pattern,
                tube_od_mm: *tube_od_mm,
                tube_wall_thickness_mm: *tube_wall_thickness_mm,
                pitch_mm: *pitch_mm,
                length_mm: *length_mm,
                outer_limit_dia_mm: *outer_limit_dia_mm,
                baffle_count: *baffle_count,
                baffle_cut_ratio: *baffle_cut_ratio,
                tie_rod_count: *tie_rod_count,
                tie_rod_dia_mm: *tie_rod_dia_mm,
                pass_partition_lanes: *pass_partition_lanes,
                u_bend_min_radius_mm: *u_bend_min_radius_mm,
                axial_start_mm: *axial_start_mm,
            };
            let overrides = TubeLayoutOverrides {
                center_exclude_dia_mm: *center_exclude_dia_mm,
                disabled_indices: disabled_tube_indices,
                tie_rod_indices: tie_rod_tube_indices,
            };
            let wall_t =
                pv_model::effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
            let inner_ratio =
                ((*tube_od_mm - 2.0 * wall_t) / (*tube_od_mm).max(1.0)).clamp(0.20, 0.95) as f32;
            let tube_segs = if *tube_od_mm >= 16.0 { 12 } else { 8 };
            let unit_mesh =
                make_hollow_frustum(inner_ratio, 1.0, inner_ratio, 1.0, 0.0, 1.0, tube_segs, false);
            let built = build_tube_bundle_assembly_with_overrides(
                &spec,
                &overrides,
                parent_to_world,
                rho,
                make_solid_cylinder,
            );
            scene.total_aabb.union(&built.batch_aabb);

            let tube_count = built.instances.len();
            *dry_weight += built.props.weight_kg;
            *total_outer += built.props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += built.props.cg_world_mm[i] * built.props.weight_kg;
            }
            scene.props_by_id.insert(att.id, built.props);
            scene.summary.instance_count += tube_count;
            scene.summary.triangle_count += built.hardware_world_mesh.indices.len() / 3;

            let pull_dir = assembly_frame_quat(ap) * Vec3::Z;
            let bundle_explode = pull_dir * 1650.0;
            // 独立抽芯距离：沿轴向平滑抽出约 92% 管束长，便于完整检查折流板、拉杆与 U 形弯管
            let bundle_pull = pull_dir * ((*length_mm as f32) * 0.92).max(1650.0);

            scene.instanced_batches.push(InstancedTubeBatch {
                node_id: att.id,
                unit_mesh,
                instances: built.instances,
                explode_offset_mm: bundle_explode,
                bundle_pull_offset_mm: bundle_pull,
                visible: att.visual.visible,
                mfg_stage: att.mfg.stage,
                aabb: built.batch_aabb,
            });

            let count_tag = if built.layout.u_tube_count > 0 {
                format!("{}根U形管/{tube_count}腿", built.layout.u_tube_count)
            } else {
                format!("{tube_count}根")
            };
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: format!("{} ({count_tag})", att.name.split('(').next().unwrap_or(&att.name)),
                type_label: att.kind.type_label().to_string(),
                spec: format!(
                    "{} Φ{tube_od_mm:.0}×{wall_t:.1}×{count_tag} L={length_mm:.0}",
                    layout_pattern.label()
                ),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: bundle_explode,
                bundle_pull_offset_mm: bundle_pull,
                mesh: built.hardware_world_mesh,
                aabb: built.hardware_aabb,
                props: built.props,
                nozzle_label: None,
            });
        }
        AttachmentKind::SphereColumns {
            count,
            column_od_mm,
            drop_height_mm,
        } => {
            let r_sphere = parent_radius_mm as f32;
            let n = (*count).clamp(4, 16);
            let col_r = (*column_od_mm * 0.5) as f32;
            let h = *drop_height_mm as f32;
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (i as f32 / n as f32) * TAU;
                let cx = (r_sphere + col_r * 0.25) * ang.cos();
                let cy = (r_sphere + col_r * 0.25) * ang.sin();
                let col = make_solid_cylinder(col_r, h, 16);
                local_mesh.append_transformed(
                    &col,
                    Mat4::from_translation(Vec3::new(cx, cy, r_sphere - h)),
                );
                // 柱底板
                let foot = make_box(col_r * 2.8, col_r * 2.8, 36.0);
                local_mesh.append_transformed(
                    &foot,
                    Mat4::from_translation(Vec3::new(cx, cy, r_sphere - h + 18.0)),
                );
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let one_vol =
                formulas::cylinder_solid_volume_m3(*column_od_mm - 28.0, 14.0, *drop_height_mm);
            let solid_vol = one_vol * f64::from(n);
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * PI * (*column_od_mm / 1000.0) * (*drop_height_mm / 1000.0),
                inner_area_m2: 0.0,
                cg_offset_mm: 0.0,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *drop_height_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;

            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: Vec3::new(0.0, 0.0, -600.0),
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::Platform {
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            is_horizontal_vessel,
        } => {
            let r_shell = parent_radius_mm as f32;
            let rail_h = (*guardrail_height_mm as f32).max(900.0);
            let mut local_mesh = CadMesh::default();
            let (deck_area, weight, unfold_len) = if *is_horizontal_vessel {
                // 卧式容器局部系：+X 竖直向上、+Z 沿筒体轴向、Y 横向水平
                let x_deck = r_shell + (*elevation_mm as f32).clamp(260.0, 1500.0);
                let plat_w = (*width_mm as f32).clamp(600.0, 2600.0);
                let parent_len = parent.kind.axial_advance_mm() as f32;
                let plat_l = if parent_len > 600.0 {
                    (parent_len * 0.80).clamp(1000.0, parent_len)
                } else {
                    2000.0
                };
                let z_center = parent_len * 0.5;
                let deck = make_box(45.0, plat_w, plat_l);
                local_mesh
                    .append_transformed(&deck, Mat4::from_translation(Vec3::new(x_deck, 0.0, z_center)));

                // 纵向双侧护栏 + 踢脚板
                let top_side = make_box(38.0, 38.0, plat_l);
                let mid_side = make_box(30.0, 30.0, plat_l);
                let kick_side = make_box(100.0, 8.0, plat_l);
                let y_rail = plat_w * 0.5 - 22.0;
                for side in [-1.0_f32, 1.0] {
                    local_mesh.append_transformed(
                        &top_side,
                        Mat4::from_translation(Vec3::new(x_deck + rail_h, side * y_rail, z_center)),
                    );
                    local_mesh.append_transformed(
                        &mid_side,
                        Mat4::from_translation(Vec3::new(x_deck + rail_h * 0.52, side * y_rail, z_center)),
                    );
                    local_mesh.append_transformed(
                        &kick_side,
                        Mat4::from_translation(Vec3::new(
                            x_deck + 50.0,
                            side * (plat_w * 0.5 - 12.0),
                            z_center,
                        )),
                    );
                }

                // 两端横向护栏 + 踢脚板
                let top_end = make_box(38.0, plat_w, 38.0);
                let mid_end = make_box(30.0, plat_w, 30.0);
                let kick_end = make_box(100.0, plat_w, 8.0);
                let z_half = plat_l * 0.5 - 22.0;
                for side in [-1.0_f32, 1.0] {
                    local_mesh.append_transformed(
                        &top_end,
                        Mat4::from_translation(Vec3::new(x_deck + rail_h, 0.0, z_center + side * z_half)),
                    );
                    local_mesh.append_transformed(
                        &mid_end,
                        Mat4::from_translation(Vec3::new(
                            x_deck + rail_h * 0.52,
                            0.0,
                            z_center + side * z_half,
                        )),
                    );
                    local_mesh.append_transformed(
                        &kick_end,
                        Mat4::from_translation(Vec3::new(
                            x_deck + 50.0,
                            0.0,
                            z_center + side * (plat_l * 0.5 - 12.0),
                        )),
                    );
                }

                // 护栏立柱
                let post = make_box(rail_h, 42.0, 42.0);
                let n_spans = ((plat_l / 1000.0).ceil() as usize).clamp(1, 12);
                for si in 0..=n_spans {
                    let pz = z_center - z_half + (plat_l - 44.0) * (si as f32 / n_spans as f32);
                    for side in [-1.0_f32, 1.0] {
                        local_mesh.append_transformed(
                            &post,
                            Mat4::from_translation(Vec3::new(
                                x_deck + rail_h * 0.5,
                                side * y_rail,
                                pz,
                            )),
                        );
                    }
                }

                // 筒体肩部双排支撑腿（避开 0° 顶部接管中心及 180° 底部鞍座）
                let leg_y = (r_shell * 0.65).min(plat_w * 0.45);
                let shoulder_x = (r_shell * r_shell - leg_y * leg_y).max(0.0).sqrt();
                let leg_h = (x_deck - 22.5 - shoulder_x).max(60.0);
                let leg_box = make_box(leg_h, 75.0, 75.0);
                let n_legs = ((plat_l / 1400.0).ceil() as usize).clamp(2, 6);
                for li in 0..n_legs {
                    let lz = z_center - plat_l * 0.36
                        + (plat_l * 0.72) * (li as f32 / (n_legs - 1).max(1) as f32);
                    for side in [-1.0_f32, 1.0] {
                        local_mesh.append_transformed(
                            &leg_box,
                            Mat4::from_translation(Vec3::new(
                                shoulder_x + leg_h * 0.5,
                                side * leg_y,
                                lz,
                            )),
                        );
                    }
                }

                let area_m2 = (f64::from(plat_l) / 1000.0) * (f64::from(plat_w) / 1000.0);
                let perim_m = 2.0 * (f64::from(plat_l) + f64::from(plat_w)) / 1000.0;
                let wt = (area_m2 * 64.0 + perim_m * 24.0 + f64::from(n_legs as u32 * 2) * 32.0)
                    .max(65.0);
                (area_m2, wt, f64::from(plat_l))
            } else {
                let r_in = r_shell + 25.0;
                let r_out = r_in + (*width_mm as f32).max(500.0);
                let elev = *elevation_mm as f32;
                let segs = ((*sweep_angle_deg / 12.0).ceil() as usize).clamp(4, 36);
                let start_rad = (*start_angle_deg as f32).to_radians();
                let sweep_rad = (*sweep_angle_deg as f32).to_radians();
                let deck_bar_w = (r_out - r_in).max(200.0);
                let r_mid = 0.5 * (r_in + r_out);
                for i in 0..segs {
                    let a0 = start_rad + sweep_rad * (i as f32 / segs as f32);
                    let a1 = start_rad + sweep_rad * ((i + 1) as f32 / segs as f32);
                    let am = 0.5 * (a0 + a1);
                    let chord = (r_mid * (a1 - a0).abs()).max(80.0);
                    let outer_chord = (r_out * (a1 - a0).abs()).max(80.0);
                    // 平台格栅铺板
                    let seg_box = make_box(deck_bar_w, chord * 1.05, 45.0);
                    let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, elev))
                        * Mat4::from_rotation_z(am)
                        * Mat4::from_translation(Vec3::new(r_mid, 0.0, 0.0));
                    local_mesh.append_transformed(&seg_box, xf);
                    // 外缘立柱
                    let post = make_box(42.0, 42.0, rail_h);
                    let xf_p = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h * 0.5))
                        * Mat4::from_rotation_z(a0)
                        * Mat4::from_translation(Vec3::new(r_out - 25.0, 0.0, 0.0));
                    local_mesh.append_transformed(&post, xf_p);
                    // 顶部护栏 + 中部横杆 + 100mm 踢脚板（HG/T 21543-2018 LG-1/3）
                    let top_rail = make_box(38.0, outer_chord * 1.04, 38.0);
                    let xf_r = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h))
                        * Mat4::from_rotation_z(am)
                        * Mat4::from_translation(Vec3::new(r_out - 25.0, 0.0, 0.0));
                    local_mesh.append_transformed(&top_rail, xf_r);
                    let mid_rail = make_box(30.0, outer_chord * 1.04, 30.0);
                    let xf_mr = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h * 0.52))
                        * Mat4::from_rotation_z(am)
                        * Mat4::from_translation(Vec3::new(r_out - 25.0, 0.0, 0.0));
                    local_mesh.append_transformed(&mid_rail, xf_mr);
                    let kickplate = make_box(8.0, outer_chord * 1.04, 100.0);
                    let xf_kp = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + 50.0))
                        * Mat4::from_rotation_z(am)
                        * Mat4::from_translation(Vec3::new(r_out - 12.0, 0.0, 0.0));
                    local_mesh.append_transformed(&kickplate, xf_kp);
                }
                // 平台下方 SJ 系列三角形悬臂托架（每隔约 30° 一组，对标 HG/T 21543-2018）
                let n_brackets = ((*sweep_angle_deg / 30.0).ceil() as usize).clamp(2, 16);
                let brk_drop = (deck_bar_w * 0.72).clamp(450.0, 950.0);
                let brace_len = (deck_bar_w * deck_bar_w + brk_drop * brk_drop).sqrt();
                let brace_pitch = brk_drop.atan2(deck_bar_w);
                for b in 0..n_brackets {
                    let t = if n_brackets <= 1 {
                        0.5
                    } else {
                        b as f32 / (n_brackets - 1) as f32
                    };
                    let ab = start_rad + sweep_rad * t;
                    let rot = Mat4::from_rotation_z(ab);
                    // 水平悬臂主梁
                    let h_beam = make_box(deck_bar_w, 65.0, 90.0);
                    local_mesh.append_transformed(
                        &h_beam,
                        rot * Mat4::from_translation(Vec3::new(r_mid, 0.0, elev - 65.0)),
                    );
                    // 贴壳竖向垫板/立柱
                    let v_pad = make_box(18.0, 120.0, brk_drop);
                    local_mesh.append_transformed(
                        &v_pad,
                        rot * Mat4::from_translation(Vec3::new(r_shell + 12.0, 0.0, elev - brk_drop * 0.5)),
                    );
                    // 三角形斜撑
                    let diag = make_box(brace_len, 55.0, 65.0);
                    local_mesh.append_transformed(
                        &diag,
                        rot * Mat4::from_translation(Vec3::new(r_mid, 0.0, elev - brk_drop * 0.5))
                            * Mat4::from_rotation_y(-brace_pitch),
                    );
                }
                // 校准平台工程算重（格栅+边框 + SJ 悬臂托架 + LG 护栏 + 踢脚板，对标 Y-101-04 ~1518 kg）
                let arc_len_m = (f64::from(r_mid) * f64::from(sweep_rad)) / 1000.0;
                let outer_arc_m = (f64::from(r_out) * f64::from(sweep_rad)) / 1000.0;
                let width_m = (*width_mm / 1000.0).max(0.5);
                let area_m2 = arc_len_m * width_m;
                let bracket_wt = (n_brackets as f64) * 58.0 * (width_m / 1.0).clamp(0.65, 1.5);
                let deck_wt = area_m2 * 64.0;
                let guardrail_wt = outer_arc_m * 24.0;
                let wt = (deck_wt + bracket_wt + guardrail_wt).max(65.0);
                (area_m2, wt, arc_len_m * 1000.0)
            };
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / (if rho > 100.0 { rho } else { 7850.0 }),
                internal_volume_m3: 0.0,
                outer_area_m2: deck_area * 2.6,
                inner_area_m2: 0.0,
                cg_offset_mm: *elevation_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: unfold_len,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            angle_deg,
            width_mm,
            is_spiral,
            has_safety_cage,
        } => {
            let z0 = *start_elevation_mm as f32;
            let z1 = (*end_elevation_mm as f32).max(z0 + 500.0);
            let height = z1 - z0;
            let r_shell = parent_radius_mm as f32;
            let r_base = r_shell + 150.0;
            let w = (*width_mm as f32).clamp(350.0, 1000.0);
            let start_ang = (*angle_deg as f32).to_radians();
            let mut local_mesh = CadMesh::default();
            if *is_spiral {
                let steps = ((height / 200.0).ceil() as usize).clamp(4, 120);
                // 按盘梯中心半径 r_mid 与标准 39.5° 坡度（tan≈0.825）计算扫角，对标 Y-101-02 (330.7° / 261°)
                let r_mid = (r_base + w * 0.5).max(500.0);
                let total_arc_rad = (height / (r_mid * 0.825)).min(TAU * 1.5);
                let step_dz = height / steps as f32;
                let step_da = total_arc_rad / steps as f32;
                let r_outer = r_base + w;
                let outer_chord = (r_outer * step_da).hypot(step_dz);
                let inner_chord = (r_base * step_da).hypot(step_dz);
                let outer_slope = step_dz.atan2((r_outer * step_da).max(1.0));
                let inner_slope = step_dz.atan2((r_base * step_da).max(1.0));
                for i in 0..steps {
                    let t = i as f32 / steps as f32;
                    let ang = start_ang + total_arc_rad * t;
                    let ang_mid = ang + step_da * 0.5;
                    let z = z0 + height * t;
                    let z_mid = z + step_dz * 0.5;
                    // 花纹钢板踏步
                    let tread = make_box(w, 260.0, 35.0);
                    let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z))
                        * Mat4::from_rotation_z(ang)
                        * Mat4::from_translation(Vec3::new(r_base + w * 0.5, 0.0, 0.0));
                    local_mesh.append_transformed(&tread, xf);
                    // 内外双螺旋梯梁（槽钢弦段）
                    let outer_str = make_box(55.0, outer_chord * 1.06, 160.0);
                    let xf_os = Mat4::from_translation(Vec3::new(0.0, 0.0, z_mid - 40.0))
                        * Mat4::from_rotation_z(ang_mid)
                        * Mat4::from_translation(Vec3::new(r_outer, 0.0, 0.0))
                        * Mat4::from_rotation_x(outer_slope);
                    local_mesh.append_transformed(&outer_str, xf_os);
                    let inner_str = make_box(55.0, inner_chord * 1.06, 160.0);
                    let xf_is = Mat4::from_translation(Vec3::new(0.0, 0.0, z_mid - 40.0))
                        * Mat4::from_rotation_z(ang_mid)
                        * Mat4::from_translation(Vec3::new(r_base, 0.0, 0.0))
                        * Mat4::from_rotation_x(inner_slope);
                    local_mesh.append_transformed(&inner_str, xf_is);
                    // 连续倾斜顶扶手 + 中扶手
                    for rail_z in [1050.0_f32, 550.0_f32] {
                        let rail = make_box(34.0, outer_chord * 1.06, 34.0);
                        let xf_hr = Mat4::from_translation(Vec3::new(0.0, 0.0, z_mid + rail_z))
                            * Mat4::from_rotation_z(ang_mid)
                            * Mat4::from_translation(Vec3::new(r_outer, 0.0, 0.0))
                            * Mat4::from_rotation_x(outer_slope);
                        local_mesh.append_transformed(&rail, xf_hr);
                    }
                    // 栏杆立柱
                    if i % 3 == 0 {
                        let post = make_box(36.0, 36.0, 1050.0);
                        let xf_p = Mat4::from_translation(Vec3::new(0.0, 0.0, z + 525.0))
                            * Mat4::from_rotation_z(ang)
                            * Mat4::from_translation(Vec3::new(r_outer, 0.0, 0.0));
                        local_mesh.append_transformed(&post, xf_p);
                    }
                    // 每隔 6 步设置贴壳支撑托架
                    if i % 6 == 0 {
                        let brk_span = r_outer - r_shell;
                        let brk = make_box(brk_span, 60.0, 80.0);
                        let xf_b = Mat4::from_translation(Vec3::new(0.0, 0.0, z - 110.0))
                            * Mat4::from_rotation_z(ang)
                            * Mat4::from_translation(Vec3::new(r_shell + brk_span * 0.5, 0.0, 0.0));
                        local_mesh.append_transformed(&brk, xf_b);
                    }
                }
            } else {
                let rot = Mat4::from_rotation_z(start_ang);
                for side in [-0.5_f32, 0.5] {
                    let rail = make_box(48.0, 28.0, height);
                    local_mesh.append_transformed(
                        &rail,
                        rot * Mat4::from_translation(Vec3::new(r_base, side * w, z0 + height * 0.5)),
                    );
                }
                let rungs = ((height / 300.0).floor() as usize).clamp(2, 80);
                for i in 0..=rungs {
                    let z = z0 + (i as f32) * (height / rungs as f32);
                    let rung = make_box(24.0, w, 24.0);
                    local_mesh.append_transformed(
                        &rung,
                        rot * Mat4::from_translation(Vec3::new(r_base, 0.0, z)),
                    );
                }
                if *has_safety_cage && height > 2200.0 {
                    let hoops = (((height - 2100.0) / 1200.0).ceil() as usize).clamp(1, 20);
                    for i in 0..=hoops {
                        let z = z0 + 2100.0 + (i as f32) * ((height - 2100.0) / hoops as f32);
                        let hoop = make_hollow_frustum(340.0, 360.0, 340.0, 360.0, -18.0, 18.0, 16, false);
                        local_mesh.append_transformed(
                            &hoop,
                            rot * Mat4::from_translation(Vec3::new(r_base + 320.0, 0.0, z)),
                        );
                    }
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let h_m = f64::from(height) / 1000.0;
            // 校准螺旋盘梯与直梯工程单位重量（对标 Y-101-02 14.72m 踏步净宽 650mm 总重 2095.69 kg -> ~142 kg/m）
            let width_factor = (*width_mm / 650.0).clamp(0.75, 1.45);
            let unit_kg_m = if *is_spiral {
                142.0 * width_factor
            } else if *has_safety_cage {
                38.0
            } else {
                24.0
            };
            let weight = (h_m * unit_kg_m).max(20.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / (if rho > 100.0 { rho } else { 7850.0 }),
                internal_volume_m3: 0.0,
                outer_area_m2: h_m * 1.4,
                inner_area_m2: 0.0,
                cg_offset_mm: 0.5 * (*start_elevation_mm + *end_elevation_mm),
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: f64::from(height),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::PreWeldClip {
            count,
            latitude_deg,
            clip_width_mm,
            clip_height_mm,
            azimuths_deg,
        } => {
            let r_shell = parent_radius_mm as f32;
            // 指定方位角（高惠「角度表达式」）优先，否则按数量周向均布
            let angles: Vec<f32> = if azimuths_deg.is_empty() {
                let n_uniform = (*count).clamp(2, 48);
                (0..n_uniform).map(|i| (i as f32 / n_uniform as f32) * TAU).collect()
            } else {
                azimuths_deg.iter().take(360).map(|a| (*a as f32).to_radians()).collect()
            };
            let n = u32::try_from(angles.len()).unwrap_or(u32::MAX);
            let w = (*clip_width_mm as f32).clamp(40.0, 600.0);
            let h = (*clip_height_mm as f32).clamp(40.0, 600.0);
            let lat_rad = (*latitude_deg as f32).clamp(-75.0, 75.0).to_radians();
            let is_sphere = matches!(parent.kind, MainComponentKind::SphereShell { .. });
            let ring_r = if is_sphere {
                r_shell * lat_rad.cos()
            } else {
                r_shell
            };
            let z_pos = if is_sphere {
                r_shell + r_shell * lat_rad.sin()
            } else {
                (parent.kind.axial_advance_mm() as f32) * (0.5 + 0.4 * lat_rad.sin())
            };
            let mut local_mesh = CadMesh::default();
            for &ang in &angles {
                let clip = make_box(w * 0.85, 18.0, h);
                let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z_pos))
                    * Mat4::from_rotation_z(ang)
                    * Mat4::from_translation(Vec3::new(ring_r + w * 0.42, 0.0, 0.0));
                local_mesh.append_transformed(&clip, xf);
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let solid_vol = f64::from(n) * (*clip_width_mm * *clip_height_mm * 16.0) / 1e9;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * (*clip_width_mm * *clip_height_mm * 2.0) / 1e6,
                inner_area_m2: 0.0,
                cg_offset_mm: f64::from(z_pos),
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *clip_width_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::SupportLeg {
            leg_type,
            count,
            leg_height_mm,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let r = parent_radius_mm as f32;
            let n = (*count).clamp(2, 8);
            let h = (*leg_height_mm as f32).clamp(300.0, 4500.0);
            let sec = (*section_size_mm as f32).clamp(60.0, 360.0);
            let z_top = *axial_offset_mm as f32;
            let z_bot = z_top - h;
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
                let rot = Mat4::from_rotation_z(ang);
                match leg_type {
                    LegType::TypeA => {
                        let col = make_solid_cylinder(sec * 0.5, h, 14);
                        local_mesh.append_transformed(
                            &col,
                            rot * Mat4::from_translation(Vec3::new(r + sec * 0.35, 0.0, z_bot)),
                        );
                        let foot = make_box(sec * 1.9, sec * 1.9, 20.0);
                        local_mesh.append_transformed(
                            &foot,
                            rot * Mat4::from_translation(Vec3::new(r + sec * 0.35, 0.0, z_bot + 10.0)),
                        );
                    }
                    LegType::TypeC => {
                        let web = make_box(sec, 14.0, h);
                        local_mesh.append_transformed(
                            &web,
                            rot * Mat4::from_translation(Vec3::new(r + sec * 0.52, 0.0, z_bot + h * 0.5)),
                        );
                        for dy in [-sec * 0.38, sec * 0.38] {
                            let flange = make_box(sec * 0.92, 16.0, h);
                            local_mesh.append_transformed(
                                &flange,
                                rot * Mat4::from_translation(Vec3::new(r + sec * 0.52, dy, z_bot + h * 0.5)),
                            );
                        }
                        let foot = make_box(sec * 2.1, sec * 1.8, 24.0);
                        local_mesh.append_transformed(
                            &foot,
                            rot * Mat4::from_translation(Vec3::new(r + sec * 0.52, 0.0, z_bot + 12.0)),
                        );
                    }
                }
                if *has_repad {
                    let pad = make_box(16.0, sec * 1.6, (h * 0.32).clamp(180.0, 420.0));
                    local_mesh.append_transformed(
                        &pad,
                        rot * Mat4::from_translation(Vec3::new(r + 6.0, 0.0, z_top - (h * 0.14).min(180.0))),
                    );
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let unit_area_m2 = match leg_type {
                LegType::TypeA => PI * (*section_size_mm / 1000.0) * 0.008,
                LegType::TypeC => (*section_size_mm / 1000.0) * 0.022,
            };
            let solid_vol = f64::from(n) * (unit_area_m2 * (*leg_height_mm / 1000.0) + 0.0018);
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * (PI * (*section_size_mm / 1000.0) * (*leg_height_mm / 1000.0)),
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm - *leg_height_mm * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *leg_height_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + Vec3::new(0.0, 0.0, -320.0),
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::LiftingLug {
            lug_kind,
            count,
            rated_load_ton,
            axial_offset_mm,
            start_angle_deg,
            projection_mm,
        } => {
            let r = parent_radius_mm as f32;
            let n = (*count).clamp(1, 4);
            let proj = (*projection_mm as f32).clamp(100.0, 600.0);
            let thk = (16.0 + (*rated_load_ton as f32) * 0.8).clamp(16.0, 48.0);
            let z_pos = *axial_offset_mm as f32;
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
                let rot = Mat4::from_rotation_z(ang);
                match lug_kind {
                    LiftingLugKind::PlateSide => {
                        let pad = make_box(16.0, proj * 1.15, proj * 1.45);
                        local_mesh.append_transformed(
                            &pad,
                            rot * Mat4::from_translation(Vec3::new(r + 6.0, 0.0, z_pos)),
                        );
                        let ear = make_box(proj, thk, proj * 1.1);
                        local_mesh.append_transformed(
                            &ear,
                            rot * Mat4::from_translation(Vec3::new(r + proj * 0.5, 0.0, z_pos)),
                        );
                    }
                    LiftingLugKind::TrunnionShaft => {
                        let pad = make_box(20.0, proj * 1.1, proj * 1.1);
                        local_mesh.append_transformed(
                            &pad,
                            rot * Mat4::from_translation(Vec3::new(r + 8.0, 0.0, z_pos)),
                        );
                        let shaft_r = (35.0 + (*rated_load_ton as f32) * 1.8).clamp(38.0, 120.0);
                        let shaft = make_solid_cylinder(shaft_r, proj, 18);
                        let to_radial = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                        local_mesh.append_transformed(
                            &shaft,
                            rot * Mat4::from_translation(Vec3::new(r, 0.0, z_pos)) * Mat4::from_quat(to_radial),
                        );
                        let keeper = make_solid_cylinder(shaft_r * 1.32, 18.0, 18);
                        local_mesh.append_transformed(
                            &keeper,
                            rot * Mat4::from_translation(Vec3::new(r + proj, 0.0, z_pos)) * Mat4::from_quat(to_radial),
                        );
                    }
                    LiftingLugKind::TopPlate => {
                        let ear = make_box(proj * 0.9, thk, proj * 1.25);
                        local_mesh.append_transformed(
                            &ear,
                            rot * Mat4::from_translation(Vec3::new(r * 0.55, 0.0, z_pos + proj * 0.6)),
                        );
                    }
                    LiftingLugKind::TailLug => {
                        // 裙座底部重型翻转尾吊耳（垫板 + 双耳板 + 销轴套筒）
                        let pad = make_box(22.0, proj * 1.35, proj * 1.55);
                        local_mesh.append_transformed(
                            &pad,
                            rot * Mat4::from_translation(Vec3::new(r + 11.0, 0.0, z_pos)),
                        );
                        for dy in [-thk * 1.35, thk * 1.35] {
                            let cheek = make_box(proj, thk * 0.9, proj * 1.15);
                            local_mesh.append_transformed(
                                &cheek,
                                rot * Mat4::from_translation(Vec3::new(r + proj * 0.5, dy, z_pos)),
                            );
                        }
                        let pin = make_solid_cylinder(thk * 1.05, thk * 4.2, 16);
                        let to_tangential = Quat::from_rotation_arc(Vec3::Z, Vec3::Y);
                        local_mesh.append_transformed(
                            &pin,
                            rot * Mat4::from_translation(Vec3::new(
                                r + proj * 0.72,
                                -thk * 2.1,
                                z_pos,
                            )) * Mat4::from_quat(to_tangential),
                        );
                    }
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let one_vol = (f64::from(proj) * f64::from(proj) * f64::from(thk) * 1.45) / 1e9;
            let solid_vol = f64::from(n) * one_vol;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * (f64::from(proj) * f64::from(proj) * 3.0) / 1e6,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: f64::from(proj),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::SightGlass {
            glass_kind,
            dn_mm,
            slot_length_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            let local_r = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm);
            let r_in = (*dn_mm * 0.5).max(25.0) as f32;
            let r_out = r_in + 10.0;
            let proj = (*projection_mm as f32).max(local_r as f32 + 95.0);
            let start_r = (local_r as f32 * 0.88).max(10.0);
            let mut local_mesh = CadMesh::default();
            match glass_kind {
                SightGlassKind::Circular => {
                    let neck = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj - 24.0, 28, true);
                    local_mesh.append_transformed(&neck, Mat4::IDENTITY);
                    let flg_ro = r_out + (r_out * 0.52).clamp(32.0, 75.0);
                    let sg_bcd = (r_out + flg_ro) * 0.52;
                    let sg_hole_r = ((flg_ro - r_out) * 0.17).clamp(4.5, 11.0);
                    let cover = make_perforated_flange_ring(
                        r_in * 0.82,
                        flg_ro,
                        proj - 24.0,
                        proj,
                        sg_bcd,
                        sg_hole_r,
                        8,
                        true,
                    );
                    local_mesh.append_transformed(&cover, Mat4::IDENTITY);
                    let lens = make_solid_cylinder(r_in * 0.82, 12.0, 24);
                    local_mesh.append_transformed(&lens, Mat4::from_translation(Vec3::new(0.0, 0.0, proj - 16.0)));
                }
                SightGlassKind::Oblong => {
                    let slot_l = (*slot_length_mm as f32).clamp(160.0, 800.0);
                    let body_h = (proj - start_r).max(80.0);
                    let body = make_box(slot_l, r_out * 2.2, body_h);
                    local_mesh.append_transformed(
                        &body,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, start_r + body_h * 0.5)),
                    );
                    let frame = make_box(slot_l + 60.0, r_out * 2.8, 28.0);
                    local_mesh.append_transformed(
                        &frame,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj - 14.0)),
                    );
                }
            }
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 75.0));
            let solid_vol = match glass_kind {
                SightGlassKind::Circular => {
                    PI * ((*dn_mm / 1000.0).powi(2) * 0.08 + (*dn_mm / 1000.0) * 0.012)
                }
                SightGlassKind::Oblong => {
                    ((*slot_length_mm / 1000.0) * (*dn_mm / 1000.0) * 0.14).max(0.004)
                }
            };
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: (solid_vol * 24.0).max(0.12),
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *dn_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            let explode_dir =
                xform.transform_vector3(Vec3::Z).normalize_or_zero() * 260.0 + parent_explode;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: explode_dir,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::TowerInternal {
            internal_kind,
            axial_start_mm,
            layer_count,
            tray_spacing_mm,
            layer_thickness_mm,
            diameter_mm,
            ..
        } => {
            let r = ((*diameter_mm * 0.5) as f32).clamp(150.0, (parent_radius_mm as f32 - 8.0).max(160.0));
            let layers = (*layer_count).clamp(1, 60);
            let spacing = (*tray_spacing_mm as f32).max(120.0);
            let thk = match internal_kind {
                TowerInternalKind::SieveTray => (*layer_thickness_mm as f32).clamp(10.0, 60.0),
                TowerInternalKind::StructuredPacking => (*layer_thickness_mm as f32).clamp(150.0, spacing),
                TowerInternalKind::MeshDemister => (*layer_thickness_mm as f32).clamp(100.0, 300.0),
            };
            let mut local_mesh = CadMesh::default();
            for i in 0..layers {
                let z = *axial_start_mm as f32 + (i as f32) * spacing;
                let disc = make_solid_cylinder(r, thk, 32);
                local_mesh.append_transformed(&disc, Mat4::from_translation(Vec3::new(0.0, 0.0, z)));
                if *internal_kind == TowerInternalKind::SieveTray {
                    let side = if i % 2 == 0 { 1.0_f32 } else { -1.0_f32 };
                    let weir = make_box(24.0, r * 1.45, spacing * 0.72);
                    local_mesh.append_transformed(
                        &weir,
                        Mat4::from_translation(Vec3::new(side * r * 0.65, 0.0, z - spacing * 0.36)),
                    );
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let area_m2 = PI * (*diameter_mm / 2000.0).powi(2);
            let weight = match internal_kind {
                TowerInternalKind::SieveTray => f64::from(layers) * area_m2 * 48.0,
                TowerInternalKind::StructuredPacking => {
                    f64::from(layers) * area_m2 * (*layer_thickness_mm / 1000.0) * 260.0
                }
                TowerInternalKind::MeshDemister => {
                    f64::from(layers) * area_m2 * (*layer_thickness_mm / 1000.0) * 160.0
                }
            };
            let solid_vol = weight / (if rho > 100.0 { rho } else { 7850.0 });
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + 0.5 * f64::from(layers) * *tray_spacing_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *diameter_mm,
            };
            *dry_weight += weight;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::NameplateAndGround {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            has_ground_lug,
        } => {
            let r = parent_radius_mm as f32;
            let standoff = (*insulation_thickness_mm as f32 + 45.0).clamp(45.0, 260.0);
            let ang = (*angle_deg as f32).to_radians();
            let rot = Mat4::from_rotation_z(ang);
            let z_pos = *axial_offset_mm as f32;
            let mut local_mesh = CadMesh::default();
            let bracket = make_box(standoff, 160.0, 110.0);
            local_mesh.append_transformed(
                &bracket,
                rot * Mat4::from_translation(Vec3::new(r + standoff * 0.5, 0.0, z_pos)),
            );
            let plate = make_box(8.0, 210.0, 140.0);
            local_mesh.append_transformed(
                &plate,
                rot * Mat4::from_translation(Vec3::new(r + standoff + 4.0, 0.0, z_pos)),
            );
            if *has_ground_lug {
                let lug = make_box(65.0, 45.0, 10.0);
                local_mesh.append_transformed(
                    &lug,
                    rot * Mat4::from_translation(Vec3::new(r + 32.0, 0.0, z_pos - 220.0)),
                );
                let bolt = make_solid_cylinder(6.0, 32.0, 8);
                local_mesh.append_transformed(
                    &bolt,
                    rot * Mat4::from_translation(Vec3::new(r + 48.0, 0.0, z_pos - 236.0)),
                );
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let weight = if *has_ground_lug { 3.2 } else { 2.4 };
            let solid_vol = weight / (if rho > 100.0 { rho } else { 7850.0 });
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 0.12,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: 210.0,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::LevelGauge {
            dn_mm,
            center_distance_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            is_magnetic,
            ..
        } => {
            let r = parent_radius_mm as f32;
            let pipe_r = ((*dn_mm * 0.5) as f32).clamp(10.0, 40.0);
            let proj = (*projection_mm as f32).max(r + 180.0);
            let span = (*center_distance_mm as f32).clamp(300.0, 4000.0);
            let z0 = *axial_offset_mm as f32;
            let z1 = z0 + span;
            let ang = (*angle_deg as f32).to_radians();
            let rot = Mat4::from_rotation_z(ang);
            let mut local_mesh = CadMesh::default();
            let to_radial = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
            for z in [z0, z1] {
                let stub = make_solid_cylinder(pipe_r, proj - r * 0.88, 14);
                local_mesh.append_transformed(
                    &stub,
                    rot * Mat4::from_translation(Vec3::new(r * 0.88, 0.0, z)) * Mat4::from_quat(to_radial),
                );
                let flg = make_solid_cylinder(pipe_r * 2.1, 22.0, 16);
                local_mesh.append_transformed(
                    &flg,
                    rot * Mat4::from_translation(Vec3::new(proj - 55.0, 0.0, z)) * Mat4::from_quat(to_radial),
                );
            }
            if *is_magnetic {
                let col = make_solid_cylinder((pipe_r * 1.65).clamp(24.0, 48.0), span + 180.0, 18);
                local_mesh.append_transformed(
                    &col,
                    rot * Mat4::from_translation(Vec3::new(proj, 0.0, z0 - 90.0)),
                );
                let indicator = make_box(22.0, 48.0, span + 40.0);
                local_mesh.append_transformed(
                    &indicator,
                    rot * Mat4::from_translation(Vec3::new(proj + 38.0, 0.0, z0 + span * 0.5)),
                );
            } else {
                let body = make_box(54.0, 68.0, span + 120.0);
                local_mesh.append_transformed(
                    &body,
                    rot * Mat4::from_translation(Vec3::new(proj, 0.0, z0 + span * 0.5)),
                );
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = parent_to_world
                .transform_point3((rot * Vec3::new(proj + 85.0, 0.0, z0 + span * 0.5).extend(1.0)).truncate());
            let weight = (12.0 + (*center_distance_mm / 1000.0) * if *is_magnetic { 11.5 } else { 18.0 }).max(14.0);
            let solid_vol = weight / (if rho > 100.0 { rho } else { 7850.0 });
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 0.18 + (*center_distance_mm / 1000.0) * 0.25,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm + *center_distance_mm * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *center_distance_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::Handhole {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            is_quick_open,
            ..
        } => {
            let local_r = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm);
            let r_in = (*dn_mm * 0.5).clamp(50.0, 250.0) as f32;
            let r_out = r_in + 8.0;
            let proj = (*projection_mm as f32).max(local_r as f32 + 120.0);
            let start_r = (local_r as f32 * 0.86).max(10.0);
            let mut local_mesh = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj - 26.0, 28, true);
            let flg_ro = r_out + (r_out * 0.45).clamp(36.0, 80.0);
            let hh_n_bolts = if *dn_mm >= 200.0 { 12 } else { 8 };
            let hh_bcd = (r_out + flg_ro) * 0.52;
            let hh_hole_r = ((flg_ro - r_out) * 0.16).clamp(5.0, 13.0);
            let flange = make_perforated_flange_ring(
                r_in,
                flg_ro,
                proj - 26.0,
                proj - 8.0,
                hh_bcd,
                hh_hole_r,
                hh_n_bolts,
                true,
            );
            local_mesh.append_transformed(&flange, Mat4::IDENTITY);
            let cover = make_perforated_blind_flange(
                flg_ro,
                proj - 8.0,
                proj + 12.0,
                hh_bcd,
                hh_hole_r,
                hh_n_bolts,
                true,
            );
            local_mesh.append_transformed(&cover, Mat4::IDENTITY);
            if *is_quick_open {
                let hinge = make_box(flg_ro * 0.7, 26.0, 36.0);
                local_mesh.append_transformed(
                    &hinge,
                    Mat4::from_translation(Vec3::new(flg_ro * 0.95, 0.0, proj + 14.0)),
                );
                let handle = make_box(24.0, flg_ro * 0.75, 42.0);
                local_mesh.append_transformed(
                    &handle,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 24.0)),
                );
            }
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 75.0));
            let pipe_len = (f64::from(proj) - parent_radius_mm).max(120.0);
            let pipe_vol = formulas::cylinder_solid_volume_m3(*dn_mm, 8.0, pipe_len);
            let cover_vol = PI * (f64::from(flg_ro) / 1000.0).powi(2) * 0.038;
            let solid_vol = pipe_vol + cover_vol * if *is_quick_open { 1.18 } else { 1.0 };
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: formulas::cylinder_internal_volume_m3(*dn_mm, pipe_len),
                outer_area_m2: PI * ((*dn_mm + 16.0) / 1000.0) * (pipe_len / 1000.0) + 0.08,
                inner_area_m2: PI * (*dn_mm / 1000.0) * (pipe_len / 1000.0),
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * (*dn_mm + 8.0),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            let explode_dir =
                xform.transform_vector3(Vec3::Z).normalize_or_zero() * 280.0 + parent_explode;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: explode_dir,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::InsulationSupportRing {
            axial_start_mm,
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
        } => {
            let ri = parent_radius_mm as f32 + 8.0;
            let ro = ri + (*ring_width_mm as f32).clamp(30.0, 200.0);
            let thk = (*ring_thickness_mm as f32).clamp(4.0, 20.0);
            let n = (*ring_count).clamp(1, 32);
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let z = *axial_start_mm as f32 + (i as f32) * (*ring_spacing_mm as f32);
                let ring = make_hollow_frustum(ri, ro, ri, ro, z - thk * 0.5, z + thk * 0.5, 44, true);
                local_mesh.append_transformed(&ring, Mat4::IDENTITY);
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let one_vol = PI
                * ((f64::from(ro) / 1000.0).powi(2) - (f64::from(ri) / 1000.0).powi(2))
                * (*ring_thickness_mm / 1000.0);
            let solid_vol = f64::from(n) * one_vol;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * 2.0 * PI * ((f64::from(ro) / 1000.0).powi(2) - (f64::from(ri) / 1000.0).powi(2)),
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + 0.5 * f64::from(n.saturating_sub(1)) * *ring_spacing_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * f64::from(ri + ro),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::HelicalStrake {
            axial_start_mm,
            height_mm,
            pitch_mm,
            starts,
            width_mm,
            thickness_mm,
            start_angle_deg,
        } => {
            let shell_thk = match &parent.kind {
                MainComponentKind::Cylinder { thickness_mm, .. } => *thickness_mm as f32,
                _ => 8.0,
            };
            let r_shell = parent_radius_mm as f32 + shell_thk;
            let w = (*width_mm as f32).clamp(40.0, 450.0);
            let thk = (*thickness_mm as f32).clamp(4.0, 30.0);
            let h = (*height_mm as f32).max(500.0);
            let pitch = (*pitch_mm as f32).max(500.0);
            let n_starts = (*starts).clamp(1, 6);
            let turns = (h / pitch).max(0.25);
            let r_mid = r_shell + w * 0.5;
            let steps = ((turns * 36.0).ceil() as usize).clamp(24, 180);
            let base_ang0 = (*start_angle_deg as f32).to_radians();

            let mut local_mesh = CadMesh::default();
            for s in 0..n_starts {
                let s_ang = base_ang0 + (s as f32 / n_starts as f32) * TAU;
                for k in 0..steps {
                    let f0 = k as f32 / steps as f32;
                    let f1 = (k + 1) as f32 / steps as f32;
                    let fm = 0.5 * (f0 + f1);
                    let a0 = s_ang + f0 * turns * TAU;
                    let a1 = s_ang + f1 * turns * TAU;
                    let am = s_ang + fm * turns * TAU;
                    let z0 = *axial_start_mm as f32 + f0 * h;
                    let z1 = *axial_start_mm as f32 + f1 * h;
                    let zm = 0.5 * (z0 + z1);
                    let p0 = Vec3::new(r_mid * a0.cos(), r_mid * a0.sin(), z0);
                    let p1 = Vec3::new(r_mid * a1.cos(), r_mid * a1.sin(), z1);
                    let seg_vec = p1 - p0;
                    let seg_len = seg_vec.length().max(1.0);
                    let t_dir = seg_vec / seg_len;
                    let r_dir = Vec3::new(am.cos(), am.sin(), 0.0);
                    let n_dir = t_dir.cross(r_dir).normalize_or_zero();
                    let center = Vec3::new(r_mid * am.cos(), r_mid * am.sin(), zm);
                    let seg_xf = Mat4::from_cols(
                        glam::Vec4::new(r_dir.x, r_dir.y, r_dir.z, 0.0),
                        glam::Vec4::new(n_dir.x, n_dir.y, n_dir.z, 0.0),
                        glam::Vec4::new(t_dir.x, t_dir.y, t_dir.z, 0.0),
                        glam::Vec4::new(center.x, center.y, center.z, 1.0),
                    );
                    let seg_box = make_box(w, thk, seg_len * 1.05);
                    local_mesh.append_transformed(&seg_box, seg_xf);
                }
            }

            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let single_len_mm =
                f64::from(h).hypot(f64::from(turns) * std::f64::consts::TAU * f64::from(r_mid));
            let solid_vol = f64::from(n_starts)
                * (f64::from(w) / 1000.0)
                * (f64::from(thk) / 1000.0)
                * (single_len_mm / 1000.0);
            let weight = solid_vol * rho;
            let outer_area =
                f64::from(n_starts) * 2.0 * (f64::from(w) / 1000.0) * (single_len_mm / 1000.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: outer_area,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + f64::from(h) * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: single_len_mm,
            };
            *dry_weight += weight;
            *total_outer += outer_area;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + Vec3::Z * 180.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::InternalBaffleOrPipe {
            baffle_kind,
            axial_offset_mm,
            angle_deg,
            size_mm,
            thickness_mm,
        } => {
            let shell_r_in = (parent_radius_mm as f32).max(100.0);
            let r = (shell_r_in - 20.0).max(80.0);
            let sz = (*size_mm as f32).clamp(80.0, shell_r_in * 4.0);
            let thk = (*thickness_mm as f32).clamp(4.0, 24.0);
            let ang = (*angle_deg as f32).to_radians();
            let rot = Mat4::from_rotation_z(ang);
            let z_pos = *axial_offset_mm as f32;
            let mut local_mesh = CadMesh::default();
            match baffle_kind {
                InternalBaffleKind::ImpingementPlate => {
                    let plate_sz = sz.min(r * 1.85);
                    let plate = make_box(thk, plate_sz, plate_sz);
                    local_mesh.append_transformed(
                        &plate,
                        rot * Mat4::from_translation(Vec3::new((r - 90.0).max(20.0), 0.0, z_pos)),
                    );
                    for dy in [-plate_sz * 0.35, plate_sz * 0.35] {
                        let leg = make_box(90.0, thk, 32.0);
                        local_mesh.append_transformed(
                            &leg,
                            rot * Mat4::from_translation(Vec3::new((r - 45.0).max(10.0), dy, z_pos)),
                        );
                    }
                }
                InternalBaffleKind::VortexBreaker => {
                    let vb_sz = sz.min(r * 1.85);
                    let b1 = make_box(vb_sz * 0.55, thk, vb_sz);
                    let b2 = make_box(vb_sz * 0.55, vb_sz, thk);
                    local_mesh.append_transformed(
                        &b1,
                        rot * Mat4::from_translation(Vec3::new((r - vb_sz * 0.28).max(20.0), 0.0, z_pos)),
                    );
                    local_mesh.append_transformed(
                        &b2,
                        rot * Mat4::from_translation(Vec3::new((r - vb_sz * 0.28).max(20.0), 0.0, z_pos)),
                    );
                }
                InternalBaffleKind::DistributorPipe => {
                    let pipe_sz = sz.min(r * 1.85);
                    let pipe_r = (pipe_sz * 0.08).clamp(20.0, 75.0);
                    let pipe = make_solid_cylinder(pipe_r, pipe_sz, 16);
                    let to_radial = Quat::from_rotation_arc(Vec3::Z, -Vec3::X);
                    local_mesh.append_transformed(
                        &pipe,
                        rot * Mat4::from_translation(Vec3::new(r, 0.0, z_pos)) * Mat4::from_quat(to_radial),
                    );
                }
                InternalBaffleKind::CenterStandpipe => {
                    // 内部竖直中心立管（严格按母壳内半径 shell_r_in 推算：DN2000 -> Φ325×8 L=1593 + 顶罩 Φ480×8）
                    let stand_ro = (shell_r_in * 0.1625).clamp(80.0, 220.0);
                    let stand_ri = (stand_ro - thk).max(stand_ro * 0.85);
                    let stand_h = sz.clamp(300.0, 4000.0);
                    let stand = make_hollow_frustum(stand_ri, stand_ro, stand_ri, stand_ro, z_pos, z_pos + stand_h, 28, true);
                    local_mesh.append_transformed(&stand, Mat4::IDENTITY);

                    let hood_ro = (stand_ro * (240.0 / 162.5)).clamp(120.0, shell_r_in * 0.45);
                    let hood_ri = (hood_ro - thk).max(hood_ro * 0.88);
                    let hood_h = (stand_h * 0.1833).clamp(160.0, 420.0);
                    let hood_z0 = z_pos + stand_h - hood_h * 0.35;
                    let hood = make_hollow_frustum(hood_ri, hood_ro, hood_ri, hood_ro, hood_z0, hood_z0 + hood_h, 32, true);
                    local_mesh.append_transformed(&hood, Mat4::IDENTITY);
                    let cap = make_solid_cylinder(hood_ro, thk, 32);
                    local_mesh.append_transformed(&cap, Mat4::from_translation(Vec3::new(0.0, 0.0, hood_z0 + hood_h)));
                }
                InternalBaffleKind::HelicalGuideVane => {
                    // 3 段 120° 连续接力右旋贴壁环形螺旋导流叶片（累计 360° 整圈，r_in=Ø1310/2=655mm，r_out=R975=shell_r_in-25mm，板宽 B=320mm）
                    let r_out = (shell_r_in - 25.0).max(200.0);
                    let r_in = (shell_r_in * 0.655).clamp(120.0, r_out - 120.0);
                    let blade_w = r_out - r_in;
                    let r_mid = 0.5 * (r_in + r_out);
                    let pitch_mm = sz.clamp(600.0, 4000.0);
                    let vane_sweep_deg = 120.0_f32;
                    let vane_sweep_rad = vane_sweep_deg.to_radians();
                    let segs = 18_usize;
                    let seg_arc = (r_mid * vane_sweep_rad / (segs as f32)).max(25.0);
                    let vane_rise = pitch_mm * (vane_sweep_deg / 360.0);
                    let helix_tilt = (pitch_mm / (TAU * r_mid)).atan();

                    for vane_idx in 0..3_usize {
                        let base_ang = (*angle_deg as f32 + vane_sweep_deg * (vane_idx as f32)).to_radians();
                        let z_base = z_pos + vane_rise * (vane_idx as f32);
                        for s in 0..segs {
                            let t = (s as f32 + 0.5) / (segs as f32);
                            let ang = base_ang + vane_sweep_rad * t;
                            let z_seg = z_base + vane_rise * t;
                            let strip = make_box(blade_w, seg_arc * 1.06, thk);
                            let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z_seg))
                                * Mat4::from_rotation_z(ang)
                                * Mat4::from_translation(Vec3::new(r_mid, 0.0, 0.0))
                                * Mat4::from_rotation_x(helix_tilt);
                            local_mesh.append_transformed(&strip, xf);
                        }
                    }
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let solid_vol = match baffle_kind {
                InternalBaffleKind::ImpingementPlate => (*size_mm * *size_mm * *thickness_mm * 1.25) / 1e9,
                InternalBaffleKind::VortexBreaker => (2.0 * *size_mm * (*size_mm * 0.55) * *thickness_mm) / 1e9,
                InternalBaffleKind::DistributorPipe => {
                    let pipe_d = (*size_mm * 0.16).clamp(40.0, 150.0);
                    formulas::cylinder_solid_volume_m3(pipe_d, *thickness_mm, *size_mm)
                }
                InternalBaffleKind::CenterStandpipe => {
                    let stand_d = (parent_radius_mm * 0.325).clamp(160.0, 440.0);
                    let hood_d = (stand_d * (480.0 / 325.0)).clamp(240.0, parent_radius_mm * 0.9);
                    let hood_h = (*size_mm * 0.1833).clamp(160.0, 420.0);
                    formulas::cylinder_solid_volume_m3(stand_d - *thickness_mm, *thickness_mm, *size_mm)
                        + formulas::cylinder_solid_volume_m3(hood_d - *thickness_mm, *thickness_mm, hood_h)
                        + (PI * (hood_d * 0.5).powi(2) * *thickness_mm) / 1e9
                }
                InternalBaffleKind::HelicalGuideVane => {
                    let r_out = (parent_radius_mm - 25.0).max(200.0);
                    let r_in = (parent_radius_mm * 0.655).clamp(120.0, r_out - 120.0);
                    let pitch_mm = (*size_mm).clamp(600.0, 4000.0);
                    let li = (std::f64::consts::TAU * r_in).hypot(pitch_mm);
                    let lo = (std::f64::consts::TAU * r_out).hypot(pitch_mm);
                    let area_one_mm2 = 0.5 * (li + lo) * (r_out - r_in) * (120.0 / 360.0);
                    (3.0 * area_one_mm2 * *thickness_mm) / 1e9
                }
            };
            let weight = (solid_vol * rho).max(1.5);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *size_mm,
            };
            *dry_weight += weight;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::BracketSupport {
            count,
            support_height_mm,
            base_width_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let r = parent_radius_mm as f32;
            let n = (*count).clamp(2, 8);
            let h = (*support_height_mm as f32).clamp(200.0, 1800.0);
            let w = (*base_width_mm as f32).clamp(140.0, 480.0);
            let z_top = *axial_offset_mm as f32;
            let z_bot = z_top - h;
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
                let rot = Mat4::from_rotation_z(ang);
                let base = make_box(w * 1.15, w, 22.0);
                local_mesh.append_transformed(
                    &base,
                    rot * Mat4::from_translation(Vec3::new(r * 0.94, 0.0, z_bot + 11.0)),
                );
                let web = make_box(w * 0.95, 18.0, h);
                local_mesh.append_transformed(
                    &web,
                    rot * Mat4::from_translation(Vec3::new(r * 0.94, 0.0, z_bot + h * 0.5)),
                );
                for dy in [-w * 0.36, w * 0.36] {
                    let side_rib = make_box(w * 0.85, 14.0, h * 0.88);
                    local_mesh.append_transformed(
                        &side_rib,
                        rot * Mat4::from_translation(Vec3::new(r * 0.94, dy, z_bot + h * 0.44)),
                    );
                }
                if *has_repad {
                    let pad = make_box(16.0, w * 1.2, (h * 0.4).clamp(160.0, 320.0));
                    local_mesh.append_transformed(
                        &pad,
                        rot * Mat4::from_translation(Vec3::new(r * 0.96, 0.0, z_top - 40.0)),
                    );
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let one_vol = (f64::from(w) * f64::from(w) * 22.0 + f64::from(w) * f64::from(h) * 44.0) / 1e9;
            let solid_vol = f64::from(n) * one_vol;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * (f64::from(w) * f64::from(h) * 4.2) / 1e6,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm - *support_height_mm * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *support_height_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + Vec3::new(0.0, 0.0, -280.0),
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::SafetyReliefDevice {
            device_kind,
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            let r_in = (*dn_mm * 0.5).clamp(12.0, 120.0) as f32;
            let r_out = r_in + 6.0;
            let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 160.0);
            let start_r = (parent_radius_mm as f32 * 0.88).max(10.0);
            let mut local_mesh = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 24, true);
            // 进口法兰盘（带螺栓通孔）
            let flg_ro = r_out + (r_out * 0.65).clamp(26.0, 65.0);
            let sv_n_bolts = if *dn_mm >= 100.0 { 8 } else { 4 };
            let sv_bcd = (r_out + flg_ro) * 0.52;
            let sv_hole_r = ((flg_ro - r_out) * 0.17).clamp(4.5, 11.0);
            let flg = make_perforated_flange_ring(
                r_in,
                flg_ro,
                proj - 22.0,
                proj,
                sv_bcd,
                sv_hole_r,
                sv_n_bolts,
                true,
            );
            local_mesh.append_transformed(&flg, Mat4::IDENTITY);
            // 阀体与弹簧罩 / 爆破片夹持器
            match device_kind {
                SafetyReliefKind::SafetyValve => {
                    let bonnet = make_solid_cylinder(r_out * 1.15, 220.0, 20);
                    local_mesh.append_transformed(&bonnet, Mat4::from_translation(Vec3::new(0.0, 0.0, proj)));
                    let outlet = make_solid_cylinder(r_out * 1.25, 130.0, 18);
                    let to_side = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                    local_mesh.append_transformed(
                        &outlet,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 65.0)) * Mat4::from_quat(to_side),
                    );
                }
                SafetyReliefKind::RuptureDisc => {
                    let holder = make_solid_cylinder(flg_ro * 1.05, 68.0, 24);
                    local_mesh.append_transformed(&holder, Mat4::from_translation(Vec3::new(0.0, 0.0, proj)));
                }
                SafetyReliefKind::ValveAndDisc => {
                    let holder = make_solid_cylinder(flg_ro * 1.05, 68.0, 24);
                    local_mesh.append_transformed(&holder, Mat4::from_translation(Vec3::new(0.0, 0.0, proj)));
                    let bonnet = make_solid_cylinder(r_out * 1.15, 220.0, 20);
                    local_mesh.append_transformed(&bonnet, Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 68.0)));
                    let outlet = make_solid_cylinder(r_out * 1.25, 130.0, 18);
                    let to_side = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                    local_mesh.append_transformed(
                        &outlet,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 130.0)) * Mat4::from_quat(to_side),
                    );
                }
            }
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 260.0));
            let weight = match device_kind {
                SafetyReliefKind::SafetyValve => (14.0 + *dn_mm * 0.42).max(16.0),
                SafetyReliefKind::RuptureDisc => (6.0 + *dn_mm * 0.16).max(8.0),
                SafetyReliefKind::ValveAndDisc => (20.0 + *dn_mm * 0.56).max(24.0),
            };
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / (if rho > 100.0 { rho } else { 7850.0 }),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.22,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *dn_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            let explode_dir =
                xform.transform_vector3(Vec3::Z).normalize_or_zero() * 260.0 + parent_explode;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: explode_dir,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::ExternalJacketOrCoil {
            jacket_kind,
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            wall_thickness_mm,
            coil_pitch_mm,
        } => {
            let r_shell = parent_radius_mm as f32 + 12.0;
            let z0 = *axial_start_mm as f32;
            let j_len = (*jacket_length_mm as f32).max(200.0);
            let thk = (*wall_thickness_mm as f32).clamp(4.0, 30.0);
            let mut local_mesh = CadMesh::default();
            let solid_vol = match jacket_kind {
                JacketKind::OverallJacket | JacketKind::DimpleJacket => {
                    let gap = (*gap_or_pipe_dn_mm as f32).clamp(25.0, 180.0);
                    let ri = r_shell + gap;
                    let ro = ri + thk;
                    let shell = make_hollow_frustum(ri, ro, ri, ro, z0, z0 + j_len, 44, true);
                    local_mesh.append_transformed(&shell, Mat4::IDENTITY);
                    // 上下封闭环板
                    for z_end in [z0, z0 + j_len - thk] {
                        let cap = make_hollow_frustum(r_shell, ro, r_shell, ro, z_end, z_end + thk, 44, true);
                        local_mesh.append_transformed(&cap, Mat4::IDENTITY);
                    }
                    formulas::cylinder_solid_volume_m3(f64::from(ri * 2.0), *wall_thickness_mm, *jacket_length_mm)
                }
                JacketKind::HalfPipeCoil => {
                    let pipe_r = ((*gap_or_pipe_dn_mm * 0.5) as f32).clamp(25.0, 90.0);
                    let pitch = (*coil_pitch_mm as f32).max(pipe_r * 2.4);
                    let turns = ((j_len / pitch).floor() as usize).clamp(1, 36);
                    for t_idx in 0..turns {
                        let zc = z0 + (t_idx as f32 + 0.5) * pitch;
                        let ring = make_hollow_frustum(
                            r_shell,
                            r_shell + pipe_r,
                            r_shell,
                            r_shell + pipe_r,
                            zc - pipe_r * 0.7,
                            zc + pipe_r * 0.7,
                            36,
                            true,
                        );
                        local_mesh.append_transformed(&ring, Mat4::IDENTITY);
                    }
                    let coil_len_m = f64::from(turns as u32) * PI * (f64::from(r_shell + pipe_r * 0.5) * 2.0) / 1000.0;
                    let arc_sec_m2 = 0.5 * PI * (*gap_or_pipe_dn_mm / 1000.0) * (*wall_thickness_mm / 1000.0);
                    coil_len_m * arc_sec_m2
                }
            };
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let weight = (solid_vol * rho).max(15.0);
            let outer_area = PI * ((parent_radius_mm * 2.0 + 2.0 * *gap_or_pipe_dn_mm) / 1000.0) * (*jacket_length_mm / 1000.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: outer_area,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + *jacket_length_mm * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * (parent_radius_mm * 2.0 + 2.0 * *gap_or_pipe_dn_mm),
            };
            *dry_weight += weight;
            *total_outer += outer_area;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            impeller_stages,
            motor_power_kw,
            axial_mount_mm,
        } => {
            let shaft_r = ((*shaft_diameter_mm * 0.5) as f32).clamp(18.0, 90.0);
            let shaft_l = (*shaft_length_mm as f32).clamp(500.0, 8000.0);
            let imp_d = (*impeller_diameter_mm as f32).clamp(200.0, (parent_radius_mm as f32 * 1.7).max(300.0));
            let stages = (*impeller_stages).clamp(1, 4);
            let z_mount = *axial_mount_mm as f32;
            let mut local_mesh = CadMesh::default();
            // 搅拌轴（从安装法兰向下伸入釜内）
            let shaft = make_solid_cylinder(shaft_r, shaft_l + 320.0, 16);
            local_mesh.append_transformed(
                &shaft,
                Mat4::from_translation(Vec3::new(0.0, 0.0, z_mount - shaft_l)),
            );
            // 机架底座 + 减速电机外筒
            let stand = make_solid_cylinder(shaft_r * 3.8, 280.0, 18);
            local_mesh.append_transformed(&stand, Mat4::from_translation(Vec3::new(0.0, 0.0, z_mount)));
            let motor = make_solid_cylinder(shaft_r * 3.2, 420.0, 18);
            local_mesh.append_transformed(&motor, Mat4::from_translation(Vec3::new(0.0, 0.0, z_mount + 280.0)));
            // 多层四叶桨叶
            for s in 0..stages {
                let z_imp = z_mount - shaft_l + 240.0 + (s as f32) * (shaft_l * 0.55 / (stages as f32));
                let hub = make_solid_cylinder(shaft_r * 1.8, 95.0, 16);
                local_mesh.append_transformed(&hub, Mat4::from_translation(Vec3::new(0.0, 0.0, z_imp - 47.5)));
                for b in 0..4 {
                    let ang = (b as f32) * std::f32::consts::FRAC_PI_2;
                    let blade = make_box(imp_d * 0.45, 16.0, (imp_d * 0.16).clamp(60.0, 180.0));
                    local_mesh.append_transformed(
                        &blade,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, z_imp))
                            * Mat4::from_rotation_z(ang)
                            * Mat4::from_translation(Vec3::new(imp_d * 0.25, 0.0, 0.0)),
                    );
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let shaft_wt = PI * (*shaft_diameter_mm / 2000.0).powi(2) * (*shaft_length_mm / 1000.0) * rho;
            let motor_wt = (45.0 + *motor_power_kw * 14.0).max(55.0);
            let imp_wt = f64::from(stages) * (*impeller_diameter_mm / 1000.0) * 26.0;
            let weight = shaft_wt + motor_wt + imp_wt;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / (if rho > 100.0 { rho } else { 7850.0 }),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.85,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_mount_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *shaft_length_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + Vec3::new(0.0, 0.0, 480.0),
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::BreatherAndArrestor {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_flame_arrestor,
        } => {
            let r_in = (*dn_mm * 0.5).clamp(25.0, 180.0) as f32;
            let r_out = r_in + 6.0;
            let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 160.0);
            let start_r = (parent_radius_mm as f32 * 0.88).max(10.0);
            let mut local_mesh = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 24, true);
            let mut top_z = proj;
            if *has_flame_arrestor {
                // 阻火器波纹芯壳体
                let arr = make_solid_cylinder(r_out * 1.85, 130.0, 24);
                local_mesh.append_transformed(&arr, Mat4::from_translation(Vec3::new(0.0, 0.0, top_z)));
                top_z += 130.0;
            }
            // 呼吸阀防雨帽罩
            let hood = make_solid_cylinder(r_out * 2.15, 110.0, 24);
            local_mesh.append_transformed(&hood, Mat4::from_translation(Vec3::new(0.0, 0.0, top_z)));
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, top_z + 160.0));
            let weight = (12.0 + *dn_mm * 0.16) * if *has_flame_arrestor { 1.65 } else { 1.0 };
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / (if rho > 100.0 { rho } else { 7850.0 }),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.35,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *dn_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::CathodicAnode {
            count,
            anode_length_mm,
            unit_weight_kg,
            axial_start_mm,
            axial_spacing_mm,
        } => {
            let r_in = (parent_radius_mm as f32 - 55.0).max(80.0);
            let n = (*count).clamp(1, 32);
            let len = (*anode_length_mm as f32).clamp(150.0, 1200.0);
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (i as f32 / n as f32) * TAU;
                let z = *axial_start_mm as f32 + (i as f32) * (*axial_spacing_mm as f32);
                let block = make_box(45.0, 95.0, len);
                let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z))
                    * Mat4::from_rotation_z(ang)
                    * Mat4::from_translation(Vec3::new(r_in, 0.0, 0.0));
                local_mesh.append_transformed(&block, xf);
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let weight = f64::from(n) * (*unit_weight_kg).max(2.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / rho.max(2700.0),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + 0.5 * f64::from(n.saturating_sub(1)) * *axial_spacing_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *anode_length_mm,
            };
            *dry_weight += weight;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::DrainAndVentSet {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_siphon_or_elbow,
            ..
        } => {
            let r_in = (*dn_mm * 0.5).clamp(10.0, 260.0) as f32;
            let wall_mm = if *dn_mm >= 150.0 { 8.0 } else { 5.0 };
            let r_out = r_in + wall_mm as f32;
            let flg_ro = r_out + (r_out * 0.55).clamp(24.0, 75.0);
            let is_bottom_head = matches!(
                parent.kind,
                MainComponentKind::EllipticalHead { flipped: true, .. }
                    | MainComponentKind::SphericalDishedHead { flipped: true, .. }
            );

            let (world_mesh, tip_world, pipe_len) = if is_bottom_head && *has_siphon_or_elbow {
                // 塔器下封头底排净 90° 弯管穿裙座引出（含 SH/T 3096 裙座加强套管与出口法兰）
                let drop_h = if *axial_offset_mm > 80.0 {
                    (*axial_offset_mm as f32).clamp(180.0, 950.0)
                } else {
                    380.0
                };
                let horiz_len = (*projection_mm as f32).max(parent_radius_mm as f32 + 220.0);
                let ang = (*angle_deg as f32).to_radians();
                let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
                let to_radial = Quat::from_rotation_arc(Vec3::Z, radial_dir);

                let mut local_mesh = CadMesh::default();
                // 1) 从下封头底部中心 (0,0,0) 向下垂直引出
                let v_pipe = make_hollow_frustum(r_in, r_out, r_in, r_out, -drop_h, 25.0, 24, true);
                local_mesh.append_transformed(&v_pipe, Mat4::IDENTITY);
                // 2) 底部 90° 弯头转角球壳过渡
                let elbow_knee = make_uv_sphere(r_out * 1.12, Vec3::new(0.0, 0.0, -drop_h), 16, 12);
                local_mesh.append_transformed(&elbow_knee, Mat4::IDENTITY);
                // 3) 水平穿裙座引出管
                let h_pipe = make_hollow_frustum(r_in, r_out, r_in, r_out, 0.0, horiz_len, 24, true);
                local_mesh.append_transformed(
                    &h_pipe,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, -drop_h)) * Mat4::from_quat(to_radial),
                );
                // 4) SH/T 3096 穿裙座加强套管（位于裙座半径 r = parent_radius_mm 处）
                let sleeve_r_in = r_out + 12.0;
                let sleeve_r_out = sleeve_r_in + 12.0;
                let r_skirt = parent_radius_mm as f32;
                let sleeve = make_hollow_frustum(
                    sleeve_r_in,
                    sleeve_r_out,
                    sleeve_r_in,
                    sleeve_r_out,
                    (r_skirt - 70.0).max(0.0),
                    r_skirt + 70.0,
                    24,
                    true,
                );
                local_mesh.append_transformed(
                    &sleeve,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, -drop_h)) * Mat4::from_quat(to_radial),
                );
                // 5) 水平出口端法兰盘（带螺栓通孔）
                let dv_n_bolts = if *dn_mm >= 150.0 { 8 } else { 4 };
                let dv_bcd = (r_out + flg_ro) * 0.52;
                let dv_hole_r = ((flg_ro - r_out) * 0.17).clamp(4.0, 11.0);
                let flg = make_perforated_flange_ring(
                    r_in,
                    flg_ro,
                    horiz_len - 24.0,
                    horiz_len,
                    dv_bcd,
                    dv_hole_r,
                    dv_n_bolts,
                    true,
                );
                local_mesh.append_transformed(
                    &flg,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, -drop_h)) * Mat4::from_quat(to_radial),
                );

                let mut wm = CadMesh::default();
                wm.append_transformed(&local_mesh, parent_to_world);
                let tip_local = Vec3::new(0.0, 0.0, -drop_h) + radial_dir * (horiz_len + 90.0);
                let tip = parent_to_world.transform_point3(tip_local);
                (wm, tip, f64::from(drop_h) + f64::from(horiz_len))
            } else {
                let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 120.0);
                let start_r = (parent_radius_mm as f32 * 0.86).max(10.0);
                let mut local_mesh = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 22, true);
                let dv_n_bolts = if *dn_mm >= 150.0 { 8 } else { 4 };
                let dv_bcd = (r_out + flg_ro) * 0.52;
                let dv_hole_r = ((flg_ro - r_out) * 0.17).clamp(4.0, 11.0);
                if *has_siphon_or_elbow {
                    let elbow = make_solid_cylinder(r_out, 160.0, 18);
                    let to_side = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                    local_mesh.append_transformed(
                        &elbow,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj)) * Mat4::from_quat(to_side),
                    );
                    let flg = make_perforated_flange_ring(
                        r_in,
                        flg_ro,
                        0.0,
                        20.0,
                        dv_bcd,
                        dv_hole_r,
                        dv_n_bolts,
                        true,
                    );
                    local_mesh.append_transformed(
                        &flg,
                        Mat4::from_translation(Vec3::new(160.0, 0.0, proj)) * Mat4::from_quat(to_side),
                    );
                } else {
                    let flg = make_perforated_flange_ring(
                        r_in,
                        flg_ro,
                        proj - 20.0,
                        proj,
                        dv_bcd,
                        dv_hole_r,
                        dv_n_bolts,
                        true,
                    );
                    local_mesh.append_transformed(&flg, Mat4::IDENTITY);
                }
                let ang = (*angle_deg as f32).to_radians();
                let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
                let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
                let xform = parent_to_world
                    * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                    * Mat4::from_quat(rot);
                let mut wm = CadMesh::default();
                wm.append_transformed(&local_mesh, xform);
                let tip = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 80.0));
                let len = (f64::from(proj) - parent_radius_mm).max(120.0)
                    + if *has_siphon_or_elbow { 180.0 } else { 0.0 };
                (wm, tip, len)
            };
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let solid_vol = formulas::cylinder_solid_volume_m3(*dn_mm, wall_mm, pipe_len) + 0.0012;
            let weight = (solid_vol * rho).max(3.5);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: formulas::cylinder_internal_volume_m3(*dn_mm, pipe_len),
                outer_area_m2: PI * ((*dn_mm + 2.0 * wall_mm) / 1000.0) * (pipe_len / 1000.0),
                inner_area_m2: PI * (*dn_mm / 1000.0) * (pipe_len / 1000.0),
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * (*dn_mm + wall_mm),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
    }
}

/// 简化 TSG 21 划类提示（第一组/第二组常规介质快速提示）
fn classify_tsg21(p_mpa: f64, v_m3: f64) -> String {
    if p_mpa < 0.1 || v_m3 < 0.03 {
        return "非标常压容器".to_string();
    }
    let pv = p_mpa * v_m3;
    if p_mpa >= 1.6 && pv >= 1.0 {
        "第 III 类压力容器（参考）".to_string()
    } else if p_mpa >= 0.1 && pv >= 0.25 {
        "第 II 类压力容器（参考）".to_string()
    } else {
        "第 I 类压力容器（参考）".to_string()
    }
}

/// 管口 / 鞍座 / 平台 / 螺旋盘梯 / 吊耳三维安全净距与干涉检查（基于三角网格精确净距，红线阈值 50mm）
fn detect_nozzle_clearances(parts: &[RenderPart]) -> Vec<ClashAlert> {
    let mut alerts = Vec::new();
    let is_platform = |p: &RenderPart| p.type_label == "塔器平台" || p.type_label == "卧式平台";
    let is_ladder = |p: &RenderPart| p.type_label == "螺旋盘梯" || p.type_label == "直梯";
    let is_lug = |p: &RenderPart| p.type_label.contains("吊耳") || p.type_label.contains("轴耳");

    let targets: Vec<&RenderPart> = parts
        .iter()
        .filter(|p| {
            p.nozzle_label.is_some()
                || p.type_label == "鞍座"
                || is_platform(p)
                || is_ladder(p)
                || is_lug(p)
        })
        .collect();
    for i in 0..targets.len() {
        for j in (i + 1)..targets.len() {
            let a = targets[i];
            let b = targets[j];
            // 同一节点拆分出的多个子部件（如接管+法兰+补强圈）允许相连，不计为干涉
            if a.node_id == b.node_id {
                continue;
            }
            // 平台与直连梯子、同标高分段拼接平台之间、以及两段连续盘梯之间允许正常搭接
            let is_normal_access_join = (is_platform(a) && is_ladder(b))
                || (is_ladder(a) && is_platform(b))
                || (is_platform(a) && is_platform(b))
                || (is_ladder(a) && is_ladder(b));
            if is_normal_access_join {
                continue;
            }
            if !a.aabb.intersects_with_clearance(&b.aabb, 50.0) {
                continue;
            }
            if let Some(dist_mm) =
                pv_geom::mesh_pair_clearance_mm(&a.mesh, &a.aabb, &b.mesh, &b.aabb, 50.0)
            {
                if dist_mm <= 0.5 {
                    alerts.push(ClashAlert {
                        part_a: a.name.clone(),
                        part_b: b.name.clone(),
                        message: format!("{} 与 {} 存在三维实体干涉", a.name, b.name),
                        is_hard_clash: true,
                    });
                } else {
                    alerts.push(ClashAlert {
                        part_a: a.name.clone(),
                        part_b: b.name.clone(),
                        message: format!(
                            "{} 与 {} 实测最小净距 {:.1}mm（不足 50mm，扳手/焊缝/梯子避让提醒）",
                            a.name, b.name, dist_mm
                        ),
                        is_hard_clash: false,
                    });
                }
            }
        }
    }
    alerts
}

/// CPU 射线拾取（支持爆炸偏移、管束独立抽芯与单轴剖切面剔除）
#[must_use]
pub fn pick_ray(
    scene: &EvaluatedScene,
    ray_origin: Vec3,
    ray_dir: Vec3,
    explode_factor: f32,
    bundle_pull_factor: f32,
    clip_plane: Option<(usize, f32)>,
) -> Option<RayHit> {
    let mut planes = [None; 3];
    if let Some((axis, cut_val)) = clip_plane
        && axis < 3
    {
        planes[axis] = Some((cut_val, false));
    }
    pick_ray_multi_clip(
        scene,
        ray_origin,
        ray_dir,
        explode_factor,
        bundle_pull_factor,
        planes,
    )
}

/// CPU 射线拾取（支持爆炸偏移、管束独立抽芯与 X/Y/Z 独立三向正反向剖切剔除）
///
/// `clip_planes[axis] = Some((cut_val, invert))`：
/// - `invert == false`：剔除 `coord > cut_val`
/// - `invert == true`：剔除 `coord < cut_val`
#[must_use]
pub fn pick_ray_multi_clip(
    scene: &EvaluatedScene,
    ray_origin: Vec3,
    ray_dir: Vec3,
    explode_factor: f32,
    bundle_pull_factor: f32,
    clip_planes: [Option<(f32, bool)>; 3],
) -> Option<RayHit> {
    let dir = ray_dir.normalize_or_zero();
    if dir.length_squared() < 1e-8 {
        return None;
    }

    let mut best: Option<RayHit> = None;
    for part in &scene.parts {
        if !part.visual.visible {
            continue;
        }
        let offset =
            part.explode_offset_mm * explode_factor + part.bundle_pull_offset_mm * bundle_pull_factor;
        let shifted_aabb = Aabb {
            min: [
                part.aabb.min[0] + offset.x,
                part.aabb.min[1] + offset.y,
                part.aabb.min[2] + offset.z,
            ],
            max: [
                part.aabb.max[0] + offset.x,
                part.aabb.max[1] + offset.y,
                part.aabb.max[2] + offset.z,
            ],
        };
        if !ray_intersects_aabb(ray_origin, dir, &shifted_aabb) {
            continue;
        }

        let verts = &part.mesh.vertices;
        for tri in part.mesh.indices.as_chunks::<3>().0 {
            let (Some(v0), Some(v1), Some(v2)) = (
                verts.get(tri[0] as usize),
                verts.get(tri[1] as usize),
                verts.get(tri[2] as usize),
            ) else {
                continue;
            };
            let p0 = Vec3::from(v0.position) + offset;
            let p1 = Vec3::from(v1.position) + offset;
            let p2 = Vec3::from(v2.position) + offset;

            if let Some(t) = ray_triangle_intersect(ray_origin, dir, p0, p1, p2) {
                let hit_pt = ray_origin + dir * t;
                let clipped = clip_planes.iter().enumerate().any(|(axis, plane)| {
                    plane.is_some_and(|(cut_val, invert)| {
                        let coord = match axis {
                            0 => hit_pt.x,
                            1 => hit_pt.y,
                            _ => hit_pt.z,
                        };
                        if invert {
                            coord < cut_val
                        } else {
                            coord > cut_val
                        }
                    })
                });
                if clipped {
                    continue;
                }
                let is_closer = best.is_none_or(|b| t < b.distance_mm);
                if is_closer {
                    best = Some(RayHit {
                        node_id: part.node_id,
                        distance_mm: t,
                        point_mm: hit_pt,
                    });
                }
            }
        }
    }
    best
}

fn ray_intersects_aabb(origin: Vec3, dir: Vec3, aabb: &Aabb) -> bool {
    let mut tmin = f32::NEG_INFINITY;
    let mut tmax = f32::INFINITY;
    for i in 0..3 {
        let o = origin[i];
        let d = dir[i];
        if d.abs() < 1e-8 {
            if o < aabb.min[i] || o > aabb.max[i] {
                return false;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (aabb.min[i] - o) * inv;
            let mut t2 = (aabb.max[i] - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return false;
            }
        }
    }
    tmax >= 0.0
}

fn ray_triangle_intersect(origin: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-6 {
        return None;
    }
    let f = 1.0 / a;
    let s = origin - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * e2.dot(q);
    if t > 1e-3 { Some(t) } else { None }
}

// ============================================================================
// 基础参数化 CAD 网格原语（同步输出实体三角面 + 黑色工程轮廓硬边）
// ============================================================================

fn push_quad(
    mesh: &mut CadMesh,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    n0: Vec3,
    n1: Vec3,
    n2: Vec3,
    n3: Vec3,
) {
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(MeshVertex {
        position: p0.to_array(),
        normal: n0.to_array(),
    });
    mesh.vertices.push(MeshVertex {
        position: p1.to_array(),
        normal: n1.to_array(),
    });
    mesh.vertices.push(MeshVertex {
        position: p2.to_array(),
        normal: n2.to_array(),
    });
    mesh.vertices.push(MeshVertex {
        position: p3.to_array(),
        normal: n3.to_array(),
    });
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// 壳体径向开孔描述符（用于筒体、锥壳、裙座的真实 3D 通孔裁剪）
#[derive(Debug, Clone, Copy)]
struct ShellOpening {
    angle_rad: f32,
    axial_z: f32,
    hole_r: f32,
    eccentricity: f32,
    tilt_rad: f32,
}

/// 收集筒体/锥壳/裙座上需要真实开孔的径向附件（接管、手孔、视镜、安全泄放、排净放空）
fn collect_shell_openings(mc: &MainComponent, r_ref: f32) -> Vec<ShellOpening> {
    let mut out = Vec::new();
    for att in &mc.attachments {
        match &att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                flange_spec,
                ..
            } => {
                let hole_r = (*dn_mm * 0.5) as f32;
                if hole_r >= 2.0 {
                    let ecc = (flange_spec.eccentricity_mm as f32).clamp(-r_ref * 0.85, r_ref * 0.85);
                    let td = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
                    let tilt_rad = if td.abs() > 0.5 { (td as f32).to_radians() } else { 0.0 };
                    out.push(ShellOpening {
                        angle_rad: (*angle_deg as f32).to_radians(),
                        axial_z: *axial_offset_mm as f32,
                        hole_r,
                        eccentricity: ecc,
                        tilt_rad,
                    });
                }
            }
            AttachmentKind::Handhole {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let hole_r = (*dn_mm * 0.5).clamp(50.0, 250.0) as f32;
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            AttachmentKind::SightGlass {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let hole_r = (*dn_mm * 0.5).max(25.0) as f32;
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            AttachmentKind::SafetyReliefDevice {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let hole_r = (*dn_mm * 0.5).clamp(12.0, 120.0) as f32;
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            AttachmentKind::DrainAndVentSet {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let hole_r = (*dn_mm * 0.5).clamp(10.0, 260.0) as f32;
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            AttachmentKind::LevelGauge {
                dn_mm,
                center_distance_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let hole_r = ((*dn_mm * 0.5) as f32).clamp(10.0, 40.0);
                let span = (*center_distance_mm as f32).clamp(300.0, 4000.0);
                let z0 = *axial_offset_mm as f32;
                let ang = (*angle_deg as f32).to_radians();
                for z in [z0, z0 + span] {
                    out.push(ShellOpening {
                        angle_rad: ang,
                        axial_z: z,
                        hole_r,
                        eccentricity: 0.0,
                        tilt_rad: 0.0,
                    });
                }
            }
            AttachmentKind::BreatherAndArrestor {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let hole_r = (*dn_mm * 0.5).clamp(25.0, 180.0) as f32;
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            _ => {}
        }
    }
    out
}

/// 判定方位角是否位于封头/球壳极轴（0°/180°/360° 容差 1°）
fn is_polar_opening_angle(angle_deg: f64) -> bool {
    let ang_norm = angle_deg.rem_euclid(360.0);
    ang_norm < 1.0 || (360.0 - ang_norm) < 1.0 || (ang_norm - 180.0).abs() < 1.0
}

/// 收集椭圆封头/球冠碟形封头/罐顶极点轴向开孔的最大半径
fn collect_polar_head_opening_radius(mc: &MainComponent) -> f32 {
    let is_bottom_head = matches!(
        mc.kind,
        MainComponentKind::EllipticalHead { flipped: true, .. }
            | MainComponentKind::SphericalDishedHead { flipped: true, .. }
    );
    let mut max_r: f32 = 0.0;
    for att in &mc.attachments {
        match &att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                flange_spec,
                ..
            } => {
                if is_polar_opening_angle(*angle_deg)
                    && axial_offset_mm.abs() <= 80.0
                    && flange_spec.eccentricity_mm.abs() <= 1.0
                {
                    max_r = max_r.max((*dn_mm * 0.5) as f32);
                }
            }
            AttachmentKind::DrainAndVentSet {
                dn_mm,
                has_siphon_or_elbow,
                ..
            } if is_bottom_head && *has_siphon_or_elbow => {
                max_r = max_r.max((*dn_mm * 0.5).clamp(10.0, 260.0) as f32);
            }
            AttachmentKind::AgitatorAssembly {
                shaft_diameter_mm, ..
            } => {
                let shaft_r = ((*shaft_diameter_mm * 0.5) as f32).clamp(18.0, 90.0);
                max_r = max_r.max(shaft_r * 1.35);
            }
            AttachmentKind::BreatherAndArrestor {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } if is_polar_opening_angle(*angle_deg) && axial_offset_mm.abs() <= 80.0 => {
                max_r = max_r.max((*dn_mm * 0.5).clamp(25.0, 180.0) as f32);
            }
            AttachmentKind::SafetyReliefDevice {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } if is_polar_opening_angle(*angle_deg) && axial_offset_mm.abs() <= 80.0 => {
                max_r = max_r.max((*dn_mm * 0.5).clamp(12.0, 120.0) as f32);
            }
            AttachmentKind::Handhole {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } if is_polar_opening_angle(*angle_deg) && axial_offset_mm.abs() <= 80.0 => {
                max_r = max_r.max((*dn_mm * 0.5).clamp(50.0, 250.0) as f32);
            }
            _ => {}
        }
    }
    max_r
}

/// 收集封头/罐顶上的非极点径向开孔（排除已由 polar_hole_r 处理的极点开孔）
fn collect_head_radial_openings(mc: &MainComponent, r_ref: f32) -> Vec<ShellOpening> {
    let is_bottom_head = matches!(
        mc.kind,
        MainComponentKind::EllipticalHead { flipped: true, .. }
            | MainComponentKind::SphericalDishedHead { flipped: true, .. }
    );
    let mut out = Vec::new();
    for att in &mc.attachments {
        match &att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                flange_spec,
                ..
            } => {
                if axial_offset_mm.abs() <= 80.0
                    && (is_polar_opening_angle(*angle_deg) || flange_spec.eccentricity_mm.abs() > 1.0)
                {
                    continue;
                }
                let hole_r = (*dn_mm * 0.5) as f32;
                if hole_r >= 2.0 {
                    let ecc = (flange_spec.eccentricity_mm as f32).clamp(-r_ref * 0.85, r_ref * 0.85);
                    let td = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
                    let tilt_rad = if td.abs() > 0.5 { (td as f32).to_radians() } else { 0.0 };
                    out.push(ShellOpening {
                        angle_rad: (*angle_deg as f32).to_radians(),
                        axial_z: *axial_offset_mm as f32,
                        hole_r,
                        eccentricity: ecc,
                        tilt_rad,
                    });
                }
            }
            AttachmentKind::Handhole {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                if is_polar_opening_angle(*angle_deg) && axial_offset_mm.abs() <= 80.0 {
                    continue;
                }
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r: (*dn_mm * 0.5).clamp(50.0, 250.0) as f32,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            AttachmentKind::SightGlass {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r: (*dn_mm * 0.5).max(25.0) as f32,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            AttachmentKind::SafetyReliefDevice {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                if is_polar_opening_angle(*angle_deg) && axial_offset_mm.abs() <= 80.0 {
                    continue;
                }
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r: (*dn_mm * 0.5).clamp(12.0, 120.0) as f32,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            AttachmentKind::DrainAndVentSet {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                has_siphon_or_elbow,
                ..
            } => {
                if is_bottom_head && *has_siphon_or_elbow {
                    continue;
                }
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r: (*dn_mm * 0.5).clamp(10.0, 260.0) as f32,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            AttachmentKind::BreatherAndArrestor {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                if is_polar_opening_angle(*angle_deg) && axial_offset_mm.abs() <= 80.0 {
                    continue;
                }
                out.push(ShellOpening {
                    angle_rad: (*angle_deg as f32).to_radians(),
                    axial_z: *axial_offset_mm as f32,
                    hole_r: (*dn_mm * 0.5).clamp(25.0, 180.0) as f32,
                    eccentricity: 0.0,
                    tilt_rad: 0.0,
                });
            }
            _ => {}
        }
    }
    out
}

/// 球壳 3D 开孔描述符（射线起点、单位轴向与通孔半径）
#[derive(Debug, Clone, Copy)]
struct SphereOpening {
    origin: Vec3,
    dir: Vec3,
    hole_r: f32,
}

/// 收集球壳上所有极点与径向开孔（接管、人手孔、视镜、安全泄放、液位计、呼吸阀、排净）
fn collect_sphere_openings(mc: &MainComponent, r_in: f32, center: Vec3) -> Vec<SphereOpening> {
    let mut out = Vec::new();
    let push_radial = |out: &mut Vec<SphereOpening>,
                       angle_deg: f64,
                       axial_z: f32,
                       hole_r: f32,
                       ecc: f32,
                       tilt_rad: f32| {
        if hole_r < 2.0 {
            return;
        }
        let ang = (angle_deg as f32).to_radians();
        let (ca, sa) = (ang.cos(), ang.sin());
        let origin = Vec3::new(-sa * ecc, ca * ecc, axial_z);
        let (st, ct) = tilt_rad.sin_cos();
        let dir = Vec3::new(ca * ct, sa * ct, -st).normalize_or_zero();
        out.push(SphereOpening { origin, dir, hole_r });
    };
    for att in &mc.attachments {
        match &att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                flange_spec,
                ..
            } => {
                let hole_r = (*dn_mm * 0.5) as f32;
                if hole_r < 2.0 {
                    continue;
                }
                let ang_norm = angle_deg.rem_euclid(360.0);
                if is_polar_opening_angle(*angle_deg) {
                    let dir = if (ang_norm - 180.0).abs() < 1.0 {
                        -Vec3::Z
                    } else {
                        Vec3::Z
                    };
                    out.push(SphereOpening { origin: center, dir, hole_r });
                } else {
                    let ecc = (flange_spec.eccentricity_mm as f32).clamp(-r_in * 0.85, r_in * 0.85);
                    let td = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
                    let tilt_rad = if td.abs() > 0.5 { (td as f32).to_radians() } else { 0.0 };
                    push_radial(&mut out, *angle_deg, *axial_offset_mm as f32, hole_r, ecc, tilt_rad);
                }
            }
            AttachmentKind::Handhole { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_radial(&mut out, *angle_deg, *axial_offset_mm as f32, (*dn_mm * 0.5).clamp(50.0, 250.0) as f32, 0.0, 0.0);
            }
            AttachmentKind::SightGlass { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_radial(&mut out, *angle_deg, *axial_offset_mm as f32, (*dn_mm * 0.5).max(25.0) as f32, 0.0, 0.0);
            }
            AttachmentKind::SafetyReliefDevice { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_radial(&mut out, *angle_deg, *axial_offset_mm as f32, (*dn_mm * 0.5).clamp(12.0, 120.0) as f32, 0.0, 0.0);
            }
            AttachmentKind::DrainAndVentSet { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_radial(&mut out, *angle_deg, *axial_offset_mm as f32, (*dn_mm * 0.5).clamp(10.0, 260.0) as f32, 0.0, 0.0);
            }
            AttachmentKind::BreatherAndArrestor { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_radial(&mut out, *angle_deg, *axial_offset_mm as f32, (*dn_mm * 0.5).clamp(25.0, 180.0) as f32, 0.0, 0.0);
            }
            AttachmentKind::LevelGauge {
                dn_mm,
                center_distance_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let hole_r = ((*dn_mm * 0.5) as f32).clamp(10.0, 40.0);
                let span = (*center_distance_mm as f32).clamp(300.0, 4000.0);
                let z0 = *axial_offset_mm as f32;
                for z in [z0, z0 + span] {
                    push_radial(&mut out, *angle_deg, z, hole_r, 0.0, 0.0);
                }
            }
            _ => {}
        }
    }
    out
}

/// 收集平盖/平底板上的中心与偏心通孔 (cx, cy, hole_r)
fn collect_disc_openings(mc: &MainComponent, r_plate: f32) -> Vec<(f32, f32, f32)> {
    let mut holes: Vec<(f32, f32, f32)> = Vec::new();
    let push_hole = |holes: &mut Vec<(f32, f32, f32)>, angle_deg: f64, axial_offset_mm: f64, hole_r: f32| {
        if hole_r < 2.0 || hole_r >= r_plate - 4.0 {
            return;
        }
        if is_polar_opening_angle(angle_deg) && axial_offset_mm.abs() <= 80.0 {
            holes.push((0.0, 0.0, hole_r));
        } else {
            let r_off = (axial_offset_mm.abs() as f32).min((r_plate - hole_r - 8.0).max(0.0));
            let ang = (angle_deg as f32).to_radians();
            holes.push((r_off * ang.cos(), r_off * ang.sin(), hole_r));
        }
    };
    for att in &mc.attachments {
        match &att.kind {
            AttachmentKind::Nozzle { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_hole(&mut holes, *angle_deg, *axial_offset_mm, (*dn_mm * 0.5) as f32);
            }
            AttachmentKind::AgitatorAssembly { shaft_diameter_mm, .. } => {
                let shaft_r = ((*shaft_diameter_mm * 0.5) as f32).clamp(18.0, 90.0) * 1.35;
                if shaft_r < r_plate - 6.0 {
                    holes.push((0.0, 0.0, shaft_r));
                }
            }
            AttachmentKind::Handhole { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_hole(&mut holes, *angle_deg, *axial_offset_mm, (*dn_mm * 0.5).clamp(50.0, 250.0) as f32);
            }
            AttachmentKind::SightGlass { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_hole(&mut holes, *angle_deg, *axial_offset_mm, (*dn_mm * 0.5).max(25.0) as f32);
            }
            AttachmentKind::SafetyReliefDevice { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_hole(&mut holes, *angle_deg, *axial_offset_mm, (*dn_mm * 0.5).clamp(12.0, 120.0) as f32);
            }
            AttachmentKind::DrainAndVentSet { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_hole(&mut holes, *angle_deg, *axial_offset_mm, (*dn_mm * 0.5).clamp(10.0, 260.0) as f32);
            }
            AttachmentKind::BreatherAndArrestor { dn_mm, axial_offset_mm, angle_deg, .. } => {
                push_hole(&mut holes, *angle_deg, *axial_offset_mm, (*dn_mm * 0.5).clamp(25.0, 180.0) as f32);
            }
            _ => {}
        }
    }
    holes
}

/// 生成带任意中心/偏心多通孔的平盖/底板圆盘网格（含完整内孔壁与双侧轮廓硬边）
fn make_perforated_disc_with_openings(
    r_outer: f32,
    height: f32,
    holes: &[(f32, f32, f32)],
    segs: usize,
) -> CadMesh {
    if holes.is_empty() {
        return make_solid_cylinder(r_outer, height, segs);
    }
    if holes.len() == 1 && holes[0].0.hypot(holes[0].1) < 1.0 {
        let hr = holes[0].2.clamp(2.0, (r_outer - 4.0).max(2.0));
        return make_hollow_frustum(hr, r_outer, hr, r_outer, 0.0, height, segs.max(48), true);
    }

    let dedup_sorted = |mut vals: Vec<f32>, eps: f32| -> Vec<f32> {
        vals.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::with_capacity(vals.len());
        for v in vals {
            if out.last().map(|&prev| (v - prev).abs() > eps).unwrap_or(true) {
                out.push(v);
            }
        }
        out
    };

    let base_n = scale_radial_segs(segs.max(28));
    let mut xs = Vec::with_capacity(base_n + 1 + holes.len() * 15);
    let mut ys = Vec::with_capacity(base_n + 1 + holes.len() * 15);
    for i in 0..=base_n {
        let v = -r_outer + (i as f32 / base_n as f32) * (2.0 * r_outer);
        xs.push(v);
        ys.push(v);
    }
    let refine = scale_hole_refine(14);
    for &(cx, cy, hr) in holes {
        let span = hr * 1.25;
        for k in 0..=refine {
            let f = (k as f32 / refine as f32) * 2.0 - 1.0;
            xs.push((cx + f * span).clamp(-r_outer, r_outer));
            ys.push((cy + f * span).clamp(-r_outer, r_outer));
        }
    }
    let x_lines = dedup_sorted(xs, 0.25);
    let y_lines = dedup_sorted(ys, 0.25);
    let nx = x_lines.len();
    let ny = y_lines.len();
    if nx < 2 || ny < 2 {
        return make_solid_cylinder(r_outer, height, segs);
    }

    let eval_sd = |x: f32, y: f32| -> f32 {
        let mut sd = r_outer - x.hypot(y);
        for &(cx, cy, hr) in holes {
            sd = sd.min((x - cx).hypot(y - cy) - hr);
        }
        sd
    };
    let mut sd_grid = vec![0.0f32; nx * ny];
    for j in 0..ny {
        let y = y_lines[j];
        for i in 0..nx {
            sd_grid[j * nx + i] = eval_sd(x_lines[i], y);
        }
    }

    let push_tri = |m: &mut CadMesh, a: Vec3, b: Vec3, c: Vec3, n: Vec3| {
        let base = m.vertices.len() as u32;
        let nn = n.to_array();
        m.vertices.extend([
            MeshVertex {
                position: a.to_array(),
                normal: nn,
            },
            MeshVertex {
                position: b.to_array(),
                normal: nn,
            },
            MeshVertex {
                position: c.to_array(),
                normal: nn,
            },
        ]);
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    };

    let mut mesh = CadMesh::default();
    for j in 0..(ny - 1) {
        let ya = y_lines[j];
        let yb = y_lines[j + 1];
        for i in 0..(nx - 1) {
            let xa = x_lines[i];
            let xb = x_lines[i + 1];
            let corners = [(xa, ya), (xb, ya), (xb, yb), (xa, yb)];
            let sds = [
                sd_grid[j * nx + i],
                sd_grid[j * nx + (i + 1)],
                sd_grid[(j + 1) * nx + (i + 1)],
                sd_grid[(j + 1) * nx + i],
            ];
            if sds.iter().all(|&s| s < 0.0) {
                continue;
            }
            if sds.iter().all(|&s| s >= 0.0) {
                let t0 = Vec3::new(xa, ya, height);
                let t1 = Vec3::new(xb, ya, height);
                let t2 = Vec3::new(xb, yb, height);
                let t3 = Vec3::new(xa, yb, height);
                push_quad(&mut mesh, t0, t1, t2, t3, Vec3::Z, Vec3::Z, Vec3::Z, Vec3::Z);
                let b0 = Vec3::new(xa, ya, 0.0);
                let b1 = Vec3::new(xb, ya, 0.0);
                let b2 = Vec3::new(xb, yb, 0.0);
                let b3 = Vec3::new(xa, yb, 0.0);
                push_quad(&mut mesh, b0, b3, b2, b1, -Vec3::Z, -Vec3::Z, -Vec3::Z, -Vec3::Z);
                continue;
            }
            let mut poly: Vec<(f32, f32)> = Vec::with_capacity(6);
            let mut exits: Vec<(f32, f32)> = Vec::with_capacity(2);
            let mut entries: Vec<(f32, f32)> = Vec::with_capacity(2);
            for k in 0..4 {
                let kn = (k + 1) % 4;
                let s0 = sds[k];
                let s1 = sds[kn];
                if s0 >= 0.0 {
                    poly.push(corners[k]);
                }
                if (s0 >= 0.0) != (s1 >= 0.0) {
                    let denom = s0 - s1;
                    let frac = if denom.abs() > 1e-6 {
                        (s0 / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    let p = (
                        corners[k].0 + (corners[kn].0 - corners[k].0) * frac,
                        corners[k].1 + (corners[kn].1 - corners[k].1) * frac,
                    );
                    poly.push(p);
                    if s0 >= 0.0 {
                        exits.push(p);
                    } else {
                        entries.push(p);
                    }
                }
            }
            if poly.len() >= 3 {
                let t0 = Vec3::new(poly[0].0, poly[0].1, height);
                let b0 = Vec3::new(poly[0].0, poly[0].1, 0.0);
                for m in 1..(poly.len() - 1) {
                    let ta = Vec3::new(poly[m].0, poly[m].1, height);
                    let tb = Vec3::new(poly[m + 1].0, poly[m + 1].1, height);
                    push_tri(&mut mesh, t0, ta, tb, Vec3::Z);
                    let ba = Vec3::new(poly[m].0, poly[m].1, 0.0);
                    let bb = Vec3::new(poly[m + 1].0, poly[m + 1].1, 0.0);
                    push_tri(&mut mesh, b0, bb, ba, -Vec3::Z);
                }
            }
            for p_idx in 0..exits.len().min(entries.len()) {
                let a = exits[p_idx];
                let b = entries[p_idx];
                let ab = Vec3::new(a.0, a.1, 0.0);
                let bb = Vec3::new(b.0, b.1, 0.0);
                let bt = Vec3::new(b.0, b.1, height);
                let at = Vec3::new(a.0, a.1, height);
                let nw = (bb - ab).cross(Vec3::Z).normalize_or_zero();
                push_quad(&mut mesh, ab, bb, bt, at, nw, nw, nw, nw);
                mesh.edge_positions.extend_from_slice(&[
                    at.to_array(),
                    bt.to_array(),
                    ab.to_array(),
                    bb.to_array(),
                ]);
            }
        }
    }
    mesh
}

/// 通用回转封头壳体网格生成器（同时支持极点轴向通孔与任意非极点径向开孔裁剪）
#[allow(clippy::too_many_arguments)]
fn build_revolved_shell_with_openings(
    outer_profile: &[(f32, f32)],
    inner_profile: &[(f32, f32)],
    total_h: f32,
    flipped: bool,
    u_segs: usize,
    polar_hole_r: f32,
    radial_openings: &[ShellOpening],
) -> CadMesh {
    let u_segs = scale_radial_segs(u_segs);
    let mut mesh = CadMesh::default();
    let map_z = |z: f32| if flipped { total_h - z } else { z };
    let has_polar = polar_hole_r > 2.0;

    if radial_openings.is_empty() {
        let emit_revolve = |m: &mut CadMesh, prof: &[(f32, f32)], inward: bool, emit_base_edges: bool| {
            let mut prof_normals: Vec<(f32, f32)> = Vec::with_capacity(prof.len());
            for j in 0..prof.len() {
                let (r_cur, _) = prof[j];
                let (mut nr, mut nz) = if j == prof.len().saturating_sub(1) && r_cur < 1e-3 {
                    (0.0_f32, 1.0_f32)
                } else if j <= 1 && prof.len() >= 2 && (prof[1].0 - prof[0].0).abs() < 1e-3 {
                    (1.0_f32, 0.0_f32)
                } else {
                    let (r_prev, z_prev) = prof[j.saturating_sub(1)];
                    let (r_next, z_next) = prof[(j + 1).min(prof.len().saturating_sub(1))];
                    let dr = r_next - r_prev;
                    let dz_raw = z_next - z_prev;
                    let len = dz_raw.hypot(dr).max(1e-6);
                    (dz_raw / len, -dr / len)
                };
                if flipped {
                    nz = -nz;
                }
                if inward {
                    nr = -nr;
                    nz = -nz;
                }
                prof_normals.push((nr, nz));
            }
            for j in 0..(prof.len().saturating_sub(1)) {
                let (r0, z0_raw) = prof[j];
                let (r1, z1_raw) = prof[j + 1];
                let z0 = map_z(z0_raw);
                let z1 = map_z(z1_raw);
                let (nr0, nz0) = prof_normals[j];
                let (nr1, nz1) = prof_normals[j + 1];
                let flip_w = flipped ^ inward;
                for i in 0..u_segs {
                    let a0 = (i as f32 / u_segs as f32) * TAU;
                    let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
                    let (c0, s0) = (a0.cos(), a0.sin());
                    let (c1, s1) = (a1.cos(), a1.sin());
                    let p00 = Vec3::new(r0 * c0, r0 * s0, z0);
                    let p01 = Vec3::new(r0 * c1, r0 * s1, z0);
                    let p11 = Vec3::new(r1 * c1, r1 * s1, z1);
                    let p10 = Vec3::new(r1 * c0, r1 * s0, z1);
                    let n00 = Vec3::new(nr0 * c0, nr0 * s0, nz0).normalize_or_zero();
                    let n01 = Vec3::new(nr0 * c1, nr0 * s1, nz0).normalize_or_zero();
                    let n11 = Vec3::new(nr1 * c1, nr1 * s1, nz1).normalize_or_zero();
                    let n10 = Vec3::new(nr1 * c0, nr1 * s0, nz1).normalize_or_zero();
                    if flip_w {
                        push_quad(m, p00, p10, p11, p01, n00, n10, n11, n01);
                    } else {
                        push_quad(m, p00, p01, p11, p10, n00, n01, n11, n10);
                    }
                    if emit_base_edges && (j == 0 || j == 1) {
                        m.edge_positions
                            .extend_from_slice(&[p00.to_array(), p01.to_array()]);
                    }
                }
            }
        };
        emit_revolve(&mut mesh, outer_profile, false, true);
        if has_polar {
            emit_revolve(&mut mesh, inner_profile, true, false);
            let z_out_rim = map_z(outer_profile.last().map(|p| p.1).unwrap_or(total_h));
            let z_in_rim = map_z(inner_profile.last().map(|p| p.1).unwrap_or(total_h));
            let z_lo = z_out_rim.min(z_in_rim);
            let z_hi = z_out_rim.max(z_in_rim);
            for i in 0..u_segs {
                let a0 = (i as f32 / u_segs as f32) * TAU;
                let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
                let (c0, s0) = (a0.cos(), a0.sin());
                let (c1, s1) = (a1.cos(), a1.sin());
                let p00 = Vec3::new(polar_hole_r * c0, polar_hole_r * s0, z_lo);
                let p01 = Vec3::new(polar_hole_r * c1, polar_hole_r * s1, z_lo);
                let p11 = Vec3::new(polar_hole_r * c1, polar_hole_r * s1, z_hi);
                let p10 = Vec3::new(polar_hole_r * c0, polar_hole_r * s0, z_hi);
                let n0 = Vec3::new(-c0, -s0, 0.0);
                let n1 = Vec3::new(-c1, -s1, 0.0);
                push_quad(&mut mesh, p00, p10, p11, p01, n0, n0, n1, n1);
                mesh.edge_positions.extend_from_slice(&[
                    p00.to_array(),
                    p01.to_array(),
                    p10.to_array(),
                    p11.to_array(),
                ]);
            }
        }
        return mesh;
    }

    // 存在非极点径向开孔：在 (theta, s) 参数网格上执行自适应 cut-cell 裁剪，生成双壁与开孔厚度壁
    let sample_prof = |prof: &[(f32, f32)], s: f32| -> (f32, f32) {
        let n = prof.len();
        if n == 0 {
            return (0.0, 0.0);
        }
        if n == 1 {
            return prof[0];
        }
        let f = s.clamp(0.0, 1.0) * ((n - 1) as f32);
        let idx = (f.floor() as usize).min(n - 2);
        let frac = (f - idx as f32).clamp(0.0, 1.0);
        let (r0, z0) = prof[idx];
        let (r1, z1) = prof[idx + 1];
        (r0 + (r1 - r0) * frac, z0 + (z1 - z0) * frac)
    };

    let dedup_sorted = |mut vals: Vec<f32>, eps: f32| -> Vec<f32> {
        vals.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::with_capacity(vals.len());
        for v in vals {
            if out.last().map(|&prev| (v - prev).abs() > eps).unwrap_or(true) {
                out.push(v);
            }
        }
        out
    };

    let r_ref = inner_profile.first().map(|p| p.0).unwrap_or(200.0).max(20.0);
    let mut theta_raw = Vec::with_capacity(u_segs + 1 + radial_openings.len() * 17);
    for i in 0..=u_segs {
        theta_raw.push((i as f32 / u_segs as f32) * TAU);
    }
    let base_s = (outer_profile.len() * 2).max(24);
    let mut s_raw = Vec::with_capacity(base_s + 1 + radial_openings.len() * 13);
    for j in 0..=base_s {
        s_raw.push(j as f32 / base_s as f32);
    }
    let theta_refine = scale_hole_refine(16);
    let s_refine = scale_hole_refine(12);
    for op in radial_openings {
        let ecc_ang = (op.eccentricity / r_ref).clamp(-0.92, 0.92).asin();
        let a_mid = (op.angle_rad + ecc_ang).rem_euclid(TAU);
        let half_a = ((op.hole_r * 1.3) / (r_ref * ecc_ang.cos().max(0.35))).clamp(0.08, 1.4);
        for k in 0..=theta_refine {
            let f = (k as f32 / theta_refine as f32) * 2.0 - 1.0;
            theta_raw.push((a_mid + f * half_a).rem_euclid(TAU));
        }
        let target_raw_z = if flipped { total_h - op.axial_z } else { op.axial_z };
        let s_est = (target_raw_z / total_h.max(1.0)).clamp(0.0, 1.0);
        let half_s = ((op.hole_r * 1.4) / total_h.max(20.0)).clamp(0.08, 0.45);
        for k in 0..=s_refine {
            let f = (k as f32 / s_refine as f32) * 2.0 - 1.0;
            s_raw.push((s_est + f * half_s).clamp(0.0, 1.0));
        }
    }
    theta_raw.push(0.0);
    theta_raw.push(TAU);
    s_raw.push(0.0);
    s_raw.push(1.0);

    let theta_lines = dedup_sorted(theta_raw, 1e-4);
    let s_lines = dedup_sorted(s_raw, 1e-4);
    let nt = theta_lines.len();
    let ns = s_lines.len();

    let eval_sd = |theta: f32, s: f32| -> f32 {
        let (r_in, z_raw) = sample_prof(inner_profile, s);
        let z_m = map_z(z_raw);
        let mut min_sd = f32::INFINITY;
        for op in radial_openings {
            let mut d_ang = (theta - op.angle_rad).rem_euclid(TAU);
            if d_ang > std::f32::consts::PI {
                d_ang -= TAU;
            }
            let x_base = r_in * d_ang.sin() - op.eccentricity;
            let z_base = r_in * d_ang.cos();
            let y_base = z_m - op.axial_z;
            let (st, ct) = op.tilt_rad.sin_cos();
            let z_noz = -y_base * st + z_base * ct;
            if z_noz > 0.05 * r_in.max(20.0) {
                let y_noz = y_base * ct + z_base * st;
                let sd = x_base.hypot(y_noz) - op.hole_r;
                if sd < min_sd {
                    min_sd = sd;
                }
            }
        }
        min_sd
    };

    let pt_on = |prof: &[(f32, f32)], theta: f32, s: f32, inward: bool| -> (Vec3, Vec3) {
        let (r, z_raw) = sample_prof(prof, s);
        let (sa, ca) = theta.sin_cos();
        let p = Vec3::new(r * ca, r * sa, map_z(z_raw));
        let s_lo = (s - 0.01).max(0.0);
        let s_hi = (s + 0.01).min(1.0);
        let (r0, z0) = sample_prof(prof, s_lo);
        let (r1, z1) = sample_prof(prof, s_hi);
        let dr = r1 - r0;
        let dz = map_z(z1) - map_z(z0);
        let t_theta = Vec3::new(-sa, ca, 0.0);
        let t_s = Vec3::new(dr * ca, dr * sa, dz);
        let raw_n = t_theta.cross(t_s).normalize_or_zero();
        let flip_w = flipped ^ inward;
        let n = if flip_w { -raw_n } else { raw_n };
        (p, n)
    };

    let push_tri = |m: &mut CadMesh, a: Vec3, b: Vec3, c: Vec3, na: Vec3, nb: Vec3, nc: Vec3| {
        let base = m.vertices.len() as u32;
        m.vertices.extend([
            MeshVertex {
                position: a.to_array(),
                normal: na.to_array(),
            },
            MeshVertex {
                position: b.to_array(),
                normal: nb.to_array(),
            },
            MeshVertex {
                position: c.to_array(),
                normal: nc.to_array(),
            },
        ]);
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    };

    let mut sd_grid = vec![0.0f32; nt * ns];
    for j in 0..ns {
        let sv = s_lines[j];
        for i in 0..nt {
            sd_grid[j * nt + i] = eval_sd(theta_lines[i], sv);
        }
    }

    for j in 0..(ns - 1) {
        let sa = s_lines[j];
        let sb = s_lines[j + 1];
        for i in 0..(nt - 1) {
            let ta = theta_lines[i];
            let tb = theta_lines[i + 1];
            let corners = [(ta, sa), (tb, sa), (tb, sb), (ta, sb)];
            let sds = [
                sd_grid[j * nt + i],
                sd_grid[j * nt + (i + 1)],
                sd_grid[(j + 1) * nt + (i + 1)],
                sd_grid[(j + 1) * nt + i],
            ];
            if sds.iter().all(|&s| s < 0.0) {
                continue;
            }
            if sds.iter().all(|&s| s >= 0.0) {
                let (o00, no00) = pt_on(outer_profile, ta, sa, false);
                let (o01, no01) = pt_on(outer_profile, tb, sa, false);
                let (o11, no11) = pt_on(outer_profile, tb, sb, false);
                let (o10, no10) = pt_on(outer_profile, ta, sb, false);
                let (i00, ni00) = pt_on(inner_profile, ta, sa, true);
                let (i01, ni01) = pt_on(inner_profile, tb, sa, true);
                let (i11, ni11) = pt_on(inner_profile, tb, sb, true);
                let (i10, ni10) = pt_on(inner_profile, ta, sb, true);
                if flipped {
                    push_quad(&mut mesh, o00, o10, o11, o01, no00, no10, no11, no01);
                    push_quad(&mut mesh, i00, i01, i11, i10, ni00, ni01, ni11, ni10);
                } else {
                    push_quad(&mut mesh, o00, o01, o11, o10, no00, no01, no11, no10);
                    push_quad(&mut mesh, i00, i10, i11, i01, ni00, ni10, ni11, ni01);
                }
                if j == 0 {
                    mesh.edge_positions.extend_from_slice(&[o00.to_array(), o01.to_array()]);
                }
                continue;
            }
            let mut poly: Vec<(f32, f32)> = Vec::with_capacity(6);
            let mut exits: Vec<(f32, f32)> = Vec::with_capacity(2);
            let mut entries: Vec<(f32, f32)> = Vec::with_capacity(2);
            for k in 0..4 {
                let kn = (k + 1) % 4;
                let s0 = sds[k];
                let s1 = sds[kn];
                if s0 >= 0.0 {
                    poly.push(corners[k]);
                }
                if (s0 >= 0.0) != (s1 >= 0.0) {
                    let denom = s0 - s1;
                    let frac = if denom.abs() > 1e-6 {
                        (s0 / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    let p = (
                        corners[k].0 + (corners[kn].0 - corners[k].0) * frac,
                        corners[k].1 + (corners[kn].1 - corners[k].1) * frac,
                    );
                    poly.push(p);
                    if s0 >= 0.0 {
                        exits.push(p);
                    } else {
                        entries.push(p);
                    }
                }
            }
            if poly.len() >= 3 {
                let (o0, no0) = pt_on(outer_profile, poly[0].0, poly[0].1, false);
                let (i0, ni0) = pt_on(inner_profile, poly[0].0, poly[0].1, true);
                for m in 1..(poly.len() - 1) {
                    let (oa, noa) = pt_on(outer_profile, poly[m].0, poly[m].1, false);
                    let (ob, nob) = pt_on(outer_profile, poly[m + 1].0, poly[m + 1].1, false);
                    let (ia, nia) = pt_on(inner_profile, poly[m].0, poly[m].1, true);
                    let (ib, nib) = pt_on(inner_profile, poly[m + 1].0, poly[m + 1].1, true);
                    if flipped {
                        push_tri(&mut mesh, o0, ob, oa, no0, nob, noa);
                        push_tri(&mut mesh, i0, ia, ib, ni0, nia, nib);
                    } else {
                        push_tri(&mut mesh, o0, oa, ob, no0, noa, nob);
                        push_tri(&mut mesh, i0, ib, ia, ni0, nib, nia);
                    }
                }
            }
            for p_idx in 0..exits.len().min(entries.len()) {
                let a = exits[p_idx];
                let b = entries[p_idx];
                let (a_out, _) = pt_on(outer_profile, a.0, a.1, false);
                let (b_out, _) = pt_on(outer_profile, b.0, b.1, false);
                let (a_in, _) = pt_on(inner_profile, a.0, a.1, true);
                let (b_in, _) = pt_on(inner_profile, b.0, b.1, true);
                if flipped {
                    let n_bore = (a_out - a_in).cross(b_in - a_in).normalize_or_zero();
                    push_quad(&mut mesh, a_in, a_out, b_out, b_in, n_bore, n_bore, n_bore, n_bore);
                } else {
                    let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                    push_quad(&mut mesh, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore);
                }
                mesh.edge_positions.extend_from_slice(&[
                    a_out.to_array(),
                    b_out.to_array(),
                    a_in.to_array(),
                    b_in.to_array(),
                ]);
            }
        }
    }

    if has_polar {
        let z_out_rim = map_z(outer_profile.last().map(|p| p.1).unwrap_or(total_h));
        let z_in_rim = map_z(inner_profile.last().map(|p| p.1).unwrap_or(total_h));
        let z_lo = z_out_rim.min(z_in_rim);
        let z_hi = z_out_rim.max(z_in_rim);
        for i in 0..(nt - 1) {
            let a0 = theta_lines[i];
            let a1 = theta_lines[i + 1];
            if eval_sd(0.5 * (a0 + a1), 1.0) < 0.0 {
                continue;
            }
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let p00 = Vec3::new(polar_hole_r * c0, polar_hole_r * s0, z_lo);
            let p01 = Vec3::new(polar_hole_r * c1, polar_hole_r * s1, z_lo);
            let p11 = Vec3::new(polar_hole_r * c1, polar_hole_r * s1, z_hi);
            let p10 = Vec3::new(polar_hole_r * c0, polar_hole_r * s0, z_hi);
            let n0 = Vec3::new(-c0, -s0, 0.0);
            let n1 = Vec3::new(-c1, -s1, 0.0);
            push_quad(&mut mesh, p00, p10, p11, p01, n0, n0, n1, n1);
            mesh.edge_positions.extend_from_slice(&[
                p00.to_array(),
                p01.to_array(),
                p10.to_array(),
                p11.to_array(),
            ]);
        }
    }
    mesh
}

/// 生成带真实 3D 径向开孔（含孔壁厚度面与相贯线轮廓边）的空心圆台/圆筒网格
#[allow(clippy::too_many_arguments)]
fn make_hollow_frustum_with_openings(
    r1_in: f32,
    r1_out: f32,
    r2_in: f32,
    r2_out: f32,
    z0: f32,
    z1: f32,
    segs: usize,
    with_edges: bool,
    openings: &[ShellOpening],
) -> CadMesh {
    if openings.is_empty() {
        return make_hollow_frustum(r1_in, r1_out, r2_in, r2_out, z0, z1, segs, with_edges);
    }
    let orig_segs = segs;
    let segs = scale_radial_segs(segs);

    let dz = (z1 - z0).max(1e-3);
    let r_ref = (0.5 * (r1_in + r2_in)).max(20.0);

    let dedup_sorted = |mut vals: Vec<f32>, eps: f32| -> Vec<f32> {
        vals.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::with_capacity(vals.len());
        for v in vals {
            if out.last().map(|&prev| (v - prev).abs() > eps).unwrap_or(true) {
                out.push(v);
            }
        }
        out
    };

    // 自适应 (theta, z) 网格：基础环向 segs 段 + 轴向加密段，并在每个开孔周围局部加密
    let refine = scale_hole_refine(16);
    let mut theta_raw: Vec<f32> = Vec::with_capacity(segs + 1 + openings.len() * (refine + 1));
    for i in 0..=segs {
        theta_raw.push((i as f32 / segs as f32) * TAU);
    }
    let base_z_segs = scale_meridional_segs(8);
    let mut z_raw: Vec<f32> = Vec::with_capacity(base_z_segs + 1 + openings.len() * (refine + 1));
    for j in 0..=base_z_segs {
        z_raw.push(z0 + (j as f32 / base_z_segs as f32) * dz);
    }

    for op in openings {
        let ecc_ang = (op.eccentricity / r_ref).clamp(-0.92, 0.92).asin();
        let a_mid = (op.angle_rad + ecc_ang).rem_euclid(TAU);
        let half_a = ((op.hole_r * 1.25) / (r_ref * ecc_ang.cos().max(0.35))).clamp(0.06, 1.35);
        for k in 0..=refine {
            let f = (k as f32 / refine as f32) * 2.0 - 1.0;
            let a = (a_mid + f * half_a).rem_euclid(TAU);
            theta_raw.push(a);
        }
        let cos_t = op.tilt_rad.cos().abs().max(0.35);
        let z_mid = op.axial_z - r_ref * ecc_ang.cos() * op.tilt_rad.tan();
        let half_z = (op.hole_r * 1.25 / cos_t).max(10.0);
        let zlo = (z_mid - half_z).clamp(z0, z1);
        let zhi = (z_mid + half_z).clamp(z0, z1);
        if zhi - zlo > 0.5 {
            for k in 0..=refine {
                z_raw.push(zlo + (k as f32 / refine as f32) * (zhi - zlo));
            }
        }
    }
    theta_raw.push(0.0);
    theta_raw.push(TAU);
    z_raw.push(z0);
    z_raw.push(z1);

    let theta_lines = dedup_sorted(theta_raw, 1e-4);
    let z_lines = dedup_sorted(z_raw, 0.25);
    if theta_lines.len() < 2 || z_lines.len() < 2 {
        return make_hollow_frustum(r1_in, r1_out, r2_in, r2_out, z0, z1, orig_segs, with_edges);
    }

    let r_in_at = |z: f32| -> f32 {
        let frac = ((z - z0) / dz).clamp(0.0, 1.0);
        r1_in + (r2_in - r1_in) * frac
    };
    let r_out_at = |z: f32| -> f32 {
        let frac = ((z - z0) / dz).clamp(0.0, 1.0);
        r1_out + (r2_out - r1_out) * frac
    };
    let eval_sd = |theta: f32, z: f32| -> f32 {
        let r_mid = r_in_at(z);
        let mut min_sd = f32::INFINITY;
        for op in openings {
            let mut d_ang = (theta - op.angle_rad).rem_euclid(TAU);
            if d_ang > std::f32::consts::PI {
                d_ang -= TAU;
            }
            let x_base = r_mid * d_ang.sin() - op.eccentricity;
            let z_base = r_mid * d_ang.cos();
            let y_base = z - op.axial_z;
            let (st, ct) = op.tilt_rad.sin_cos();
            let z_noz = -y_base * st + z_base * ct;
            if z_noz > 0.05 * r_mid {
                let y_noz = y_base * ct + z_base * st;
                let sd = x_base.hypot(y_noz) - op.hole_r;
                if sd < min_sd {
                    min_sd = sd;
                }
            }
        }
        min_sd
    };

    let slope_out = (r2_out - r1_out) / dz;
    let slope_in = (r2_in - r1_in) / dz;
    let pt_out = |theta: f32, z: f32| -> (Vec3, Vec3) {
        let (s, c) = theta.sin_cos();
        let r = r_out_at(z);
        let n = Vec3::new(c, s, -slope_out).normalize_or_zero();
        (Vec3::new(r * c, r * s, z), n)
    };
    let pt_in = |theta: f32, z: f32| -> (Vec3, Vec3) {
        let (s, c) = theta.sin_cos();
        let r = r_in_at(z);
        let n = Vec3::new(-c, -s, slope_in).normalize_or_zero();
        (Vec3::new(r * c, r * s, z), n)
    };

    let push_tri = |m: &mut CadMesh, a: Vec3, b: Vec3, c: Vec3, na: Vec3, nb: Vec3, nc: Vec3| {
        let base = m.vertices.len() as u32;
        m.vertices.extend([
            MeshVertex {
                position: a.to_array(),
                normal: na.to_array(),
            },
            MeshVertex {
                position: b.to_array(),
                normal: nb.to_array(),
            },
            MeshVertex {
                position: c.to_array(),
                normal: nc.to_array(),
            },
        ]);
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    };

    let nt = theta_lines.len();
    let nz = z_lines.len();
    let mut sd_grid = vec![0.0f32; nt * nz];
    for j in 0..nz {
        let z = z_lines[j];
        for i in 0..nt {
            sd_grid[j * nt + i] = eval_sd(theta_lines[i], z);
        }
    }

    let mut mesh = CadMesh::default();

    for j in 0..(nz - 1) {
        let za = z_lines[j];
        let zb = z_lines[j + 1];
        for i in 0..(nt - 1) {
            let ta = theta_lines[i];
            let tb = theta_lines[i + 1];
            let corners = [(ta, za), (tb, za), (tb, zb), (ta, zb)];
            let sds = [
                sd_grid[j * nt + i],
                sd_grid[j * nt + (i + 1)],
                sd_grid[(j + 1) * nt + (i + 1)],
                sd_grid[(j + 1) * nt + i],
            ];
            let all_out = sds.iter().all(|&s| s >= 0.0);
            let all_in = sds.iter().all(|&s| s < 0.0);
            if all_in {
                continue;
            }
            if all_out {
                let (o00, no00) = pt_out(ta, za);
                let (o01, no01) = pt_out(tb, za);
                let (o11, no11) = pt_out(tb, zb);
                let (o10, no10) = pt_out(ta, zb);
                push_quad(&mut mesh, o00, o01, o11, o10, no00, no01, no11, no10);

                let (i00, ni00) = pt_in(ta, za);
                let (i01, ni01) = pt_in(tb, za);
                let (i11, ni11) = pt_in(tb, zb);
                let (i10, ni10) = pt_in(ta, zb);
                push_quad(&mut mesh, i00, i10, i11, i01, ni00, ni10, ni11, ni01);
                continue;
            }

            // 混合单元（cut-cell）：沿零等值面精确线性插值裁剪，并生成孔壁厚度面与相贯线轮廓边
            let mut poly: Vec<(f32, f32)> = Vec::with_capacity(6);
            let mut exits: Vec<(f32, f32)> = Vec::with_capacity(2);
            let mut entries: Vec<(f32, f32)> = Vec::with_capacity(2);
            for k in 0..4 {
                let kn = (k + 1) % 4;
                let s0 = sds[k];
                let s1 = sds[kn];
                if s0 >= 0.0 {
                    poly.push(corners[k]);
                }
                if (s0 >= 0.0) != (s1 >= 0.0) {
                    let denom = s0 - s1;
                    let frac = if denom.abs() > 1e-6 {
                        (s0 / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    let p = (
                        corners[k].0 + (corners[kn].0 - corners[k].0) * frac,
                        corners[k].1 + (corners[kn].1 - corners[k].1) * frac,
                    );
                    poly.push(p);
                    if s0 >= 0.0 {
                        exits.push(p);
                    } else {
                        entries.push(p);
                    }
                }
            }

            if poly.len() >= 3 {
                let (o0, no0) = pt_out(poly[0].0, poly[0].1);
                let (i0, ni0) = pt_in(poly[0].0, poly[0].1);
                for m in 1..(poly.len() - 1) {
                    let (oa, noa) = pt_out(poly[m].0, poly[m].1);
                    let (ob, nob) = pt_out(poly[m + 1].0, poly[m + 1].1);
                    push_tri(&mut mesh, o0, oa, ob, no0, noa, nob);

                    let (ia, nia) = pt_in(poly[m].0, poly[m].1);
                    let (ib, nib) = pt_in(poly[m + 1].0, poly[m + 1].1);
                    push_tri(&mut mesh, i0, ib, ia, ni0, nib, nia);
                }
            }

            // 生成开孔处筒体壁厚内孔壁面（法线指向孔内）与外/内表面相贯轮廓边
            let pair_count = exits.len().min(entries.len());
            for p_idx in 0..pair_count {
                let a = exits[p_idx];
                let b = entries[p_idx];
                let (a_out, _) = pt_out(a.0, a.1);
                let (b_out, _) = pt_out(b.0, b.1);
                let (a_in, _) = pt_in(a.0, a.1);
                let (b_in, _) = pt_in(b.0, b.1);
                let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                push_quad(&mut mesh, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore);
                if with_edges {
                    mesh.edge_positions.extend_from_slice(&[
                        a_out.to_array(),
                        b_out.to_array(),
                        a_in.to_array(),
                        b_in.to_array(),
                    ]);
                }
            }
        }
    }

    // 两端环面（跳过被开孔截断的边缘段）
    for i in 0..(nt - 1) {
        let ta = theta_lines[i];
        let tb = theta_lines[i + 1];
        let tm = 0.5 * (ta + tb);
        if eval_sd(tm, z0) >= 0.0 {
            let (o0, _) = pt_out(ta, z0);
            let (o1, _) = pt_out(tb, z0);
            let (i0, _) = pt_in(ta, z0);
            let (i1, _) = pt_in(tb, z0);
            let nb = -Vec3::Z;
            push_quad(&mut mesh, i0, i1, o1, o0, nb, nb, nb, nb);
            if with_edges {
                mesh.edge_positions.extend_from_slice(&[o0.to_array(), o1.to_array()]);
            }
        }
        if eval_sd(tm, z1) >= 0.0 {
            let (o0, _) = pt_out(ta, z1);
            let (o1, _) = pt_out(tb, z1);
            let (i0, _) = pt_in(ta, z1);
            let (i1, _) = pt_in(tb, z1);
            let nt_n = Vec3::Z;
            push_quad(&mut mesh, o0, o1, i1, i0, nt_n, nt_n, nt_n, nt_n);
            if with_edges {
                mesh.edge_positions.extend_from_slice(&[o0.to_array(), o1.to_array()]);
            }
        }
    }

    mesh
}

/// 生成径向圆筒接管的精确柱-柱相贯线马鞍口网格（支持偏心距 ecc 与斜交角 tilt_rad）
#[allow(clippy::too_many_arguments)]
fn make_saddle_cut_nozzle_pipe(
    r_in: f32,
    r_out: f32,
    shell_r: f32,
    z_end: f32,
    ecc: f32,
    tilt_rad: f32,
    segs: usize,
    with_edges: bool,
) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    let sin_t = tilt_rad.sin();
    let cos_t = tilt_rad.cos().abs().max(0.25);
    let z_shell = |x: f32, y: f32| -> f32 {
        let xe = x + ecc;
        let sq = (shell_r * shell_r - xe * xe).max(0.0);
        ((sq.sqrt() - y * sin_t) / cos_t).clamp(0.0, (z_end - 8.0).max(0.0))
    };
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let zo0 = z_shell(r_out * c0, r_out * s0);
        let zo1 = z_shell(r_out * c1, r_out * s1);
        let zi0 = z_shell(r_in * c0, r_in * s0);
        let zi1 = z_shell(r_in * c1, r_in * s1);

        // 外壁
        let o00 = Vec3::new(r_out * c0, r_out * s0, zo0);
        let o01 = Vec3::new(r_out * c1, r_out * s1, zo1);
        let o11 = Vec3::new(r_out * c1, r_out * s1, z_end);
        let o10 = Vec3::new(r_out * c0, r_out * s0, z_end);
        let no0 = Vec3::new(c0, s0, 0.0);
        let no1 = Vec3::new(c1, s1, 0.0);
        push_quad(&mut mesh, o00, o01, o11, o10, no0, no1, no1, no0);

        // 内壁
        let i00 = Vec3::new(r_in * c0, r_in * s0, zi0);
        let i01 = Vec3::new(r_in * c1, r_in * s1, zi1);
        let i11 = Vec3::new(r_in * c1, r_in * s1, z_end);
        let i10 = Vec3::new(r_in * c0, r_in * s0, z_end);
        let ni0 = Vec3::new(-c0, -s0, 0.0);
        let ni1 = Vec3::new(-c1, -s1, 0.0);
        push_quad(&mut mesh, i00, i10, i11, i01, ni0, ni0, ni1, ni1);

        // 马鞍口底环面与外端环面
        let n_start = -Vec3::Z;
        push_quad(&mut mesh, i00, i01, o01, o00, n_start, n_start, n_start, n_start);
        let n_end = Vec3::Z;
        push_quad(&mut mesh, o10, o11, i11, i10, n_end, n_end, n_end, n_end);

        if with_edges {
            mesh.edge_positions
                .extend_from_slice(&[o00.to_array(), o01.to_array(), o10.to_array(), o11.to_array()]);
            if i % (segs / 4).max(1) == 0 {
                mesh.edge_positions
                    .extend_from_slice(&[o00.to_array(), o10.to_array()]);
            }
        }
    }
    mesh
}

/// 生成贴合母壳外圆柱曲率的马鞍曲面补强圈网格
///
/// 严格消除与接管、母壳的共面串色（Z-fighting）：
/// 1. 曲面方程附加 +0.35mm 显示微偏置，彻底分离母壳外表面三角形，消除底面撕裂闪烁；
/// 2. 补全内孔圆柱壁四边形，避免背向透视穿孔；
/// 3. 轮廓硬边添加内孔上下环边，提升 CAD 渲染品质。
fn make_saddle_cut_repad(
    r_in: f32,
    r_out: f32,
    shell_r_out: f32,
    repad_thk: f32,
    segs: usize,
) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    // 附加 +0.35mm 微偏置，使补强圈底面物理微浮于母壳外表面，杜绝两层异色三角形产生 GPU 深度缓冲冲突
    let z_surf = |x: f32| -> f32 { (shell_r_out * shell_r_out - x * x).max(0.0).sqrt() + 0.35 };
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let zi0 = z_surf(r_in * c0);
        let zi1 = z_surf(r_in * c1);
        let zo0 = z_surf(r_out * c0);
        let zo1 = z_surf(r_out * c1);

        let ib0 = Vec3::new(r_in * c0, r_in * s0, zi0);
        let ib1 = Vec3::new(r_in * c1, r_in * s1, zi1);
        let it0 = Vec3::new(r_in * c0, r_in * s0, zi0 + repad_thk);
        let it1 = Vec3::new(r_in * c1, r_in * s1, zi1 + repad_thk);

        let ob0 = Vec3::new(r_out * c0, r_out * s0, zo0);
        let ob1 = Vec3::new(r_out * c1, r_out * s1, zo1);
        let ot0 = Vec3::new(r_out * c0, r_out * s0, zo0 + repad_thk);
        let ot1 = Vec3::new(r_out * c1, r_out * s1, zo1 + repad_thk);

        // 外圆柱壁（法向朝外）
        let no0 = Vec3::new(c0, s0, 0.0);
        let no1 = Vec3::new(c1, s1, 0.0);
        push_quad(&mut mesh, ob0, ob1, ot1, ot0, no0, no1, no1, no0);

        // 顶面马鞍环面（法向朝 +Z）
        let nt = Vec3::Z;
        push_quad(&mut mesh, ot0, ot1, it1, it0, nt, nt, nt, nt);

        // 底面马鞍环面（法向朝 -Z）
        let nb = -Vec3::Z;
        push_quad(&mut mesh, ib0, ib1, ob1, ob0, nb, nb, nb, nb);

        // 内孔圆柱壁（法向朝孔心，补齐内壁完整实体）
        let ni0 = -Vec3::new(c0, s0, 0.0);
        let ni1 = -Vec3::new(c1, s1, 0.0);
        push_quad(&mut mesh, ib0, it0, it1, ib1, ni0, ni0, ni1, ni1);

        // 轮廓硬边：外圆上下边与内孔上下边
        mesh.edge_positions.extend_from_slice(&[
            ot0.to_array(),
            ot1.to_array(),
            ob0.to_array(),
            ob1.to_array(),
            it0.to_array(),
            it1.to_array(),
            ib0.to_array(),
            ib1.to_array(),
        ]);
    }
    mesh
}

/// 生成带壁厚的空心圆筒/锥壳，同时生成两端圆环黑色轮廓硬边
fn make_hollow_frustum(
    r0_in: f32,
    r0_out: f32,
    r1_in: f32,
    r1_out: f32,
    z0: f32,
    z1: f32,
    segs: usize,
    with_edges: bool,
) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    let dz = z1 - z0;
    let dr_out = r1_out - r0_out;
    let dr_in = r1_in - r0_in;

    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        // 外壁
        let o00 = Vec3::new(r0_out * c0, r0_out * s0, z0);
        let o01 = Vec3::new(r0_out * c1, r0_out * s1, z0);
        let o11 = Vec3::new(r1_out * c1, r1_out * s1, z1);
        let o10 = Vec3::new(r1_out * c0, r1_out * s0, z1);
        let no0 = Vec3::new(c0 * dz, s0 * dz, -dr_out).normalize_or_zero();
        let no1 = Vec3::new(c1 * dz, s1 * dz, -dr_out).normalize_or_zero();
        push_quad(&mut mesh, o00, o01, o11, o10, no0, no1, no1, no0);

        // 内壁
        let i00 = Vec3::new(r0_in * c0, r0_in * s0, z0);
        let i01 = Vec3::new(r0_in * c1, r0_in * s1, z0);
        let i11 = Vec3::new(r1_in * c1, r1_in * s1, z1);
        let i10 = Vec3::new(r1_in * c0, r1_in * s0, z1);
        let ni0 = Vec3::new(-c0 * dz, -s0 * dz, dr_in).normalize_or_zero();
        let ni1 = Vec3::new(-c1 * dz, -s1 * dz, dr_in).normalize_or_zero();
        push_quad(&mut mesh, i00, i10, i11, i01, ni0, ni0, ni1, ni1);

        // 起始端环面
        let n_start = -Vec3::Z;
        push_quad(&mut mesh, i00, i01, o01, o00, n_start, n_start, n_start, n_start);

        // 终止端环面
        let n_end = Vec3::Z;
        push_quad(&mut mesh, o10, o11, i11, i10, n_end, n_end, n_end, n_end);

        if with_edges {
            mesh.edge_positions
                .extend_from_slice(&[o00.to_array(), o01.to_array(), o10.to_array(), o11.to_array()]);
            // 4 条轴向母线增加工业轮廓清晰度
            if i % (segs / 4).max(1) == 0 {
                mesh.edge_positions
                    .extend_from_slice(&[o00.to_array(), o10.to_array()]);
            }
        }
    }
    mesh
}

/// 生成标准 90° 空心环面弯管段（外管壁 + 内管壁 + 两端圆环轮廓硬边）
///
/// 弯管曲率中心位于 `(0, bend_r, 0)`，在 YZ 平面上从 `alpha=0`（切向为 +Z）平滑弯转 90° 至 `alpha=PI/2`（切向为 +Y）
fn make_hollow_elbow_90(
    r_in: f32,
    r_out: f32,
    bend_r: f32,
    arc_segs: usize,
    ring_segs: usize,
    with_edges: bool,
) -> CadMesh {
    let arc_segs = scale_meridional_segs(arc_segs.max(16));
    let ring_segs = scale_radial_segs(ring_segs.max(20));
    let mut mesh = CadMesh::default();
    let r_b = bend_r.max(r_out * 1.05);

    // 沿 90° 圆弧划分 arc_segs 个微元段
    for i in 0..arc_segs {
        let a0 = (i as f32 / arc_segs as f32) * std::f32::consts::FRAC_PI_2;
        let a1 = ((i + 1) as f32 / arc_segs as f32) * std::f32::consts::FRAC_PI_2;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();

        // 弯管中心线上点：alpha=0 -> (0, 0, 0); alpha=PI/2 -> (0, r_b, r_b)
        let center0 = Vec3::new(0.0, r_b * (1.0 - c0), r_b * s0);
        let center1 = Vec3::new(0.0, r_b * (1.0 - c1), r_b * s1);

        // 主曲率法向单位向量 N（朝向弯管弯曲外侧，即 +Y / -Z 方向）
        let rad0 = Vec3::new(0.0, -c0, s0);
        let rad1 = Vec3::new(0.0, -c1, s1);

        for j in 0..ring_segs {
            let p0 = (j as f32 / ring_segs as f32) * TAU;
            let p1 = ((j + 1) as f32 / ring_segs as f32) * TAU;
            let (sp0, cp0) = p0.sin_cos();
            let (sp1, cp1) = p1.sin_cos();

            // 截面局部径向单位向量
            let n00 = Vec3::new(cp0, rad0.y * sp0, rad0.z * sp0).normalize_or_zero();
            let n01 = Vec3::new(cp1, rad0.y * sp1, rad0.z * sp1).normalize_or_zero();
            let n11 = Vec3::new(cp1, rad1.y * sp1, rad1.z * sp1).normalize_or_zero();
            let n10 = Vec3::new(cp0, rad1.y * sp0, rad1.z * sp0).normalize_or_zero();

            // 外管壁
            let o00 = center0 + n00 * r_out;
            let o01 = center0 + n01 * r_out;
            let o11 = center1 + n11 * r_out;
            let o10 = center1 + n10 * r_out;
            push_quad(&mut mesh, o00, o01, o11, o10, n00, n01, n11, n10);

            // 内管壁
            let i00 = center0 + n00 * r_in;
            let i01 = center0 + n01 * r_in;
            let i11 = center1 + n11 * r_in;
            let i10 = center1 + n10 * r_in;
            push_quad(&mut mesh, i00, i10, i11, i01, -n00, -n10, -n11, -n01);

            // 起始端环面（alpha = 0, 切向为 -Z）
            if i == 0 {
                let nb = -Vec3::Z;
                push_quad(&mut mesh, i00, i01, o01, o00, nb, nb, nb, nb);
            }
            // 终止端环面（alpha = PI/2, 切向为 +Y）
            if i == arc_segs - 1 {
                let nt = Vec3::Y;
                push_quad(&mut mesh, o10, o11, i11, i10, nt, nt, nt, nt);
            }

            if with_edges {
                if i == 0 {
                    mesh.edge_positions.extend_from_slice(&[o00.to_array(), o01.to_array()]);
                }
                if i == arc_segs - 1 {
                    mesh.edge_positions.extend_from_slice(&[o10.to_array(), o11.to_array()]);
                }
                if j % (ring_segs / 4).max(1) == 0 {
                    mesh.edge_positions.extend_from_slice(&[o00.to_array(), o10.to_array()]);
                }
            }
        }
    }
    mesh
}

/// 设备法兰螺栓孔排布参数统一计算：返回 `(孔数, 螺栓中心圆半径 bcd_r, 螺栓孔半径 hole_r)`
fn equipment_flange_bolt_layout(ri: f32, ro: f32, bolt_count: u32) -> (u32, f32, f32) {
    let n_bolts = bolt_count.clamp(8, 48);
    let bcd_r = (ri + ro) * 0.5 + (ro - ri) * 0.12;
    let hole_r = ((ro - ri) * 0.15).clamp(8.0, 22.0);
    (n_bolts, bcd_r, hole_r)
}

/// 生成带真实圆形螺栓通孔的法兰环网格（按 SEC-17 跨对称轴均布 `n_bolts` 个通孔，含内孔壁与孔口硬边）
fn make_perforated_flange_ring(
    r_in: f32,
    r_out: f32,
    z0: f32,
    z1: f32,
    bcd_r: f32,
    hole_r: f32,
    n_bolts: u32,
    with_edges: bool,
) -> CadMesh {
    let z_lo = z0.min(z1);
    let z_hi = z0.max(z1);
    if n_bolts < 3 || r_out <= r_in + 4.0 || (z_hi - z_lo) < 1e-3 {
        return make_hollow_frustum(r_in, r_out, r_in, r_out, z_lo, z_hi, 36, with_edges);
    }
    let half_sector = std::f32::consts::PI / (n_bolts as f32);
    // 保证孔扇区 [-beta, +beta] 对孔心 (bcd_r, 0) 严格星形可见（内圆弧切角上限）
    let tan_limit = (r_in / bcd_r.max(1e-3)).clamp(-0.998, 0.998).acos();
    let beta = half_sector.min(tan_limit * 0.90);
    let max_r_radial = ((bcd_r - r_in).min(r_out - bcd_r) - 1.5).max(0.0);
    let max_r_chord = bcd_r * beta.sin() * 0.82;
    let hr = hole_r.min(max_r_radial).min(max_r_chord);
    if hr < 1.5 || beta < 1e-3 {
        return make_hollow_frustum(r_in, r_out, r_in, r_out, z_lo, z_hi, 36, with_edges);
    }

    // 构建单个基准扇区 [-half_sector, +half_sector]（孔心位于 (+bcd_r, 0)）
    let mut sector = CadMesh::default();
    let center = glam::Vec2::new(bcd_r, 0.0);
    let (arc_segs, rad_segs, side_step) = match mesh_precision() {
        1 => (8_usize, 3_usize, 0.10_f32),
        2 => (12_usize, 4_usize, 0.07_f32),
        3 => (16_usize, 6_usize, 0.045_f32), // 默认 3 档：螺栓孔周 44 段，外圆弧 16 段，圆润细腻
        4 => (22_usize, 8_usize, 0.030_f32), // 4 档：螺栓孔 60 段
        _ => (28_usize, 10_usize, 0.020_f32), // 5 档：螺栓孔 76 段
    };
    let mut perim = Vec::with_capacity(2 * (arc_segs + rad_segs));

    // 1. 外圆弧：-beta -> +beta
    for i in 0..arc_segs {
        let a = -beta + 2.0 * beta * (i as f32 / arc_segs as f32);
        perim.push(glam::Vec2::new(r_out * a.cos(), r_out * a.sin()));
    }
    // 2. 上径向边（+beta）：r_out -> r_in
    for i in 0..rad_segs {
        let t = i as f32 / rad_segs as f32;
        let r = r_out + (r_in - r_out) * t;
        perim.push(glam::Vec2::new(r * beta.cos(), r * beta.sin()));
    }
    // 3. 内圆弧：+beta -> -beta
    for i in 0..arc_segs {
        let a = beta - 2.0 * beta * (i as f32 / arc_segs as f32);
        perim.push(glam::Vec2::new(r_in * a.cos(), r_in * a.sin()));
    }
    // 4. 下径向边（-beta）：r_in -> r_out
    for i in 0..rad_segs {
        let t = i as f32 / rad_segs as f32;
        let r = r_in + (r_out - r_in) * t;
        perim.push(glam::Vec2::new(r * (-beta).cos(), r * (-beta).sin()));
    }

    let m = perim.len();
    let n_top = Vec3::Z;
    let n_bot = -Vec3::Z;
    for k in 0..m {
        let q0 = perim[k];
        let q1 = perim[(k + 1) % m];
        let d0 = (q0 - center).normalize_or_zero();
        let d1 = (q1 - center).normalize_or_zero();
        let h0 = center + d0 * hr;
        let h1 = center + d1 * hr;

        let h0_lo = Vec3::new(h0.x, h0.y, z_lo);
        let h1_lo = Vec3::new(h1.x, h1.y, z_lo);
        let h0_hi = Vec3::new(h0.x, h0.y, z_hi);
        let h1_hi = Vec3::new(h1.x, h1.y, z_hi);

        let q0_lo = Vec3::new(q0.x, q0.y, z_lo);
        let q1_lo = Vec3::new(q1.x, q1.y, z_lo);
        let q0_hi = Vec3::new(q0.x, q0.y, z_hi);
        let q1_hi = Vec3::new(q1.x, q1.y, z_hi);

        // 上端面 (+Z) 与下端面 (-Z)
        push_quad(&mut sector, h0_hi, q0_hi, q1_hi, h1_hi, n_top, n_top, n_top, n_top);
        push_quad(&mut sector, h0_lo, h1_lo, q1_lo, q0_lo, n_bot, n_bot, n_bot, n_bot);

        // 螺栓孔圆柱内壁（法向指向孔心）
        let nh0 = Vec3::new(-d0.x, -d0.y, 0.0);
        let nh1 = Vec3::new(-d1.x, -d1.y, 0.0);
        push_quad(&mut sector, h0_lo, h0_hi, h1_hi, h1_lo, nh0, nh0, nh1, nh1);

        if with_edges {
            sector.edge_positions.extend_from_slice(&[
                h0_lo.to_array(),
                h1_lo.to_array(),
                h0_hi.to_array(),
                h1_hi.to_array(),
            ]);
        }
    }

    // 孔扇区 [-beta, +beta] 的外柱壁与内柱壁
    for i in 0..arc_segs {
        let a0 = -beta + 2.0 * beta * (i as f32 / arc_segs as f32);
        let a1 = -beta + 2.0 * beta * ((i + 1) as f32 / arc_segs as f32);
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let o00 = Vec3::new(r_out * c0, r_out * s0, z_lo);
        let o01 = Vec3::new(r_out * c1, r_out * s1, z_lo);
        let o11 = Vec3::new(r_out * c1, r_out * s1, z_hi);
        let o10 = Vec3::new(r_out * c0, r_out * s0, z_hi);
        let no0 = Vec3::new(c0, s0, 0.0);
        let no1 = Vec3::new(c1, s1, 0.0);
        push_quad(&mut sector, o00, o01, o11, o10, no0, no1, no1, no0);

        let i00 = Vec3::new(r_in * c0, r_in * s0, z_lo);
        let i01 = Vec3::new(r_in * c1, r_in * s1, z_lo);
        let i11 = Vec3::new(r_in * c1, r_in * s1, z_hi);
        let i10 = Vec3::new(r_in * c0, r_in * s0, z_hi);
        let ni0 = Vec3::new(-c0, -s0, 0.0);
        let ni1 = Vec3::new(-c1, -s1, 0.0);
        push_quad(&mut sector, i00, i10, i11, i01, ni0, ni0, ni1, ni1);

        if with_edges {
            sector.edge_positions.extend_from_slice(&[
                o00.to_array(),
                o01.to_array(),
                o10.to_array(),
                o11.to_array(),
                i00.to_array(),
                i01.to_array(),
                i10.to_array(),
                i11.to_array(),
            ]);
        }
    }

    // 若 beta < half_sector，补齐左右两侧纯环形桥接带 [-half_sector, -beta] 与 [+beta, +half_sector]
    let side_span = half_sector - beta;
    if side_span > 1e-4 {
        let side_segs = ((side_span / side_step).ceil() as usize).clamp(2, 16);
        for (a_start, a_end) in [(-half_sector, -beta), (beta, half_sector)] {
            for s in 0..side_segs {
                let a0 = a_start + (a_end - a_start) * (s as f32 / side_segs as f32);
                let a1 = a_start + (a_end - a_start) * ((s + 1) as f32 / side_segs as f32);
                let (c0, s0) = (a0.cos(), a0.sin());
                let (c1, s1) = (a1.cos(), a1.sin());

                let o00 = Vec3::new(r_out * c0, r_out * s0, z_lo);
                let o01 = Vec3::new(r_out * c1, r_out * s1, z_lo);
                let o11 = Vec3::new(r_out * c1, r_out * s1, z_hi);
                let o10 = Vec3::new(r_out * c0, r_out * s0, z_hi);
                let no0 = Vec3::new(c0, s0, 0.0);
                let no1 = Vec3::new(c1, s1, 0.0);
                push_quad(&mut sector, o00, o01, o11, o10, no0, no1, no1, no0);

                let i00 = Vec3::new(r_in * c0, r_in * s0, z_lo);
                let i01 = Vec3::new(r_in * c1, r_in * s1, z_lo);
                let i11 = Vec3::new(r_in * c1, r_in * s1, z_hi);
                let i10 = Vec3::new(r_in * c0, r_in * s0, z_hi);
                let ni0 = Vec3::new(-c0, -s0, 0.0);
                let ni1 = Vec3::new(-c1, -s1, 0.0);
                push_quad(&mut sector, i00, i10, i11, i01, ni0, ni0, ni1, ni1);

                push_quad(&mut sector, i00, i01, o01, o00, n_bot, n_bot, n_bot, n_bot);
                push_quad(&mut sector, o10, o11, i11, i10, n_top, n_top, n_top, n_top);

                if with_edges {
                    sector.edge_positions.extend_from_slice(&[
                        o00.to_array(),
                        o01.to_array(),
                        o10.to_array(),
                        o11.to_array(),
                        i00.to_array(),
                        i01.to_array(),
                        i10.to_array(),
                        i11.to_array(),
                    ]);
                }
            }
        }
    }

    // 按 SEC-17 跨中角向旋转复制 n_bolts 个扇区，无缝拼成完整带孔法兰环
    let mut mesh = CadMesh::default();
    for bi in 0..n_bolts {
        let hole_ang = bolt_hole_angle_deg(n_bolts, bi).to_radians() as f32;
        mesh.append_transformed(&sector, Mat4::from_rotation_z(hole_ang));
    }
    mesh
}

/// 生成带周边螺栓通孔的盲板法兰盖（实心中心圆盘 + 外圈带孔法兰环）
fn make_perforated_blind_flange(
    r_out: f32,
    z0: f32,
    z1: f32,
    bcd_r: f32,
    hole_r: f32,
    n_bolts: u32,
    with_edges: bool,
) -> CadMesh {
    let z_lo = z0.min(z1);
    let z_hi = z0.max(z1);
    let r_core = (bcd_r - hole_r * 1.45).max(r_out * 0.20);
    if r_core >= bcd_r - hole_r - 1.5 || r_core <= 2.0 {
        let mut m = CadMesh::default();
        let cyl = make_solid_cylinder(r_out, z_hi - z_lo, 32);
        m.append_transformed(&cyl, Mat4::from_translation(Vec3::new(0.0, 0.0, z_lo)));
        return m;
    }
    let mut mesh = make_perforated_flange_ring(
        r_core,
        r_out,
        z_lo,
        z_hi,
        bcd_r,
        hole_r,
        n_bolts,
        with_edges,
    );
    let core = make_solid_cylinder(r_core, z_hi - z_lo, 20);
    mesh.append_transformed(&core, Mat4::from_translation(Vec3::new(0.0, 0.0, z_lo)));
    mesh
}

/// 生成实心圆柱（管板 / 平盖 / 螺栓 / 换热管模板）
fn make_solid_cylinder(radius: f32, height: f32, segs: usize) -> CadMesh {
    let segs = scale_radial_segs(segs);
    let mut mesh = CadMesh::default();
    let bot_c = Vec3::new(0.0, 0.0, 0.0);
    let top_c = Vec3::new(0.0, 0.0, height);
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());
        let b0 = Vec3::new(radius * c0, radius * s0, 0.0);
        let b1 = Vec3::new(radius * c1, radius * s1, 0.0);
        let t1 = Vec3::new(radius * c1, radius * s1, height);
        let t0 = Vec3::new(radius * c0, radius * s0, height);
        let n0 = Vec3::new(c0, s0, 0.0);
        let n1 = Vec3::new(c1, s1, 0.0);
        push_quad(&mut mesh, b0, b1, t1, t0, n0, n1, n1, n0);

        // 顶底盖三角扇
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(MeshVertex {
            position: bot_c.to_array(),
            normal: [0.0, 0.0, -1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: b1.to_array(),
            normal: [0.0, 0.0, -1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: b0.to_array(),
            normal: [0.0, 0.0, -1.0],
        });
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);

        let base_t = mesh.vertices.len() as u32;
        mesh.vertices.push(MeshVertex {
            position: top_c.to_array(),
            normal: [0.0, 0.0, 1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: t0.to_array(),
            normal: [0.0, 0.0, 1.0],
        });
        mesh.vertices.push(MeshVertex {
            position: t1.to_array(),
            normal: [0.0, 0.0, 1.0],
        });
        mesh.indices
            .extend_from_slice(&[base_t, base_t + 1, base_t + 2]);

        if segs >= 24 {
            mesh.edge_positions
                .extend_from_slice(&[b0.to_array(), b1.to_array(), t0.to_array(), t1.to_array()]);
        }
    }
    mesh
}

/// 生成 2:1 标准椭圆封头回转壳体（支持极点轴向通孔与非极点径向开孔）
#[allow(clippy::too_many_arguments)]
fn make_elliptical_head(
    r_inner: f32,
    thk: f32,
    straight_h: f32,
    flipped: bool,
    u_segs: usize,
    v_segs: usize,
    polar_hole_r: f32,
    radial_openings: &[ShellOpening],
) -> CadMesh {
    let v_segs = scale_meridional_segs(v_segs);
    let r_out = r_inner + thk;
    let dome_h_out = r_out * 0.5;
    let dome_h_in = r_inner * 0.5;
    let total_h = dome_h_out + straight_h;
    let has_hole = polar_hole_r > 2.0;
    let hr = if has_hole { polar_hole_r.min(r_inner * 0.82) } else { 0.0 };

    let phi_max_out = if has_hole {
        (hr / r_out).clamp(0.0, 0.98).acos()
    } else {
        std::f32::consts::FRAC_PI_2
    };
    let mut outer_profile: Vec<(f32, f32)> = Vec::with_capacity(v_segs + 3);
    outer_profile.push((r_out, 0.0));
    outer_profile.push((r_out, straight_h));
    for j in 1..=v_segs {
        let phi = (j as f32 / v_segs as f32) * phi_max_out;
        outer_profile.push((r_out * phi.cos(), straight_h + dome_h_out * phi.sin()));
    }

    let phi_max_in = if has_hole {
        (hr / r_inner).clamp(0.0, 0.98).acos()
    } else {
        std::f32::consts::FRAC_PI_2
    };
    let mut inner_profile: Vec<(f32, f32)> = Vec::with_capacity(v_segs + 3);
    inner_profile.push((r_inner, 0.0));
    inner_profile.push((r_inner, straight_h));
    for j in 1..=v_segs {
        let phi = (j as f32 / v_segs as f32) * phi_max_in;
        inner_profile.push((r_inner * phi.cos(), straight_h + dome_h_in * phi.sin()));
    }

    build_revolved_shell_with_openings(
        &outer_profile,
        &inner_profile,
        total_h,
        flipped,
        u_segs,
        hr,
        radial_openings,
    )
}

/// 生成球罐 UV 球壳（附带赤道/温带瓜瓣分缝黑线）
fn make_uv_sphere(radius: f32, center: Vec3, u_segs: usize, v_segs: usize) -> CadMesh {
    let u_segs = scale_radial_segs(u_segs);
    let v_segs = scale_meridional_segs(v_segs);
    let mut mesh = CadMesh::default();
    for j in 0..v_segs {
        let theta0 = (j as f32 / v_segs as f32) * std::f32::consts::PI;
        let theta1 = ((j + 1) as f32 / v_segs as f32) * std::f32::consts::PI;
        for i in 0..u_segs {
            let phi0 = (i as f32 / u_segs as f32) * TAU;
            let phi1 = ((i + 1) as f32 / u_segs as f32) * TAU;
            let pt = |th: f32, ph: f32| {
                Vec3::new(
                    radius * th.sin() * ph.cos(),
                    radius * th.sin() * ph.sin(),
                    radius * th.cos(),
                )
            };
            let d00 = pt(theta0, phi0);
            let d01 = pt(theta0, phi1);
            let d11 = pt(theta1, phi1);
            let d10 = pt(theta1, phi0);
            push_quad(
                &mut mesh,
                center + d00,
                center + d10,
                center + d11,
                center + d01,
                d00.normalize_or_zero(),
                d10.normalize_or_zero(),
                d11.normalize_or_zero(),
                d01.normalize_or_zero(),
            );
            // 瓜瓣纬缝与经缝硬边线
            if j == v_segs / 4 || j == v_segs / 2 || j == (3 * v_segs) / 4 {
                mesh.edge_positions
                    .extend_from_slice(&[(center + d00).to_array(), (center + d01).to_array()]);
            }
            if i % (u_segs / 8).max(1) == 0 && j >= v_segs / 4 && j < (3 * v_segs) / 4 {
                mesh.edge_positions
                    .extend_from_slice(&[(center + d00).to_array(), (center + d10).to_array()]);
            }
        }
    }
    mesh
}

/// 生成带真实 3D 极点与径向开孔（含内球壁、壁厚孔壁与相贯线轮廓边）的球罐球壳网格
fn make_uv_sphere_with_openings(
    r_inner: f32,
    thk: f32,
    center: Vec3,
    u_segs: usize,
    v_segs: usize,
    openings: &[SphereOpening],
) -> CadMesh {
    let r_out = r_inner + thk;
    if openings.is_empty() {
        return make_uv_sphere(r_out, center, u_segs, v_segs);
    }
    let u_segs = scale_radial_segs(u_segs);
    let v_segs = scale_meridional_segs(v_segs);
    let hole_refine = scale_hole_refine(14);

    let dedup_sorted = |mut vals: Vec<f32>, eps: f32| -> Vec<f32> {
        vals.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::with_capacity(vals.len());
        for v in vals {
            if out.last().map(|&prev| (v - prev).abs() > eps).unwrap_or(true) {
                out.push(v);
            }
        }
        out
    };

    let mut th_raw = Vec::with_capacity(v_segs + 1 + openings.len() * (hole_refine + 1));
    let mut ph_raw = Vec::with_capacity(u_segs + 1 + openings.len() * (hole_refine + 1));
    for j in 0..=v_segs {
        th_raw.push((j as f32 / v_segs as f32) * std::f32::consts::PI);
    }
    for i in 0..=u_segs {
        ph_raw.push((i as f32 / u_segs as f32) * TAU);
    }
    for op in openings {
        let d = op.dir.normalize_or_zero();
        let th_c = d.z.clamp(-1.0, 1.0).acos();
        let half_th = ((op.hole_r * 1.28) / r_inner.max(20.0)).clamp(0.05, 1.2);
        for k in 0..=hole_refine {
            let f = (k as f32 / hole_refine as f32) * 2.0 - 1.0;
            th_raw.push((th_c + f * half_th).clamp(0.0, std::f32::consts::PI));
        }
        let sin_c = th_c.sin();
        if sin_c > 0.15 {
            let ph_c = d.y.atan2(d.x).rem_euclid(TAU);
            let half_ph = (half_th / sin_c).clamp(0.08, 1.35);
            for k in 0..=hole_refine {
                let f = (k as f32 / hole_refine as f32) * 2.0 - 1.0;
                ph_raw.push((ph_c + f * half_ph).rem_euclid(TAU));
            }
        }
    }
    th_raw.push(0.0);
    th_raw.push(std::f32::consts::PI);
    ph_raw.push(0.0);
    ph_raw.push(TAU);

    let th_lines = dedup_sorted(th_raw, 1e-4);
    let ph_lines = dedup_sorted(ph_raw, 1e-4);
    let nth = th_lines.len();
    let nph = ph_lines.len();

    let unit_dir = |th: f32, ph: f32| -> Vec3 {
        let (st, ct) = th.sin_cos();
        let (sp, cp) = ph.sin_cos();
        Vec3::new(st * cp, st * sp, ct)
    };
    let eval_sd = |th: f32, ph: f32| -> f32 {
        let p_in = center + unit_dir(th, ph) * r_inner;
        let mut min_sd = f32::INFINITY;
        for op in openings {
            let v = p_in - op.origin;
            let proj = v.dot(op.dir);
            if proj > 0.05 * r_inner {
                let perp = (v - op.dir * proj).length();
                let sd = perp - op.hole_r;
                if sd < min_sd {
                    min_sd = sd;
                }
            }
        }
        min_sd
    };

    let mut sd_grid = vec![0.0f32; nth * nph];
    for j in 0..nth {
        let th = th_lines[j];
        for i in 0..nph {
            sd_grid[j * nph + i] = eval_sd(th, ph_lines[i]);
        }
    }

    let push_tri = |m: &mut CadMesh, a: Vec3, b: Vec3, c: Vec3, na: Vec3, nb: Vec3, nc: Vec3| {
        let base = m.vertices.len() as u32;
        m.vertices.extend([
            MeshVertex {
                position: a.to_array(),
                normal: na.to_array(),
            },
            MeshVertex {
                position: b.to_array(),
                normal: nb.to_array(),
            },
            MeshVertex {
                position: c.to_array(),
                normal: nc.to_array(),
            },
        ]);
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    };

    let mut mesh = CadMesh::default();
    for j in 0..(nth - 1) {
        let th0 = th_lines[j];
        let th1 = th_lines[j + 1];
        for i in 0..(nph - 1) {
            let ph0 = ph_lines[i];
            let ph1 = ph_lines[i + 1];
            // CCW 外法向顺序：(th0, ph0) -> (th1, ph0) -> (th1, ph1) -> (th0, ph1)
            let corners = [(th0, ph0), (th1, ph0), (th1, ph1), (th0, ph1)];
            let sds = [
                sd_grid[j * nph + i],
                sd_grid[(j + 1) * nph + i],
                sd_grid[(j + 1) * nph + (i + 1)],
                sd_grid[j * nph + (i + 1)],
            ];
            if sds.iter().all(|&s| s < 0.0) {
                continue;
            }
            if sds.iter().all(|&s| s >= 0.0) {
                let d0 = unit_dir(th0, ph0);
                let d1 = unit_dir(th1, ph0);
                let d2 = unit_dir(th1, ph1);
                let d3 = unit_dir(th0, ph1);
                push_quad(
                    &mut mesh,
                    center + d0 * r_out,
                    center + d1 * r_out,
                    center + d2 * r_out,
                    center + d3 * r_out,
                    d0,
                    d1,
                    d2,
                    d3,
                );
                push_quad(
                    &mut mesh,
                    center + d0 * r_inner,
                    center + d3 * r_inner,
                    center + d2 * r_inner,
                    center + d1 * r_inner,
                    -d0,
                    -d3,
                    -d2,
                    -d1,
                );
                continue;
            }
            let mut poly: Vec<(f32, f32)> = Vec::with_capacity(6);
            let mut exits: Vec<(f32, f32)> = Vec::with_capacity(2);
            let mut entries: Vec<(f32, f32)> = Vec::with_capacity(2);
            for k in 0..4 {
                let kn = (k + 1) % 4;
                let s0 = sds[k];
                let s1 = sds[kn];
                if s0 >= 0.0 {
                    poly.push(corners[k]);
                }
                if (s0 >= 0.0) != (s1 >= 0.0) {
                    let denom = s0 - s1;
                    let frac = if denom.abs() > 1e-6 {
                        (s0 / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    let p = (
                        corners[k].0 + (corners[kn].0 - corners[k].0) * frac,
                        corners[k].1 + (corners[kn].1 - corners[k].1) * frac,
                    );
                    poly.push(p);
                    if s0 >= 0.0 {
                        exits.push(p);
                    } else {
                        entries.push(p);
                    }
                }
            }
            if poly.len() >= 3 {
                let d0 = unit_dir(poly[0].0, poly[0].1);
                let o0 = center + d0 * r_out;
                let i0 = center + d0 * r_inner;
                for m in 1..(poly.len() - 1) {
                    let da = unit_dir(poly[m].0, poly[m].1);
                    let db = unit_dir(poly[m + 1].0, poly[m + 1].1);
                    push_tri(&mut mesh, o0, center + da * r_out, center + db * r_out, d0, da, db);
                    push_tri(&mut mesh, i0, center + db * r_inner, center + da * r_inner, -d0, -db, -da);
                }
            }
            for p_idx in 0..exits.len().min(entries.len()) {
                let a = exits[p_idx];
                let b = entries[p_idx];
                let da = unit_dir(a.0, a.1);
                let db = unit_dir(b.0, b.1);
                let a_out = center + da * r_out;
                let b_out = center + db * r_out;
                let a_in = center + da * r_inner;
                let b_in = center + db * r_inner;
                let n_bore = (b_in - a_in).cross(a_out - a_in).normalize_or_zero();
                push_quad(&mut mesh, a_in, b_in, b_out, a_out, n_bore, n_bore, n_bore, n_bore);
                mesh.edge_positions.extend_from_slice(&[
                    a_out.to_array(),
                    b_out.to_array(),
                    a_in.to_array(),
                    b_in.to_array(),
                ]);
            }
        }
    }
    mesh
}

/// 生成中心在原点的长方体（附带 12 条黑色硬边）
fn make_box(sx: f32, sy: f32, sz: f32) -> CadMesh {
    let mut mesh = CadMesh::default();
    let hx = sx * 0.5;
    let hy = sy * 0.5;
    let hz = sz * 0.5;
    let c = [
        Vec3::new(-hx, -hy, -hz),
        Vec3::new(hx, -hy, -hz),
        Vec3::new(hx, hy, -hz),
        Vec3::new(-hx, hy, -hz),
        Vec3::new(-hx, -hy, hz),
        Vec3::new(hx, -hy, hz),
        Vec3::new(hx, hy, hz),
        Vec3::new(-hx, hy, hz),
    ];
    let faces = [
        ([0, 3, 2, 1], -Vec3::Z),
        ([4, 5, 6, 7], Vec3::Z),
        ([0, 1, 5, 4], -Vec3::Y),
        ([2, 3, 7, 6], Vec3::Y),
        ([0, 4, 7, 3], -Vec3::X),
        ([1, 2, 6, 5], Vec3::X),
    ];
    for (idx, n) in faces {
        push_quad(
            &mut mesh, c[idx[0]], c[idx[1]], c[idx[2]], c[idx[3]], n, n, n, n,
        );
    }
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, b) in edges {
        mesh.edge_positions
            .extend_from_slice(&[c[a].to_array(), c[b].to_array()]);
    }
    mesh
}

/// 生成球形/碟形/球冠形封头回转壳体（支持极点轴向通孔与非极点径向开孔）
#[allow(clippy::too_many_arguments)]
fn make_spherical_dished_head(
    head_kind: SphericalHeadKind,
    r_inner: f32,
    thk: f32,
    dome_h: f32,
    straight_h: f32,
    flipped: bool,
    u_segs: usize,
    v_segs: usize,
    polar_hole_r: f32,
    radial_openings: &[ShellOpening],
) -> CadMesh {
    let v_segs = scale_meridional_segs(v_segs);
    let r_out = r_inner + thk;
    let h = dome_h.max(r_out * 0.14);
    let total_h = h + straight_h;
    let has_hole = polar_hole_r > 2.0;
    let hr = if has_hole { polar_hole_r.min(r_inner * 0.82) } else { 0.0 };

    let build_profile = |rad: f32, h_dome: f32, min_r: f32| -> Vec<(f32, f32)> {
        let mut prof: Vec<(f32, f32)> = Vec::with_capacity(v_segs + 4);
        prof.push((rad, 0.0));
        if straight_h > 0.5 {
            prof.push((rad, straight_h));
        }
        for j in 1..=v_segs {
            let t = j as f32 / v_segs as f32;
            let (r, z_dome) = match head_kind {
                SphericalHeadKind::Hemispherical => {
                    let phi = t * std::f32::consts::FRAC_PI_2;
                    (rad * phi.cos(), h_dome * phi.sin())
                }
                SphericalHeadKind::Torispherical => {
                    let phi = t * std::f32::consts::FRAC_PI_2;
                    let r = rad * phi.cos().powf(0.88);
                    let z = h_dome * phi.sin().powf(0.82);
                    (r, z)
                }
                SphericalHeadKind::SphericalCap => {
                    let r_cap = (rad * rad + h_dome * h_dome) / (2.0 * h_dome.max(1.0));
                    let max_alpha = (rad / r_cap).clamp(0.05, 1.0).asin();
                    let alpha = (1.0 - t) * max_alpha;
                    let r = r_cap * alpha.sin();
                    let z = h_dome - (r_cap - r_cap * alpha.cos());
                    (r, z)
                }
            };
            let z_cur = straight_h + z_dome;
            if min_r > 0.0 && r < min_r {
                if let Some(&(rp, zp)) = prof.last() {
                    let denom = (rp - r).abs();
                    let frac = if denom > 1e-5 {
                        ((rp - min_r) / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    prof.push((min_r, zp + (z_cur - zp) * frac));
                }
                break;
            }
            prof.push((r, z_cur));
        }
        prof
    };

    let outer_profile = build_profile(r_out, h, hr);
    let h_in = (h - thk).max(r_inner * 0.12);
    let inner_profile = build_profile(r_inner, h_in, hr);
    build_revolved_shell_with_openings(
        &outer_profile,
        &inner_profile,
        total_h,
        flipped,
        u_segs,
        hr,
        radial_openings,
    )
}

/// 生成金属波纹膨胀节回转网格（两端直管 + 多波正弦波纹）
fn make_expansion_joint_mesh(
    r_in: f32,
    thk: f32,
    total_len: f32,
    wave_count: u32,
    wave_height: f32,
    wave_pitch: f32,
    u_segs: usize,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let r_out = r_in + thk;
    let bellows_len = (wave_count as f32 * wave_pitch).min(total_len * 0.82);
    let end_stub = ((total_len - bellows_len) * 0.5).max(15.0);

    let stub_a = make_hollow_frustum(r_in, r_out, r_in, r_out, 0.0, end_stub, u_segs, true);
    let stub_b = make_hollow_frustum(
        r_in,
        r_out,
        r_in,
        r_out,
        total_len - end_stub,
        total_len,
        u_segs,
        true,
    );
    mesh.append_transformed(&stub_a, Mat4::IDENTITY);
    mesh.append_transformed(&stub_b, Mat4::IDENTITY);

    let u_segs = scale_radial_segs(u_segs);
    let steps_per_wave = 16usize;
    let steps = (wave_count as usize * steps_per_wave).clamp(16, 256);
    let mut profile: Vec<(f32, f32)> = Vec::with_capacity(steps + 1);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let z = end_stub + t * bellows_len;
        let wave_phase = t * wave_count as f32 * TAU;
        let r = r_out + wave_height * 0.5 * (1.0 - wave_phase.cos());
        profile.push((r, z));
    }
    let mut prof_normals: Vec<(f32, f32)> = Vec::with_capacity(profile.len());
    for j in 0..profile.len() {
        let (r_prev, z_prev) = profile[j.saturating_sub(1)];
        let (r_next, z_next) = profile[(j + 1).min(profile.len().saturating_sub(1))];
        let dr = r_next - r_prev;
        let dz = z_next - z_prev;
        let len = dz.hypot(dr).max(1e-6);
        prof_normals.push((dz / len, -dr / len));
    }
    for j in 0..(profile.len().saturating_sub(1)) {
        let (r0, z0) = profile[j];
        let (r1, z1) = profile[j + 1];
        let (nr0, nz0) = prof_normals[j];
        let (nr1, nz1) = prof_normals[j + 1];
        let is_crest = j % steps_per_wave == steps_per_wave / 2;
        for i in 0..u_segs {
            let a0 = (i as f32 / u_segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let p00 = Vec3::new(r0 * c0, r0 * s0, z0);
            let p01 = Vec3::new(r0 * c1, r0 * s1, z0);
            let p11 = Vec3::new(r1 * c1, r1 * s1, z1);
            let p10 = Vec3::new(r1 * c0, r1 * s0, z1);
            let n00 = Vec3::new(nr0 * c0, nr0 * s0, nz0).normalize_or_zero();
            let n01 = Vec3::new(nr0 * c1, nr0 * s1, nz0).normalize_or_zero();
            let n11 = Vec3::new(nr1 * c1, nr1 * s1, nz1).normalize_or_zero();
            let n10 = Vec3::new(nr1 * c0, nr1 * s0, nz1).normalize_or_zero();
            push_quad(&mut mesh, p00, p01, p11, p10, n00, n01, n11, n10);
            if is_crest {
                mesh.edge_positions
                    .extend_from_slice(&[p00.to_array(), p01.to_array()]);
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets::{preset_3e_128_kettle_exchanger, preset_u_tube_exchanger};

    /// SEC-17 回归：任意偶数孔数下，所有螺栓孔必须避开主正交轴（0/90/180/270°）。
    ///
    /// 本测试为 BUG-3（`n = 4p+2` 时旧公式 `θ₀ = 180°/n` 精确命中 90°/270°）的防回归门禁。
    #[test]
    fn sec17_bolt_holes_never_land_on_orthogonal_axes() {
        for n in (2..=64u32).step_by(2) {
            for m in 0..n {
                let phi = bolt_hole_angle_deg(n, m);
                // 归一化到 [0, 360)
                let phi = phi.rem_euclid(360.0);
                for axis in [0.0, 90.0, 180.0, 270.0] {
                    let delta = (phi - axis).abs().min(360.0 - (phi - axis).abs());
                    assert!(
                        delta >= 1.0,
                        "SEC-17 违例：n={n} 第 {m} 孔 φ={phi:.3}° 距正交轴 {axis}° 仅 {delta:.3}°"
                    );
                }
            }
        }
    }

    /// SEC-17：`n = 4p+2`（6/10/14/18…）必须采用 `90°/n` 而非 `180°/n`。
    #[test]
    fn sec17_offset_deg_matches_number_theory_solution() {
        // n = 4p：沿用 180°/n
        for n in [4u32, 8, 12, 16, 20, 24, 32, 48] {
            let expected = 180.0 / f64::from(n);
            assert!(
                (bolt_hole_straddle_offset_deg(n) - expected).abs() < 1e-12,
                "n={n} 期望 θ₀*={expected}°"
            );
        }
        // n = 4p+2：必须改用 90°/n
        for n in [6u32, 10, 14, 18, 22, 26, 30] {
            let expected = 90.0 / f64::from(n);
            assert!(
                (bolt_hole_straddle_offset_deg(n) - expected).abs() < 1e-12,
                "n={n} 期望 θ₀*={expected}°（旧公式 180°/n 会命中正交轴）"
            );
        }
        // 奇孔数不适用跨中规范，退化为 0
        for n in [3u32, 5, 7, 9, 11] {
            assert_eq!(bolt_hole_straddle_offset_deg(n), 0.0, "奇孔数 n={n} 应返回 0");
        }
    }

    /// SEC-17 实盘验算：`n = 6` 与 `n = 10` 的孔位集合与最小角裕度。
    #[test]
    fn sec17_known_hole_sets_for_n6_and_n10() {
        let holes6: Vec<f64> = (0..6).map(|m| bolt_hole_angle_deg(6, m)).collect();
        for expect in [15.0, 75.0, 135.0, 195.0, 255.0, 315.0] {
            assert!(
                holes6.iter().any(|h| (h - expect).abs() < 1e-9),
                "n=6 孔位应含 {expect}°，实际 {holes6:?}"
            );
        }
        assert!((holes6.iter().map(|h| h.rem_euclid(90.0)).fold(90.0, f64::min) - 15.0).abs() < 1e-9);

        let holes10: Vec<f64> = (0..10).map(|m| bolt_hole_angle_deg(10, m)).collect();
        for expect in [9.0, 45.0, 81.0, 117.0, 153.0, 189.0, 225.0, 261.0, 297.0, 333.0] {
            assert!(
                holes10.iter().any(|h| (h - expect).abs() < 1e-9),
                "n=10 孔位应含 {expect}°，实际 {holes10:?}"
            );
        }
    }

    /// SEC-17 退化输入：`n < 2` 不得产生 NaN/inf。
    #[test]
    fn sec17_degenerate_inputs_stay_finite() {
        for n in [0u32, 1] {
            assert!(bolt_hole_straddle_offset_deg(n).is_finite());
            for m in 0..4 {
                assert!(bolt_hole_angle_deg(n, m).is_finite());
            }
        }
    }

    /// SEC-17：3D 设备法兰与管法兰螺栓孔数在实盘预置中必须全部通过跨中约束。
    #[test]
    fn sec17_preset_flange_bolt_counts_all_compliant() {
        for doc in [
            preset_3e_128_kettle_exchanger(),
            preset_u_tube_exchanger(),
        ] {
            let mut checked = 0usize;
            for ap in &doc.assemblies {
                for mc in &ap.main_chain {
                    let count = match &mc.kind {
                        MainComponentKind::EquipmentFlange { bolt_count, .. } => Some(*bolt_count),
                        _ => None,
                    };
                    if let Some(raw) = count {
                        let n = raw.clamp(8, 48);
                        for m in 0..n {
                            let phi = bolt_hole_angle_deg(n, m).rem_euclid(360.0);
                            for axis in [0.0, 90.0, 180.0, 270.0] {
                                let d = (phi - axis).abs().min(360.0 - (phi - axis).abs());
                                assert!(d >= 1.0, "预置法兰 n={n} 第 {m} 孔距主轴 {axis}° 仅 {d:.3}°");
                            }
                        }
                        checked += 1;
                    }
                }
            }
            assert!(checked > 0, "预置工程应至少包含一个设备法兰");
        }
    }

    #[test]
    fn evaluate_3e_128_builds_parts_and_instanced_tubes() {
        let doc = preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        assert!(scene.revision > 0);
        assert!(scene.parts.len() >= 25);
        assert!(scene.summary.instance_count >= 400);
        assert!(scene.summary.dry_weight_kg > 5000.0);
        assert!(scene.total_aabb.is_valid());
        assert!(scene
            .instanced_batches
            .iter()
            .all(|b| b.bundle_pull_offset_mm.length() > 1000.0));
        // 换热管模板网格必须为空心管（无端盖圆心点，且同时包含内壁与外壁顶点）
        for batch in &scene.instanced_batches {
            let mut has_inner = false;
            let mut has_outer = false;
            for v in &batch.unit_mesh.vertices {
                let r = (v.position[0] * v.position[0] + v.position[1] * v.position[1]).sqrt();
                assert!(r > 0.4, "空心换热管不应出现实心端盖中心顶点，实际 r={r}");
                if r < 0.95 {
                    has_inner = true;
                } else {
                    has_outer = true;
                }
            }
            assert!(has_inner && has_outer, "换热管模板应同时具备内壁与外壁");
        }
    }

    #[test]
    fn evaluate_u_tube_exchanger_builds_bends_baffles_and_tie_rods() {
        let doc = preset_u_tube_exchanger();
        let scene = evaluate_document(&doc);
        assert!(scene.summary.instance_count >= 300);
        assert_eq!(scene.summary.instance_count % 2, 0);
        assert!(scene.summary.triangle_count > 10_000);
        assert!(scene.total_aabb.is_valid());
    }

    #[test]
    fn stress_tube_bundle_reaches_high_density_without_16mm_clamp() {
        let mut doc = preset_3e_128_kettle_exchanger();
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                for att in &mut mc.attachments {
                    if let AttachmentKind::TubeBundle {
                        tube_od_mm,
                        pitch_mm,
                        ..
                    } = &mut att.kind
                    {
                        *tube_od_mm = 7.0;
                        *pitch_mm = 8.4;
                    }
                }
            }
        }
        let scene = evaluate_document(&doc);
        assert!(scene.summary.instance_count >= 15_000);
    }

    #[test]
    fn evaluate_batch3_standard_parts_builds_valid_meshes_and_weights() {
        let mut doc = preset_3e_128_kettle_exchanger();
        let ap = &mut doc.assemblies[0];
        ap.main_chain.push(MainComponent {
            id: 9001,
            name: "碟形封头1".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::SphericalDishedHead {
                head_kind: SphericalHeadKind::Torispherical,
                inner_diameter_mm: 1600.0,
                thickness_mm: 14.0,
                crown_radius_mm: 1440.0,
                knuckle_radius_mm: 160.0,
                straight_flange_mm: 40.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            },
            visual: PartVisual::default(),
            mfg: Default::default(),
            attachments: vec![],
        });
        ap.main_chain.push(MainComponent {
            id: 9002,
            name: "波纹膨胀节1".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: MainComponentKind::ExpansionJoint {
                inner_diameter_mm: 1600.0,
                thickness_mm: 10.0,
                length_mm: 650.0,
                wave_count: 4,
                wave_height_mm: 55.0,
                wave_pitch_mm: 70.0,
                ply_count: 2,
                standard: "GB/T 16749-2018".to_string(),
            },
            visual: PartVisual::default(),
            mfg: Default::default(),
            attachments: vec![
                Attachment {
                    id: 9003,
                    name: "C型支腿1".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::SupportLeg {
                        leg_type: LegType::TypeC,
                        count: 4,
                        leg_height_mm: 1200.0,
                        section_size_mm: 140.0,
                        axial_offset_mm: 100.0,
                        start_angle_deg: 45.0,
                        has_repad: true,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9004,
                    name: "轴耳1".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::LiftingLug {
                        lug_kind: LiftingLugKind::TrunnionShaft,
                        count: 2,
                        rated_load_ton: 15.0,
                        axial_offset_mm: 300.0,
                        start_angle_deg: 90.0,
                        projection_mm: 240.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9005,
                    name: "SG1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::SightGlass {
                        glass_kind: SightGlassKind::Oblong,
                        dn_mm: 100.0,
                        slot_length_mm: 320.0,
                        projection_mm: 980.0,
                        axial_offset_mm: 220.0,
                        angle_deg: 90.0,
                        pn_mpa: 1.6,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9006,
                    name: "塔盘组1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::TowerInternal {
                        internal_kind: TowerInternalKind::SieveTray,
                        axial_start_mm: 120.0,
                        layer_count: 4,
                        tray_spacing_mm: 450.0,
                        layer_thickness_mm: 20.0,
                        diameter_mm: 1560.0,
                        tray_start_no: 1,
                        tray_no_step: 1,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
            ],
        });
        let scene = evaluate_document(&doc);
        for id in [9001, 9002, 9003, 9004, 9005, 9006] {
            let props = scene.props_by_id.get(&id);
            assert!(props.is_some_and(|p| p.weight_kg > 1.0));
        }
    }

    #[test]
    fn evaluate_batch4_common_attachments_builds_valid_meshes_and_weights() {
        let mut doc = preset_3e_128_kettle_exchanger();
        let ap = &mut doc.assemblies[0];
        if let Some(mc) = ap.main_chain.first_mut() {
            mc.attachments.extend([
                Attachment {
                    id: 9101,
                    name: "铭牌与接地1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::NameplateAndGround {
                        axial_offset_mm: 500.0,
                        angle_deg: 90.0,
                        insulation_thickness_mm: 80.0,
                        has_ground_lug: true,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9102,
                    name: "LG1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::LevelGauge {
                        dn_mm: 25.0,
                        center_distance_mm: 1200.0,
                        projection_mm: 950.0,
                        axial_offset_mm: 300.0,
                        angle_deg: 90.0,
                        pn_mpa: 1.6,
                        is_magnetic: true,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9103,
                    name: "H1".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Handhole {
                        dn_mm: 200.0,
                        projection_mm: 920.0,
                        axial_offset_mm: 700.0,
                        angle_deg: 0.0,
                        pn_mpa: 1.6,
                        is_quick_open: true,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9104,
                    name: "保温支承圈1".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::InsulationSupportRing {
                        axial_start_mm: 300.0,
                        ring_count: 3,
                        ring_spacing_mm: 1200.0,
                        ring_width_mm: 80.0,
                        ring_thickness_mm: 6.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9105,
                    name: "防冲板1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::InternalBaffleOrPipe {
                        baffle_kind: InternalBaffleKind::ImpingementPlate,
                        axial_offset_mm: 600.0,
                        angle_deg: 0.0,
                        size_mm: 240.0,
                        thickness_mm: 8.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9106,
                    name: "支承式支座1".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::BracketSupport {
                        count: 4,
                        support_height_mm: 550.0,
                        base_width_mm: 240.0,
                        axial_offset_mm: 200.0,
                        start_angle_deg: 45.0,
                        has_repad: true,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
            ]);
        }
        let scene = evaluate_document(&doc);
        for id in [9101, 9102, 9103, 9104, 9105, 9106] {
            let props = scene.props_by_id.get(&id);
            assert!(props.is_some_and(|p| p.weight_kg > 1.0));
        }
    }

    #[test]
    fn evaluate_batch5_process_attachments_builds_valid_meshes_and_weights() {
        let mut doc = preset_3e_128_kettle_exchanger();
        let ap = &mut doc.assemblies[0];
        if let Some(mc) = ap.main_chain.first_mut() {
            mc.attachments.extend([
                Attachment {
                    id: 9201,
                    name: "PSV1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::SafetyReliefDevice {
                        device_kind: SafetyReliefKind::ValveAndDisc,
                        dn_mm: 50.0,
                        set_pressure_mpa: 1.65,
                        projection_mm: 980.0,
                        axial_offset_mm: 450.0,
                        angle_deg: 0.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9202,
                    name: "外半管盘管1".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::ExternalJacketOrCoil {
                        jacket_kind: JacketKind::HalfPipeCoil,
                        axial_start_mm: 200.0,
                        jacket_length_mm: 1800.0,
                        gap_or_pipe_dn_mm: 80.0,
                        wall_thickness_mm: 6.0,
                        coil_pitch_mm: 160.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9203,
                    name: "顶置搅拌器1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::AgitatorAssembly {
                        shaft_diameter_mm: 65.0,
                        shaft_length_mm: 2200.0,
                        impeller_diameter_mm: 760.0,
                        impeller_stages: 2,
                        motor_power_kw: 11.0,
                        axial_mount_mm: 2600.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9204,
                    name: "BV1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::BreatherAndArrestor {
                        dn_mm: 150.0,
                        projection_mm: 960.0,
                        axial_offset_mm: 800.0,
                        angle_deg: 0.0,
                        has_flame_arrestor: true,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9205,
                    name: "牺牲阳极组1".to_string(),
                    material: "Al-Zn-In".to_string(),
                    density_kg_m3: 2750.0,
                    kind: AttachmentKind::CathodicAnode {
                        count: 6,
                        anode_length_mm: 500.0,
                        unit_weight_kg: 16.0,
                        axial_start_mm: 300.0,
                        axial_spacing_mm: 400.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: 9206,
                    name: "DR1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::DrainAndVentSet {
                        dn_mm: 40.0,
                        projection_mm: 940.0,
                        axial_offset_mm: 550.0,
                        angle_deg: 180.0,
                        pn_mpa: 1.6,
                        has_siphon_or_elbow: true,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
            ]);
        }
        let scene = evaluate_document(&doc);
        for id in [9201, 9202, 9203, 9204, 9205, 9206] {
            let props = scene.props_by_id.get(&id);
            assert!(props.is_some_and(|p| p.weight_kg > 1.0));
        }
    }

    #[test]
    fn evaluate_y101_spray_tower_builds_saddle_nozzle_elbow_and_realistic_weights() {
        let doc = pv_model::presets::preset_y101_spray_tower();
        let scene = evaluate_document(&doc);
        assert!(scene.parts.len() >= 25);
        // 验证总高 30m 塔器标杆模型重量在合理工程区间（本体 22801.61 + 盘梯 2095.69 + 平台 1817.86 ≈ 26715 kg）
        assert!(scene.summary.dry_weight_kg > 20_000.0 && scene.summary.dry_weight_kg < 32_000.0);
        // 验证大口径烟气进口 N2 (DN1800, 270° 沿 -Y, 外伸 1680mm) 采用马鞍口相贯线后不会穿透到塔内中心轴
        let n2 = scene.parts.iter().find(|p| p.name.starts_with("N2"));
        assert!(n2.is_some());
        if let Some(part) = n2 {
            assert!(
                part.aabb.min[1] < -1600.0 && part.aabb.max[1] < -200.0,
                "N2 aabb_y=({}, {})",
                part.aabb.min[1],
                part.aabb.max[1]
            );
        }
        // 验证盘梯与平台算重校准（盘梯对标 Y-101-02 ~2096 kg，平台含中间休息平台 + EL14720 主操作平台）
        let stair_wt: f64 = scene
            .parts
            .iter()
            .filter(|p| p.type_label == "螺旋盘梯")
            .map(|p| p.props.weight_kg)
            .sum();
        assert!(stair_wt > 1800.0 && stair_wt < 2400.0, "spiral stair weight={stair_wt}");
        let plat_wt: f64 = scene
            .parts
            .iter()
            .filter(|p| p.type_label == "塔器平台")
            .map(|p| p.props.weight_kg)
            .sum();
        assert!(plat_wt > 1200.0 && plat_wt < 3200.0, "platform weight={plat_wt}");
    }

    #[test]
    fn head_axial_nozzles_connect_without_floating_gap() {
        // 1. V-1101 预设的底/顶椭圆封头中心接管均须与母封头相交连接，不得悬空
        let v1101 = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&v1101);
        let bot_head = scene.parts.iter().find(|p| p.name == "下椭圆封头");
        let n3 = scene.parts.iter().find(|p| p.name == "N3(出料)");
        let top_head = scene.parts.iter().find(|p| p.name == "上椭圆封头");
        let n1 = scene.parts.iter().find(|p| p.name == "N1(进料)");
        assert!(bot_head.is_some() && n3.is_some() && top_head.is_some() && n1.is_some());
        if let (Some(bh), Some(p_n3), Some(th), Some(p_n1)) = (bot_head, n3, top_head, n1) {
            assert!(
                p_n3.aabb.max[2] >= bh.aabb.min[2] && p_n3.aabb.min[2] < bh.aabb.min[2],
                "下封头管口应从封头底向 -Z 伸出并与封头贴合：head={:?}, n3={:?}",
                bh.aabb,
                p_n3.aabb
            );
            assert!(
                p_n1.aabb.min[2] <= th.aabb.max[2] && p_n1.aabb.max[2] > th.aabb.max[2],
                "上封头管口应从封头顶向 +Z 伸出并与封头贴合：head={:?}, n1={:?}",
                th.aabb,
                p_n1.aabb
            );
        }

        // 2. 碟形封头（含 flipped=true/false）极轴中心接管贴合与方向校验
        let doc = PvDocument {
            schema_version: 1,
            title: "DISHED-HEAD-NOZ.pvdoc".to_string(),
            dirty: false,
            work_mode: pv_model::WorkMode::Design,
            meta: pv_model::ProjectMeta::default(),
            lining: pv_model::LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![
                    MainComponent {
                        id: 2,
                        name: "下碟形封头".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: MainComponentKind::SphericalDishedHead {
                            head_kind: SphericalHeadKind::Torispherical,
                            inner_diameter_mm: 1200.0,
                            thickness_mm: 14.0,
                            crown_radius_mm: 1080.0,
                            knuckle_radius_mm: 120.0,
                            straight_flange_mm: 40.0,
                            flipped: true,
                            standard: "GB/T 25198-2023".to_string(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                        attachments: vec![Attachment {
                            id: 3,
                            name: "ND_BOT".to_string(),
                            material: "S30408".to_string(),
                            density_kg_m3: 7930.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 100.0,
                                projection_mm: 480.0,
                                wall_thickness_mm: 6.0,
                                axial_offset_mm: 0.0,
                                angle_deg: 180.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                flange_spec: Default::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        }],
                    },
                    MainComponent {
                        id: 4,
                        name: "上碟形封头".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: MainComponentKind::SphericalDishedHead {
                            head_kind: SphericalHeadKind::Torispherical,
                            inner_diameter_mm: 1200.0,
                            thickness_mm: 14.0,
                            crown_radius_mm: 1080.0,
                            knuckle_radius_mm: 120.0,
                            straight_flange_mm: 40.0,
                            flipped: false,
                            standard: "GB/T 25198-2023".to_string(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                        attachments: vec![Attachment {
                            id: 5,
                            name: "ND_TOP".to_string(),
                            material: "S30408".to_string(),
                            density_kg_m3: 7930.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 100.0,
                                projection_mm: 480.0,
                                wall_thickness_mm: 6.0,
                                axial_offset_mm: 0.0,
                                angle_deg: 0.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                flange_spec: Default::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        }],
                    },
                ],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 20,
        };
        let scene2 = evaluate_document(&doc);
        let db = scene2.parts.iter().find(|p| p.name == "下碟形封头");
        let nd_bot = scene2.parts.iter().find(|p| p.name == "ND_BOT");
        let dt = scene2.parts.iter().find(|p| p.name == "上碟形封头");
        let nd_top = scene2.parts.iter().find(|p| p.name == "ND_TOP");
        assert!(db.is_some() && nd_bot.is_some() && dt.is_some() && nd_top.is_some());
        if let (Some(h_b), Some(n_b), Some(h_t), Some(n_t)) = (db, nd_bot, dt, nd_top) {
            assert!(n_b.aabb.max[2] >= h_b.aabb.min[2] && n_b.aabb.min[2] < h_b.aabb.min[2]);
            assert!(n_t.aabb.min[2] <= h_t.aabb.max[2] && n_t.aabb.max[2] > h_t.aabb.max[2]);
        }
    }

    #[test]
    fn cone_radial_nozzle_interpolates_local_radius() {
        let doc = PvDocument {
            schema_version: 1,
            title: "CONE-NOZ.pvdoc".to_string(),
            dirty: false,
            work_mode: pv_model::WorkMode::Design,
            meta: pv_model::ProjectMeta::default(),
            lining: pv_model::LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "锥壳1".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cone {
                        d1_mm: 2000.0,
                        d2_mm: 1000.0,
                        thickness_mm: 12.0,
                        length_mm: 1000.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![Attachment {
                        id: 3,
                        name: "NC_SMALL".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 100.0,
                            projection_mm: 750.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 900.0,
                            angle_deg: 0.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    }],
                }],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 20,
        };
        let scene = evaluate_document(&doc);
        let noz = scene.parts.iter().find(|p| p.name == "NC_SMALL");
        assert!(noz.is_some());
        if let Some(p) = noz {
            // t=0.9 时局部内半径 r=550mm，起点 start_r=467.5mm，绝不能从大端 r=850mm 开始悬空
            assert!(
                p.aabb.min[0] < 550.0 && p.aabb.max[0] > 700.0,
                "锥壳小端接管起点应小于局部内半径 550mm，实际 aabb={:?}",
                p.aabb
            );
        }
    }

    #[test]
    fn pick_ray_multi_clip_filters_positive_inverted_and_combined_planes() {
        let doc = preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let center = scene.total_aabb.center();
        // 避开 C1 人孔（DN450）打孔通孔区域，将测试射线偏移至完整的筒体实体壁段
        let test_x = center.x + 400.0;
        let ray_origin = Vec3::new(test_x, scene.total_aabb.min[1] - 2000.0, center.z);
        let ray_dir = Vec3::Y;

        // 1. 无剖切：命中前壁（Y 小于中心）
        let hit_unclipped = pick_ray_multi_clip(&scene, ray_origin, ray_dir, 0.0, 0.0, [None; 3]);
        assert!(hit_unclipped.is_some());
        let front_y = hit_unclipped.map_or(0.0, |h| h.point_mm.y);
        assert!(front_y < center.y, "front_y={} center.y={}", front_y, center.y);

        // 2. 反向 Y 剖切（剔除 Y < center.y）：跳过前壁，穿透命中后壁（Y >= center.y）
        let hit_inv_y = pick_ray_multi_clip(
            &scene,
            ray_origin,
            ray_dir,
            0.0,
            0.0,
            [None, Some((center.y, true)), None],
        );
        assert!(hit_inv_y.is_some());
        let back_y = hit_inv_y.map_or(0.0, |h| h.point_mm.y);
        assert!(back_y >= center.y - 1e-3);

        // 3. 正向 X + 反向 Y 联合剖切（额外剔除 X > test_x - 10.0）：整条射线落入裁剪区，命中为空
        let hit_combined = pick_ray_multi_clip(
            &scene,
            ray_origin,
            ray_dir,
            0.0,
            0.0,
            [Some((test_x - 10.0, false)), Some((center.y, true)), None],
        );
        assert!(hit_combined.is_none());
    }

    #[test]
    fn perforated_flange_ring_punches_real_through_holes_at_sec17_angles() {
        let r_in = 100.0_f32;
        let r_out = 180.0_f32;
        let bcd_r = 145.0_f32;
        let hole_r = 11.0_f32;
        let n_bolts = 8_u32;
        let mesh = make_perforated_flange_ring(r_in, r_out, 0.0, 24.0, bcd_r, hole_r, n_bolts, true);
        assert!(!mesh.vertices.is_empty());
        assert!(!mesh.indices.is_empty());
        assert!(!mesh.edge_positions.is_empty());

        // 每个 SEC-17 螺栓孔内部严禁有任何顶点侵入，且每个孔壁上都必须存在多组柱面顶点
        for bi in 0..n_bolts {
            let ang = bolt_hole_angle_deg(n_bolts, bi).to_radians() as f32;
            let cx = bcd_r * ang.cos();
            let cy = bcd_r * ang.sin();
            let mut bore_verts = 0usize;
            for v in &mesh.vertices {
                let dx = v.position[0] - cx;
                let dy = v.position[1] - cy;
                let dist = dx.hypot(dy);
                assert!(
                    dist >= hole_r - 0.15,
                    "法兰孔 {bi} 内部出现侵入顶点：dist={dist:.3} < hole_r={hole_r}"
                );
                if (dist - hole_r).abs() < 0.25 {
                    bore_verts += 1;
                }
            }
            assert!(
                bore_verts >= 24,
                "法兰孔 {bi} 缺少完整通孔内壁顶点，实际仅 {bore_verts} 个"
            );
        }
    }

    #[test]
    fn equipment_and_nozzle_flanges_show_real_bolt_holes() {
        let doc = preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let eq_flange = scene.parts.iter().find(|p| p.type_label == "设备法兰");
        let noz_flange = scene.parts.iter().find(|p| p.type_label == "接管法兰");
        assert!(eq_flange.is_some(), "3E-128 应包含设备法兰");
        assert!(noz_flange.is_some(), "3E-128 应包含接管法兰");
        if let Some(ef) = eq_flange {
            // 带孔设备法兰比旧实心环（约 384 三角面）具有更丰富的通孔网格与孔口硬边
            assert!(
                ef.mesh.indices.len() / 3 >= 800,
                "设备法兰三角面过少，疑似未生成通孔网格：{}",
                ef.mesh.indices.len() / 3
            );
        }
        if let Some(nf) = noz_flange {
            assert!(
                nf.mesh.indices.len() / 3 >= 400,
                "接管法兰三角面过少，疑似未生成通孔网格：{}",
                nf.mesh.indices.len() / 3
            );
        }
    }

    #[test]
    fn cylinder_shell_cuts_real_through_openings_for_radial_nozzles() {
        let openings = vec![ShellOpening {
            angle_rad: 0.0,
            axial_z: 1000.0,
            hole_r: 150.0,
            eccentricity: 0.0,
            tilt_rad: 0.0,
        }];
        let mesh = make_hollow_frustum_with_openings(
            600.0, 620.0, 600.0, 620.0, 0.0, 2000.0, 48, true, &openings,
        );
        assert!(!mesh.vertices.is_empty());
        let mut bore_rim_verts = 0usize;
        for vert in &mesh.vertices {
            let p = vert.position;
            if p[0] > 300.0 {
                let dist = p[1].hypot(p[2] - 1000.0);
                assert!(
                    dist >= 149.0,
                    "筒体径向接管开孔内部出现残留顶点：dist={dist:.2} < 150.0"
                );
                if (dist - 150.0).abs() < 3.0 {
                    bore_rim_verts += 1;
                }
            }
        }
        assert!(
            bore_rim_verts >= 32,
            "筒体开孔边缘缺少孔壁厚度顶点，实际仅 {bore_rim_verts} 个"
        );
    }

    #[test]
    fn elliptical_head_cuts_real_polar_opening_for_axial_nozzle() {
        let hole_r = 125.0;
        let mesh = make_elliptical_head(600.0, 16.0, 40.0, false, 48, 16, hole_r, &[]);
        assert!(!mesh.vertices.is_empty());
        let mut rim_verts = 0usize;
        for vert in &mesh.vertices {
            let p = vert.position;
            let r = p[0].hypot(p[1]);
            assert!(
                r >= hole_r - 0.5,
                "椭圆封头极点开孔内部出现残留顶点：r={r:.2} < {hole_r}"
            );
            if (r - hole_r).abs() < 0.5 {
                rim_verts += 1;
            }
        }
        assert!(
            rim_verts >= 96,
            "椭圆封头极点开孔缺少完整内孔壁顶点，实际仅 {rim_verts} 个"
        );
    }

    #[test]
    fn sphere_shell_cuts_real_polar_and_radial_openings() {
        let r_in = 1500.0f32;
        let thk = 24.0f32;
        let center = Vec3::new(0.0, 0.0, r_in + thk);
        let openings = vec![
            SphereOpening {
                origin: center,
                dir: Vec3::Z,
                hole_r: 200.0,
            },
            SphereOpening {
                origin: center,
                dir: Vec3::X,
                hole_r: 180.0,
            },
        ];
        let mesh = make_uv_sphere_with_openings(r_in, thk, center, 40, 24, &openings);
        assert!(!mesh.vertices.is_empty());
        for vert in &mesh.vertices {
            let p = vert.position;
            let v = Vec3::from_array(p) - center;
            if v.z > 800.0 {
                let r_xy = v.x.hypot(v.y);
                assert!(r_xy >= 198.5, "球壳北极开孔内部出现残留顶点：r_xy={r_xy:.2}");
            }
            if v.x > 800.0 {
                let r_yz = v.y.hypot(v.z);
                assert!(r_yz >= 178.5, "球壳赤道开孔内部出现残留顶点：r_yz={r_yz:.2}");
            }
        }
    }

    #[test]
    fn flat_cover_and_tank_bottom_cut_real_openings() {
        let holes = vec![(0.0, 0.0, 100.0), (260.0, 0.0, 80.0)];
        let mesh = make_perforated_disc_with_openings(500.0, 28.0, &holes, 48);
        assert!(!mesh.vertices.is_empty());
        for vert in &mesh.vertices {
            let p = vert.position;
            let d0 = p[0].hypot(p[1]);
            let d1 = (p[0] - 260.0).hypot(p[1]);
            assert!(d0 >= 99.0, "平盖中心开孔内部出现残留顶点：d0={d0:.2}");
            assert!(d1 >= 79.0, "平盖偏心开孔内部出现残留顶点：d1={d1:.2}");
        }
    }

    #[test]
    fn elliptical_head_cuts_radial_off_axis_opening() {
        let openings = vec![ShellOpening {
            angle_rad: 0.0,
            axial_z: 140.0,
            hole_r: 90.0,
            eccentricity: 0.0,
            tilt_rad: 0.0,
        }];
        let mesh = make_elliptical_head(600.0, 16.0, 60.0, false, 48, 16, 0.0, &openings);
        assert!(!mesh.vertices.is_empty());
        let mut rim_verts = 0usize;
        for vert in &mesh.vertices {
            let p = vert.position;
            if p[0] > 200.0 {
                let dist = p[1].hypot(p[2] - 140.0);
                assert!(dist >= 88.5, "椭圆封头非极点径向开孔内部出现残留顶点：dist={dist:.2}");
                if (dist - 90.0).abs() < 4.0 {
                    rim_verts += 1;
                }
            }
        }
        assert!(rim_verts >= 24, "椭圆封头非极点径向开孔缺少壁厚孔壁顶点：实际 {rim_verts} 个");
    }

    #[test]
    fn hollow_elbow_90_generates_smooth_curved_geometry() {
        let r_in = 100.0f32;
        let r_out = 108.0f32;
        let bend_r = 300.0f32;
        let mesh = make_hollow_elbow_90(r_in, r_out, bend_r, 16, 20, true);
        assert!(!mesh.vertices.is_empty());
        assert!(!mesh.indices.is_empty());
        assert!(!mesh.edge_positions.is_empty());

        // 验证起始端（alpha=0）与终止端（alpha=PI/2）顶点范围
        let mut has_start_z0 = false;
        let mut has_end_y_max = false;
        for vert in &mesh.vertices {
            let p = vert.position;
            if p[2].abs() < 1.0 && p[1].abs() < 120.0 {
                has_start_z0 = true;
            }
            if (p[1] - bend_r).abs() < 120.0 && (p[2] - bend_r).abs() < 120.0 {
                has_end_y_max = true;
            }
        }
        assert!(has_start_z0, "90° 弯头起始截面缺少与主管道切向对齐顶点");
        assert!(has_end_y_max, "90° 弯头终止截面缺少 90° 转角出管顶点");
    }

    #[test]
    fn custom_assembly_frame_evaluates_reverse_vertical_and_rotated_horizontal() {
        use pv_model::AssemblyFrame;

        let doc = PvDocument {
            schema_version: 1,
            title: "CUSTOM-FRAME.pvdoc".to_string(),
            dirty: false,
            work_mode: pv_model::WorkMode::Design,
            meta: pv_model::ProjectMeta::default(),
            lining: pv_model::LiningSpec::default(),
            assemblies: vec![
                // 倒立立式液包：起点 (1000,0,0) 沿 -Z 向下生长 800mm
                AssemblyPoint {
                    id: 1,
                    name: "倒立液包".to_string(),
                    origin_mm: [1000.0, 0.0, 0.0],
                    orientation: Orientation::Vertical,
                    custom_frame: Some(AssemblyFrame {
                        axis_dir: [0.0, 0.0, -1.0],
                        zero_angle_dir: [1.0, 0.0, 0.0],
                    }),
                    main_chain: vec![MainComponent {
                        id: 2,
                        name: "倒立筒体".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: MainComponentKind::Cylinder {
                            inner_diameter_mm: 400.0,
                            thickness_mm: 10.0,
                            length_mm: 800.0,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                        attachments: vec![],
                    }],
                },
                // 水平面旋转卧式：起点 (-325,563,13160)，轴向 (0.4983,-0.867,0)，0° 接管指向 +Z
                AssemblyPoint {
                    id: 3,
                    name: "旋转卧式".to_string(),
                    origin_mm: [-325.0, 563.0, 13160.0],
                    orientation: Orientation::Horizontal,
                    custom_frame: Some(AssemblyFrame {
                        axis_dir: [0.4983, -0.867, 0.0],
                        zero_angle_dir: [0.0, 0.0, 1.0],
                    }),
                    main_chain: vec![MainComponent {
                        id: 4,
                        name: "斜向筒体".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: MainComponentKind::Cylinder {
                            inner_diameter_mm: 500.0,
                            thickness_mm: 10.0,
                            length_mm: 1000.0,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                        attachments: vec![Attachment {
                            id: 5,
                            name: "N_TOP".to_string(),
                            material: "20#".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 100.0,
                                projection_mm: 600.0,
                                wall_thickness_mm: 6.0,
                                axial_offset_mm: 500.0,
                                angle_deg: 0.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                flange_spec: Default::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        }],
                    }],
                },
            ],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 20,
        };

        let scene = evaluate_document(&doc);
        let rev_cyl = scene.parts.iter().find(|p| p.name == "倒立筒体");
        assert!(rev_cyl.is_some());
        if let Some(p) = rev_cyl {
            assert!(
                p.aabb.min[2] < -790.0 && p.aabb.max[2] < 10.0,
                "倒立筒体应沿 -Z 生长至 [-800, 0]，实际 z=({}, {})",
                p.aabb.min[2],
                p.aabb.max[2]
            );
        }

        let rot_cyl = scene.parts.iter().find(|p| p.name == "斜向筒体");
        let top_noz = scene.parts.iter().find(|p| p.name == "N_TOP");
        assert!(rot_cyl.is_some() && top_noz.is_some());
        if let (Some(c), Some(n)) = (rot_cyl, top_noz) {
            // 沿 (0.4983, -0.867, 0) 生长 1000mm，终点约 (+173, -304, 13160)
            assert!(c.aabb.max[0] > 150.0 && c.aabb.min[1] < -280.0);
            // 0° 接管应向 +Z 伸出 600mm（超出筒体顶面 13160+260=13420）
            assert!(
                n.aabb.max[2] > 13700.0,
                "旋转卧式 0° 接管应指向 +Z，实际 max.z={}",
                n.aabb.max[2]
            );
        }
    }

    #[test]
    fn ring_platform_opposite_nozzle_has_no_false_clash() {
        let doc = PvDocument {
            schema_version: 1,
            title: "PLAT-NOZ.pvdoc".to_string(),
            dirty: false,
            work_mode: pv_model::WorkMode::Design,
            meta: pv_model::ProjectMeta::default(),
            lining: pv_model::LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1(立)".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "塔筒".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: 2000.0,
                        thickness_mm: 20.0,
                        length_mm: 6000.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![
                        Attachment {
                            id: 3,
                            name: "PF1".to_string(),
                            material: "Q235B".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Platform {
                                elevation_mm: 3000.0,
                                start_angle_deg: 315.0,
                                sweep_angle_deg: 270.0,
                                width_mm: 900.0,
                                guardrail_height_mm: 1050.0,
                                is_horizontal_vessel: false,
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                        Attachment {
                            id: 4,
                            name: "N_OPP".to_string(),
                            material: "20#".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 100.0,
                                projection_mm: 1400.0,
                                wall_thickness_mm: 6.0,
                                axial_offset_mm: 3200.0,
                                angle_deg: 270.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                flange_spec: Default::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                    ],
                }],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 10,
        };

        let scene = evaluate_document(&doc);
        let plat_part = scene.parts.iter().find(|p| p.name == "PF1");
        let noz_part = scene.parts.iter().find(|p| p.name == "N_OPP");
        assert!(plat_part.is_some() && noz_part.is_some());
        if let (Some(p), Some(n)) = (plat_part, noz_part) {
            assert!(
                p.aabb.intersects_with_clearance(&n.aabb, 0.0),
                "前置条件：270° 环形平台与缺口方位管口整体 AABB 应有重叠区"
            );
        }
        assert!(
            scene.clash_alerts.is_empty(),
            "270° 环形平台与 270° 缺口方位管口实际不干涉，实测 {:?}",
            scene.clash_alerts
        );
    }

    #[test]
    fn close_nozzles_distinguish_hard_clash_and_measured_clearance() {
        let make_doc = |axial_b: f64| PvDocument {
            schema_version: 1,
            title: "NOZ-DIST.pvdoc".to_string(),
            dirty: false,
            work_mode: pv_model::WorkMode::Design,
            meta: pv_model::ProjectMeta::default(),
            lining: pv_model::LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1(立)".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "筒体".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: 1600.0,
                        thickness_mm: 16.0,
                        length_mm: 3000.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![
                        Attachment {
                            id: 3,
                            name: "NA".to_string(),
                            material: "20#".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 100.0,
                                projection_mm: 1100.0,
                                wall_thickness_mm: 6.0,
                                axial_offset_mm: 1000.0,
                                angle_deg: 0.0,
                                has_repad: false,
                                pn_mpa: 0.0,
                                is_manhole: false,
                                flange_spec: Default::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                        Attachment {
                            id: 4,
                            name: "NB".to_string(),
                            material: "20#".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 100.0,
                                projection_mm: 1100.0,
                                wall_thickness_mm: 6.0,
                                axial_offset_mm: axial_b,
                                angle_deg: 0.0,
                                has_repad: false,
                                pn_mpa: 0.0,
                                is_manhole: false,
                                flange_spec: Default::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                    ],
                }],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 10,
        };

        // 管外壁半径 56mm，两管中心距 132mm => 净距约 20mm（触发净距预警）
        let near_scene = evaluate_document(&make_doc(1132.0));
        assert_eq!(near_scene.clash_alerts.len(), 1);
        assert!(!near_scene.clash_alerts[0].is_hard_clash);
        assert!(near_scene.clash_alerts[0].message.contains("实测最小净距"));

        // 两管中心距 40mm => 硬干涉
        let hard_scene = evaluate_document(&make_doc(1040.0));
        assert_eq!(hard_scene.clash_alerts.len(), 1);
        assert!(hard_scene.clash_alerts[0].is_hard_clash);
    }

    #[test]
    fn eccentric_head_nozzles_separate_cleanly_along_axial_direction() {
        let fs_a = pv_model::NozzleFlangeSpec {
            eccentricity_mm: 500.0,
            ..Default::default()
        };
        let fs_b = pv_model::NozzleFlangeSpec {
            eccentricity_mm: 500.0,
            ..Default::default()
        };
        let fs_c = pv_model::NozzleFlangeSpec {
            eccentricity_mm: 500.0,
            ..Default::default()
        };

        let doc = PvDocument {
            schema_version: 1,
            title: "HEAD-ECC.pvdoc".to_string(),
            dirty: false,
            work_mode: pv_model::WorkMode::Design,
            meta: pv_model::ProjectMeta::default(),
            lining: pv_model::LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1(立)".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "顶封头".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::EllipticalHead {
                        inner_diameter_mm: 1600.0,
                        thickness_mm: 14.0,
                        blank_thickness_mm: 16.0,
                        min_formed_thickness_mm: 12.6,
                        straight_flange_mm: 25.0,
                        flipped: false,
                        standard: "GB/T 25198-2023".to_string(),
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![
                        Attachment {
                            id: 3,
                            name: "H_0".to_string(),
                            material: "20#".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 80.0,
                                projection_mm: 550.0,
                                wall_thickness_mm: 6.0,
                                axial_offset_mm: 0.0,
                                angle_deg: 0.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                flange_spec: fs_a,
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                        Attachment {
                            id: 4,
                            name: "H_180".to_string(),
                            material: "20#".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 80.0,
                                projection_mm: 550.0,
                                wall_thickness_mm: 6.0,
                                axial_offset_mm: 0.0,
                                angle_deg: 180.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                flange_spec: fs_b,
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                        Attachment {
                            id: 5,
                            name: "H_90".to_string(),
                            material: "20#".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 80.0,
                                projection_mm: 550.0,
                                wall_thickness_mm: 6.0,
                                axial_offset_mm: 0.0,
                                angle_deg: 90.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                flange_spec: fs_c,
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                    ],
                }],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 10,
        };
        let scene = evaluate_document(&doc);
        let p0 = scene.parts.iter().find(|p| p.name == "H_0");
        let p180 = scene.parts.iter().find(|p| p.name == "H_180");
        let p90 = scene.parts.iter().find(|p| p.name == "H_90");
        assert!(p0.is_some() && p180.is_some() && p90.is_some());
        if let (Some(a), Some(b), Some(c)) = (p0, p180, p90) {
            assert!(a.aabb.center().x > 400.0, "0° E=500 应位于 +X≈500");
            assert!(b.aabb.center().x < -400.0, "180° E=500 应位于 -X≈-500");
            assert!(c.aabb.center().y > 400.0 && c.aabb.max[2] > 500.0, "90° E=500 应沿 +Z 伸出且在 +Y≈500");
        }
        assert!(scene.clash_alerts.is_empty(), "三只封头偏心管口不应碰撞：{:?}", scene.clash_alerts);
    }

    #[test]
    fn stacked_top_and_bottom_saddles_have_zero_clash() {
        let doc = PvDocument {
            schema_version: 1,
            title: "STACK-SADDLE.pvdoc".to_string(),
            dirty: false,
            work_mode: pv_model::WorkMode::Design,
            meta: pv_model::ProjectMeta::default(),
            lining: pv_model::LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1(卧)".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Horizontal,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "筒体1".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: 400.0,
                        thickness_mm: 10.0,
                        length_mm: 3000.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![
                        Attachment {
                            id: 3,
                            name: "底部鞍座".to_string(),
                            material: "Q345R".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Saddle {
                                axial_offset_mm: 600.0,
                                center_height_mm: 400.0,
                                wrap_angle_deg: 120.0,
                                width_mm: 140.0,
                                spec: pv_model::SaddleDetailSpec::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                        Attachment {
                            id: 4,
                            name: "顶部鞍座".to_string(),
                            material: "Q345R".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Saddle {
                                axial_offset_mm: 600.0,
                                center_height_mm: 400.0,
                                wrap_angle_deg: 120.0,
                                width_mm: 140.0,
                                spec: pv_model::SaddleDetailSpec {
                                    angle_deg: 0.0,
                                    ..Default::default()
                                },
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                    ],
                }],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 10,
        };
        let scene = evaluate_document(&doc);
        let bot = scene.parts.iter().find(|p| p.name == "底部鞍座");
        let top = scene.parts.iter().find(|p| p.name == "顶部鞍座");
        assert!(bot.is_some() && top.is_some());
        if let (Some(b), Some(t)) = (bot, top) {
            assert!(b.aabb.min[2] < -150.0, "180° 鞍座应在卧式容器底部(-Z)");
            assert!(t.aabb.max[2] > 150.0, "0° 鞍座应在卧式容器顶部(+Z)");
        }
        assert!(scene.clash_alerts.is_empty(), "上下双层鞍座不应互碰：{:?}", scene.clash_alerts);
    }

    #[test]
    fn horizontal_vessel_top_platform_clears_top_nozzle_and_bottom_saddle() {
        let doc = PvDocument {
            schema_version: 1,
            title: "HORIZ-PLAT.pvdoc".to_string(),
            dirty: false,
            work_mode: pv_model::WorkMode::Design,
            meta: pv_model::ProjectMeta::default(),
            lining: pv_model::LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1(卧)".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Horizontal,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "筒体1".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: 1000.0,
                        thickness_mm: 10.0,
                        length_mm: 2400.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![
                        Attachment {
                            id: 3,
                            name: "N1".to_string(),
                            material: "20#".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 50.0,
                                projection_mm: 710.0,
                                wall_thickness_mm: 5.0,
                                axial_offset_mm: 600.0,
                                angle_deg: 0.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                flange_spec: Default::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                        Attachment {
                            id: 4,
                            name: "S1".to_string(),
                            material: "Q345R".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Saddle {
                                axial_offset_mm: 400.0,
                                center_height_mm: 800.0,
                                wrap_angle_deg: 120.0,
                                width_mm: 170.0,
                                spec: Default::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                        Attachment {
                            id: 5,
                            name: "卧式平台".to_string(),
                            material: "Q235B".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Platform {
                                elevation_mm: 700.0,
                                start_angle_deg: 0.0,
                                sweep_angle_deg: 180.0,
                                width_mm: 1000.0,
                                guardrail_height_mm: 1050.0,
                                is_horizontal_vessel: true,
                            },
                            visual: PartVisual::default(),
                            mfg: Default::default(),
                        },
                    ],
                }],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 10,
        };
        let scene = evaluate_document(&doc);
        let plat = scene.parts.iter().find(|p| p.name == "卧式平台");
        assert!(plat.is_some());
        if let Some(p) = plat {
            assert!(p.aabb.min[2] > 350.0, "卧式平台应位于筒体上方，实测 min.z={}", p.aabb.min[2]);
        }
        assert!(
            scene.clash_alerts.is_empty(),
            "卧式顶部平台应完全避开 0° 接管与 180° 鞍座：{:?}",
            scene.clash_alerts
        );
    }
}
