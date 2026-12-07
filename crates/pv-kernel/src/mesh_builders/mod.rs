//! 基础参数化 CAD 网格原语、壳体开孔收集与相贯裁剪生成器

mod fasteners;
mod flange_profile;
mod head_profiles;
mod perforated;
mod perforated_grid;
mod primitives;
mod tubesheet_3d;

pub(crate) use fasteners::{
    compute_equipment_flange_bolt_plan, infer_standard_metric_dia_from_hole_mm,
    make_standard_anchor_bolt_assembly, make_standard_hex_bolt_assembly,
    make_standard_stud_bolt_assembly_with_len, parse_metric_bolt_dia_mm,
};
#[cfg(test)]
pub(crate) use fasteners::{make_hex_prism, make_standard_stud_bolt_assembly};
pub(crate) use flange_profile::{resolve_equipment_flange_profile, resolve_flange_profile};
pub(crate) use head_profiles::{
    DishedHeadProfileSpec, EllipticalHeadProfileSpec, dished_head_profiles,
    elliptical_head_profiles, offset_profile_inward,
};
pub(crate) use perforated::{
    build_revolved_shell_with_openings, make_hollow_frustum_with_openings,
    make_perforated_disc_with_openings, make_perforated_profile_with_openings,
    make_saddle_cut_nozzle_pipe, make_saddle_cut_repad,
};
pub(crate) use primitives::{
    equipment_flange_bolt_layout, make_box, make_eccentric_hollow_frustum, make_elliptical_head,
    make_expansion_joint_mesh, make_helical_tube_mesh, make_hollow_elbow_90, make_hollow_frustum,
    make_perforated_blind_flange, make_perforated_flange_ring, make_solid_cylinder,
    make_spherical_dished_head, make_uv_sphere, make_uv_sphere_with_openings,
};
pub(crate) use tubesheet_3d::build_tubesheet_3d;

use glam::Vec3;
use pv_geom::{CadMesh, MeshVertex};
use pv_model::{AttachmentKind, MainComponent, MainComponentKind};

// ============================================================================

pub(crate) fn push_quad(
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
pub(crate) struct ShellOpening {
    pub(super) angle_rad: f32,
    pub(super) axial_z: f32,
    pub(super) hole_r: f32,
    pub(super) eccentricity: f32,
    pub(super) tilt_rad: f32,
}

/// 收集筒体/锥壳/裙座上需要真实开孔的径向附件（接管、手孔、视镜、安全泄放、排净放空）
pub(crate) fn collect_shell_openings(mc: &MainComponent, r_ref: f32) -> Vec<ShellOpening> {
    collect_shell_openings_with_skip(mc, r_ref, &[])
}

/// 同 `collect_shell_openings`，额外排除外盘管配套接管等不应在主壳体打通孔的附件
pub(crate) fn collect_shell_openings_with_skip(
    mc: &MainComponent,
    r_ref: f32,
    skip_ids: &[pv_model::NodeId],
) -> Vec<ShellOpening> {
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
                if skip_ids.contains(&att.id)
                    || crate::attachments::coil_taper::is_coil_companion_nozzle(mc, att, None)
                {
                    continue;
                }
                let hole_r = (*dn_mm * 0.5) as f32;
                if hole_r >= 2.0 {
                    let ecc =
                        (flange_spec.eccentricity_mm as f32).clamp(-r_ref * 0.85, r_ref * 0.85);
                    let td = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
                    let tilt_rad = if td.abs() > 0.5 {
                        (td as f32).to_radians()
                    } else {
                        0.0
                    };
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
pub(crate) fn is_polar_opening_angle(angle_deg: f64) -> bool {
    let ang_norm = angle_deg.rem_euclid(360.0);
    ang_norm < 1.0 || (360.0 - ang_norm) < 1.0 || (ang_norm - 180.0).abs() < 1.0
}

/// 收集椭圆封头/球冠碟形封头/罐顶极点轴向开孔的最大半径
pub(crate) fn collect_polar_head_opening_radius(mc: &MainComponent) -> f32 {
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
pub(crate) fn collect_head_radial_openings(mc: &MainComponent, r_ref: f32) -> Vec<ShellOpening> {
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
                    && (is_polar_opening_angle(*angle_deg)
                        || flange_spec.eccentricity_mm.abs() > 1.0)
                {
                    continue;
                }
                let hole_r = (*dn_mm * 0.5) as f32;
                if hole_r >= 2.0 {
                    let ecc =
                        (flange_spec.eccentricity_mm as f32).clamp(-r_ref * 0.85, r_ref * 0.85);
                    let td = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
                    let tilt_rad = if td.abs() > 0.5 {
                        (td as f32).to_radians()
                    } else {
                        0.0
                    };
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
pub(crate) struct SphereOpening {
    pub(super) origin: Vec3,
    pub(super) dir: Vec3,
    pub(super) hole_r: f32,
}

/// 收集球壳上所有极点与径向开孔（接管、人手孔、视镜、安全泄放、液位计、呼吸阀、排净）
pub(crate) fn collect_sphere_openings(
    mc: &MainComponent,
    r_in: f32,
    center: Vec3,
) -> Vec<SphereOpening> {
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
        out.push(SphereOpening {
            origin,
            dir,
            hole_r,
        });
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
                    out.push(SphereOpening {
                        origin: center,
                        dir,
                        hole_r,
                    });
                } else {
                    let ecc = (flange_spec.eccentricity_mm as f32).clamp(-r_in * 0.85, r_in * 0.85);
                    let td = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
                    let tilt_rad = if td.abs() > 0.5 {
                        (td as f32).to_radians()
                    } else {
                        0.0
                    };
                    push_radial(
                        &mut out,
                        *angle_deg,
                        *axial_offset_mm as f32,
                        hole_r,
                        ecc,
                        tilt_rad,
                    );
                }
            }
            AttachmentKind::Handhole {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_radial(
                    &mut out,
                    *angle_deg,
                    *axial_offset_mm as f32,
                    (*dn_mm * 0.5).clamp(50.0, 250.0) as f32,
                    0.0,
                    0.0,
                );
            }
            AttachmentKind::SightGlass {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_radial(
                    &mut out,
                    *angle_deg,
                    *axial_offset_mm as f32,
                    (*dn_mm * 0.5).max(25.0) as f32,
                    0.0,
                    0.0,
                );
            }
            AttachmentKind::SafetyReliefDevice {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_radial(
                    &mut out,
                    *angle_deg,
                    *axial_offset_mm as f32,
                    (*dn_mm * 0.5).clamp(12.0, 120.0) as f32,
                    0.0,
                    0.0,
                );
            }
            AttachmentKind::DrainAndVentSet {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_radial(
                    &mut out,
                    *angle_deg,
                    *axial_offset_mm as f32,
                    (*dn_mm * 0.5).clamp(10.0, 260.0) as f32,
                    0.0,
                    0.0,
                );
            }
            AttachmentKind::BreatherAndArrestor {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_radial(
                    &mut out,
                    *angle_deg,
                    *axial_offset_mm as f32,
                    (*dn_mm * 0.5).clamp(25.0, 180.0) as f32,
                    0.0,
                    0.0,
                );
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
pub(crate) fn collect_disc_openings(mc: &MainComponent, r_plate: f32) -> Vec<(f32, f32, f32)> {
    let mut holes: Vec<(f32, f32, f32)> = Vec::new();
    let push_hole =
        |holes: &mut Vec<(f32, f32, f32)>, angle_deg: f64, axial_offset_mm: f64, hole_r: f32| {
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
            AttachmentKind::Nozzle {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_hole(
                    &mut holes,
                    *angle_deg,
                    *axial_offset_mm,
                    (*dn_mm * 0.5) as f32,
                );
            }
            AttachmentKind::AgitatorAssembly {
                shaft_diameter_mm, ..
            } => {
                let shaft_r = ((*shaft_diameter_mm * 0.5) as f32).clamp(18.0, 90.0) * 1.35;
                if shaft_r < r_plate - 6.0 {
                    holes.push((0.0, 0.0, shaft_r));
                }
            }
            AttachmentKind::Handhole {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_hole(
                    &mut holes,
                    *angle_deg,
                    *axial_offset_mm,
                    (*dn_mm * 0.5).clamp(50.0, 250.0) as f32,
                );
            }
            AttachmentKind::SightGlass {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_hole(
                    &mut holes,
                    *angle_deg,
                    *axial_offset_mm,
                    (*dn_mm * 0.5).max(25.0) as f32,
                );
            }
            AttachmentKind::SafetyReliefDevice {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_hole(
                    &mut holes,
                    *angle_deg,
                    *axial_offset_mm,
                    (*dn_mm * 0.5).clamp(12.0, 120.0) as f32,
                );
            }
            AttachmentKind::DrainAndVentSet {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_hole(
                    &mut holes,
                    *angle_deg,
                    *axial_offset_mm,
                    (*dn_mm * 0.5).clamp(10.0, 260.0) as f32,
                );
            }
            AttachmentKind::BreatherAndArrestor {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                push_hole(
                    &mut holes,
                    *angle_deg,
                    *axial_offset_mm,
                    (*dn_mm * 0.5).clamp(25.0, 180.0) as f32,
                );
            }
            _ => {}
        }
    }
    holes
}
