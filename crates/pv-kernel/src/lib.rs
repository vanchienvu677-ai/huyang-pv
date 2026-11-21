//! L2 参数化双表示几何内核
//!
//! 职责：
//! 1. 将 `PvDocument` 装配点链自动递推为世界空间高精度三角网格 + 黑色工程硬边轮廓线；
//! 2. 为换热管束生成 GPU Instancing 实例矩阵阵列（单次 DrawCall 支撑 20,000+ 根换热管）；
//! 3. 按核准国标公式精确计算单件与整机重量、体积、内外表面积、三态重量及 XYZ 重心；
//! 4. 提供 Möller–Trumbore 射线拾取（支持爆炸偏移与剖切面剔除）与包围盒安全净距检查。

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

pub mod heat_exchanger;

use glam::{Mat4, Quat, Vec3};
use heat_exchanger::{TubeBundleSpec, build_tube_bundle_assembly};
use pv_geom::formulas;
use pv_geom::{Aabb, CadMesh, InstanceRaw, MeshVertex, PhysicalProps};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, LegType, LiftingLugKind, LiningKind, MainComponent,
    MainComponentKind, MfgStage, NodeId, Orientation, PartVisual, PvDocument, SightGlassKind,
    SphericalHeadKind, TowerInternalKind, spherical_head_dome_height_mm,
};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_SCENE_REVISION: AtomicU64 = AtomicU64::new(1);

/// 单个可渲染/可拾取构件单元
#[derive(Debug, Clone)]
pub struct RenderPart {
    /// 对应文档节点 ID
    pub node_id: NodeId,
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
        let base_rot = orientation_quat(ap.orientation);
        let origin = Vec3::new(
            ap.origin_mm[0] as f32,
            ap.origin_mm[1] as f32,
            ap.origin_mm[2] as f32,
        );
        let axis_dir = base_rot * Vec3::Z;

        // 先计算总长度，便于爆炸图围绕设备中心对称展开
        let total_len: f64 = ap
            .main_chain
            .iter()
            .map(|m| m.kind.axial_advance_mm())
            .sum();
        let half_len = (total_len * 0.5) as f32;

        let mut cursor_mm = 0.0_f64;

        for mc in &ap.main_chain {
            let advance = mc.kind.axial_advance_mm();
            let seg_origin = origin + axis_dir * (cursor_mm as f32);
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

            let aabb = mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let seg_center_axial = (cursor_mm + advance * 0.5) as f32;
            let explode_scale = (seg_center_axial - half_len) * 0.35;
            let explode_offset_mm = axis_dir * explode_scale;

            dry_weight += props.weight_kg;
            total_vol += props.internal_volume_m3;
            total_outer += props.outer_area_m2;
            total_inner += props.inner_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * props.weight_kg;
            }

            scene.props_by_id.insert(mc.id, props);
            scene.summary.triangle_count += mesh.indices.len() / 3;

            scene.parts.push(RenderPart {
                node_id: mc.id,
                name: mc.name.clone(),
                type_label: mc.kind.type_label().to_string(),
                spec: mc.kind.spec_description(),
                is_shell,
                visual: mc.visual,
                mfg_stage: mc.mfg.stage,
                explode_offset_mm,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh,
                aabb,
                props,
                nozzle_label: None,
            });

            // 构建寄生在此主构件上的全部附属件
            let parent_radius_mm = mc.kind.end_diameter_mm() * 0.5;
            for att in &mc.attachments {
                build_attachment(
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

            cursor_mm += advance;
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

/// 计算装配点局部 +Z 轴到世界空间的旋转四元数
///
/// 约定世界坐标系：+X 向右、+Y 向里/前、+Z 竖直向上。
/// - 立式：局部 +Z = 世界 +Z（容器竖直站立）
/// - 卧式：局部 +Z = 世界 +X（容器水平左右摆放，局部 +X = 世界 +Z 顶部，局部 +Y = 世界 -Y 前侧）
fn orientation_quat(orientation: Orientation) -> Quat {
    match orientation {
        Orientation::Vertical => Quat::IDENTITY,
        Orientation::Horizontal => {
            // 令局部 +Z -> 世界 +X，局部 +X -> 世界 +Z，局部 +Y -> 世界 -Y（右手系）
            let mat = Mat4::from_cols(
                glam::Vec4::new(0.0, 0.0, 1.0, 0.0),  // local X -> +Z (上方 0°)
                glam::Vec4::new(0.0, -1.0, 0.0, 0.0), // local Y -> -Y (观察者前侧 90°)
                glam::Vec4::new(1.0, 0.0, 0.0, 0.0),  // local Z -> +X (设备轴向)
                glam::Vec4::new(0.0, 0.0, 0.0, 1.0),
            );
            Quat::from_mat4(&mat)
        }
        Orientation::Tilted { yaw_deg, pitch_deg } => {
            let yaw = (yaw_deg as f32).to_radians();
            let pitch = (pitch_deg as f32).to_radians();
            Quat::from_rotation_z(yaw) * Quat::from_rotation_y(pitch)
        }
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
            let mesh = make_hollow_frustum(ri, ro, ri, ro, 0.0, len, 48, true);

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
            let mesh = make_elliptical_head(
                (*inner_diameter_mm * 0.5) as f32,
                *thickness_mm as f32,
                *straight_flange_mm as f32,
                *flipped,
                48,
                16,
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
            let mesh = make_hollow_frustum(r1i, r1i + t, r2i, r2i + t, 0.0, *length_mm as f32, 48, true);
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
            ..
        } => {
            let ri = (*inner_diameter_mm * 0.5) as f32;
            let ro = (*outer_diameter_mm * 0.5) as f32;
            let h = *height_mm as f32;
            let mut mesh = make_hollow_frustum(ri, ro, ri, ro, 0.0, h * 0.55, 48, true);
            // 颈部过渡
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
            mesh.append_transformed(&neck, Mat4::IDENTITY);

            // 在螺栓节圆上添加真实螺栓头细节（高惠 V2.1 截图辨识度拉满）
            let bcd_r = (ri + ro) * 0.5 + (ro - ri) * 0.12;
            let n_bolts = (*bolt_count).clamp(8, 64);
            let bolt_r = ((ro - ri) * 0.14).clamp(8.0, 22.0);
            let bolt_unit = make_solid_cylinder(bolt_r, h * 0.85, 8);
            for i in 0..n_bolts {
                let ang = (i as f32 / n_bolts as f32) * TAU;
                let bx = bcd_r * ang.cos();
                let by = bcd_r * ang.sin();
                let xform = Mat4::from_translation(Vec3::new(bx, by, -h * 0.15));
                mesh.append_transformed(&bolt_unit, xform);
            }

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
                cg_offset_mm: *height_mm * 0.45,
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
            let r_outer = ((*inner_diameter_mm * 0.5) + *thickness_mm) as f32;
            let mesh = make_uv_sphere(r_outer, Vec3::new(0.0, 0.0, r_outer), 40, 24);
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
            let mesh = make_solid_cylinder(r, *thickness_mm as f32, 40);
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
        } => {
            let r1 = (*bottom_diameter_mm * 0.5) as f32;
            let r2 = (*top_diameter_mm * 0.5) as f32;
            let t = *thickness_mm as f32;
            let mesh = make_hollow_frustum(r1, r1 + t, r2, r2 + t, 0.0, *height_mm as f32, 48, true);
            let (solid_vol, _, outer_area, inner_area) =
                formulas::cone_props(*bottom_diameter_mm, *top_diameter_mm, *thickness_mm, *height_mm);
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: outer_area,
                inner_area_m2: inner_area,
                cg_offset_mm: *height_mm * 0.5,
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
            let mesh = make_solid_cylinder(r, t.max(6.0), 48);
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
            let mesh = make_hollow_frustum(r_base - t, r_base, 12.0, 12.0 + t, 0.0, h, 48, true);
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
            let mesh = make_spherical_dished_head(
                *head_kind,
                (*inner_diameter_mm * 0.5) as f32,
                *thickness_mm as f32,
                dome_h as f32,
                *straight_flange_mm as f32,
                *flipped,
                48,
                16,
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

/// 生成寄生附属件并汇入场景
#[allow(clippy::too_many_arguments)]
fn build_attachment(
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
            ..
        } => {
            let r_in = (*dn_mm * 0.5) as f32;
            let r_out = r_in + (*wall_thickness_mm as f32);
            let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 120.0);
            let start_r = (parent_radius_mm as f32 * 0.85).max(10.0);

            // 接管局部沿 +Z 延伸
            let mut local_mesh = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 28, true);
            // 管法兰盘 + 螺栓圈
            let flg_ro = r_out + (r_out * 0.42).clamp(38.0, 120.0);
            let flg_thk = (r_out * 0.22).clamp(22.0, 46.0);
            let flange_disc = make_hollow_frustum(
                r_in,
                flg_ro,
                r_in,
                flg_ro,
                proj - flg_thk,
                proj,
                32,
                true,
            );
            local_mesh.append_transformed(&flange_disc, Mat4::IDENTITY);
            let n_bolts = if *dn_mm >= 300.0 { 16 } else { 8 };
            let bolt_r = (flg_ro - r_out) * 0.14;
            let bolt_mesh = make_solid_cylinder(bolt_r.clamp(5.0, 14.0), flg_thk * 1.45, 6);
            let bcd = (r_out + flg_ro) * 0.52;
            for i in 0..n_bolts {
                let a = (i as f32 / n_bolts as f32) * TAU;
                let xform = Mat4::from_translation(Vec3::new(
                    bcd * a.cos(),
                    bcd * a.sin(),
                    proj - flg_thk * 1.2,
                ));
                local_mesh.append_transformed(&bolt_mesh, xform);
            }
            // 可选补强圈
            if *has_repad {
                let repad = make_hollow_frustum(
                    r_out,
                    r_out * 1.55,
                    r_out,
                    r_out * 1.55,
                    parent_radius_mm as f32 - 8.0,
                    parent_radius_mm as f32 + 18.0,
                    32,
                    true,
                );
                local_mesh.append_transformed(&repad, Mat4::IDENTITY);
            }

            // 方位矩阵：封头/球壳的顶部或底部按轴向，否则径向按方位角发射
            let is_axial_head_nozzle = matches!(
                parent.kind,
                MainComponentKind::EllipticalHead { .. } | MainComponentKind::SphereShell { .. }
            ) && ((*angle_deg).abs() < 1.0 || (*angle_deg - 180.0).abs() < 1.0);

            let local_xform = if is_axial_head_nozzle {
                if (*angle_deg - 180.0).abs() < 1.0 {
                    let z0 = if matches!(parent.kind, MainComponentKind::SphereShell { .. }) {
                        parent_radius_mm as f32
                    } else {
                        parent.kind.axial_advance_mm() as f32
                    };
                    Mat4::from_translation(Vec3::new(0.0, 0.0, z0))
                        * Mat4::from_rotation_x(std::f32::consts::PI)
                } else if matches!(parent.kind, MainComponentKind::SphereShell { .. }) {
                    Mat4::from_translation(Vec3::new(0.0, 0.0, parent_radius_mm as f32))
                } else {
                    Mat4::IDENTITY
                }
            } else {
                let ang = (*angle_deg as f32).to_radians();
                // 0° -> +X（卧式时指向世界 +Z 正上方），90° -> +Y（卧式时指向前侧）
                let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
                let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
                Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                    * Mat4::from_quat(rot)
            };

            let xform = parent_to_world * local_xform;
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 85.0));
            let explode_dir = xform
                .transform_vector3(Vec3::Z)
                .normalize_or_zero()
                * 320.0
                + parent_explode;

            let pipe_len = (f64::from(proj) - parent_radius_mm).max(120.0);
            let pipe_vol = formulas::cylinder_solid_volume_m3(*dn_mm, *wall_thickness_mm, pipe_len);
            let flg_vol = PI
                * ((f64::from(flg_ro) / 1000.0).powi(2) - (*dn_mm / 2000.0).powi(2))
                * (f64::from(flg_thk) / 1000.0);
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

            scene.parts.push(RenderPart {
                node_id: att.id,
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
        AttachmentKind::Saddle {
            axial_offset_mm,
            center_height_mm,
            width_mm,
            ..
        } => {
            let r = parent_radius_mm as f32;
            let h = (*center_height_mm as f32).max(r + 120.0);
            let w = *width_mm as f32;
            let span_y = r * 1.72;
            // 在父局部坐标系中：-X 为正下方（卧式时对应世界 -Z 地面），Y 为横向宽度，Z 为轴向
            let mut local_mesh = CadMesh::default();
            // 底板
            let base_plate = make_box(28.0, span_y, w * 1.25);
            local_mesh.append_transformed(
                &base_plate,
                Mat4::from_translation(Vec3::new(-h + 14.0, 0.0, *axial_offset_mm as f32)),
            );
            // 腹板主体（高度从底板到筒体下方切入）
            let web_h = h - r * 0.52;
            let web = make_box(web_h, span_y * 0.92, 22.0);
            local_mesh.append_transformed(
                &web,
                Mat4::from_translation(Vec3::new(
                    -h + 28.0 + web_h * 0.5,
                    0.0,
                    *axial_offset_mm as f32,
                )),
            );
            // 左右筋板（高惠截图经典 4 筋板鞍座）
            for side in [-1.0_f32, -0.35, 0.35, 1.0] {
                let rib = make_box(web_h * 0.92, 18.0, w * 1.05);
                local_mesh.append_transformed(
                    &rib,
                    Mat4::from_translation(Vec3::new(
                        -h + 28.0 + web_h * 0.46,
                        side * span_y * 0.42,
                        *axial_offset_mm as f32,
                    )),
                );
            }

            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let solid_vol =
                (f64::from(span_y) * f64::from(w) * 28.0 + f64::from(web_h) * f64::from(span_y) * 32.0)
                    / 1e9;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: (f64::from(span_y) * f64::from(web_h) * 2.4) / 1e6,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: f64::from(span_y),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;

            let down = parent_to_world.transform_vector3(-Vec3::X).normalize_or_zero();
            scene.parts.push(RenderPart {
                node_id: att.id,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + down * 340.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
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
        } => {
            let ri = parent_radius_mm as f32 + 10.0;
            let ro = ri + *height_mm as f32;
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

            let solid_vol = PI
                * ((f64::from(ro) / 1000.0).powi(2) - (f64::from(ri) / 1000.0).powi(2))
                * (*thickness_mm / 1000.0);
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 2.0
                    * PI
                    * ((f64::from(ro) / 1000.0).powi(2) - (f64::from(ri) / 1000.0).powi(2)),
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
        } => {
            let spec = TubeBundleSpec {
                bundle_kind: *bundle_kind,
                layout_pattern: *layout_pattern,
                tube_od_mm: *tube_od_mm,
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
            let unit_mesh = make_solid_cylinder(1.0, 1.0, 8);
            let built = build_tube_bundle_assembly(&spec, parent_to_world, rho, make_solid_cylinder);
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

            let pull_dir = orientation_quat(ap.orientation) * Vec3::Z;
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
                name: format!("{} ({count_tag})", att.name.split('(').next().unwrap_or(&att.name)),
                type_label: att.kind.type_label().to_string(),
                spec: format!(
                    "{} Φ{tube_od_mm:.0}×{count_tag} L={length_mm:.0}",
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
            ..
        } => {
            let r_in = parent_radius_mm as f32 + 25.0;
            let r_out = r_in + (*width_mm as f32).max(500.0);
            let elev = *elevation_mm as f32;
            let rail_h = (*guardrail_height_mm as f32).max(900.0);
            let segs = ((*sweep_angle_deg / 12.0).ceil() as usize).clamp(4, 36);
            let start_rad = (*start_angle_deg as f32).to_radians();
            let sweep_rad = (*sweep_angle_deg as f32).to_radians();
            let mut local_mesh = CadMesh::default();
            let deck_bar_w = (r_out - r_in).max(200.0);
            let r_mid = 0.5 * (r_in + r_out);
            for i in 0..segs {
                let a0 = start_rad + sweep_rad * (i as f32 / segs as f32);
                let a1 = start_rad + sweep_rad * ((i + 1) as f32 / segs as f32);
                let am = 0.5 * (a0 + a1);
                let chord = (r_mid * (a1 - a0).abs()).max(80.0);
                let seg_box = make_box(deck_bar_w, chord * 1.05, 45.0);
                let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, elev))
                    * Mat4::from_rotation_z(am)
                    * Mat4::from_translation(Vec3::new(r_mid, 0.0, 0.0));
                local_mesh.append_transformed(&seg_box, xf);
                let post = make_box(42.0, 42.0, rail_h);
                let xf_p = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h * 0.5))
                    * Mat4::from_rotation_z(a0)
                    * Mat4::from_translation(Vec3::new(r_out - 25.0, 0.0, 0.0));
                local_mesh.append_transformed(&post, xf_p);
                let top_rail = make_box(42.0, chord * 1.06, 42.0);
                let xf_r = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h))
                    * Mat4::from_rotation_z(am)
                    * Mat4::from_translation(Vec3::new(r_out - 25.0, 0.0, 0.0));
                local_mesh.append_transformed(&top_rail, xf_r);
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let arc_len_m = (f64::from(r_mid) * f64::from(sweep_rad)) / 1000.0;
            let deck_area = arc_len_m * (*width_mm / 1000.0);
            let weight = (deck_area * 85.0).max(45.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / rho.max(7850.0),
                internal_volume_m3: 0.0,
                outer_area_m2: deck_area * 2.2,
                inner_area_m2: 0.0,
                cg_offset_mm: *elevation_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: arc_len_m * 1000.0,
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
            let r_base = parent_radius_mm as f32 + 180.0;
            let w = (*width_mm as f32).clamp(350.0, 1000.0);
            let start_ang = (*angle_deg as f32).to_radians();
            let mut local_mesh = CadMesh::default();
            if *is_spiral {
                let steps = ((height / 220.0).ceil() as usize).clamp(4, 120);
                let total_arc_rad = (height / (r_base.max(500.0) * 0.84)).min(TAU * 1.5);
                for i in 0..steps {
                    let t = i as f32 / steps as f32;
                    let ang = start_ang + total_arc_rad * t;
                    let z = z0 + height * t;
                    let tread = make_box(w, 260.0, 35.0);
                    let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z))
                        * Mat4::from_rotation_z(ang)
                        * Mat4::from_translation(Vec3::new(r_base + w * 0.5, 0.0, 0.0));
                    local_mesh.append_transformed(&tread, xf);
                    if i % 3 == 0 {
                        let post = make_box(36.0, 36.0, 1050.0);
                        let xf_p = Mat4::from_translation(Vec3::new(0.0, 0.0, z + 525.0))
                            * Mat4::from_rotation_z(ang)
                            * Mat4::from_translation(Vec3::new(r_base + w, 0.0, 0.0));
                        local_mesh.append_transformed(&post, xf_p);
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
            let unit_kg_m = if *is_spiral {
                62.0
            } else if *has_safety_cage {
                34.0
            } else {
                22.0
            };
            let weight = (h_m * unit_kg_m).max(20.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / rho.max(7850.0),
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
        } => {
            let r_shell = parent_radius_mm as f32;
            let n = (*count).clamp(2, 48);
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
            for i in 0..n {
                let ang = (i as f32 / n as f32) * TAU;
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
            let r_in = (*dn_mm * 0.5).max(25.0) as f32;
            let r_out = r_in + 10.0;
            let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 95.0);
            let start_r = (parent_radius_mm as f32 * 0.88).max(10.0);
            let mut local_mesh = CadMesh::default();
            match glass_kind {
                SightGlassKind::Circular => {
                    let neck = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj - 24.0, 28, true);
                    local_mesh.append_transformed(&neck, Mat4::IDENTITY);
                    let flg_ro = r_out + (r_out * 0.52).clamp(32.0, 75.0);
                    let cover = make_hollow_frustum(r_in * 0.82, flg_ro, r_in * 0.82, flg_ro, proj - 24.0, proj, 32, true);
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
            let solid_vol = weight / rho.max(7850.0);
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

/// 管口间 / 管口与鞍座安全净距检查（红线阈值 50mm）
fn detect_nozzle_clearances(parts: &[RenderPart]) -> Vec<ClashAlert> {
    let mut alerts = Vec::new();
    let targets: Vec<&RenderPart> = parts
        .iter()
        .filter(|p| p.nozzle_label.is_some() || p.type_label == "鞍座")
        .collect();
    for i in 0..targets.len() {
        for j in (i + 1)..targets.len() {
            let a = targets[i];
            let b = targets[j];
            if a.aabb.intersects_with_clearance(&b.aabb, 0.0) {
                alerts.push(ClashAlert {
                    part_a: a.name.clone(),
                    part_b: b.name.clone(),
                    message: format!("{} 与 {} 存在三维实体干涉", a.name, b.name),
                    is_hard_clash: true,
                });
            } else if a.aabb.intersects_with_clearance(&b.aabb, 50.0) {
                alerts.push(ClashAlert {
                    part_a: a.name.clone(),
                    part_b: b.name.clone(),
                    message: format!("{} 与 {} 净距不足 50mm（扳手/焊缝避让提醒）", a.name, b.name),
                    is_hard_clash: false,
                });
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
        for tri in part.mesh.indices.chunks_exact(3) {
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

/// 生成实心圆柱（管板 / 平盖 / 螺栓 / 换热管模板）
fn make_solid_cylinder(radius: f32, height: f32, segs: usize) -> CadMesh {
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

/// 生成 2:1 标准椭圆封头回转壳体
fn make_elliptical_head(
    r_inner: f32,
    thk: f32,
    straight_h: f32,
    flipped: bool,
    u_segs: usize,
    v_segs: usize,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let r_out = r_inner + thk;
    let dome_h = r_out * 0.5;
    let total_h = dome_h + straight_h;

    let mut profile: Vec<(f32, f32)> = Vec::with_capacity(v_segs + 3);
    profile.push((r_out, 0.0));
    profile.push((r_out, straight_h));
    for j in 1..=v_segs {
        let phi = (j as f32 / v_segs as f32) * std::f32::consts::FRAC_PI_2;
        let r = r_out * phi.cos();
        let z = straight_h + dome_h * phi.sin();
        profile.push((r, z));
    }

    // 若 flipped=true（下/左封头），穹顶朝向 z=0，直边在 z=total_h 衔接后续筒体
    let map_z = |z: f32| if flipped { total_h - z } else { z };

    for j in 0..(profile.len() - 1) {
        let (r0, z0_raw) = profile[j];
        let (r1, z1_raw) = profile[j + 1];
        let z0 = map_z(z0_raw);
        let z1 = map_z(z1_raw);

        for i in 0..u_segs {
            let a0 = (i as f32 / u_segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let p00 = Vec3::new(r0 * c0, r0 * s0, z0);
            let p01 = Vec3::new(r0 * c1, r0 * s1, z0);
            let p11 = Vec3::new(r1 * c1, r1 * s1, z1);
            let p10 = Vec3::new(r1 * c0, r1 * s0, z1);

            let face_n = (p01 - p00).cross(p10 - p00).normalize_or_zero();
            let n = if flipped { -face_n } else { face_n };
            if flipped {
                push_quad(&mut mesh, p00, p10, p11, p01, n, n, n, n);
            } else {
                push_quad(&mut mesh, p00, p01, p11, p10, n, n, n, n);
            }

            if j == 0 || j == 1 {
                mesh.edge_positions
                    .extend_from_slice(&[p00.to_array(), p01.to_array()]);
            }
        }
    }
    mesh
}

/// 生成球罐 UV 球壳（附带赤道/温带瓜瓣分缝黑线）
fn make_uv_sphere(radius: f32, center: Vec3, u_segs: usize, v_segs: usize) -> CadMesh {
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

/// 生成球形/碟形/球冠形封头回转壳体
fn make_spherical_dished_head(
    head_kind: SphericalHeadKind,
    r_inner: f32,
    thk: f32,
    dome_h: f32,
    straight_h: f32,
    flipped: bool,
    u_segs: usize,
    v_segs: usize,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    let r_out = r_inner + thk;
    let h = dome_h.max(r_out * 0.14);
    let total_h = h + straight_h;

    let mut profile: Vec<(f32, f32)> = Vec::with_capacity(v_segs + 3);
    profile.push((r_out, 0.0));
    if straight_h > 0.5 {
        profile.push((r_out, straight_h));
    }
    for j in 1..=v_segs {
        let t = j as f32 / v_segs as f32;
        let (r, z_dome) = match head_kind {
            SphericalHeadKind::Hemispherical => {
                let phi = t * std::f32::consts::FRAC_PI_2;
                (r_out * phi.cos(), h * phi.sin())
            }
            SphericalHeadKind::Torispherical => {
                let phi = t * std::f32::consts::FRAC_PI_2;
                let r = r_out * phi.cos().powf(0.88);
                let z = h * phi.sin().powf(0.82);
                (r, z)
            }
            SphericalHeadKind::SphericalCap => {
                let r_cap = (r_out * r_out + h * h) / (2.0 * h);
                let max_alpha = (r_out / r_cap).clamp(0.05, 1.0).asin();
                let alpha = (1.0 - t) * max_alpha;
                let r = r_cap * alpha.sin();
                let z = h - (r_cap - r_cap * alpha.cos());
                (r, z)
            }
        };
        profile.push((r, straight_h + z_dome));
    }

    let map_z = |z: f32| if flipped { total_h - z } else { z };
    for j in 0..(profile.len().saturating_sub(1)) {
        let (r0, z0_raw) = profile[j];
        let (r1, z1_raw) = profile[j + 1];
        let z0 = map_z(z0_raw);
        let z1 = map_z(z1_raw);
        for i in 0..u_segs {
            let a0 = (i as f32 / u_segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let p00 = Vec3::new(r0 * c0, r0 * s0, z0);
            let p01 = Vec3::new(r0 * c1, r0 * s1, z0);
            let p11 = Vec3::new(r1 * c1, r1 * s1, z1);
            let p10 = Vec3::new(r1 * c0, r1 * s0, z1);
            let face_n = (p01 - p00).cross(p10 - p00).normalize_or_zero();
            let n = if flipped { -face_n } else { face_n };
            if flipped {
                push_quad(&mut mesh, p00, p10, p11, p01, n, n, n, n);
            } else {
                push_quad(&mut mesh, p00, p01, p11, p10, n, n, n, n);
            }
            if j == 0 || j == 1 {
                mesh.edge_positions
                    .extend_from_slice(&[p00.to_array(), p01.to_array()]);
            }
        }
    }
    mesh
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

    let steps = (wave_count as usize * 8).clamp(8, 128);
    let mut profile: Vec<(f32, f32)> = Vec::with_capacity(steps + 1);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let z = end_stub + t * bellows_len;
        let wave_phase = t * wave_count as f32 * TAU;
        let r = r_out + wave_height * 0.5 * (1.0 - wave_phase.cos());
        profile.push((r, z));
    }
    for j in 0..(profile.len().saturating_sub(1)) {
        let (r0, z0) = profile[j];
        let (r1, z1) = profile[j + 1];
        let is_crest = j % 8 == 4;
        for i in 0..u_segs {
            let a0 = (i as f32 / u_segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / u_segs as f32) * TAU;
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let p00 = Vec3::new(r0 * c0, r0 * s0, z0);
            let p01 = Vec3::new(r0 * c1, r0 * s1, z0);
            let p11 = Vec3::new(r1 * c1, r1 * s1, z1);
            let p10 = Vec3::new(r1 * c0, r1 * s0, z1);
            let n = (p01 - p00).cross(p10 - p00).normalize_or_zero();
            push_quad(&mut mesh, p00, p01, p11, p10, n, n, n, n);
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
}
