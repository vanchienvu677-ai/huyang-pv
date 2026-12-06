//! SolidCore B-Rep 接管真三维开孔裁剪、全壳型内腔齐平修剪与真贴合马鞍形补强圈构体

use super::primitives::{
    make_dome_head_body, make_hollow_cone_body, make_hollow_cylinder_body,
    make_shell_inner_cavity_body, round_body_edges_by_z,
};
use super::{ensure_solidcore_session, mat4_to_row_major_f64};
use crate::mesh_builders::resolve_flange_profile;
use glam::{Mat4, Vec3};
use pv_model::{
    Attachment, AttachmentKind, MainComponent, MainComponentKind, spherical_head_dome_height_mm,
};
use solidcore_ops::boolean::{BooleanOp, boolean};
use solidcore_ops::{Body, make_box, make_cylinder, make_sphere};

/// 主构件内表面参考几何参数 `(内半径, 壁厚, 是否封头或球类曲面)`
#[must_use]
pub fn main_shell_geom_info(kind: &MainComponentKind, axial_offset_mm: f64) -> (f64, f64, bool) {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::Skirt {
            bottom_diameter_mm: inner_diameter_mm,
            thickness_mm,
            ..
        } => (inner_diameter_mm * 0.5, *thickness_mm, false),
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let frac = if *length_mm > 1.0 {
                (axial_offset_mm / length_mm).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let d = d1_mm + (d2_mm - d1_mm) * frac;
            (d * 0.5, *thickness_mm, false)
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::SphericalDishedHead {
            inner_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => (inner_diameter_mm * 0.5, *thickness_mm, true),
        MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        }
        | MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            ..
        } => (outer_diameter_mm * 0.5, *thickness_mm, true),
        _ => (250.0, 10.0, false),
    }
}

/// 接管与母壳交接的 B-Rep 子部件输出枚举标签（便于 L2 视口上色复用）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NozzleSubRole {
    /// 接管管颈（已含内腔平齐修剪）
    Pipe,
    /// 配对法兰环
    Flange,
    /// 贴合母壳弧面的马鞍形补强圈或开孔垫环
    Repad,
}

/// 严格对齐 `pv-kernel/src/attachments/nozzle.rs` 计算接管相对父主构件的刚体变换及开孔起止参数
struct NozzlePlacement {
    local_xform: Mat4,
    dn_mm: f64,
    cut_z0: f64,
    cut_len: f64,
    pipe_start_z: f64,
    pipe_end_z: f64,
    repad_base_z: f64,
    shell_thk: f64,
    is_cyl_wall: bool,
    flg_ro: f64,
    flg_thk: f64,
    has_flange: bool,
    pipe_ri: f64,
    pipe_ro: f64,
    neck_ri: f64,
    neck_ro: f64,
    flange_back_z: f64,
    bolt_circle: f64,
    bolt_hole_dia: f64,
    bolt_count: u32,
    neck_radius: f64,
}

fn compute_nozzle_placement(mc: &MainComponent, att: &Attachment) -> Option<NozzlePlacement> {
    let AttachmentKind::Nozzle {
        dn_mm,
        projection_mm,
        wall_thickness_mm,
        axial_offset_mm,
        angle_deg,
        pn_mpa,
        flange_spec,
        ..
    } = &att.kind
    else {
        return None;
    };

    let (local_parent_r, shell_thk, _is_head_or_sphere) =
        main_shell_geom_info(&mc.kind, *axial_offset_mm);
    let parent_r = match &mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm, ..
        }
        | MainComponentKind::EllipticalHead {
            inner_diameter_mm, ..
        }
        | MainComponentKind::SphericalDishedHead {
            inner_diameter_mm, ..
        }
        | MainComponentKind::SphereShell {
            inner_diameter_mm, ..
        } => inner_diameter_mm * 0.5,
        MainComponentKind::Cone { d1_mm, d2_mm, .. } => 0.25 * (d1_mm + d2_mm),
        MainComponentKind::FlatCover {
            outer_diameter_mm, ..
        }
        | MainComponentKind::Tubesheet {
            outer_diameter_mm, ..
        } => outer_diameter_mm * 0.5,
        _ => local_parent_r,
    };

    let ang_norm = angle_deg.rem_euclid(360.0);
    let is_polar_angle =
        ang_norm < 1.0 || (360.0 - ang_norm) < 1.0 || (ang_norm - 180.0).abs() < 1.0;
    let ecc_max = (parent_r * 0.90).max(0.0);
    let ecc_signed = flange_spec.eccentricity_mm.clamp(-ecc_max, ecc_max);
    let ecc_r = ecc_signed.abs();
    let is_flat_cover = matches!(
        mc.kind,
        MainComponentKind::FlatCover { .. } | MainComponentKind::Tubesheet { .. }
    );

    let head_axial: Option<(f64, f64, bool)> =
        if axial_offset_mm.abs() <= 80.0 && (is_polar_angle || ecc_r > 1.0 || is_flat_cover) {
            match &mc.kind {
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
                    let surf_z = straight_flange_mm + ho * (1.0 - ratio * ratio).sqrt();
                    Some((surf_z, mc.kind.axial_advance_mm(), *flipped))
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
                        straight_flange_mm + (dome_h + thickness_mm) * (1.0 - ratio * ratio).sqrt();
                    Some((surf_z, mc.kind.axial_advance_mm(), *flipped))
                }
                MainComponentKind::FlatCover { thickness_mm, .. }
                | MainComponentKind::Tubesheet { thickness_mm, .. } => {
                    Some((*thickness_mm, *thickness_mm, false))
                }
                _ => None,
            }
        } else {
            None
        };

    let is_sphere_axial =
        matches!(mc.kind, MainComponentKind::SphereShell { .. }) && is_polar_angle;
    let is_cyl_wall = head_axial.is_none()
        && !is_sphere_axial
        && matches!(
            mc.kind,
            MainComponentKind::Cylinder { .. } | MainComponentKind::Skirt { .. }
        );

    let shell_r_in = local_parent_r;
    let shell_r_out = shell_r_in + shell_thk;
    let (pipe_ri, pipe_ro) = flange_spec.effective_pipe_radii_mm(*dn_mm, *wall_thickness_mm, false);
    let r_out = pipe_ro;

    let (proj, start_r, cut_z0, cut_len, local_xform) =
        if let Some((head_surf_z, total_adv, head_flipped)) = head_axial {
            let p = (*projection_mm).max(head_surf_z + 100.0);
            let sr = (head_surf_z - 45.0).max(0.0);
            let cz0 = (head_surf_z - shell_thk * 3.0 - 60.0).max(0.0);
            let clen = (p - cz0 + 30.0).max(120.0);
            let ang_rad = (*angle_deg as f32).to_radians();
            let (ex, ey) = if ecc_r > 1.0 {
                (
                    ecc_signed as f32 * ang_rad.cos(),
                    ecc_signed as f32 * ang_rad.sin(),
                )
            } else {
                (0.0, 0.0)
            };
            let xf = if head_flipped {
                Mat4::from_translation(Vec3::new(ex, ey, total_adv as f32))
                    * Mat4::from_rotation_x(std::f32::consts::PI)
            } else {
                Mat4::from_translation(Vec3::new(ex, ey, 0.0))
            };
            (p, sr, cz0, clen, xf)
        } else if is_sphere_axial {
            let sphere_center_z = parent_r + shell_thk;
            let p = (*projection_mm).max(sphere_center_z + 120.0);
            let sr = (parent_r * 0.92).max(10.0);
            let cz0 = (parent_r * 0.5).max(5.0);
            let clen = (p - cz0 + 30.0).max(150.0);
            let xf = if (ang_norm - 180.0).abs() < 1.0 {
                Mat4::from_translation(Vec3::new(0.0, 0.0, sphere_center_z as f32))
                    * Mat4::from_rotation_x(std::f32::consts::PI)
            } else {
                Mat4::from_translation(Vec3::new(0.0, 0.0, sphere_center_z as f32))
            };
            (p, sr, cz0, clen, xf)
        } else {
            let p = (*projection_mm).max(shell_r_in + 120.0);
            let sr = (shell_r_in * 0.80).max(10.0);
            let cz0 = (shell_r_in * 0.25).max(10.0);
            let clen = (p - cz0 + shell_thk * 4.0 + 120.0).max(shell_r_out * 2.2);

            let ang = (*angle_deg as f32).to_radians();
            let (ca, sa) = (ang.cos(), ang.sin());
            let ecc = (flange_spec.eccentricity_mm as f32)
                .clamp(-(shell_r_in as f32) * 0.85, (shell_r_in as f32) * 0.85);
            let base_frame = Mat4::from_cols(
                glam::Vec4::new(-sa, ca, 0.0, 0.0),
                glam::Vec4::new(0.0, 0.0, 1.0, 0.0),
                glam::Vec4::new(ca, sa, 0.0, 0.0),
                glam::Vec4::new(-sa * ecc, ca * ecc, *axial_offset_mm as f32, 1.0),
            );
            let tilt_delta = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
            let xf = if tilt_delta.abs() > 0.5 {
                base_frame * Mat4::from_rotation_x((tilt_delta as f32).to_radians())
            } else {
                base_frame
            };
            (p, sr, cz0, clen, xf)
        };

    let has_flange = *pn_mpa > 0.0 || flange_spec.is_class_series();
    let std_flange = if has_flange {
        let fstd = pv_standards::FlangeStandard::from_standard_name(
            &flange_spec.standard,
            flange_spec.is_class_series(),
        );
        let ftype = pv_standards::FlangeType::from_code(&flange_spec.flange_type);
        let p_val = if flange_spec.is_class_series() {
            flange_spec.class_rating.map(f64::from)
        } else {
            Some(*pn_mpa * 10.0)
        };
        fstd.zip(ftype)
            .zip(p_val)
            .and_then(|((standard, flange_type), pressure)| {
                pv_standards::StandardsCatalog::find_flange(standard, flange_type, pressure, *dn_mm)
            })
    } else {
        None
    };
    let profile = if has_flange {
        resolve_flange_profile(
            flange_spec,
            *pn_mpa,
            *dn_mm,
            pipe_ri * 2.0,
            pipe_ro * 2.0,
            proj,
        )
    } else {
        None
    };
    let flg_ro = profile
        .map(|p| (p.flange_od_mm * 0.5).max(r_out + 18.0))
        .or_else(|| std_flange.map(|r| (r.flange_od * 0.5).max(r_out + 18.0)))
        .unwrap_or_else(|| r_out + (r_out * 0.42).clamp(38.0, 120.0));
    let flg_thk = profile
        .map(|p| p.thickness_mm)
        .or_else(|| std_flange.map(|r| r.flange_thickness.clamp(12.0, 120.0)))
        .unwrap_or_else(|| (r_out * 0.22).clamp(22.0, 46.0));
    let pipe_end_z = if has_flange {
        profile
            .map(|p| p.weld_z_mm)
            .unwrap_or_else(|| (proj - flg_thk).max(start_r + 10.0))
    } else {
        proj
    };

    let (inner_wall_z, repad_base_z) = if let Some((head_surf_z, _, _)) = head_axial {
        ((head_surf_z - shell_thk).max(0.0), head_surf_z)
    } else {
        (shell_r_in, shell_r_out)
    };
    let l2 = flange_spec.internal_projection_mm.max(0.0);
    let pipe_start_z = if l2 > 0.1 {
        (inner_wall_z - l2).max(0.0)
    } else {
        start_r
    };

    Some(NozzlePlacement {
        local_xform,
        dn_mm: *dn_mm,
        cut_z0,
        cut_len,
        pipe_start_z,
        pipe_end_z,
        repad_base_z,
        shell_thk,
        is_cyl_wall,
        flg_ro,
        flg_thk,
        has_flange,
        pipe_ri,
        pipe_ro,
        neck_ri: profile
            .map(|p| (p.neck_diameter_mm - 2.0 * p.neck_wall_mm).max(pipe_ri) * 0.5)
            .unwrap_or(pipe_ri),
        neck_ro: profile.map(|p| p.neck_diameter_mm * 0.5).unwrap_or(pipe_ro),
        flange_back_z: profile.map(|p| p.back_z_mm).unwrap_or(pipe_end_z),
        bolt_circle: profile.map(|p| p.bolt_circle_mm * 0.5).unwrap_or(0.0),
        bolt_hole_dia: profile.map(|p| p.bolt_hole_dia_mm).unwrap_or(0.0),
        bolt_count: profile.map(|p| p.bolt_count).unwrap_or(0),
        neck_radius: profile.map(|p| p.neck_radius_mm).unwrap_or(0.0),
    })
}

/// 从文档侧表解析盘管配套接管，并执行 B-Rep 主壳开孔。
pub fn cut_nozzles_on_main_body_for_document(
    doc: &pv_model::PvDocument,
    mc: &MainComponent,
    body: Body,
    warnings: &mut Vec<String>,
) -> (Body, usize) {
    let skip_ids: Vec<_> = mc
        .attachments
        .iter()
        .filter(|att| {
            matches!(att.kind, AttachmentKind::Nozzle { .. })
                && crate::attachments::coil_taper::is_coil_companion_nozzle(
                    mc,
                    att,
                    Some(&doc.get_attachment_extra(att.id)),
                )
        })
        .map(|att| att.id)
        .collect();
    cut_nozzles_on_main_body_with_skip(mc, body, warnings, &skip_ids)
}

/// 对主构件执行 B-Rep 接管开孔；调用方必须传入从文档扩展字段解析的跳过节点 ID。
pub fn cut_nozzles_on_main_body_with_skip(
    mc: &MainComponent,
    body: Body,
    warnings: &mut Vec<String>,
    skip_ids: &[pv_model::NodeId],
) -> (Body, usize) {
    ensure_solidcore_session();
    let mut cut_count = 0usize;
    let mut current = body;
    for att in &mc.attachments {
        let AttachmentKind::Nozzle { dn_mm, .. } = &att.kind else {
            continue;
        };
        if skip_ids.contains(&att.id) {
            continue;
        }
        let Some(place) = compute_nozzle_placement(mc, att) else {
            continue;
        };
        let hole_r = (*dn_mm * 0.5).max(2.0);
        let cutter = match make_cylinder([0.0, 0.0, place.cut_z0], hole_r, place.cut_len) {
            Ok(b) => b,
            Err(e) => {
                warnings.push(format!(
                    "接管 {} 开孔刀具构造失败，已跳过布尔挖孔: {e}",
                    att.name
                ));
                continue;
            }
        };
        let row_xf = mat4_to_row_major_f64(place.local_xform);
        if let Err(e) = cutter.transform(&row_xf) {
            warnings.push(format!(
                "接管 {} 刀具变换失败，已跳过布尔挖孔: {e}",
                att.name
            ));
            continue;
        }
        let Ok(backup) = current.copy() else {
            warnings.push(format!(
                "接管 {} 开孔前实体拷贝失败，已跳过此孔布尔",
                att.name
            ));
            continue;
        };
        current = match boolean(current, cutter, BooleanOp::Subtract) {
            Ok(Some(cut_res)) => {
                cut_count += 1;
                cut_res
            }
            Ok(None) => {
                warnings.push(format!(
                    "接管 {} 布尔减孔返回空实体，已恢复开孔前主体并继续",
                    att.name
                ));
                backup
            }
            Err(e) => {
                warnings.push(format!(
                    "接管 {} B-Rep 布尔减孔失败（已保留开孔前几何继续导出）: {e}",
                    att.name
                ));
                backup
            }
        };
    }
    (current, cut_count)
}

/// 构造真贴合母壳弧面的三维马鞍形/曲面补强圈（支持圆筒、锥壳、椭圆/球形/碟形封头与球壳；
/// 尺寸优先取 NB/T 11025-2022 标准原表，布尔退化时降级至贴合母壳外表的平面补强环并显式告警）
fn build_conformal_repad_body(
    mc: &MainComponent,
    att: &Attachment,
    place: &NozzlePlacement,
    nozzle_ro: f64,
    warnings: &mut Vec<String>,
) -> Option<Body> {
    let AttachmentKind::Nozzle { flange_spec, .. } = &att.kind else {
        return None;
    };
    let (repad_id_mm, repad_od_mm, repad_thk) =
        flange_spec.effective_repad_dims_mm(place.dn_mm, nozzle_ro * 2.0, place.shell_thk);
    let repad_ri = (repad_id_mm * 0.5).max(nozzle_ro + 0.5);
    let repad_ro = (repad_od_mm * 0.5).max(repad_ri + 25.0);

    // 构造母壳外侧等厚薄壳带，与接管斜穿环柱执行真三维布尔交集切出无缝贴合曲面补强圈
    let skin_band: Option<Body> = match mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } if place.is_cyl_wall => {
            let r_out = inner_diameter_mm * 0.5 + thickness_mm;
            make_hollow_cylinder_body(
                (r_out - 0.5).max(1.0),
                r_out + repad_thk,
                length_mm.max(repad_ro * 3.0),
            )
            .ok()
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let r1_out = d1_mm * 0.5 + thickness_mm;
            let r2_out = d2_mm * 0.5 + thickness_mm;
            make_hollow_cone_body(
                (r1_out - 0.5).max(1.0),
                r1_out + repad_thk,
                (r2_out - 0.5).max(1.0),
                r2_out + repad_thk,
                length_mm.max(20.0),
            )
            .ok()
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ro = inner_diameter_mm * 0.5 + thickness_mm;
            let dome_h_out = inner_diameter_mm * 0.25 + thickness_mm;
            make_dome_head_body(
                (ro - 0.5).max(5.0),
                repad_thk + 0.5,
                (dome_h_out - 0.5).max(2.0),
                straight_flange_mm,
                flipped,
            )
            .ok()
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
            let dome_h_in = spherical_head_dome_height_mm(
                head_kind,
                inner_diameter_mm,
                crown_radius_mm,
                knuckle_radius_mm,
            );
            let dome_h_out = dome_h_in + thickness_mm;
            make_dome_head_body(
                (ro - 0.5).max(5.0),
                repad_thk + 0.5,
                (dome_h_out - 0.5).max(2.0),
                straight_flange_mm,
                flipped,
            )
            .ok()
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => {
            let r_out = inner_diameter_mm * 0.5 + thickness_mm;
            if let (Ok(outer_s), Ok(inner_s)) = (
                make_sphere([0.0, 0.0, r_out], r_out + repad_thk),
                make_sphere([0.0, 0.0, r_out], (r_out - 0.5).max(1.0)),
            ) {
                boolean(outer_s, inner_s, BooleanOp::Subtract)
                    .ok()
                    .flatten()
            } else {
                None
            }
        }
        _ => None,
    };

    if let Some(band) = skin_band {
        if let Ok(annulus) = make_hollow_cylinder_body(repad_ri, repad_ro, place.cut_len) {
            let trans_ann = mat4_to_row_major_f64(
                place.local_xform
                    * Mat4::from_translation(Vec3::new(0.0, 0.0, place.cut_z0 as f32)),
            );
            if annulus.transform(&trans_ann).is_ok()
                && let Ok(Some(saddle_pad)) = boolean(band, annulus, BooleanOp::Intersect)
            {
                return Some(saddle_pad);
            }
        }
        warnings.push(format!(
            "接管 {} 曲面补强圈布尔求交退化，已降级为平面贴合补强环",
            att.name
        ));
    }

    let repad = match make_hollow_cylinder_body(repad_ri, repad_ro, repad_thk) {
        Ok(b) => b,
        Err(err) => {
            warnings.push(format!("接管 {} 补强圈回退实体构造失败：{err}", att.name));
            return None;
        }
    };
    let r_xf = mat4_to_row_major_f64(
        place.local_xform * Mat4::from_translation(Vec3::new(0.0, 0.0, place.repad_base_z as f32)),
    );
    if let Err(err) = repad.transform(&r_xf) {
        warnings.push(format!("接管 {} 补强圈位姿变换失败：{err}", att.name));
        return None;
    }
    Some(repad)
}

/// 构建单只接管及其附属法兰、补强圈的 B-Rep 实体列表（处于父主构件局部坐标系中）
pub fn build_nozzle_bodies(
    mc: &MainComponent,
    att: &Attachment,
    warnings: &mut Vec<String>,
) -> Vec<(String, NozzleSubRole, Body)> {
    ensure_solidcore_session();
    let AttachmentKind::Nozzle {
        dn_mm: _dn_mm,
        wall_thickness_mm: _wall_thickness_mm,
        has_repad,
        flange_spec,
        ..
    } = &att.kind
    else {
        return Vec::new();
    };
    let Some(place) = compute_nozzle_placement(mc, att) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    let ri = place.pipe_ri.max(2.0);
    let ro = place.pipe_ro.max(ri + 1.0);
    let len = (place.pipe_end_z - place.pipe_start_z).max(15.0);
    let nozzle_xf = mat4_to_row_major_f64(place.local_xform);

    // 1. 管颈：对全部无内伸接管（含偏心、斜插与封头斜接管）统一采用母壳真内腔实体做内壁齐平布尔修剪
    match make_hollow_cylinder_body(ri, ro, len) {
        Ok(pipe) => {
            let trans_z = mat4_to_row_major_f64(Mat4::from_translation(Vec3::new(
                0.0,
                0.0,
                place.pipe_start_z as f32,
            )));
            match pipe
                .transform(&trans_z)
                .and_then(|()| pipe.transform(&nozzle_xf))
            {
                Ok(()) => {
                    let final_pipe = if flange_spec.internal_projection_mm <= 0.1
                        && let Some(cavity) = make_shell_inner_cavity_body(mc)
                    {
                        if let Ok(pipe_bak) = pipe.copy() {
                            match boolean(pipe, cavity, BooleanOp::Subtract) {
                                Ok(Some(trimmed)) => trimmed,
                                Ok(None) | Err(_) => {
                                    warnings.push(format!(
                                        "接管 {} 内腔平齐布尔修剪退化，保留原伸入长度",
                                        att.name
                                    ));
                                    pipe_bak
                                }
                            }
                        } else {
                            pipe
                        }
                    } else {
                        pipe
                    };
                    out.push((
                        format!("{}_管身", att.name),
                        NozzleSubRole::Pipe,
                        final_pipe,
                    ));
                }
                Err(err) => {
                    warnings.push(format!(
                        "接管 {} B-Rep 管颈位姿变换失败，已回退参数化管颈：{err}",
                        att.name
                    ));
                }
            }
        }
        Err(err) => {
            warnings.push(format!(
                "接管 {} B-Rep 管颈构造失败，已回退参数化管颈：{err}",
                att.name
            ));
        }
    }

    // 2. 配对管法兰环
    if place.has_flange
        && let Ok(mut flange) = make_hollow_cylinder_body(ri, place.flg_ro, place.flg_thk)
    {
        let back_z = place.flange_back_z;
        let ring_xf =
            mat4_to_row_major_f64(Mat4::from_translation(Vec3::new(0.0, 0.0, back_z as f32)));
        let _ = flange.transform(&ring_xf);
        if place.neck_ro > ro + 0.5
            && place.pipe_end_z < back_z - 1.0
            && let Ok(neck) = make_hollow_cone_body(
                ri,
                ro,
                place.neck_ri.max(ri),
                place.neck_ro,
                back_z - place.pipe_end_z,
            )
        {
            let neck_xf = mat4_to_row_major_f64(Mat4::from_translation(Vec3::new(
                0.0,
                0.0,
                place.pipe_end_z as f32,
            )));
            if neck.transform(&neck_xf).is_ok()
                && let Ok(copy) = flange.copy()
                && let Ok(Some(joined)) = boolean(copy, neck, BooleanOp::Union)
            {
                flange = joined;
            }
        }
        if place.bolt_count >= 4 && place.bolt_circle > 0.0 && place.bolt_hole_dia > 0.0 {
            for index in 0..place.bolt_count {
                let angle = std::f64::consts::TAU * f64::from(index) / f64::from(place.bolt_count);
                let cutter = make_cylinder(
                    [
                        place.bolt_circle * angle.cos(),
                        place.bolt_circle * angle.sin(),
                        back_z - 2.0,
                    ],
                    place.bolt_hole_dia * 0.5,
                    place.flg_thk + 4.0,
                );
                if let Ok(cutter) = cutter
                    && let Ok(copy) = flange.copy()
                    && let Ok(Some(drilled)) = boolean(copy, cutter, BooleanOp::Subtract)
                {
                    flange = drilled;
                }
            }
        }
        if place.neck_radius >= 0.5
            && let Some((rounded, _)) =
                round_body_edges_by_z(&flange, &[back_z], 0.5, place.neck_radius)
        {
            flange = rounded;
        }
        let full_xf = mat4_to_row_major_f64(place.local_xform);
        if flange.transform(&full_xf).is_ok() {
            out.push((format!("{}_法兰", att.name), NozzleSubRole::Flange, flange));
        }
    }

    // 3. 补强圈（带真三维贴合马鞍/曲面交集）
    if *has_repad && let Some(repad) = build_conformal_repad_body(mc, att, &place, ro, warnings) {
        out.push((format!("{}_补强圈", att.name), NozzleSubRole::Repad, repad));
    }

    out
}

/// 为常见标准支撑/非标块体附件构造 SolidCore 精确 B-Rep 实体
pub fn build_other_attachment_body(
    mc: &MainComponent,
    att: &Attachment,
    warnings: &mut Vec<String>,
) -> Option<Body> {
    ensure_solidcore_session();
    let (shell_r_in, shell_thk, _) = main_shell_geom_info(&mc.kind, 0.0);
    let shell_r_out = shell_r_in + shell_thk;
    match &att.kind {
        AttachmentKind::StiffeningRing {
            axial_offset_mm,
            height_mm,
            thickness_mm,
            ..
        } => {
            let ri = shell_r_out;
            let ro = ri + height_mm.max(10.0);
            let thk = thickness_mm.max(4.0);
            let b = make_hollow_cylinder_body(ri, ro, thk).ok()?;
            let xf = mat4_to_row_major_f64(Mat4::from_translation(Vec3::new(
                0.0,
                0.0,
                *axial_offset_mm as f32,
            )));
            b.transform(&xf).ok()?;
            Some(b)
        }
        AttachmentKind::Saddle {
            axial_offset_mm,
            center_height_mm,
            width_mm,
            ..
        } => {
            let w_x = (shell_r_out * 1.35).max(200.0);
            let l_y = width_mm.max(120.0);
            let h_z = center_height_mm.max(shell_r_out + 100.0);
            let block = make_box(
                [-w_x * 0.5, -h_z, *axial_offset_mm - l_y * 0.5],
                [w_x, h_z, l_y],
            )
            .ok()?;
            let shell_cut =
                make_cylinder([0.0, 0.0, *axial_offset_mm - l_y], shell_r_out, l_y * 2.0).ok()?;
            match boolean(block, shell_cut, BooleanOp::Subtract) {
                Ok(Some(res)) => Some(res),
                _ => {
                    warnings.push(format!("鞍座 {} B-Rep 弧面裁剪退化，已跳过", att.name));
                    None
                }
            }
        }
        AttachmentKind::CustomPart {
            shape,
            axial_offset_mm,
            angle_deg,
            radial_offset_mm,
            ..
        } => {
            let b = match shape {
                pv_model::CustomPartShape::Box {
                    length_mm,
                    width_mm,
                    height_mm,
                } => make_box(
                    [-length_mm * 0.5, -width_mm * 0.5, 0.0],
                    [length_mm.max(1.0), width_mm.max(1.0), height_mm.max(1.0)],
                )
                .ok()?,
                pv_model::CustomPartShape::Cylinder {
                    od_mm,
                    id_mm,
                    length_mm,
                } => make_hollow_cylinder_body(
                    (*id_mm * 0.5).max(0.0),
                    (*od_mm * 0.5).max(1.0),
                    length_mm.max(1.0),
                )
                .ok()?,
                pv_model::CustomPartShape::RevolvedProfile { .. }
                | pv_model::CustomPartShape::ExternalMesh { .. }
                | pv_model::CustomPartShape::ImportedBrep { .. } => {
                    warnings.push(format!(
                        "自定义件 {} 为回转轮廓或外部三角网，SolidCore B-Rep 轨道暂跳过",
                        att.name
                    ));
                    return None;
                }
            };
            let ang = (*angle_deg as f32).to_radians();
            let xf = mat4_to_row_major_f64(
                Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                    * Mat4::from_rotation_z(ang)
                    * Mat4::from_translation(Vec3::new(
                        (shell_r_out + radial_offset_mm) as f32,
                        0.0,
                        0.0,
                    ))
                    * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
            );
            b.transform(&xf).ok()?;
            Some(b)
        }
        _ => None,
    }
}
