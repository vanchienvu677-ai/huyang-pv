//! 寄生附属件几何生成入口与核心结构件（接管/人孔、鞍座、耳座、加强圈、管束、球罐支柱、平台、梯子、预焊件）

mod process;

use crate::heat_exchanger::{TubeBundleSpec, TubeLayoutOverrides, build_tube_bundle_assembly_with_overrides};
use crate::main_parts::{assembly_frame_quat, axial_head_outer_surface_z_mm, shell_local_inner_radius_mm};
use crate::mesh_builders::{
    make_box,
    make_hollow_elbow_90,
    make_hollow_frustum,
    make_perforated_blind_flange,
    make_perforated_flange_ring,
    make_saddle_cut_nozzle_pipe,
    make_saddle_cut_repad,
    make_solid_cylinder,
};
use crate::{
    EvaluatedScene,
    InstancedTubeBatch,
    RenderPart,
    bolt_hole_angle_deg,
    scale_radial_segs,
};
use glam::{Mat4, Vec3};
use pv_geom::{CadMesh, PhysicalProps, formulas};
use pv_model::{
    AssemblyPoint,
    Attachment,
    AttachmentKind,
    MainComponent,
    MainComponentKind,
    PartVisual,
    PvDocument,
};
use std::f32::consts::TAU;
use std::f64::consts::PI;

/// 生成寄生附属件并汇入场景
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_attachment(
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
                (0..n_uniform)
                    .map(|i| (i as f32 / n_uniform as f32) * TAU)
                    .collect()
            } else {
                azimuths_deg
                    .iter()
                    .take(360)
                    .map(|a| (*a as f32).to_radians())
                    .collect()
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
        _ => {
            process::build_process_attachment(
                doc,
                att,
                ap,
                parent,
                parent_to_world,
                parent_radius_mm,
                parent_explode,
                scene,
                dry_weight,
                total_outer,
                weighted_cg,
            );
        }
    }
}
