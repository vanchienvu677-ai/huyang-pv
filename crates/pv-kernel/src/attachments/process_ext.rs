//! 工艺与辅助附属件扩展几何生成（内部防冲/导流件、支承支座、安全泄放、夹套盘管、搅拌器、呼吸阀阻火器、牺牲阳极、排净放空）

use crate::main_parts::shell_wall_thickness_mm;
use crate::mesh_builders::{
    make_box, make_helical_tube_mesh, make_hollow_frustum, make_perforated_flange_ring,
    make_solid_cylinder, make_spherical_dished_head, make_uv_sphere, push_quad,
};
use crate::{EvaluatedScene, RenderPart};
use glam::{Mat4, Quat, Vec3};
use pv_geom::{CadMesh, PhysicalProps, formulas};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, InternalBaffleKind, JacketKind, MainComponent,
    MainComponentKind, PvDocument, SafetyReliefKind,
};
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;
use std::f32::consts::TAU;
use std::f64::consts::PI;

/// 生成扩展工艺与辅助附属件并汇入场景
#[allow(clippy::too_many_arguments, unused_variables)]
pub(super) fn build_process_attachment_ext(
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
            let att_extra = doc.get_attachment_extra(att.id);
            let parent_is_head = matches!(
                parent.kind,
                MainComponentKind::EllipticalHead { .. }
                    | MainComponentKind::SphericalDishedHead { .. }
                    | MainComponentKind::FlatCover { .. }
            );
            let mut local_mesh = CadMesh::default();
            match baffle_kind {
                InternalBaffleKind::ImpingementPlate => {
                    let plate_w = if att_extra.channel_width_mm > 40.0 {
                        (att_extra.channel_width_mm as f32).min(r * 1.65)
                    } else {
                        sz.min(r * 1.65)
                    };
                    let plate_h = sz.min(r * 1.65);
                    let r_mount = (r - 85.0).max(20.0);
                    let plate = make_box(thk, plate_w, plate_h);
                    local_mesh.append_transformed(
                        &plate,
                        rot * Mat4::from_translation(Vec3::new(r_mount, 0.0, z_pos)),
                    );
                    for dy in [-plate_w * 0.35, plate_w * 0.35] {
                        let leg = make_box(80.0, thk, 32.0);
                        local_mesh.append_transformed(
                            &leg,
                            rot * Mat4::from_translation(Vec3::new(r_mount + 40.0, dy, z_pos)),
                        );
                    }
                }
                InternalBaffleKind::VortexBreaker => {
                    // 挂于封头底部中心时严格居中对齐极轴并收缩半径防止穿出封头壁
                    let vb_sz = sz.min(r * 1.1);
                    let vb_h = if att_extra.channel_width_mm > 20.0 {
                        (att_extra.channel_width_mm as f32).min(r * 0.65)
                    } else {
                        vb_sz * 0.55
                    };
                    let r_cx = if parent_is_head {
                        0.0
                    } else {
                        (r - vb_sz * 0.32).max(20.0)
                    };
                    let b1 = make_box(vb_sz, thk, vb_h);
                    let b2 = make_box(thk, vb_sz, vb_h);
                    local_mesh.append_transformed(
                        &b1,
                        rot * Mat4::from_translation(Vec3::new(r_cx, 0.0, z_pos + vb_h * 0.5)),
                    );
                    local_mesh.append_transformed(
                        &b2,
                        rot * Mat4::from_translation(Vec3::new(r_cx, 0.0, z_pos + vb_h * 0.5)),
                    );
                }
                InternalBaffleKind::DistributorPipe => {
                    let pipe_sz = sz.min(r * 1.85);
                    let pipe_r = (pipe_sz * 0.08).clamp(20.0, 75.0);
                    let pipe = make_solid_cylinder(pipe_r, pipe_sz, 16);
                    let to_radial = Quat::from_rotation_arc(Vec3::Z, -Vec3::X);
                    local_mesh.append_transformed(
                        &pipe,
                        rot * Mat4::from_translation(Vec3::new(r, 0.0, z_pos))
                            * Mat4::from_quat(to_radial),
                    );
                }
                InternalBaffleKind::CenterStandpipe => {
                    // 内部竖直中心立管（严格按母壳内半径 shell_r_in 推算：DN2000 -> Φ325×8 L=1593 + 顶罩 Φ480×8）
                    let stand_ro = (shell_r_in * 0.1625).clamp(80.0, 220.0);
                    let stand_ri = (stand_ro - thk).max(stand_ro * 0.85);
                    let stand_h = sz.clamp(300.0, 4000.0);
                    let stand = make_hollow_frustum(
                        stand_ri,
                        stand_ro,
                        stand_ri,
                        stand_ro,
                        z_pos,
                        z_pos + stand_h,
                        28,
                        true,
                    );
                    local_mesh.append_transformed(&stand, Mat4::IDENTITY);

                    let hood_ro = (stand_ro * (240.0 / 162.5)).clamp(120.0, shell_r_in * 0.45);
                    let hood_ri = (hood_ro - thk).max(hood_ro * 0.88);
                    let hood_h = (stand_h * 0.1833).clamp(160.0, 420.0);
                    let hood_z0 = z_pos + stand_h - hood_h * 0.35;
                    let hood = make_hollow_frustum(
                        hood_ri,
                        hood_ro,
                        hood_ri,
                        hood_ro,
                        hood_z0,
                        hood_z0 + hood_h,
                        32,
                        true,
                    );
                    local_mesh.append_transformed(&hood, Mat4::IDENTITY);
                    let cap = make_solid_cylinder(hood_ro, thk, 32);
                    local_mesh.append_transformed(
                        &cap,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, hood_z0 + hood_h)),
                    );
                }
                InternalBaffleKind::HelicalGuideVane => {
                    let r_out = (shell_r_in - 25.0).max(200.0);
                    let r_in = (shell_r_in * 0.655).clamp(120.0, r_out - 120.0);
                    let blade_w = r_out - r_in;
                    let r_mid = 0.5 * (r_in + r_out);
                    let pitch_mm = sz.clamp(600.0, 4000.0);
                    let vane_sweep_deg = 120.0_f32;
                    let vane_sweep_rad = vane_sweep_deg.to_radians();
                    let segs = crate::scale_meridional_segs(16).clamp(24, 48);
                    let seg_arc = (r_mid * vane_sweep_rad / (segs as f32)).max(25.0);
                    let vane_rise = pitch_mm * (vane_sweep_deg / 360.0);
                    let helix_tilt = (pitch_mm / (TAU * r_mid)).atan();

                    for vane_idx in 0..3_usize {
                        let base_ang =
                            (*angle_deg as f32 + vane_sweep_deg * (vane_idx as f32)).to_radians();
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
                InternalBaffleKind::ChannelPassPartition => {
                    // 管箱分程隔板（3200）：按相邻圆筒/椭圆封头/碟形封头真实内腔轮廓裁剪，彻底消除方形穿模
                    let (plate_mesh, _) = build_channel_pass_partition_mesh(
                        doc, ap, parent, shell_r_in, sz, thk, z_pos, rot, &att_extra,
                    );
                    local_mesh.append_transformed(&plate_mesh, Mat4::IDENTITY);
                }
                InternalBaffleKind::LongitudinalBaffle => {
                    // 壳程纵向分程隔板（3670）：沿壳程全长 ltb_L1 剖分圆筒，并带两侧纵向密封扁钢条
                    let span_w = sz.min(shell_r_in * 1.98);
                    let ax_len = if att_extra.channel_width_mm > 80.0 {
                        att_extra.channel_width_mm as f32
                    } else {
                        parent.kind.axial_advance_mm() as f32
                    };
                    let plate = make_box(span_w, thk, ax_len);
                    local_mesh.append_transformed(
                        &plate,
                        rot * Mat4::from_translation(Vec3::new(0.0, 0.0, z_pos + ax_len * 0.5)),
                    );
                    for sx in [-0.5_f32, 0.5] {
                        let seal = make_box(thk * 1.4, thk * 2.2, ax_len);
                        local_mesh.append_transformed(
                            &seal,
                            rot * Mat4::from_translation(Vec3::new(
                                sx * (span_w - thk),
                                0.0,
                                z_pos + ax_len * 0.5,
                            )),
                        );
                    }
                }
                InternalBaffleKind::ShellOverflowBaffle => {
                    // 筒体溢流挡液隔板（3640）：在 z_pos 处按弓高占满筒底下半剖面弦板（防止矩形飞出圆壁）
                    let baffle_h = sz.clamp(80.0, r * 1.9);
                    let strips = 8_usize;
                    for i in 0..strips {
                        let h_frac = (i as f32 + 0.5) / strips as f32;
                        let dx_from_wall = h_frac * baffle_h;
                        let x_c = r - dx_from_wall;
                        let chord = (2.0 * (r * r - x_c * x_c).max(0.0).sqrt()).max(20.0);
                        let strip_h = (baffle_h / strips as f32) * 1.04;
                        let strip = make_box(strip_h, chord, thk);
                        local_mesh.append_transformed(
                            &strip,
                            rot * Mat4::from_translation(Vec3::new(-x_c, 0.0, z_pos)),
                        );
                    }
                }
                InternalBaffleKind::FloatingHeadHookRing => {
                    // 浮头勾圈与浮头球冠组件（3150）：按 ftbsh_loc 置于管束尾端，包含浮头管板 + 勾圈法兰 + 球冠封头
                    let ft_ri = (sz * 0.5).clamp(120.0, shell_r_in * 1.15);
                    let ft_ro = if att_extra.secondary_od_mm > f64::from(sz) {
                        (att_extra.secondary_od_mm * 0.5) as f32
                    } else {
                        ft_ri + 55.0
                    };
                    let hook_h = thk.clamp(24.0, 140.0);
                    let plate = make_solid_cylinder(ft_ri, hook_h, 40);
                    local_mesh.append_transformed(
                        &plate,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, z_pos)),
                    );
                    let hook_ring = make_perforated_flange_ring(
                        ft_ri * 0.92,
                        ft_ro,
                        z_pos + hook_h * 0.25,
                        z_pos + hook_h * 1.15,
                        0.5 * (ft_ri + ft_ro),
                        14.0,
                        20,
                        true,
                    );
                    local_mesh.append_transformed(&hook_ring, Mat4::IDENTITY);
                    let crown_r = if att_extra.secondary_radius_mm > f64::from(ft_ri * 0.9) {
                        att_extra.secondary_radius_mm as f32
                    } else {
                        ft_ri * 1.65
                    };
                    let dome_h = (crown_r - (crown_r * crown_r - ft_ri * ft_ri).max(0.0).sqrt())
                        .clamp(ft_ri * 0.16, ft_ri * 0.75);
                    let cap_thk = if att_extra.channel_width_mm > 4.0 {
                        (att_extra.channel_width_mm as f32).clamp(6.0, 36.0)
                    } else {
                        12.0
                    };
                    let cap = make_spherical_dished_head(
                        pv_model::SphericalHeadKind::SphericalCap,
                        ft_ri,
                        cap_thk,
                        dome_h,
                        crown_r,
                        0.0,
                        15.0,
                        false,
                        36,
                        12,
                        0.0,
                        &[],
                    );
                    local_mesh.append_transformed(
                        &cap,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, z_pos + hook_h)),
                    );
                }
                InternalBaffleKind::JacketHelicalBaffle => {
                    // 夹套外环隙螺旋导流板（3550）：贴合母壳外径向 SpiralBaffle_od 环隙连续螺旋展开
                    let shell_out_r = (parent_radius_mm as f32).max(150.0);
                    let outer_r = if att_extra.secondary_od_mm > parent_radius_mm * 2.05 {
                        (att_extra.secondary_od_mm * 0.5) as f32
                    } else {
                        shell_out_r + sz.clamp(25.0, 140.0)
                    };
                    let blade_w = (outer_r - shell_out_r).clamp(20.0, 160.0);
                    let r_mid = shell_out_r + blade_w * 0.5;
                    let pitch = if att_extra.pitch_mm > 30.0 {
                        att_extra.pitch_mm as f32
                    } else {
                        sz.clamp(80.0, 350.0)
                    };
                    let total_len = if att_extra.channel_width_mm > 100.0 {
                        att_extra.channel_width_mm as f32
                    } else {
                        parent.kind.axial_advance_mm() as f32
                    };
                    let turns = (total_len / pitch).clamp(1.0, 40.0);
                    let segs = ((turns * 18.0).ceil() as usize).clamp(18, 420);
                    let sweep = turns * TAU;
                    let step_a = sweep / segs as f32;
                    let seg_arc = (r_mid * step_a).max(20.0);
                    let tilt = (pitch / (TAU * r_mid)).atan();
                    for s in 0..segs {
                        let frac = (s as f32 + 0.5) / segs as f32;
                        let a = (*angle_deg as f32).to_radians() + sweep * frac;
                        let z_seg = z_pos + total_len * frac;
                        let strip = make_box(blade_w, seg_arc * 1.06, thk);
                        let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z_seg))
                            * Mat4::from_rotation_z(a)
                            * Mat4::from_translation(Vec3::new(r_mid, 0.0, 0.0))
                            * Mat4::from_rotation_x(tilt);
                        local_mesh.append_transformed(&strip, xf);
                    }
                }
                InternalBaffleKind::InternalSlopeLadder => {
                    // 容器内部斜梯（3460）：严格约束在圆腔弦高之内，斜梁沿 Z 轴建模绕 Y 轴倾斜对齐踏步
                    let w_lad = sz.clamp(260.0, r * 0.9);
                    let x_chord =
                        ((r * r - (0.5 * w_lad).powi(2)).max(0.0).sqrt() - 35.0).max(120.0);
                    let span_h = (x_chord * 1.65).clamp(240.0, 2600.0);
                    let slope_rad = (att_extra.slope_deg as f32).clamp(25.0, 70.0).to_radians();
                    let parent_len = parent.kind.axial_advance_mm() as f32;
                    let raw_run_z = span_h / slope_rad.tan();
                    let run_z = if parent_len > 500.0 {
                        raw_run_z.min((parent_len - z_pos - 80.0).max(span_h * 0.45))
                    } else {
                        raw_run_z
                    };
                    let beam_len = span_h.hypot(run_z);
                    let eff_slope_rad = span_h.atan2(run_z);
                    let mid_z = z_pos + run_z * 0.5;
                    let mid_x = -x_chord * 0.05;
                    for side in [-0.5_f32, 0.5] {
                        let beam = make_box(56.0, 24.0, beam_len);
                        local_mesh.append_transformed(
                            &beam,
                            rot * Mat4::from_translation(Vec3::new(mid_x, side * w_lad, mid_z))
                                * Mat4::from_rotation_y(-eff_slope_rad),
                        );
                    }
                    let steps = ((span_h / 260.0).floor() as usize).clamp(3, 18);
                    for st in 0..=steps {
                        let frac = st as f32 / steps as f32 - 0.5;
                        let px = mid_x - frac * span_h;
                        let pz = mid_z + frac * run_z;
                        let tread = make_box(22.0, w_lad, 160.0);
                        local_mesh.append_transformed(
                            &tread,
                            rot * Mat4::from_translation(Vec3::new(px, 0.0, pz)),
                        );
                    }
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let solid_vol = match baffle_kind {
                InternalBaffleKind::ImpingementPlate => {
                    (*size_mm * *size_mm * *thickness_mm * 1.25) / 1e9
                }
                InternalBaffleKind::VortexBreaker => {
                    (2.0 * *size_mm * (*size_mm * 0.55) * *thickness_mm) / 1e9
                }
                InternalBaffleKind::DistributorPipe => {
                    let pipe_d = (*size_mm * 0.16).clamp(40.0, 150.0);
                    formulas::cylinder_solid_volume_m3(pipe_d, *thickness_mm, *size_mm)
                }
                InternalBaffleKind::CenterStandpipe => {
                    let stand_d = (parent_radius_mm * 0.325).clamp(160.0, 440.0);
                    let hood_d = (stand_d * (480.0 / 325.0)).clamp(240.0, parent_radius_mm * 0.9);
                    let hood_h = (*size_mm * 0.1833).clamp(160.0, 420.0);
                    formulas::cylinder_solid_volume_m3(
                        stand_d - *thickness_mm,
                        *thickness_mm,
                        *size_mm,
                    ) + formulas::cylinder_solid_volume_m3(
                        hood_d - *thickness_mm,
                        *thickness_mm,
                        hood_h,
                    ) + (PI * (hood_d * 0.5).powi(2) * *thickness_mm) / 1e9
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
                InternalBaffleKind::ChannelPassPartition => {
                    let (_, area_mm2) = build_channel_pass_partition_mesh(
                        doc, ap, parent, shell_r_in, sz, thk, z_pos, rot, &att_extra,
                    );
                    (area_mm2 * *thickness_mm) / 1e9
                }
                InternalBaffleKind::LongitudinalBaffle => {
                    let l = if att_extra.channel_width_mm > 50.0 {
                        att_extra.channel_width_mm
                    } else {
                        *size_mm
                    };
                    (*size_mm * l * *thickness_mm) / 1e9
                }
                InternalBaffleKind::ShellOverflowBaffle => {
                    (0.45 * *size_mm * parent_radius_mm * *thickness_mm) / 1e9
                }
                InternalBaffleKind::FloatingHeadHookRing => {
                    (PI * (*size_mm * 0.5).powi(2) * *thickness_mm) / 1e9
                }
                InternalBaffleKind::JacketHelicalBaffle => {
                    let l = if att_extra.channel_width_mm > 100.0 {
                        att_extra.channel_width_mm
                    } else {
                        parent.kind.axial_advance_mm()
                    };
                    let p = if att_extra.pitch_mm > 20.0 {
                        att_extra.pitch_mm
                    } else {
                        120.0
                    };
                    let turns = (l / p).max(1.0);
                    (turns * std::f64::consts::TAU * parent_radius_mm * *size_mm * *thickness_mm)
                        / 1e9
                }
                InternalBaffleKind::InternalSlopeLadder => {
                    (*size_mm * 1200.0 * *thickness_mm * 0.25) / 1e9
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
                mesh: world_mesh.into(),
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
            let att_extra = doc.get_attachment_extra(att.id);
            let n = (*count).clamp(2, 8);
            let h = (*support_height_mm as f32).clamp(160.0, 1800.0);
            let w = (*base_width_mm as f32).clamp(140.0, 1800.0);
            let z_top = *axial_offset_mm as f32;
            let mut local_mesh = CadMesh::default();
            if att_extra.sub_mode == "HORIZ_BRACKET" {
                // 卧式平台托架梁 / 平台支耳（3310/3510）：在 +X_local(世界竖直上) 的平台下方与筒体肩部之间水平架梁与撑耳
                let x_top = (att_extra.bracket_height_mm as f32).max(r + 60.0);
                let y_c = att_extra.bracket_y_mm as f32;
                let span_y = (att_extra.channel_width_mm as f32).clamp(240.0, 2200.0);
                let shoulder_x = if y_c.abs() < r {
                    (r * r - y_c * y_c).max(0.0).sqrt()
                } else {
                    0.0
                };
                // 水平槽钢主梁（横贯 Y 方向撑平台）
                let beam = make_box(120.0, span_y, 70.0);
                local_mesh.append_transformed(
                    &beam,
                    Mat4::from_translation(Vec3::new(x_top - 60.0, y_c, z_top)),
                );
                // 贴壳竖向支撑柱与垫板
                let strut_h = (x_top - 60.0 - shoulder_x).max(60.0);
                let strut = make_box(strut_h, 75.0, 75.0);
                let y_strut = if y_c.abs() > 10.0 { y_c } else { 0.0 };
                local_mesh.append_transformed(
                    &strut,
                    Mat4::from_translation(Vec3::new(shoulder_x + strut_h * 0.5, y_strut, z_top)),
                );
                if *has_repad {
                    let pad = make_box(16.0, 240.0, 170.0);
                    local_mesh.append_transformed(
                        &pad,
                        Mat4::from_translation(Vec3::new(shoulder_x + 8.0, y_strut, z_top)),
                    );
                }
            } else {
                let z_bot = z_top - h;
                for i in 0..n {
                    let ang =
                        (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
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
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let one_vol =
                (f64::from(w) * f64::from(w) * 22.0 + f64::from(w) * f64::from(h) * 44.0) / 1e9;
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
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::SafetyReliefDevice {
            device_kind,
            dn_mm,
            outlet_dn_mm,
            set_pressure_mpa,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            axial_datum,
        } => {
            let eff_axial_mm =
                ap.resolve_attachment_axial_mm(parent.id, *axial_offset_mm, *axial_datum);
            let r_in = (*dn_mm * 0.5).clamp(12.0, 120.0) as f32;
            let r_out = r_in + 6.0;
            let out_dn_eff = if *outlet_dn_mm > 0.0 {
                *outlet_dn_mm
            } else {
                *dn_mm * 1.25
            };
            let out_r_in = (out_dn_eff * 0.5).clamp(15.0, 220.0) as f32;
            let out_r_out = out_r_in + 6.0;
            let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 160.0);
            let start_r = (parent_radius_mm as f32 * 0.88).max(10.0);
            let mut local_mesh =
                make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 24, true);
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
            // 阀体与弹簧罩 / 爆破片夹持器（出口接管按 outlet_dn_mm 驱动）
            match device_kind {
                SafetyReliefKind::SafetyValve => {
                    let bonnet = make_solid_cylinder(r_out * 1.15, 220.0, 20);
                    local_mesh.append_transformed(
                        &bonnet,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj)),
                    );
                    let outlet = make_solid_cylinder(out_r_out, 130.0, 18);
                    let to_side = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                    local_mesh.append_transformed(
                        &outlet,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 65.0))
                            * Mat4::from_quat(to_side),
                    );
                    if *outlet_dn_mm > 0.0 {
                        let out_flg_ro = out_r_out + (out_r_out * 0.5).clamp(22.0, 55.0);
                        let out_flg = make_perforated_flange_ring(
                            out_r_in,
                            out_flg_ro,
                            112.0,
                            130.0,
                            (out_r_out + out_flg_ro) * 0.52,
                            ((out_flg_ro - out_r_out) * 0.17).clamp(4.0, 10.0),
                            if out_dn_eff >= 100.0 { 8 } else { 4 },
                            true,
                        );
                        local_mesh.append_transformed(
                            &out_flg,
                            Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 65.0))
                                * Mat4::from_quat(to_side),
                        );
                    }
                }
                SafetyReliefKind::RuptureDisc => {
                    let holder = make_solid_cylinder(flg_ro * 1.05, 68.0, 24);
                    local_mesh.append_transformed(
                        &holder,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj)),
                    );
                }
                SafetyReliefKind::ValveAndDisc => {
                    let holder = make_solid_cylinder(flg_ro * 1.05, 68.0, 24);
                    local_mesh.append_transformed(
                        &holder,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj)),
                    );
                    let bonnet = make_solid_cylinder(r_out * 1.15, 220.0, 20);
                    local_mesh.append_transformed(
                        &bonnet,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 68.0)),
                    );
                    let outlet = make_solid_cylinder(out_r_out, 130.0, 18);
                    let to_side = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                    local_mesh.append_transformed(
                        &outlet,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 130.0))
                            * Mat4::from_quat(to_side),
                    );
                }
            }
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, eff_axial_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 260.0));
            let outlet_bonus = if *outlet_dn_mm > *dn_mm {
                (*outlet_dn_mm - *dn_mm) * 0.14
            } else {
                0.0
            };
            let weight = match device_kind {
                SafetyReliefKind::SafetyValve => (14.0 + *dn_mm * 0.42 + outlet_bonus).max(16.0),
                SafetyReliefKind::RuptureDisc => (6.0 + *dn_mm * 0.16).max(8.0),
                SafetyReliefKind::ValveAndDisc => (20.0 + *dn_mm * 0.56 + outlet_bonus).max(24.0),
            };
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight
                    / (if rho > 100.0 {
                        rho
                    } else {
                        CARBON_STEEL_DENSITY_KG_M3
                    }),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.22 + (out_dn_eff - *dn_mm).max(0.0) * 0.001,
                inner_area_m2: 0.0,
                cg_offset_mm: eff_axial_mm,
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
                mesh: world_mesh.into(),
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
            let r_shell = parent_radius_mm as f32 + shell_wall_thickness_mm(&parent.kind) as f32;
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
                        let cap = make_hollow_frustum(
                            r_shell,
                            ro,
                            r_shell,
                            ro,
                            z_end,
                            z_end + thk,
                            44,
                            true,
                        );
                        local_mesh.append_transformed(&cap, Mat4::IDENTITY);
                    }
                    formulas::cylinder_solid_volume_m3(
                        f64::from(ri * 2.0),
                        *wall_thickness_mm,
                        *jacket_length_mm,
                    )
                }
                JacketKind::HalfPipeCoil => {
                    let att_extra = doc.get_attachment_extra(att.id);
                    let pipe_r = ((*gap_or_pipe_dn_mm * 0.5) as f32).clamp(14.0, 90.0);
                    let pitch = (*coil_pitch_mm as f32).max(pipe_r * 2.2);
                    let is_half = att_extra.coil_radius_mm <= 40.0 || att_extra.coil_half_pipe;
                    let coil_r = if att_extra.coil_radius_mm > 40.0 {
                        att_extra.coil_radius_mm as f32
                    } else if is_half {
                        parent_radius_mm as f32
                    } else {
                        parent_radius_mm as f32 + pipe_r
                    };
                    let in_rad = (att_extra.coil_inlet_angle_deg as f32).to_radians();
                    let coil =
                        make_helical_tube_mesh(coil_r, pipe_r, z0, j_len, pitch, is_half, in_rad);
                    local_mesh.append_transformed(&coil, Mat4::IDENTITY);
                    // 进出口径向接管短管及连接法兰示意
                    let out_rad = (att_extra.coil_outlet_angle_deg as f32).to_radians();
                    for (z_stub, ang_stub) in [(z0, in_rad), (z0 + j_len, out_rad)] {
                        let r_stub_base = if att_extra.coil_inside {
                            coil_r
                        } else {
                            coil_r.max(parent_radius_mm as f32)
                        };
                        let stub_l = if att_extra.coil_inside {
                            (parent_radius_mm as f32 - coil_r + 180.0).clamp(150.0, 600.0)
                        } else {
                            160.0
                        };
                        let stub = make_box(stub_l, pipe_r * 1.4, pipe_r * 1.4);
                        local_mesh.append_transformed(
                            &stub,
                            Mat4::from_translation(Vec3::new(0.0, 0.0, z_stub))
                                * Mat4::from_rotation_z(ang_stub)
                                * Mat4::from_translation(Vec3::new(
                                    r_stub_base + stub_l * 0.5,
                                    0.0,
                                    0.0,
                                )),
                        );
                    }
                    let turns = (j_len / pitch).max(1.0);
                    let coil_len_m = f64::from(turns) * PI * (f64::from(coil_r) * 2.0) / 1000.0;
                    let arc_sec_m2 = (if is_half { 0.5 } else { 1.0 })
                        * PI
                        * (*gap_or_pipe_dn_mm / 1000.0)
                        * (*wall_thickness_mm / 1000.0);
                    coil_len_m * arc_sec_m2
                }
            };
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let weight = (solid_vol * rho).max(15.0);
            let outer_area = PI
                * ((parent_radius_mm * 2.0 + 2.0 * *gap_or_pipe_dn_mm) / 1000.0)
                * (*jacket_length_mm / 1000.0);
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
                mesh: world_mesh.into(),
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
            let imp_d = (*impeller_diameter_mm as f32)
                .clamp(200.0, (parent_radius_mm as f32 * 1.7).max(300.0));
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
            local_mesh
                .append_transformed(&stand, Mat4::from_translation(Vec3::new(0.0, 0.0, z_mount)));
            let motor = make_solid_cylinder(shaft_r * 3.2, 420.0, 18);
            local_mesh.append_transformed(
                &motor,
                Mat4::from_translation(Vec3::new(0.0, 0.0, z_mount + 280.0)),
            );
            // 多层四叶桨叶
            for s in 0..stages {
                let z_imp =
                    z_mount - shaft_l + 240.0 + (s as f32) * (shaft_l * 0.55 / (stages as f32));
                let hub = make_solid_cylinder(shaft_r * 1.8, 95.0, 16);
                local_mesh.append_transformed(
                    &hub,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, z_imp - 47.5)),
                );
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
            let shaft_wt =
                PI * (*shaft_diameter_mm / 2000.0).powi(2) * (*shaft_length_mm / 1000.0) * rho;
            let motor_wt = (45.0 + *motor_power_kw * 14.0).max(55.0);
            let imp_wt = f64::from(stages) * (*impeller_diameter_mm / 1000.0) * 26.0;
            let weight = shaft_wt + motor_wt + imp_wt;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight
                    / (if rho > 100.0 {
                        rho
                    } else {
                        CARBON_STEEL_DENSITY_KG_M3
                    }),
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
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::BreatherAndArrestor {
            dn_mm,
            outlet_dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_flame_arrestor,
            axial_datum,
        } => {
            let eff_axial_mm =
                ap.resolve_attachment_axial_mm(parent.id, *axial_offset_mm, *axial_datum);
            let r_in = (*dn_mm * 0.5).clamp(25.0, 180.0) as f32;
            let r_out = r_in + 6.0;
            let out_dn_eff = if *outlet_dn_mm > 0.0 {
                *outlet_dn_mm
            } else {
                *dn_mm
            };
            let out_r_out = ((out_dn_eff * 0.5).clamp(25.0, 220.0) as f32) + 6.0;
            let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 160.0);
            let start_r = (parent_radius_mm as f32 * 0.88).max(10.0);
            let mut local_mesh =
                make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 24, true);
            let mut top_z = proj;
            if *has_flame_arrestor {
                // 阻火器波纹芯壳体
                let arr = make_solid_cylinder(r_out * 1.85, 130.0, 24);
                local_mesh
                    .append_transformed(&arr, Mat4::from_translation(Vec3::new(0.0, 0.0, top_z)));
                top_z += 130.0;
            }
            // 呼吸阀防雨帽罩（呼出侧直径受 outlet_dn_mm 影响）
            let hood = make_solid_cylinder(out_r_out * 2.15, 110.0, 24);
            local_mesh
                .append_transformed(&hood, Mat4::from_translation(Vec3::new(0.0, 0.0, top_z)));
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, eff_axial_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, top_z + 160.0));
            let outlet_factor = if *outlet_dn_mm > *dn_mm {
                1.0 + ((*outlet_dn_mm - *dn_mm) / (*dn_mm).max(50.0)) * 0.25
            } else {
                1.0
            };
            let weight = (12.0 + *dn_mm * 0.16)
                * if *has_flame_arrestor { 1.65 } else { 1.0 }
                * outlet_factor;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight
                    / (if rho > 100.0 {
                        rho
                    } else {
                        CARBON_STEEL_DENSITY_KG_M3
                    }),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.35 + (out_dn_eff - *dn_mm).max(0.0) * 0.001,
                inner_area_m2: 0.0,
                cg_offset_mm: eff_axial_mm,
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
                mesh: world_mesh.into(),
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
                cg_offset_mm: *axial_start_mm
                    + 0.5 * f64::from(n.saturating_sub(1)) * *axial_spacing_mm,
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
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::DrainAndVentSet {
            dn_mm,
            outlet_dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_siphon_or_elbow,
            elbow_drop_height_mm,
            has_skirt_sleeve,
            axial_datum,
            ..
        } => {
            let eff_axial_mm =
                ap.resolve_attachment_axial_mm(parent.id, *axial_offset_mm, *axial_datum);
            let r_in = (*dn_mm * 0.5).clamp(10.0, 260.0) as f32;
            let wall_mm = if *dn_mm >= 150.0 { 8.0 } else { 5.0 };
            let r_out = r_in + wall_mm as f32;
            let out_dn_eff = if *outlet_dn_mm > 0.0 {
                *outlet_dn_mm
            } else {
                *dn_mm
            };
            let out_r_in = (out_dn_eff * 0.5).clamp(10.0, 260.0) as f32;
            let out_wall_mm = if out_dn_eff >= 150.0 { 8.0 } else { 5.0 };
            let out_r_out = out_r_in + out_wall_mm as f32;
            let flg_ro = out_r_out + (out_r_out * 0.55).clamp(24.0, 75.0);
            let is_bottom_head = matches!(
                parent.kind,
                MainComponentKind::EllipticalHead { flipped: true, .. }
                    | MainComponentKind::SphericalDishedHead { flipped: true, .. }
            );

            let (world_mesh, tip_world, pipe_len) = if is_bottom_head && *has_siphon_or_elbow {
                // 塔器下封头底排净 90° 弯管穿裙座引出（优先使用 elbow_drop_height_mm，回退兼容旧文档 axial_offset_mm）
                let drop_h = if *elbow_drop_height_mm > 10.0 {
                    (*elbow_drop_height_mm as f32).clamp(120.0, 3000.0)
                } else if *axial_offset_mm > 80.0 {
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
                let elbow_knee = make_uv_sphere(
                    r_out.max(out_r_out) * 1.12,
                    Vec3::new(0.0, 0.0, -drop_h),
                    16,
                    12,
                );
                local_mesh.append_transformed(&elbow_knee, Mat4::IDENTITY);
                // 3) 水平穿裙座引出管（按 outlet_dn_mm 建管径）
                let h_pipe = make_hollow_frustum(
                    out_r_in, out_r_out, out_r_in, out_r_out, 0.0, horiz_len, 24, true,
                );
                local_mesh.append_transformed(
                    &h_pipe,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, -drop_h))
                        * Mat4::from_quat(to_radial),
                );
                // 4) SH/T 3096 穿裙座加强套管（受 has_skirt_sleeve 开关驱动）
                if *has_skirt_sleeve {
                    let sleeve_r_in = out_r_out + 12.0;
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
                        Mat4::from_translation(Vec3::new(0.0, 0.0, -drop_h))
                            * Mat4::from_quat(to_radial),
                    );
                }
                // 5) 水平出口端法兰盘（带螺栓通孔）
                let dv_n_bolts = if out_dn_eff >= 150.0 { 8 } else { 4 };
                let dv_bcd = (out_r_out + flg_ro) * 0.52;
                let dv_hole_r = ((flg_ro - out_r_out) * 0.17).clamp(4.0, 11.0);
                let flg = make_perforated_flange_ring(
                    out_r_in,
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
                    Mat4::from_translation(Vec3::new(0.0, 0.0, -drop_h))
                        * Mat4::from_quat(to_radial),
                );

                let mut wm = CadMesh::default();
                wm.append_transformed(&local_mesh, parent_to_world);
                let tip_local = Vec3::new(0.0, 0.0, -drop_h) + radial_dir * (horiz_len + 90.0);
                let tip = parent_to_world.transform_point3(tip_local);
                (wm, tip, f64::from(drop_h) + f64::from(horiz_len))
            } else {
                let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 120.0);
                let start_r = (parent_radius_mm as f32 * 0.86).max(10.0);
                let mut local_mesh =
                    make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 22, true);
                let dv_n_bolts = if out_dn_eff >= 150.0 { 8 } else { 4 };
                let dv_bcd = (out_r_out + flg_ro) * 0.52;
                let dv_hole_r = ((flg_ro - out_r_out) * 0.17).clamp(4.0, 11.0);
                let elbow_drop = if *elbow_drop_height_mm > 10.0 {
                    (*elbow_drop_height_mm as f32).clamp(120.0, 3000.0)
                } else {
                    160.0
                };
                if *has_siphon_or_elbow {
                    let elbow = make_solid_cylinder(out_r_out, elbow_drop, 18);
                    let to_side = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                    local_mesh.append_transformed(
                        &elbow,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj))
                            * Mat4::from_quat(to_side),
                    );
                    let flg = make_perforated_flange_ring(
                        out_r_in, flg_ro, 0.0, 20.0, dv_bcd, dv_hole_r, dv_n_bolts, true,
                    );
                    local_mesh.append_transformed(
                        &flg,
                        Mat4::from_translation(Vec3::new(elbow_drop, 0.0, proj))
                            * Mat4::from_quat(to_side),
                    );
                } else {
                    let flg = make_perforated_flange_ring(
                        out_r_in,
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
                if *has_skirt_sleeve {
                    let sleeve_r_in = r_out + 12.0;
                    let sleeve_r_out = sleeve_r_in + 12.0;
                    let r_skirt = (parent_radius_mm as f32 + 20.0).min(proj - 30.0);
                    let sleeve = make_hollow_frustum(
                        sleeve_r_in,
                        sleeve_r_out,
                        sleeve_r_in,
                        sleeve_r_out,
                        (r_skirt - 50.0).max(start_r),
                        (r_skirt + 50.0).min(proj),
                        20,
                        true,
                    );
                    local_mesh.append_transformed(&sleeve, Mat4::IDENTITY);
                }
                let ang = (*angle_deg as f32).to_radians();
                let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
                let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
                let xform = parent_to_world
                    * Mat4::from_translation(Vec3::new(0.0, 0.0, eff_axial_mm as f32))
                    * Mat4::from_quat(rot);
                let mut wm = CadMesh::default();
                wm.append_transformed(&local_mesh, xform);
                let tip = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 80.0));
                let len = (f64::from(proj) - parent_radius_mm).max(120.0)
                    + if *has_siphon_or_elbow {
                        f64::from(elbow_drop) + 20.0
                    } else {
                        0.0
                    };
                (wm, tip, len)
            };
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let sleeve_wt = if *has_skirt_sleeve { 3.2 } else { 0.0 };
            let eff_dia_mm = 0.5 * (*dn_mm + out_dn_eff);
            let eff_wall_mm = 0.5 * (wall_mm + out_wall_mm);
            let solid_vol =
                formulas::cylinder_solid_volume_m3(eff_dia_mm, eff_wall_mm, pipe_len) + 0.0012;
            let weight = (solid_vol * rho + sleeve_wt).max(3.5);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol + sleeve_wt / rho.max(7850.0),
                internal_volume_m3: formulas::cylinder_internal_volume_m3(eff_dia_mm, pipe_len),
                outer_area_m2: PI
                    * ((eff_dia_mm + 2.0 * eff_wall_mm) / 1000.0)
                    * (pipe_len / 1000.0),
                inner_area_m2: PI * (eff_dia_mm / 1000.0) * (pipe_len / 1000.0),
                cg_offset_mm: eff_axial_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * (eff_dia_mm + eff_wall_mm),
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
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::CustomPart {
            shape,
            axial_offset_mm,
            angle_deg,
            radial_offset_mm,
            rot_deg,
            override_weight_kg,
            ..
        } => {
            let mut imported_exact_props = None;
            let local_mesh = match shape {
                pv_model::CustomPartShape::Box {
                    length_mm,
                    width_mm,
                    height_mm,
                } => make_box(
                    (*length_mm as f32).clamp(10.0, 20000.0),
                    (*width_mm as f32).clamp(10.0, 20000.0),
                    (*height_mm as f32).clamp(10.0, 20000.0),
                ),
                pv_model::CustomPartShape::Cylinder {
                    od_mm,
                    id_mm,
                    length_mm,
                } => {
                    let ro = (*od_mm as f32 * 0.5).clamp(5.0, 10000.0);
                    let len = (*length_mm as f32).clamp(10.0, 20000.0);
                    if *id_mm > 0.5 && *id_mm < *od_mm - 1.0 {
                        let ri = (*id_mm as f32 * 0.5).clamp(1.0, ro - 0.5);
                        make_hollow_frustum(ri, ro, ri, ro, 0.0, len, 32, true)
                    } else {
                        make_solid_cylinder(ro, len, 32)
                    }
                }
                pv_model::CustomPartShape::RevolvedProfile { profile_rz_mm } => {
                    let mut m = CadMesh::default();
                    for seg in profile_rz_mm.windows(2) {
                        let r0 = (seg[0][0] as f32).clamp(1.0, 10000.0);
                        let z0 = seg[0][1] as f32;
                        let r1 = (seg[1][0] as f32).clamp(1.0, 10000.0);
                        let z1 = seg[1][1] as f32;
                        let dz = (z1 - z0).abs();
                        if dz < 0.5 {
                            continue;
                        }
                        let (rb, rt, z_min) = if z1 >= z0 { (r0, r1, z0) } else { (r1, r0, z1) };
                        let piece = make_hollow_frustum(0.0, rb, 0.0, rt, 0.0, dz, 32, true);
                        m.append_transformed(
                            &piece,
                            Mat4::from_translation(Vec3::new(0.0, 0.0, z_min)),
                        );
                    }
                    if m.vertices.is_empty() {
                        make_solid_cylinder(80.0, 160.0, 24)
                    } else {
                        m
                    }
                }
                pv_model::CustomPartShape::ExternalMesh { mesh_path, scale } => {
                    let p = std::path::Path::new(mesh_path.trim());
                    match load_custom_part_mesh(p) {
                        Ok(loaded) if !loaded.mesh.vertices.is_empty() => {
                            let (mesh, scaled_props) = scale_loaded_custom_part(loaded, *scale);
                            imported_exact_props = scaled_props;
                            mesh
                        }
                        _ => make_box(240.0, 240.0, 240.0),
                    }
                }
                pv_model::CustomPartShape::ImportedBrep {
                    brep_record_json,
                    scale,
                    features,
                    ..
                } => {
                    #[cfg(feature = "solidcore-brep")]
                    {
                        match load_persisted_brep_custom_part(brep_record_json, features) {
                            Ok(loaded) => {
                                let (mesh, scaled_props) = scale_loaded_custom_part(loaded, *scale);
                                imported_exact_props = scaled_props;
                                mesh
                            }
                            Err(error) => {
                                scene.modeling_warnings.push(crate::ModelingWarning {
                                    node_id: Some(att.id),
                                    part_name: att.name.clone(),
                                    code: "CUSTOM_PART_BREP_REBUILD_FAILED",
                                    message: format!("自定义件 B-Rep 重建失败：{error}"),
                                    severity: crate::ModelingWarningSeverity::Error,
                                });
                                CadMesh::default()
                            }
                        }
                    }
                    #[cfg(not(feature = "solidcore-brep"))]
                    {
                        let _ = (brep_record_json, features, scale);
                        scene.modeling_warnings.push(crate::ModelingWarning {
                            node_id: Some(att.id),
                            part_name: att.name.clone(),
                            code: "CUSTOM_PART_BREP_FEATURE_REQUIRED",
                            message: "自定义件需要启用 B-Rep 内核才能显示".to_string(),
                            severity: crate::ModelingWarningSeverity::Error,
                        });
                        CadMesh::default()
                    }
                }
            };

            let ext = imported_exact_props
                .map(|props| props.bounding_extents_mm)
                .unwrap_or_else(|| shape.bounding_extents_mm());
            let rad_r = if *radial_offset_mm > 1.0 {
                *radial_offset_mm as f32
            } else {
                parent_radius_mm as f32 + (ext[0] as f32 * 0.5)
            };
            let ang = (*angle_deg as f32).to_radians();
            let local_rot = Mat4::from_quat(Quat::from_euler(
                glam::EulerRot::XYZ,
                (rot_deg[0] as f32).to_radians(),
                (rot_deg[1] as f32).to_radians(),
                (rot_deg[2] as f32).to_radians(),
            ));
            let local_xf = Mat4::from_translation(Vec3::new(
                rad_r * ang.cos(),
                rad_r * ang.sin(),
                *axial_offset_mm as f32,
            )) * Mat4::from_rotation_z(ang)
                * local_rot;
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world * local_xf);
            let aabb = world_mesh.compute_aabb();
            let cg = aabb.center();
            let solid_vol = imported_exact_props
                .map(|props| props.volume_m3)
                .unwrap_or_else(|| shape.estimated_volume_m3());
            let weight = override_weight_kg
                .filter(|w| w.is_finite() && *w >= 0.0)
                .unwrap_or(solid_vol * rho);
            let outer_area = imported_exact_props
                .map(|props| props.outer_area_m2)
                .unwrap_or_else(|| shape.estimated_outer_area_m2());
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: outer_area,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: ext[0].max(ext[1]),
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
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: None,
            });
        }
        _ => {}
    }
}

#[derive(Debug, Clone, Copy)]
struct ImportedExactProps {
    volume_m3: f64,
    outer_area_m2: f64,
    bounding_extents_mm: [f64; 3],
}

/// 采样管箱/封头连续内腔在局部 Z 坐标处的内半径（mm），遇管板/平盖或壳体边界返回 `None`
fn channel_cavity_inner_radius_mm(z: f32, segs_z: &[(f32, f32, &MainComponent)]) -> Option<f32> {
    let mut best: Option<f32> = None;
    for &(z0, z1, mc) in segs_z {
        if z < z0 - 0.5 || z > z1 + 0.5 {
            continue;
        }
        let r_opt = match &mc.kind {
            MainComponentKind::Cylinder {
                inner_diameter_mm, ..
            }
            | MainComponentKind::EquipmentFlange {
                inner_diameter_mm, ..
            }
            | MainComponentKind::ExpansionJoint {
                inner_diameter_mm, ..
            } => Some((*inner_diameter_mm * 0.5) as f32),
            MainComponentKind::Gasket {
                inner_diameter_mm,
                radial_expand_mm,
                ..
            } => Some(((*inner_diameter_mm + *radial_expand_mm) * 0.5) as f32),
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                length_mm,
                ..
            } => {
                let t = ((z - z0) / (*length_mm as f32).max(1.0)).clamp(0.0, 1.0);
                Some(0.5 * (*d1_mm as f32 + (*d2_mm - *d1_mm) as f32 * t))
            }
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                straight_flange_mm,
                flipped,
                ..
            } => {
                let ri = (*inner_diameter_mm * 0.5) as f32;
                let hi = (*inner_diameter_mm * 0.25) as f32;
                let sf = (*straight_flange_mm as f32).max(0.0);
                let u = (z - z0).clamp(0.0, hi + sf);
                if *flipped {
                    if u >= hi {
                        Some(ri)
                    } else {
                        let d = ((hi - u) / hi.max(1.0)).clamp(0.0, 1.0);
                        Some(ri * (1.0 - d * d).max(0.0).sqrt())
                    }
                } else if u <= sf {
                    Some(ri)
                } else {
                    let d = ((u - sf) / hi.max(1.0)).clamp(0.0, 1.0);
                    Some(ri * (1.0 - d * d).max(0.0).sqrt())
                }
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
                let ri = (*inner_diameter_mm * 0.5) as f32;
                let hi = pv_model::spherical_head_dome_height_mm(
                    *head_kind,
                    *inner_diameter_mm,
                    *crown_radius_mm,
                    *knuckle_radius_mm,
                ) as f32;
                let sf = (*straight_flange_mm as f32).max(0.0);
                let u = (z - z0).clamp(0.0, hi + sf);
                if *flipped {
                    if u >= hi {
                        Some(ri)
                    } else {
                        let d = ((hi - u) / hi.max(1.0)).clamp(0.0, 1.0);
                        Some(ri * (1.0 - d * d).max(0.0).sqrt())
                    }
                } else if u <= sf {
                    Some(ri)
                } else {
                    let d = ((u - sf) / hi.max(1.0)).clamp(0.0, 1.0);
                    Some(ri * (1.0 - d * d).max(0.0).sqrt())
                }
            }
            _ => None,
        };
        if let Some(r_val) = r_opt {
            best = Some(match best {
                Some(prev_r) => prev_r.min(r_val),
                None => r_val,
            });
        }
    }
    best
}

/// 将 `(z, half_width)` 轮廓曲线扫掠为闭合水密隔板实体（位于 X-Z 平面，Y 方向厚度 `thk`）
fn build_contoured_plate_prism(profile: &[(f32, f32)], thk: f32) -> (CadMesh, f64) {
    let mut mesh = CadMesh::default();
    if profile.len() < 2 {
        return (mesh, 0.0);
    }
    let ht = (thk * 0.5).max(1.0);
    let n_front = Vec3::new(0.0, -1.0, 0.0);
    let n_back = Vec3::new(0.0, 1.0, 0.0);
    let mut area_mm2 = 0.0_f64;

    for pair in profile.windows(2) {
        let (z0, w0) = pair[0];
        let (z1, w1) = pair[1];
        let dz = z1 - z0;
        if dz <= 1e-3 {
            continue;
        }
        area_mm2 += f64::from(w0 + w1) * f64::from(dz);

        let dw = w1 - w0;
        let nr = Vec3::new(dz, 0.0, -dw).normalize_or_zero();
        let nl = Vec3::new(-dz, 0.0, -dw).normalize_or_zero();

        // 前板面 (-Y)
        push_quad(
            &mut mesh,
            Vec3::new(-w0, -ht, z0),
            Vec3::new(w0, -ht, z0),
            Vec3::new(w1, -ht, z1),
            Vec3::new(-w1, -ht, z1),
            n_front,
            n_front,
            n_front,
            n_front,
        );
        // 后板面 (+Y)
        push_quad(
            &mut mesh,
            Vec3::new(w0, ht, z0),
            Vec3::new(-w0, ht, z0),
            Vec3::new(-w1, ht, z1),
            Vec3::new(w1, ht, z1),
            n_back,
            n_back,
            n_back,
            n_back,
        );
        // 右轮廓边 (+X)
        push_quad(
            &mut mesh,
            Vec3::new(w0, -ht, z0),
            Vec3::new(w0, ht, z0),
            Vec3::new(w1, ht, z1),
            Vec3::new(w1, -ht, z1),
            nr,
            nr,
            nr,
            nr,
        );
        // 左轮廓边 (-X)
        push_quad(
            &mut mesh,
            Vec3::new(-w0, ht, z0),
            Vec3::new(-w0, -ht, z0),
            Vec3::new(-w1, -ht, z1),
            Vec3::new(-w1, ht, z1),
            nl,
            nl,
            nl,
            nl,
        );
        // 轮廓黑边（左右边缘前后两条）
        mesh.edge_positions.extend_from_slice(&[
            [w0, -ht, z0],
            [w1, -ht, z1],
            [w0, ht, z0],
            [w1, ht, z1],
            [-w0, -ht, z0],
            [-w1, -ht, z1],
            [-w0, ht, z0],
            [-w1, ht, z1],
        ]);
    }

    if let (Some(&(zf, wf)), Some(&(zl, wl))) = (profile.first(), profile.last()) {
        let nb = Vec3::new(0.0, 0.0, -1.0);
        push_quad(
            &mut mesh,
            Vec3::new(-wf, ht, zf),
            Vec3::new(wf, ht, zf),
            Vec3::new(wf, -ht, zf),
            Vec3::new(-wf, -ht, zf),
            nb,
            nb,
            nb,
            nb,
        );
        let nt = Vec3::new(0.0, 0.0, 1.0);
        push_quad(
            &mut mesh,
            Vec3::new(-wl, -ht, zl),
            Vec3::new(wl, -ht, zl),
            Vec3::new(wl, ht, zl),
            Vec3::new(-wl, ht, zl),
            nt,
            nt,
            nt,
            nt,
        );
        mesh.edge_positions.extend_from_slice(&[
            [-wf, -ht, zf],
            [wf, -ht, zf],
            [-wf, ht, zf],
            [wf, ht, zf],
            [-wl, -ht, zl],
            [wl, -ht, zl],
            [-wl, ht, zl],
            [wl, ht, zl],
        ]);
    }

    (mesh, area_mm2)
}

/// 生成贴合管箱圆筒与封头内壁轮廓的管箱分程隔板（支持 2 程单板及 4 程十字隔板，杜绝方形穿模）
#[allow(clippy::too_many_arguments)]
fn build_channel_pass_partition_mesh(
    doc: &PvDocument,
    ap: &AssemblyPoint,
    parent: &MainComponent,
    shell_r_in: f32,
    sz: f32,
    thk: f32,
    z_pos: f32,
    rot: Mat4,
    att_extra: &pv_model::AttachmentExtraSpec,
) -> (CadMesh, f64) {
    let mut raw_segs: Vec<(f32, f32, &MainComponent)> = Vec::with_capacity(ap.main_chain.len());
    let mut cursor_mm = 0.0_f64;
    let mut parent_z0 = 0.0_f64;
    let mut parent_idx: Option<usize> = None;

    for (idx, mc) in ap.main_chain.iter().enumerate() {
        let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
        let nested = pv_model::is_skirt_nested_bottom_head(prev, mc);
        let advance = mc.kind.axial_advance_mm();
        let placement = doc.get_main_placement(mc.id);
        let seg_cursor = if nested {
            cursor_mm - advance
        } else {
            cursor_mm + placement.axial_gap_mm
        };
        if mc.id == parent.id {
            parent_z0 = seg_cursor;
            parent_idx = Some(idx);
        }
        raw_segs.push((seg_cursor as f32, (seg_cursor + advance) as f32, mc));
        if !nested {
            cursor_mm = seg_cursor + advance;
        }
    }

    let p_z0 = parent_z0 as f32;
    let segs_z: Vec<(f32, f32, &MainComponent)> = raw_segs
        .into_iter()
        .map(|(a, b, mc)| (a - p_z0, b - p_z0, mc))
        .collect();

    // 查找包含 parent 的连续管箱内腔区间 [cav_lo, cav_hi]（遇管板/平盖或大口径突变停止）
    let is_cavity_kind = |mc: &MainComponent| -> bool {
        matches!(
            mc.kind,
            MainComponentKind::Cylinder { .. }
                | MainComponentKind::EllipticalHead { .. }
                | MainComponentKind::SphericalDishedHead { .. }
                | MainComponentKind::EquipmentFlange { .. }
                | MainComponentKind::Gasket { .. }
                | MainComponentKind::Cone { .. }
        )
    };

    let (cav_lo, cav_hi) = if let Some(p_idx) = parent_idx
        && let Some(&(pz0, pz1, _)) = segs_z.get(p_idx)
    {
        let mut lo = pz0;
        let mut hi = pz1;
        let mut k = p_idx;
        while k > 0 {
            k -= 1;
            let Some(&(a, _b, mc)) = segs_z.get(k) else {
                break;
            };
            if !is_cavity_kind(mc) {
                break;
            }
            let r_seg = (mc.kind.end_diameter_mm() * 0.5) as f32;
            if (r_seg - shell_r_in).abs() > 80.0
                && !matches!(mc.kind, MainComponentKind::Gasket { .. })
            {
                break;
            }
            lo = lo.min(a);
            if matches!(
                mc.kind,
                MainComponentKind::EllipticalHead { .. }
                    | MainComponentKind::SphericalDishedHead { .. }
            ) {
                break;
            }
        }
        let mut m = p_idx + 1;
        while m < segs_z.len() {
            let Some(&(_a, b, mc)) = segs_z.get(m) else {
                break;
            };
            if !is_cavity_kind(mc) {
                break;
            }
            let r_seg = (mc.kind.end_diameter_mm() * 0.5) as f32;
            if (r_seg - shell_r_in).abs() > 80.0
                && !matches!(mc.kind, MainComponentKind::Gasket { .. })
            {
                break;
            }
            hi = hi.max(b);
            if matches!(
                mc.kind,
                MainComponentKind::EllipticalHead { .. }
                    | MainComponentKind::SphericalDishedHead { .. }
            ) {
                break;
            }
            m += 1;
        }
        (lo, hi)
    } else {
        let p_len = (parent.kind.axial_advance_mm() as f32).max(120.0);
        (0.0, p_len)
    };

    let wall_clearance = 2.0_f32;
    let safe_cav_lo = cav_lo + wall_clearance;
    let safe_cav_hi = cav_hi;

    let (z_lo, z_hi) = if att_extra.channel_width_mm > 30.0 {
        let ax_len = att_extra.channel_width_mm as f32;
        let fwd_lo = z_pos.max(safe_cav_lo);
        let fwd_hi = (z_pos + ax_len).min(safe_cav_hi);
        if fwd_hi - fwd_lo >= 20.0 {
            (fwd_lo, fwd_hi)
        } else {
            // 挂载于紧邻管板的反向法兰端面时，自动向管箱内腔方向延伸
            let back_hi = safe_cav_hi;
            let back_lo = (back_hi - ax_len).max(safe_cav_lo);
            (back_lo, back_hi)
        }
    } else {
        // 自动模式：完整贯通管箱封头至管板密封面
        (safe_cav_lo, safe_cav_hi)
    };

    let max_half_w = (sz * 0.5).min(shell_r_in - wall_clearance).max(20.0);

    // 收集关键 Z 采样点（包含所有段边界与封头曲面加密采样）
    let mut z_samples: Vec<f32> = Vec::with_capacity(48);
    if z_hi > z_lo + 1.0 {
        z_samples.push(z_lo);
        z_samples.push(z_hi);
        for &(a, b, mc) in &segs_z {
            let seg_a = a.max(z_lo);
            let seg_b = b.min(z_hi);
            if seg_b <= seg_a + 0.5 {
                continue;
            }
            z_samples.push(seg_a);
            z_samples.push(seg_b);
            let is_dome = matches!(
                mc.kind,
                MainComponentKind::EllipticalHead { .. }
                    | MainComponentKind::SphericalDishedHead { .. }
                    | MainComponentKind::Cone { .. }
            );
            if is_dome {
                let steps = 20_usize;
                for s in 1..steps {
                    let t = s as f32 / steps as f32;
                    z_samples.push(seg_a + (seg_b - seg_a) * t);
                }
            }
        }
        z_samples.sort_by(|a, b| a.total_cmp(b));
        z_samples.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    }

    let mut profile: Vec<(f32, f32)> = Vec::with_capacity(z_samples.len());
    for z in z_samples {
        let r_cav = channel_cavity_inner_radius_mm(z, &segs_z).unwrap_or(shell_r_in);
        let half_w = (r_cav - wall_clearance).min(max_half_w);
        if half_w >= 4.0 {
            profile.push((z, half_w));
        }
    }

    // 兜底：若极少数异常输入导致轮廓点不足，退化为带间隙的直板
    if profile.len() < 2 {
        let fallback_len = (parent.kind.axial_advance_mm() as f32 * 0.95).clamp(120.0, 800.0);
        profile = vec![(z_pos, max_half_w), (z_pos + fallback_len, max_half_w)];
    }

    let (single_plate, single_area) = build_contoured_plate_prism(&profile, thk);
    let mut out = CadMesh::default();
    out.append_transformed(&single_plate, rot);
    let mut total_area = single_area;

    if att_extra.sub_mode.contains('4') || att_extra.sub_mode.contains('十') {
        out.append_transformed(
            &single_plate,
            rot * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2),
        );
        let span_z = profile
            .last()
            .zip(profile.first())
            .map_or(0.0, |(l, f)| f64::from((l.0 - f.0).max(0.0)));
        total_area = (single_area * 2.0 - f64::from(thk) * span_z).max(single_area);
    }

    (out, total_area)
}

struct LoadedCustomPartMesh {
    mesh: CadMesh,
    exact_props: Option<ImportedExactProps>,
}

/// 按统一缩放倍率缩放导入自定义件网格及其精确物理属性。
fn scale_loaded_custom_part(
    loaded: LoadedCustomPartMesh,
    scale: f64,
) -> (CadMesh, Option<ImportedExactProps>) {
    let s = (scale as f32).clamp(0.001, 10000.0);
    let scaled_props = loaded.exact_props.map(|mut props| {
        props.volume_m3 *= f64::from(s).powi(3);
        props.outer_area_m2 *= f64::from(s).powi(2);
        props.bounding_extents_mm = props
            .bounding_extents_mm
            .map(|extent| extent * f64::from(s));
        props
    });
    let mesh = if (s - 1.0).abs() < 1e-4 {
        loaded.mesh
    } else {
        let mut scaled = CadMesh::default();
        scaled.append_transformed(&loaded.mesh, Mat4::from_scale(Vec3::splat(s)));
        scaled
    };
    (mesh, scaled_props)
}

/// 加载外部自定义件网格；STEP/STP 在启用 `solidcore-brep` 时走纯 Rust `solidcore-step` 精确离散与测算。
fn load_custom_part_mesh(path: &std::path::Path) -> Result<LoadedCustomPartMesh, String> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if extension != "step" && extension != "stp" {
        return pv_geom::load_reference_mesh_file(path).map(|mesh| LoadedCustomPartMesh {
            mesh,
            exact_props: None,
        });
    }

    #[cfg(feature = "solidcore-brep")]
    {
        let (solids, failures) = crate::step_import::import_step_file(path)?;
        if solids.is_empty() {
            return Err(format!(
                "STEP 文件 {} 中没有可用实体{}",
                path.display(),
                if failures.is_empty() {
                    String::new()
                } else {
                    format!("：{}", failures.join("；"))
                }
            ));
        }
        tessellate_solidcore_records(solids.iter().map(|solid| &solid.brep))
    }
    #[cfg(not(feature = "solidcore-brep"))]
    {
        Err("读取 STEP 非标件需要启用 solidcore-brep 编译特性".to_string())
    }
}

#[cfg(feature = "solidcore-brep")]
fn load_persisted_brep_custom_part(
    brep_record_json: &str,
    features: &[pv_model::CustomPartFeature],
) -> Result<LoadedCustomPartMesh, String> {
    let base: solidcore_record::brep::Brep = serde_json::from_str(brep_record_json)
        .map_err(|error| format!("读取持久化 B-Rep 失败：{error}"))?;
    let rebuilt = crate::step_import::replay_custom_part_features(&base, features)?;
    tessellate_solidcore_records(std::iter::once(&rebuilt))
}

#[cfg(feature = "solidcore-brep")]
fn tessellate_solidcore_records<'a>(
    records: impl IntoIterator<Item = &'a solidcore_record::brep::Brep>,
) -> Result<LoadedCustomPartMesh, String> {
    let mut combined_mesh = CadMesh::default();
    let mut volume_m3 = 0.0;
    let mut outer_area_m2 = 0.0;
    let mut min_pt = [f64::INFINITY; 3];
    let mut max_pt = [f64::NEG_INFINITY; 3];

    for record in records {
        let (body, _) = solidcore_ops::Body::from_record(record, true)
            .map_err(|error| format!("恢复 SolidCore B-Rep 失败：{error}"))?;
        let body_props =
            crate::brep::measure_body_physical_props(&body, 1.0, PhysicalProps::default());
        let bounds = body.bounds().map_err(|error| error.to_string())?;
        let mesh = crate::brep::body_to_cad_mesh(&body, 3)?;
        combined_mesh.append_transformed(&mesh, Mat4::IDENTITY);
        volume_m3 += body_props.solid_volume_m3;
        outer_area_m2 += body_props.outer_area_m2;
        for axis in 0..3 {
            min_pt[axis] = min_pt[axis].min(bounds.0[axis]);
            max_pt[axis] = max_pt[axis].max(bounds.1[axis]);
        }
    }

    Ok(LoadedCustomPartMesh {
        mesh: combined_mesh,
        exact_props: Some(ImportedExactProps {
            volume_m3,
            outer_area_m2,
            bounding_extents_mm: [
                (max_pt[0] - min_pt[0]).abs(),
                (max_pt[1] - min_pt[1]).abs(),
                (max_pt[2] - min_pt[2]).abs(),
            ],
        }),
    })
}

#[cfg(all(test, feature = "solidcore-brep"))]
mod custom_part_mesh_tests {
    use super::load_custom_part_mesh;
    use crate::step_import::write_test_step_cube;

    #[test]
    fn step_custom_part_is_imported_and_tessellated() -> Result<(), String> {
        let path = std::env::temp_dir().join(format!("pv-custom-part-{}.step", std::process::id()));
        write_test_step_cube(&path, 100.0)?;

        let result = load_custom_part_mesh(&path);
        let _ = std::fs::remove_file(&path);
        let mesh = result?;
        if mesh.mesh.vertices.is_empty() || mesh.mesh.indices.is_empty() {
            return Err("STEP 实体未生成有效三角网格".to_string());
        }
        let props = mesh.exact_props.ok_or("STEP 几何属性缺失")?;
        if props.volume_m3 <= 0.0
            || props
                .bounding_extents_mm
                .iter()
                .any(|extent| *extent <= 0.0)
        {
            return Err("STEP 实体的体积或包络尺寸无效".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod pass_partition_tests {
    use crate::evaluate_document;
    use pv_model::{
        AssemblyPoint, Attachment, AttachmentKind, InternalBaffleKind, MainComponent,
        MainComponentKind, MfgStatus, Orientation, PartVisual,
    };

    #[test]
    fn channel_pass_partition_conforms_to_elliptical_head_without_clipping() -> Result<(), String> {
        let mut doc = pv_model::presets::empty_document(0);
        doc.assemblies.clear();
        let head_id = doc.alloc_id();
        let cyl_id = doc.alloc_id();
        let flg_id = doc.alloc_id();
        let gsk_id = doc.alloc_id();
        let ts_id = doc.alloc_id();
        let part_id = doc.alloc_id();

        let di = 500.0_f64;
        let ri = di * 0.5;
        let hi = di * 0.25;
        let sf = 25.0_f64;
        let cyl_len = 360.0_f64;

        let mut cyl = MainComponent {
            id: cyl_id,
            name: "管箱筒体".to_string(),
            material: "Q245R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: 10.0,
                length_mm: cyl_len,
            },
            attachments: Vec::new(),
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        };
        cyl.attachments.push(Attachment {
            id: part_id,
            name: "管箱分程隔板".to_string(),
            material: "Q245R".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ChannelPassPartition,
                axial_offset_mm: 0.0,
                angle_deg: 0.0,
                size_mm: di,
                thickness_mm: 10.0,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        });

        let ap_id = doc.alloc_id();
        doc.assemblies.push(AssemblyPoint {
            id: ap_id,
            name: "BES500管箱".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![
                MainComponent {
                    id: head_id,
                    name: "管箱椭圆封头".to_string(),
                    material: "Q245R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::EllipticalHead {
                        inner_diameter_mm: di,
                        thickness_mm: 10.0,
                        blank_thickness_mm: 10.0,
                        min_formed_thickness_mm: 8.5,
                        straight_flange_mm: sf,
                        flipped: true,
                        standard: "GB/T 25198-2023".to_string(),
                    },
                    attachments: Vec::new(),
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                },
                cyl,
                MainComponent {
                    id: flg_id,
                    name: "管箱法兰".to_string(),
                    material: "20II".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::EquipmentFlange {
                        inner_diameter_mm: di,
                        outer_diameter_mm: 660.0,
                        height_mm: 65.0,
                        bolt_count: 20,
                        facing: "RF".to_string(),
                        pn_mpa: 1.6,
                        flipped: true,
                    },
                    attachments: Vec::new(),
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                },
                MainComponent {
                    id: gsk_id,
                    name: "管程垫片".to_string(),
                    material: "缠绕垫".to_string(),
                    density_kg_m3: 2200.0,
                    kind: MainComponentKind::Gasket {
                        inner_diameter_mm: 520.0,
                        outer_diameter_mm: 560.0,
                        thickness_mm: 4.5,
                        radial_expand_mm: 0.0,
                    },
                    attachments: Vec::new(),
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                },
                MainComponent {
                    id: ts_id,
                    name: "固定管板".to_string(),
                    material: "16MnIII".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Tubesheet {
                        outer_diameter_mm: 660.0,
                        thickness_mm: 44.0,
                        tube_od_mm: 19.0,
                        tube_pitch_mm: 25.0,
                        hole_count: 203,
                    },
                    attachments: Vec::new(),
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                },
            ],
        });

        let scene = evaluate_document(&doc);
        let part = scene
            .parts
            .iter()
            .find(|p| p.node_id == part_id)
            .ok_or_else(|| "分程隔板应生成渲染件".to_string())?;
        if part.mesh.vertices.is_empty() {
            return Err("分程隔板网格为空".to_string());
        }

        let max_allowed_z = (hi + sf + cyl_len + 65.0 + 4.5) as f32 + 0.5;
        for v in &part.mesh.vertices {
            let [x, y, z] = v.position;
            if z < 1.5 {
                return Err(format!("隔板底端 Z={z} 穿出封头底顶点"));
            }
            if z > max_allowed_z {
                return Err(format!(
                    "隔板顶端 Z={z} 穿入固定管板 (上限 {max_allowed_z})"
                ));
            }
            let r_xy = x.hypot(y);
            if z < hi as f32 {
                let d = ((hi as f32 - z) / hi as f32).clamp(0.0, 1.0);
                let dome_r = (ri as f32) * (1.0 - d * d).max(0.0).sqrt();
                let max_r = (dome_r * dome_r + 25.0).sqrt() + 0.5;
                if r_xy > max_r {
                    return Err(format!(
                        "封头弧段 z={z} 处隔板半径 r={r_xy} 穿出椭圆内壁 (允许 {max_r})"
                    ));
                }
            } else if r_xy > ri as f32 + 0.5 {
                return Err(format!(
                    "直段 z={z} 处隔板半径 r={r_xy} 穿出筒体内壁 Ri={ri}"
                ));
            }
        }
        Ok(())
    }
}
