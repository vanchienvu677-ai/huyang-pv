//! 锥面/圆柱面盘管几何（供 `process_ext` 夹套盘管复用）

use crate::main_parts::shell_wall_thickness_mm;
use crate::mesh_builders::make_helical_tube_mesh;
use pv_geom::CadMesh;
use pv_model::{
    Attachment, AttachmentExtraSpec, AttachmentKind, JacketKind, MainComponent, MainComponentKind,
    PvDocument,
};
use std::f32::consts::{PI, TAU};

/// 判定外盘管是否为半管结构：显式 `sub_mode == "full_pipe"` 时强制使用整圆无缝管，否则按常规规则判定。
#[must_use]
pub(crate) fn is_coil_half_pipe(extra: &AttachmentExtraSpec) -> bool {
    !extra.sub_mode.eq_ignore_ascii_case("full_pipe")
        && (extra.coil_radius_mm <= 40.0 || extra.coil_half_pipe)
}

/// 判定接管是否属于父主构件外盘管的伴热配套接管（仅焊于外盘管端头，不穿透主锥/主筒壳内腔）。
#[must_use]
pub(crate) fn is_coil_companion_nozzle(
    parent: &MainComponent,
    att: &Attachment,
    att_extra: Option<&AttachmentExtraSpec>,
) -> bool {
    let AttachmentKind::Nozzle {
        axial_offset_mm,
        is_manhole,
        ..
    } = &att.kind
    else {
        return false;
    };
    if *is_manhole {
        return false;
    }
    let has_coil_interval = parent.attachments.iter().any(|peer| {
        matches!(
            &peer.kind,
            AttachmentKind::ExternalJacketOrCoil {
                jacket_kind: JacketKind::HalfPipeCoil,
                axial_start_mm,
                jacket_length_mm,
                ..
            } if *axial_offset_mm >= *axial_start_mm - 200.0
                && *axial_offset_mm <= *axial_start_mm + *jacket_length_mm + 200.0
        )
    });
    if !has_coil_interval {
        return false;
    }
    // 仅显式标记才改变主壳开孔语义；名称/用途只能作为 UI 建议，不能把工艺接管误接到盘管。
    att_extra.is_some_and(|e| e.sub_mode.eq_ignore_ascii_case("coil_nozzle"))
}

/// 计算盘管接管在父壳外壁外侧对应的盘管截面半径与中心安装半径 `(pipe_r, coil_center_r)`。
#[must_use]
pub(crate) fn find_parent_coil_nozzle_target(
    doc: &PvDocument,
    parent: &MainComponent,
    att: &Attachment,
    parent_radius_mm: f64,
) -> Option<(f32, f32)> {
    let att_extra = doc.get_attachment_extra(att.id);
    if !is_coil_companion_nozzle(parent, att, Some(&att_extra)) {
        return None;
    }
    let AttachmentKind::Nozzle {
        axial_offset_mm, ..
    } = &att.kind
    else {
        return None;
    };
    for peer in &parent.attachments {
        if let AttachmentKind::ExternalJacketOrCoil {
            jacket_kind: JacketKind::HalfPipeCoil,
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            ..
        } = &peer.kind
            && *axial_offset_mm >= *axial_start_mm - 200.0
            && *axial_offset_mm <= *axial_start_mm + *jacket_length_mm + 200.0
        {
            let coil_extra = doc.get_attachment_extra(peer.id);
            let is_half = is_coil_half_pipe(&coil_extra);
            let pipe_r = ((*gap_or_pipe_dn_mm * 0.5) as f32).clamp(14.0, 90.0);
            let z0 = *axial_start_mm as f32;
            let j_len = (*jacket_length_mm as f32).max(1.0);
            let (r0, r1) = coil_radii(
                &parent.kind,
                z0,
                j_len,
                is_half,
                pipe_r,
                parent_radius_mm,
                coil_extra.coil_radius_mm,
            );
            let t = ((*axial_offset_mm as f32 - z0) / j_len).clamp(0.0, 1.0);
            let r_at_noz = r0 + (r1 - r0) * t;
            return Some((pipe_r, r_at_noz));
        }
    }
    None
}

/// 收集父主构件上属于指定盘管覆盖区间的配套接管位置 `(axial_z, ang_rad, coil_r)`，供连管焊接使用。
#[must_use]
pub(crate) fn collect_coil_nozzle_ports(
    doc: &PvDocument,
    parent: &MainComponent,
    axial_start_mm: f64,
    jacket_length_mm: f64,
    parent_radius_mm: f64,
) -> Vec<(f32, f32, f32)> {
    let mut ports = Vec::new();
    for peer in &parent.attachments {
        if let AttachmentKind::Nozzle {
            axial_offset_mm,
            angle_deg,
            ..
        } = &peer.kind
            && is_coil_companion_nozzle(parent, peer, Some(&doc.get_attachment_extra(peer.id)))
            && *axial_offset_mm >= axial_start_mm - 200.0
            && *axial_offset_mm <= axial_start_mm + jacket_length_mm + 200.0
            && let Some((_, r_at)) =
                find_parent_coil_nozzle_target(doc, parent, peer, parent_radius_mm)
        {
            ports.push((
                *axial_offset_mm as f32,
                (*angle_deg as f32).to_radians(),
                r_at,
            ));
        }
    }
    ports
}

/// 生成盘管网格：锥体按覆盖区间插值起止半径贴合锥面，圆柱等径。
/// 返回 `(盘管网格, 起始半径 r0, 终止半径 r1)`；起止半径供进出口短管精准贴合定位。
#[must_use]
pub(crate) fn build_coil(
    parent_kind: &MainComponentKind,
    z0: f32,
    j_len: f32,
    pitch: f32,
    pipe_r: f32,
    parent_radius_mm: f64,
    extra: &AttachmentExtraSpec,
) -> (CadMesh, f32, f32) {
    let is_half = is_coil_half_pipe(extra);
    let (r0, r1) = coil_radii(
        parent_kind,
        z0,
        j_len,
        is_half,
        pipe_r,
        parent_radius_mm,
        extra.coil_radius_mm,
    );
    let in_rad = (extra.coil_inlet_angle_deg as f32).to_radians();
    let mesh = make_helical_tube_mesh(r0, r1, pipe_r, z0, j_len, pitch, is_half, in_rad);
    (mesh, r0, r1)
}

/// 生成盘管及贴合起止局部半径的进出口连管（若传入父壳配套 `nozzle_ports` 则用圆管顺滑接通接管口并取消冗余短断头），返回 `(网格, 平均半径)`
#[must_use]
pub(crate) fn build_coil_with_stubs(
    parent_kind: &MainComponentKind,
    z0: f32,
    j_len: f32,
    pitch: f32,
    pipe_r: f32,
    parent_radius_mm: f64,
    extra: &AttachmentExtraSpec,
    nozzle_ports: &[(f32, f32, f32)],
) -> (CadMesh, f32) {
    use super::manhole_mech::make_swept_rod_mesh;
    use crate::mesh_builders::make_solid_cylinder;
    use glam::{Mat4, Quat, Vec3};
    let (mut mesh, r0, r1) = build_coil(
        parent_kind,
        z0,
        j_len,
        pitch,
        pipe_r,
        parent_radius_mm,
        extra,
    );
    let in_rad = (extra.coil_inlet_angle_deg as f32).to_radians();
    let turns = (j_len / pitch.max(1.0)).max(0.1);
    let out_rad_helix = in_rad + turns * TAU;
    let to_radial = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
    let mut used = vec![false; nozzle_ports.len()];

    for (z_end, helix_ang, r_end) in [(z0, in_rad, r0), (z0 + j_len, out_rad_helix, r1)] {
        let best_port = nozzle_ports
            .iter()
            .enumerate()
            .filter(|(idx, (pz, _, _))| !used[*idx] && (*pz - z_end).abs() <= 400.0)
            .min_by(|(_, a), (_, b)| (a.0 - z_end).abs().total_cmp(&(b.0 - z_end).abs()));
        if let Some((idx, &(pz, pang, pr))) = best_port {
            used[idx] = true;
            // 最短周向转向（绕壳体外盘管包络弧顺滑走向接管起始心点，不再画额外朝外悬空断头）
            let mut d_ang = (pang - helix_ang + PI).rem_euclid(TAU) - PI;
            if d_ang.abs() > 2.9 {
                d_ang = PI * d_ang.signum();
            }
            let arc_steps = super::curve_sampling::adaptive_arc_steps(
                r_end.max(pr),
                d_ang,
                super::curve_sampling::chord_error_for_precision(crate::mesh_precision()),
                4,
                2048,
            );
            let mut path = Vec::with_capacity(arc_steps + 3);
            for s in 0..=arc_steps {
                let frac = s as f32 / arc_steps as f32;
                let a = helix_ang + d_ang * frac;
                let r = r_end + (pr - r_end) * frac;
                let z = z_end + (pz - z_end) * frac;
                path.push(Vec3::new(r * a.cos(), r * a.sin(), z));
            }
            path.push(Vec3::new(
                (pr + 14.0) * pang.cos(),
                (pr + 14.0) * pang.sin(),
                pz,
            ));
            let conn = make_swept_rod_mesh(&path, pipe_r, 14);
            mesh.append_transformed(&conn, Mat4::IDENTITY);
        } else {
            let fallback_ang = if (z_end - z0).abs() < 1.0 {
                in_rad
            } else if extra.coil_outlet_angle_deg.abs() > 0.1 {
                (extra.coil_outlet_angle_deg as f32).to_radians()
            } else {
                helix_ang
            };
            let stub_l = if extra.coil_inside {
                (parent_radius_mm as f32 - r_end + 180.0).clamp(150.0, 600.0)
            } else if matches!(parent_kind, MainComponentKind::Cone { .. }) {
                95.0
            } else {
                160.0
            };
            let stub = make_solid_cylinder(pipe_r * 0.92, stub_l, 12);
            mesh.append_transformed(
                &stub,
                Mat4::from_translation(Vec3::new(0.0, 0.0, z_end))
                    * Mat4::from_rotation_z(fallback_ang)
                    * Mat4::from_translation(Vec3::new(r_end, 0.0, 0.0))
                    * Mat4::from_quat(to_radial),
            );
        }
    }
    (mesh, 0.5 * (r0 + r1))
}

/// 生成内部多孔分布管或进气下弯 90° 弯头（含 3 根锥壁斜撑）
#[must_use]
pub(crate) fn build_distributor_or_elbow(
    name: &str,
    shell_r_in: f32,
    sz: f32,
    thk: f32,
    z_pos: f32,
    ang_rad: f32,
    extra: &AttachmentExtraSpec,
) -> CadMesh {
    use crate::mesh_builders::make_solid_cylinder;
    use glam::{Mat4, Quat, Vec3};
    if extra.sub_mode == "elbow_down" || name.contains("弯头") {
        let bend_r = if extra.secondary_radius_mm > 20.0 {
            extra.secondary_radius_mm as f32
        } else {
            (sz * 1.3956).max(120.0)
        };
        let drop = if extra.channel_width_mm > 20.0 {
            extra.channel_width_mm as f32
        } else {
            200.0
        };
        return build_inlet_elbow_with_braces(shell_r_in, sz, thk, z_pos, bend_r, drop, ang_rad);
    }
    let mut mesh = CadMesh::default();
    let r = (shell_r_in - 20.0).max(80.0);
    let pipe_sz = sz.min(r * 1.85);
    let pipe_r = (pipe_sz * 0.08).clamp(20.0, 75.0);
    let pipe = make_solid_cylinder(pipe_r, pipe_sz, 16);
    let to_radial = Quat::from_rotation_arc(Vec3::Z, -Vec3::X);
    mesh.append_transformed(
        &pipe,
        Mat4::from_rotation_z(ang_rad)
            * Mat4::from_translation(Vec3::new(r, 0.0, z_pos))
            * Mat4::from_quat(to_radial),
    );
    mesh
}

/// 生成进气内弯头（水平伸入→90°向下弯入锥腔）及 3-角钢锥壁斜支撑细节网格
#[must_use]
pub(crate) fn build_inlet_elbow_with_braces(
    shell_r_in: f32,
    pipe_od: f32,
    thk: f32,
    z_inlet: f32,
    bend_r: f32,
    drop_into_cone: f32,
    ang_rad: f32,
) -> CadMesh {
    use crate::mesh_builders::{make_box, make_hollow_elbow_90, make_hollow_frustum};
    use glam::{Mat4, Quat, Vec3};
    let mut mesh = CadMesh::default();
    let ro = (pipe_od * 0.5).clamp(25.0, 220.0);
    let ri = (ro - thk).max(ro * 0.72);
    let r_bend = bend_r.max(ro * 1.15);
    // 水平段末端位于距中心 r_bend 处，随后 90° 弯转向下至 z = -drop_into_cone
    let horiz_len = (shell_r_in - r_bend).max(40.0);
    let to_inward = Quat::from_rotation_arc(Vec3::Z, -Vec3::X);
    let horiz_xf = Mat4::from_rotation_z(ang_rad)
        * Mat4::from_translation(Vec3::new(shell_r_in, 0.0, z_inlet))
        * Mat4::from_quat(to_inward);
    let horiz_pipe = make_hollow_frustum(ri, ro, ri, ro, 0.0, horiz_len, 24, true);
    mesh.append_transformed(&horiz_pipe, horiz_xf);

    // 90° 弯头：make_hollow_elbow_90 局部从 +Z 弯到 +Y（center 从 (0,0,0) 到 (0,r_b,r_b)）
    // 旋转使局部 +Z 指向 -X（进气方向），局部 +Y 指向 -Z（向下弯入锥腔），则局部 +X 指向 +Y
    let elbow = make_hollow_elbow_90(ri, ro, r_bend, 18, 24, true);
    let elbow_basis = Mat4::from_cols(
        glam::Vec4::new(0.0, 1.0, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, -1.0, 0.0),
        glam::Vec4::new(-1.0, 0.0, 0.0, 0.0),
        glam::Vec4::new(r_bend, 0.0, z_inlet, 1.0),
    );
    mesh.append_transformed(&elbow, Mat4::from_rotation_z(ang_rad) * elbow_basis);

    // 竖直下伸直段至 z = -drop_into_cone
    let z_elbow_exit = z_inlet - r_bend;
    let z_bottom = -drop_into_cone.max(40.0);
    if z_elbow_exit > z_bottom + 10.0 {
        let drop_pipe = make_hollow_frustum(ri, ro, ri, ro, z_bottom, z_elbow_exit, 24, true);
        mesh.append_transformed(&drop_pipe, Mat4::IDENTITY);
    }

    // 3 根 L63×6 均布斜撑：从底部管壁半径 ro (z = z_bottom + 30) 斜向上撑到锥壁（30° 半锥角）
    for i in 0..3_usize {
        let b_ang = (i as f32) * (TAU / 3.0);
        let z_inner = z_bottom + 35.0;
        // 锥面在 z<0（大端在 z=0 处 r=shell_r_in）的局部内半径随 |z| 收缩
        let z_wall = (z_inner * 0.45).min(-80.0);
        let r_wall = (shell_r_in - (-z_wall) * 0.577_35).max(ro + 60.0);
        let p0 = Vec3::new(ro * b_ang.cos(), ro * b_ang.sin(), z_inner);
        let p1 = Vec3::new(r_wall * b_ang.cos(), r_wall * b_ang.sin(), z_wall);
        let delta = p1 - p0;
        let blen = delta.length().max(40.0);
        let mid = 0.5 * (p0 + p1);
        let q = Quat::from_rotation_arc(Vec3::X, delta.normalize_or_zero());
        let brace = make_box(blen, 63.0, 6.0);
        mesh.append_transformed(&brace, Mat4::from_translation(mid) * Mat4::from_quat(q));
    }
    mesh
}

/// 计算盘管起止半径。
///
/// 锥体（`Cone`）按盘管轴向覆盖区间线性插值起止半径，使螺旋贴合渐缩锥面；
/// 其余主构件两端半径相等，退化为等径圆柱螺旋（行为与原实现一致）。
#[must_use]
pub(crate) fn coil_radii(
    parent_kind: &MainComponentKind,
    z0: f32,
    j_len: f32,
    is_half: bool,
    pipe_r: f32,
    parent_radius_mm: f64,
    coil_radius_override: f64,
) -> (f32, f32) {
    match parent_kind {
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            length_mm,
            ..
        } => {
            let cone_len = (*length_mm as f32).max(1.0);
            let thk = shell_wall_thickness_mm(parent_kind) as f32;
            // d1 起始端(下)、d2 终止端(上)内径 → 外壁半径
            let ra = *d1_mm as f32 * 0.5 + thk;
            let rb = *d2_mm as f32 * 0.5 + thk;
            let t0 = (z0 / cone_len).clamp(0.0, 1.0);
            let t1 = ((z0 + j_len) / cone_len).clamp(0.0, 1.0);
            let off = if is_half { 0.0 } else { pipe_r };
            (ra + (rb - ra) * t0 + off, ra + (rb - ra) * t1 + off)
        }
        _ => {
            let r = if coil_radius_override > 40.0 {
                coil_radius_override as f32
            } else if is_half {
                parent_radius_mm as f32
            } else {
                parent_radius_mm as f32 + pipe_r
            };
            (r, r)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conical_coil_with_stubs_interpolates_radii_and_builds_mesh() -> Result<(), &'static str> {
        let cone = MainComponentKind::Cone {
            d1_mm: 100.0,
            d2_mm: 2000.0,
            thickness_mm: 14.0,
            length_mm: 1694.0,
        };
        let extra = AttachmentExtraSpec {
            coil_half_pipe: true,
            coil_inlet_angle_deg: 0.0,
            coil_outlet_angle_deg: 30.0,
            ..Default::default()
        };

        let (mesh, r_avg) =
            build_coil_with_stubs(&cone, 410.0, 1050.0, 140.0, 38.0, 1014.0, &extra, &[]);
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return Err("锥面盘管起止短接管网格不应为空");
        }
        // r0 = 50 + 14 + (1014 - 64) * (410 / 1694) ≈ 293.9; r1 = 50 + 14 + (1014 - 64) * (1460 / 1694) ≈ 882.8; r_avg ≈ 588.4
        if !(550.0..=620.0).contains(&r_avg) {
            return Err("锥面盘管平均半径应位于区间插值范围内");
        }

        // full_pipe 模式下应启用整圆偏移且直连盘管伴热接管不产生额外外伸悬空断头
        let full_extra = AttachmentExtraSpec {
            sub_mode: "full_pipe".to_string(),
            coil_half_pipe: false,
            coil_inlet_angle_deg: 0.0,
            ..Default::default()
        };
        let ports = [(332.0, 0.0, 350.0), (1544.0, 0.0, 960.0)];
        let (full_mesh, full_r) = build_coil_with_stubs(
            &cone,
            332.0,
            1212.0,
            173.2,
            17.0,
            1014.0,
            &full_extra,
            &ports,
        );
        if full_mesh.vertices.is_empty() || full_r <= 500.0 {
            return Err("整圆盘管及接管连管网格生成异常");
        }
        Ok(())
    }

    #[test]
    fn inlet_elbow_with_braces_drops_into_cone_and_spans_to_wall() -> Result<(), &'static str> {
        let mesh = build_inlet_elbow_with_braces(1000.0, 273.0, 8.0, 320.0, 381.0, 200.0, 0.0);
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return Err("进气内弯头与斜撑网格不应为空");
        }
        let aabb = mesh.compute_aabb();
        if aabb.min[2] > -195.0 {
            return Err("进气内弯头应下探至锥腔 -200 mm 附近");
        }
        if aabb.max[0] < 995.0 {
            return Err("进气内弯头水平段应延伸至筒体内壁处");
        }
        Ok(())
    }

    #[test]
    fn coil_nozzle_stops_outside_cone_wall_and_skips_opening() -> Result<(), &'static str> {
        use pv_model::presets::preset_3e_128_kettle_exchanger;
        use pv_model::{Attachment, NozzleFlangeSpec, PartVisual};
        let mut doc = preset_3e_128_kettle_exchanger();
        let cone_id = doc.alloc_id();
        let noz_id = doc.alloc_id();
        let coil_id = doc.alloc_id();
        let cone = MainComponent {
            id: cone_id,
            name: "下锥体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cone {
                d1_mm: 400.0,
                d2_mm: 2000.0,
                thickness_mm: 16.0,
                length_mm: 1600.0,
            },
            attachments: vec![
                Attachment {
                    id: coil_id,
                    name: "底部加热盘管".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::ExternalJacketOrCoil {
                        jacket_kind: JacketKind::HalfPipeCoil,
                        axial_start_mm: 300.0,
                        jacket_length_mm: 1100.0,
                        gap_or_pipe_dn_mm: 34.0,
                        wall_thickness_mm: 3.5,
                        coil_pitch_mm: 173.2,
                        jacket_radial_gap_mm: None,
                        half_pipe_dn_mm: None,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
                Attachment {
                    id: noz_id,
                    name: "S8 蒸汽入口".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 25.0,
                        projection_mm: 1200.0,
                        wall_thickness_mm: 3.5,
                        axial_offset_mm: 1400.0,
                        angle_deg: 0.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        flange_spec: NozzleFlangeSpec {
                            service_purpose: "加热盘管蒸汽入口".to_string(),
                            facing: "RF".to_string(),
                            ..Default::default()
                        },
                        is_manhole: false,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                },
            ],
            visual: PartVisual::default(),
            mfg: Default::default(),
        };
        if let Some(ap) = doc.assemblies.first_mut() {
            ap.main_chain.push(cone);
        }
        let plain_process_nozzle = doc
            .assemblies
            .last()
            .and_then(|ap| ap.main_chain.last())
            .and_then(|mc| {
                mc.attachments
                    .iter()
                    .find(|a| a.id == noz_id)
                    .map(|a| (mc, a))
            })
            .ok_or("测试接管应已挂载")?;
        if is_coil_companion_nozzle(plain_process_nozzle.0, plain_process_nozzle.1, None) {
            return Err("仅凭“蒸汽入口”名称不得把穿壳工艺接管识别为盘管接管");
        }
        doc.set_attachment_extra(
            coil_id,
            &AttachmentExtraSpec {
                sub_mode: "full_pipe".to_string(),
                ..Default::default()
            },
        );
        doc.set_attachment_extra(
            noz_id,
            &AttachmentExtraSpec {
                sub_mode: "coil_nozzle".to_string(),
                ..Default::default()
            },
        );
        let scene = crate::evaluate_document(&doc);
        let noz_parts: Vec<_> = scene.parts.iter().filter(|p| p.node_id == noz_id).collect();
        if noz_parts.is_empty() {
            return Err("盘管接管网格不应为空");
        }
        // 在 z=1400 处锥内半径 = 200 + (1000-200)*(1400/1600) = 900; 外半径 = 916
        let min_x = noz_parts
            .iter()
            .map(|p| p.aabb.min[0])
            .fold(f32::MAX, f32::min);
        if min_x < 915.0 {
            return Err("盘管接管起点不应穿破锥体外壳内腔");
        }
        Ok(())
    }
}
