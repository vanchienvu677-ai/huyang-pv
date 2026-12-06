//! 工艺接管与人孔三维几何生成（含相贯线马鞍口、国标打孔法兰、垫片、盲板、螺柱、90°弯头与补强圈子件）

use crate::main_parts::{axial_head_outer_surface_z_mm, shell_local_inner_radius_mm};
use crate::mesh_builders::{
    infer_standard_metric_dia_from_hole_mm, make_hollow_elbow_90, make_hollow_frustum,
    make_perforated_blind_flange, make_perforated_flange_ring,
    make_perforated_profile_with_openings, make_saddle_cut_nozzle_pipe, make_saddle_cut_repad,
    make_solid_cylinder, make_standard_stud_bolt_assembly_with_len, parse_metric_bolt_dia_mm,
    resolve_flange_profile,
};
use crate::{
    EvaluatedScene, InstancedFastenerBatch, RenderPart, bolt_hole_angle_deg, transform_aabb,
};
#[cfg(feature = "solidcore-brep")]
use crate::{ModelingWarning, ModelingWarningSeverity};
use glam::{Mat4, Vec3};
use pv_geom::{Aabb, CadMesh, InstanceRaw, PhysicalProps, formulas};
use pv_model::{
    Attachment, AttachmentKind, MainComponent, MainComponentKind, PartVisual, PvDocument,
};
use std::f64::consts::PI;

#[allow(clippy::too_many_arguments)]
pub(super) fn build_nozzle_attachment(
    doc: &PvDocument,
    att: &Attachment,
    parent: &MainComponent,
    parent_to_world: Mat4,
    parent_radius_mm: f64,
    parent_explode: Vec3,
    use_brep: bool,
    scene: &mut EvaluatedScene,
    dry_weight: &mut f64,
    total_outer: &mut f64,
    weighted_cg: &mut [f64; 3],
) {
    let rho = att.density_kg_m3;
    if let AttachmentKind::Nozzle {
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
    } = &att.kind
    {
        let att_extra = doc.get_attachment_extra(att.id);
        let (pipe_ri_mm, pipe_ro_mm) =
            flange_spec.effective_pipe_radii_mm(*dn_mm, *wall_thickness_mm, *is_manhole);
        let r_in = pipe_ri_mm as f32;
        let r_out = pipe_ro_mm as f32;
        // 常压人孔（如 HG/T 21515 / 21525，pn_mpa == 0.0）同样自带成套人孔法兰与盖板
        let has_flange = *pn_mpa > 0.0 || flange_spec.is_class_series() || *is_manhole;

        // 当为人孔且非美标 Class 体系时，优先联动 HG/T 21515~21526 / 21596~21599 标准原表
        let mh_rec = if *is_manhole && !flange_spec.is_class_series() {
            let std_f = (!flange_spec.manhole_standard.trim().is_empty())
                .then_some(flange_spec.manhole_standard.as_str());
            let face_f = if !flange_spec.manhole_facing.trim().is_empty() {
                Some(flange_spec.manhole_facing.as_str())
            } else if !flange_spec.facing.trim().is_empty() {
                Some(flange_spec.facing.as_str())
            } else {
                None
            };
            pv_standards::StandardsCatalog::find_manhole_handhole_exact(
                false,
                std_f,
                face_f,
                dn_mm.round().max(100.0) as u32,
                *pn_mpa,
            )
        } else {
            None
        };
        let mh_min_h1 = if *is_manhole && flange_spec.manhole_h1_mm > 1.0 {
            flange_spec.manhole_h1_mm as f32
        } else {
            0.0
        };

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

        let coil_nozzle_target =
            super::coil_taper::find_parent_coil_nozzle_target(doc, parent, att, parent_radius_mm);
        let (proj, start_r, repad_z0, _repad_z1, repad_ref_r, pipe_len) =
            if let Some((_, coil_r)) = coil_nozzle_target {
                let p = (*projection_mm as f32).max(coil_r + 60.0);
                let sr = coil_r.max(shell_r_out + 2.0);
                let len = f64::from((p - sr).max(60.0));
                (p, sr, shell_r_out, shell_r_out, shell_r_out, len)
            } else if let Some((head_surf_z, _, _)) = head_axial {
                let p = (*projection_mm as f32)
                    .max(head_surf_z + 100.0)
                    .max(if mh_min_h1 > 0.0 {
                        head_surf_z + mh_min_h1
                    } else {
                        0.0
                    });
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
                let p = (*projection_mm as f32)
                    .max(sphere_r_out + 120.0)
                    .max(if mh_min_h1 > 0.0 {
                        sphere_r_out + mh_min_h1
                    } else {
                        0.0
                    });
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
                let p = (*projection_mm as f32)
                    .max(shell_r_in + 120.0)
                    .max(if mh_min_h1 > 0.0 {
                        shell_r_out + mh_min_h1
                    } else {
                        0.0
                    });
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
        let std_flange = if has_flange && (*pn_mpa > 0.0 || flange_spec.is_class_series()) {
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
                    pv_standards::StandardsCatalog::find_flange(
                        standard,
                        flange_type,
                        pressure,
                        *dn_mm,
                    )
                })
        } else {
            None
        };
        let flange_profile = if has_flange {
            resolve_flange_profile(
                flange_spec,
                *pn_mpa,
                *dn_mm,
                pipe_ri_mm * 2.0,
                pipe_ro_mm * 2.0,
                f64::from(proj),
            )
        } else {
            None
        };
        let flg_ro = mh_rec
            .map(|m| (m.flange_od_mm as f32 * 0.5).max(r_out + 18.0))
            .or_else(|| flange_profile.map(|p| (p.flange_od_mm as f32 * 0.5).max(r_out + 18.0)))
            .or_else(|| std_flange.map(|r| (r.flange_od as f32 * 0.5).max(r_out + 18.0)))
            .unwrap_or_else(|| r_out + (r_out * 0.42).clamp(38.0, 120.0));
        let flg_thk = mh_rec
            .map(|m| (m.flange_thk_mm as f32).clamp(12.0, 120.0))
            .or_else(|| flange_profile.map(|p| p.thickness_mm as f32))
            .or_else(|| std_flange.map(|r| (r.flange_thickness as f32).clamp(12.0, 120.0)))
            .unwrap_or_else(|| (r_out * 0.22).clamp(22.0, 46.0));
        let cover_thk = mh_rec
            .map(|m| (m.cover_thk_mm as f32).clamp(8.0, 120.0))
            .unwrap_or(flg_thk);
        // 1:1 带颈法兰人孔（WN/SO）：当标准表 h4_face_mm > flg_thk + 6mm 时在法兰背面生成锥形过渡颈
        let flange_is_weld_neck = matches!(
            flange_spec.flange_type.trim().to_ascii_uppercase().as_str(),
            "WN" | "LWN"
        );
        let hub_h = mh_rec
            .map(|m| ((m.h4_face_mm as f32) - flg_thk).clamp(0.0, 90.0))
            .or_else(|| {
                flange_profile
                    .filter(|_| flange_is_weld_neck)
                    .map(|profile| (profile.total_height_mm - profile.thickness_mm).max(0.0) as f32)
            })
            .filter(|&h| h >= 6.0)
            .unwrap_or(0.0);
        // 解决法兰与接管颜色串色（Z-fighting）：配置法兰时接管管身精确截止于法兰（或锥颈）背面，平齐对接绝无重叠
        let flange_back_z = if has_flange {
            (proj - flg_thk).max(start_r)
        } else {
            proj
        };
        let pipe_end = if has_flange && hub_h > 0.0 {
            flange_profile
                .filter(|_| flange_is_weld_neck)
                .map(|profile| profile.weld_z_mm as f32)
                .unwrap_or_else(|| (flange_back_z - hub_h).max(start_r))
        } else {
            flange_back_z
        };

        // 径向圆筒/裙座接管采用精确柱-柱相贯线马鞍口（含偏心距与斜交角修正）；外盘管配套接管不内伸进主壳内腔
        let l2_mm = if coil_nozzle_target.is_some() {
            0.0
        } else {
            flange_spec.internal_projection_mm.max(0.0)
        };
        let pipe_len = pipe_len + l2_mm;
        let segs = if *dn_mm >= 600.0 { 48 } else { 36 };
        let saddle_ecc =
            (flange_spec.eccentricity_mm as f32).clamp(-shell_r_in * 0.85, shell_r_in * 0.85);
        let saddle_tilt_delta = (flange_spec.tilt_angle_deg - 90.0).clamp(-60.0, 60.0);
        let saddle_tilt_rad = if saddle_tilt_delta.abs() > 0.5 {
            (saddle_tilt_delta as f32).to_radians()
        } else {
            0.0
        };
        // HG/T 21526 长圆形快开人孔（450×350 / 500×400）跑道型三维截面参数（长轴沿 Y）
        let requests_oblong_manhole = *is_manhole
            && (mh_rec.is_some_and(|m| m.series_code == "21526")
                || flange_spec.manhole_standard.contains("21526"));
        let requested_dn = dn_mm.round().max(0.0) as u32;
        let has_exact_oblong_size = (*dn_mm - f64::from(requested_dn)).abs() < 1e-6
            && pv_standards::oblong_manhole_short_axis_mm(requested_dn).is_some();
        let is_oblong_manhole = requests_oblong_manhole && has_exact_oblong_size;
        let (oblong_r_in, oblong_r_out, oblong_half_flat_y) = if is_oblong_manhole {
            let b_in = pv_standards::oblong_manhole_short_axis_mm(requested_dn)
                .map(|width| width as f32)
                .unwrap_or(*dn_mm as f32);
            let hf = ((*dn_mm as f32 - b_in) * 0.5).max(30.0);
            let ri = b_in * 0.5;
            (ri, ri + (*wall_thickness_mm as f32), hf)
        } else {
            (r_in, r_out, 0.0_f32)
        };
        let pipe_local = if is_oblong_manhole {
            let z_start = if l2_mm > 1.0 {
                let inner_base = if is_axial_head_nozzle {
                    (repad_z0 - shell_thk).max(0.0)
                } else {
                    shell_r_in
                };
                (inner_base - l2_mm as f32).max(0.0)
            } else {
                start_r
            };
            super::manhole_mech::make_racetrack_tube_mesh(
                oblong_r_in,
                oblong_r_out,
                oblong_half_flat_y,
                z_start,
                pipe_end,
                18,
            )
        } else if l2_mm > 1.0 {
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
            let elbow_r =
                pv_standards::elbow_bend_radius_mm(*dn_mm, &flange_spec.elbow_radius_kind) as f32;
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
        let (flange_local, gasket_local, blind_local, bolts_local, mechanism_local) = if has_flange
        {
            let n_bolts = mh_rec
                .map(|m| m.bolt_count)
                .filter(|&n| n >= 4)
                .or_else(|| std_flange.map(|r| r.bolt_count).filter(|&n| n >= 4))
                .unwrap_or({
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
            let hole_r = mh_rec
                .map(|m| (m.bolt_hole_dia_mm as f32 * 0.5).clamp(5.0, 26.0))
                .or_else(|| std_flange.map(|r| (r.bolt_hole_dia as f32 * 0.5).clamp(5.0, 26.0)))
                .unwrap_or_else(|| ((flg_ro - r_out) * 0.16).clamp(5.5, 16.0));
            let bcd_lo = r_out + hole_r + 2.0;
            let bcd_hi = (flg_ro - hole_r - 2.0).max(bcd_lo);
            let bcd = mh_rec
                .map(|m| (m.bolt_circle_mm as f32 * 0.5).clamp(bcd_lo, bcd_hi))
                .or_else(|| {
                    flange_profile.map(|p| (p.bolt_circle_mm as f32 * 0.5).clamp(bcd_lo, bcd_hi))
                })
                .or_else(|| std_flange.map(|r| (r.bolt_circle as f32 * 0.5).clamp(bcd_lo, bcd_hi)))
                .unwrap_or_else(|| ((r_out + flg_ro) * 0.52).clamp(bcd_lo, bcd_hi));
            let n_bolts = flange_profile.map_or(n_bolts, |profile| profile.bolt_count.max(4));
            let hole_r = flange_profile
                .map(|profile| (profile.bolt_hole_dia_mm as f32 * 0.5).clamp(5.0, 26.0))
                .unwrap_or(hole_r);
            // 1:1 密封面凸台高度与阶梯（FF=0, RF=2mm, MFM凹凸面=4.5mm, TG榫槽面=4.5mm窄榫环）
            let eff_facing = mh_rec.map_or(flange_spec.facing.as_str(), |m| m.facing);
            let is_mfm = eff_facing.eq_ignore_ascii_case("MFM");
            let is_tg = eff_facing.eq_ignore_ascii_case("TG");
            let rf_h = if eff_facing.eq_ignore_ascii_case("FF") {
                0.0_f32
            } else if is_mfm || is_tg {
                4.5_f32
            } else {
                flange_profile.map_or(2.0_f32, |p| p.rf_height_mm as f32)
            };
            let gasket_ro = flange_profile
                .map(|profile| (profile.rf_diameter_mm as f32 * 0.5).min(bcd - hole_r - 1.5))
                .unwrap_or(bcd - hole_r - 1.5)
                .max(r_out + 6.0);
            let oblong_flg_ro = (flg_ro - oblong_half_flat_y).max(oblong_r_out + 18.0);
            let oblong_bcd = (bcd - oblong_half_flat_y).max(oblong_r_out + hole_r + 2.0);
            let oblong_gasket_ro = (oblong_bcd - hole_r - 1.5).max(oblong_r_out + 6.0);
            let oblong_bolt_xy = if is_oblong_manhole {
                super::manhole_mech::racetrack_bolt_positions(
                    oblong_bcd,
                    oblong_half_flat_y,
                    n_bolts,
                )
            } else {
                Vec::new()
            };
            let oblong_bolt_holes: Vec<(f32, f32, f32)> = oblong_bolt_xy
                .iter()
                .map(|&(x, y)| (x, y, hole_r))
                .collect();

            let flg = if is_oblong_manhole {
                let annulus_sdf = |x: f32, y: f32| {
                    let center_y = y.clamp(-oblong_half_flat_y, oblong_half_flat_y);
                    let distance = x.hypot(y - center_y);
                    (oblong_flg_ro - distance).min(distance - oblong_r_in)
                };
                let mut f = make_perforated_profile_with_openings(
                    oblong_flg_ro,
                    oblong_half_flat_y + oblong_flg_ro,
                    proj - rf_h - flange_back_z,
                    &oblong_bolt_holes,
                    36,
                    annulus_sdf,
                );
                let mut translated = CadMesh::default();
                translated.append_transformed(
                    &f,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, flange_back_z)),
                );
                f = translated;
                if rf_h > 0.5 {
                    let rf_annulus_sdf = |x: f32, y: f32| {
                        let center_y = y.clamp(-oblong_half_flat_y, oblong_half_flat_y);
                        let distance = x.hypot(y - center_y);
                        (oblong_gasket_ro - distance).min(distance - oblong_r_in)
                    };
                    let rf_ring = make_perforated_profile_with_openings(
                        oblong_gasket_ro,
                        oblong_half_flat_y + oblong_gasket_ro,
                        rf_h,
                        &oblong_bolt_holes,
                        36,
                        rf_annulus_sdf,
                    );
                    let mut translated_rf = CadMesh::default();
                    translated_rf.append_transformed(
                        &rf_ring,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj - rf_h)),
                    );
                    let rf_ring = translated_rf;
                    f.append_transformed(&rf_ring, Mat4::IDENTITY);
                }
                f
            } else {
                // 真实打孔管法兰盘：按 SEC-17 跨中角向开设圆形通孔及内壁轮廓边（起始于 flange_back_z，终止于 proj - rf_h）
                let mut f = make_perforated_flange_ring(
                    r_in,
                    flg_ro,
                    flange_back_z,
                    proj - rf_h,
                    bcd,
                    hole_r,
                    n_bolts,
                    true,
                );
                // 1:1 带颈法兰锥形过渡颈（WN/SO）与 RF/MFM/TG 突面密封台阶
                if hub_h > 0.0 && flange_back_z > pipe_end + 1.0 {
                    let hub_ro = flange_profile
                        .filter(|_| flange_is_weld_neck)
                        .map(|p| (p.neck_diameter_mm * 0.5) as f32)
                        .unwrap_or_else(|| {
                            (r_out + (bcd - hole_r - r_out) * 0.58)
                                .clamp(r_out + 6.0, (bcd - hole_r - 2.0).max(r_out + 6.0))
                        });
                    let hub_mesh = make_hollow_frustum(
                        r_in,
                        r_out + 1.0,
                        r_in,
                        hub_ro,
                        pipe_end,
                        flange_back_z,
                        segs,
                        true,
                    );
                    f.append_transformed(&hub_mesh, Mat4::IDENTITY);
                }
                if rf_h > 0.5 {
                    let (f_ri, f_ro) = if is_tg {
                        let mid = 0.5 * (r_out + gasket_ro);
                        let hw = ((gasket_ro - r_out) * 0.24).clamp(4.0, 12.0);
                        ((mid - hw).max(r_in + 2.0), (mid + hw).min(gasket_ro))
                    } else if is_mfm {
                        (r_in, (gasket_ro * 0.94 + r_in * 0.06).max(r_out + 4.0))
                    } else {
                        (r_in, gasket_ro)
                    };
                    let rf_ring =
                        make_hollow_frustum(f_ri, f_ro, f_ri, f_ro, proj - rf_h, proj, segs, true);
                    f.append_transformed(&rf_ring, Mat4::IDENTITY);
                }
                f
            };
            // 独立垫片环（缠绕垫/非金属平垫，位于法兰密封面外侧 3mm）
            let gasket_mesh = if is_oblong_manhole {
                let gasket_sdf = |x: f32, y: f32| {
                    let center_y = y.clamp(-oblong_half_flat_y, oblong_half_flat_y);
                    let distance = x.hypot(y - center_y);
                    (oblong_gasket_ro - distance).min(distance - (oblong_r_in + 1.0))
                };
                let mut gasket = make_perforated_profile_with_openings(
                    oblong_gasket_ro,
                    oblong_half_flat_y + oblong_gasket_ro,
                    2.7,
                    &oblong_bolt_holes,
                    36,
                    gasket_sdf,
                );
                let mut translated_gasket = CadMesh::default();
                translated_gasket.append_transformed(
                    &gasket,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 0.15)),
                );
                gasket = translated_gasket;
                gasket
            } else {
                make_hollow_frustum(
                    r_in + 1.0,
                    gasket_ro,
                    r_in + 1.0,
                    gasket_ro,
                    proj,
                    proj + 2.7,
                    segs,
                    true,
                )
            };
            // 盲板法兰盖 (BL) 与 标准紧固件组（HG/T 20613/20634 + GB/T 6170六角螺母 + GB/T 97.1平垫圈）拆分独立子件
            let has_blind = flange_spec.has_effective_blind_flange(*is_manhole);
            let has_mating = flange_spec.has_effective_gasket_and_bolts(*is_manhole);
            let cover_z0 = proj + 3.0;
            let cover_z1 = cover_z0 + cover_thk;

            // 人孔专属启闭机构（同步计算开盖运动学变换矩阵，应用于盲盖与活动件以支持 0°–120° 预览与碰撞干涉校核）
            let (mech_opt, cover_open_xform) = if *is_manhole && has_blind {
                let mech_kind = mh_rec.map_or("回转盖", |m| m.open_mechanism);
                let arm_rise_mm = mh_rec
                    .map(|m| ((m.h3_arm_mm - m.total_height_mm) as f32).clamp(65.0, 180.0))
                    .unwrap_or(95.0);
                let mech_flg_ro = if is_oblong_manhole {
                    oblong_flg_ro
                } else {
                    flg_ro
                };
                let mech_r_out = if is_oblong_manhole {
                    oblong_r_out
                } else {
                    r_out
                };
                let open_deg = (flange_spec.manhole_open_angle_deg as f32).clamp(0.0, 120.0);
                let (mech_mesh, open_xf) = super::manhole_mech::build_manhole_mechanism_kinematic(
                    mech_kind,
                    &flange_spec.manhole_open_dir,
                    *dn_mm,
                    mech_flg_ro,
                    mech_r_out,
                    flange_back_z,
                    proj,
                    cover_z0,
                    cover_z1,
                    arm_rise_mm,
                    open_deg,
                );
                let angle_tag = if open_deg > 0.5 {
                    format!(" · 开盖 {open_deg:.0}°")
                } else {
                    String::new()
                };
                let mech_spec = if flange_spec.manhole_open_dir.trim().is_empty() {
                    format!(
                        "{} {}{}（按 DN 分档尺寸）",
                        mh_rec.map_or("HG/T 21517-2014", |m| m.standard),
                        mech_kind,
                        angle_tag
                    )
                } else {
                    format!(
                        "{} {} ({}){}（按 DN 分档尺寸）",
                        mh_rec.map_or("HG/T 21517-2014", |m| m.standard),
                        mech_kind,
                        flange_spec.manhole_open_dir.trim(),
                        angle_tag
                    )
                };
                (Some((mech_mesh, mech_spec)), open_xf)
            } else {
                (None, Mat4::IDENTITY)
            };

            let blind_opt = if has_blind {
                let mut cover_mesh = if is_oblong_manhole {
                    let cover_sdf = |x: f32, y: f32| {
                        let center_y = y.clamp(-oblong_half_flat_y, oblong_half_flat_y);
                        oblong_flg_ro - x.hypot(y - center_y)
                    };
                    let mut cm = make_perforated_profile_with_openings(
                        oblong_flg_ro,
                        oblong_half_flat_y + oblong_flg_ro,
                        cover_z1 - (cover_z0 + rf_h),
                        &oblong_bolt_holes,
                        36,
                        cover_sdf,
                    );
                    let mut translated_cover = CadMesh::default();
                    translated_cover.append_transformed(
                        &cm,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, cover_z0 + rf_h)),
                    );
                    cm = translated_cover;
                    if rf_h > 0.5 {
                        // 凸台位于螺栓圆内，无螺孔穿过，用严格水密的跑道实心板生成器
                        let cov_rf = super::manhole_mech::make_racetrack_solid_plate_mesh(
                            oblong_gasket_ro,
                            oblong_half_flat_y,
                            cover_z0,
                            cover_z0 + rf_h,
                            18,
                        );
                        cm.append_transformed(&cov_rf, Mat4::IDENTITY);
                    }
                    cm
                } else {
                    let mut cm = make_perforated_blind_flange(
                        flg_ro,
                        cover_z0 + rf_h,
                        cover_z1,
                        bcd,
                        hole_r,
                        n_bolts,
                        true,
                    );
                    if rf_h > 0.5 {
                        let cov_rf = make_solid_cylinder(gasket_ro, rf_h, segs);
                        cm.append_transformed(
                            &cov_rf,
                            Mat4::from_translation(Vec3::new(0.0, 0.0, cover_z0)),
                        );
                    }
                    cm
                };
                if cover_open_xform != Mat4::IDENTITY {
                    let mut opened = CadMesh::default();
                    opened.append_transformed(&cover_mesh, cover_open_xform);
                    cover_mesh = opened;
                }
                Some(cover_mesh)
            } else {
                None
            };
            let (gasket_opt, bolts_opt) = if has_mating {
                let series = if flange_spec.is_class_series() {
                    "Class"
                } else {
                    "PN"
                };
                let p_rating = if flange_spec.is_class_series() {
                    flange_spec.class_rating.unwrap_or(150)
                } else {
                    (*pn_mpa * 10.0).round().max(6.0) as u32
                };
                let dn_u32 = dn_mm.round().max(15.0) as u32;
                let std_bolt_set =
                    pv_standards::StandardsCatalog::find_flange_bolt_set(series, p_rating, dn_u32);
                let bolt_dia_mm = mh_rec
                    .and_then(|m| parse_metric_bolt_dia_mm(m.bolt_spec))
                    .or_else(|| std_flange.and_then(|r| parse_metric_bolt_dia_mm(&r.bolt_spec)))
                    .or_else(|| std_bolt_set.and_then(|s| parse_metric_bolt_dia_mm(s.bolt_size)))
                    .unwrap_or_else(|| infer_standard_metric_dia_from_hole_mm(hole_r * 2.0));
                let bolt_std_name = if let Some(m) = mh_rec {
                    m.standard
                } else {
                    std_bolt_set.map_or("NB/T 47027-2012", |s| s.standard)
                };
                let base_stud_len = mh_rec
                    .map(|m| m.bolt_length_mm)
                    .or_else(|| std_bolt_set.map(|s| s.stud_length_for_facing(&flange_spec.facing)))
                    .unwrap_or_else(|| {
                        pv_standards::StandardsCatalog::calc_nbt47027_stud(
                            f64::from(bolt_dia_mm),
                            f64::from(flg_thk),
                            3.0,
                            0.0,
                        )
                        .estimated_length_mm
                    });
                let std_stud_len = if doc.lining.extend_bolts
                    && doc.lining.kind != pv_model::LiningKind::None
                {
                    pv_standards::StandardsCatalog::calc_lined_bolt_length_mm(base_stud_len, dn_u32)
                } else {
                    base_stud_len
                };
                let bolts_spec_str = format!(
                    "{bolt_std_name} M{bolt_dia_mm}×{std_stud_len:.0} (重型六角螺母) ×{n_bolts}"
                );
                let grip_z0 = flange_back_z;
                let grip_z1 = if has_blind { cover_z1 } else { proj - rf_h };
                let bolt_unit = make_standard_stud_bolt_assembly_with_len(
                    bolt_dia_mm,
                    grip_z0,
                    grip_z1,
                    true,
                    false,
                    Some(std_stud_len as f32),
                );
                let bolt_xy = if is_oblong_manhole {
                    oblong_bolt_xy
                } else {
                    (0..n_bolts)
                        .map(|i| {
                            let a = bolt_hole_angle_deg(n_bolts, i).to_radians() as f32;
                            (bcd * a.cos(), bcd * a.sin())
                        })
                        .collect()
                };
                (
                    Some(gasket_mesh),
                    Some((bolt_unit, bolt_xy, bolts_spec_str)),
                )
            } else {
                (None, None)
            };
            (Some(flg), gasket_opt, blind_opt, bolts_opt, mech_opt)
        } else {
            (None, None, None, None, None)
        };
        // 可选补强圈：独立子件分色（天蓝）并贴合母壳曲率，爆炸时位于壳体与短节之间
        // 尺寸优先查 NB/T 11025-2022 标准原表（与 B-Rep 轨道完全对齐），并消除与接管/壳体共面串色：
        // 1. 内孔至少预留 1.5mm 装配焊接间隙，杜绝补强圈内孔壁与接管外壁在 r_out 绝对共面
        // 2. 贴合外表面时底面外浮 0.35mm 偏置，杜绝补强圈底面与母壳外表面三角面绝对共面
        let pipe_local = {
            let mut m = pipe_local;
            let (baffle_opt, _) = super::supports_std::build_manhole_baffle_and_tell_hole(
                r_in,
                shell_r_in + 4.0,
                att_extra.manhole_has_baffle_plate,
                r_out + 40.0,
                repad_z0,
                false,
            );
            if let Some(ref b) = baffle_opt {
                m.append_transformed(b, Mat4::IDENTITY);
            }
            m
        };
        let repad_local = if *has_repad {
            let (repad_id_mm, repad_od_mm, repad_thk_mm) = flange_spec.effective_repad_dims_mm(
                *dn_mm,
                f64::from(r_out * 2.0),
                f64::from(shell_thk),
            );
            let repad_thk = repad_thk_mm as f32;
            let (mut repad, tell_ro) = if is_oblong_manhole {
                let repad_ri = oblong_r_out + 1.5;
                let repad_ro = (repad_ri + 55.0).max(oblong_r_out * 1.42);
                let rz0 = repad_z0.max(start_r) + 0.35;
                (
                    super::manhole_mech::make_racetrack_tube_mesh(
                        repad_ri,
                        repad_ro,
                        oblong_half_flat_y,
                        rz0,
                        rz0 + repad_thk,
                        18,
                    ),
                    repad_ro,
                )
            } else {
                let repad_ri = (repad_id_mm as f32 * 0.5).max(r_out + 1.5);
                let repad_ro = (repad_od_mm as f32 * 0.5)
                    .min((repad_ref_r * 0.96).max(repad_ri + 45.0))
                    .max(repad_ri + 25.0);
                let m = if is_radial_cyl_shell {
                    make_saddle_cut_repad(
                        repad_ri,
                        repad_ro,
                        shell_r_out,
                        repad_thk,
                        saddle_ecc,
                        saddle_tilt_rad,
                        segs,
                    )
                } else {
                    let rz0 = repad_z0.max(start_r) + 0.35;
                    let rz1 = rz0 + repad_thk;
                    make_hollow_frustum(
                        repad_ri, repad_ro, repad_ri, repad_ro, rz0, rz1, segs, true,
                    )
                };
                (m, repad_ro)
            };
            let (_, tell_opt) = super::supports_std::build_manhole_baffle_and_tell_hole(
                r_in,
                shell_r_in + 4.0,
                false,
                tell_ro,
                repad_z0.max(start_r) + repad_thk,
                att_extra.repad_tell_hole,
            );
            if let Some(ref th) = tell_opt {
                repad.append_transformed(th, Mat4::IDENTITY);
            }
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
            let ecc =
                (flange_spec.eccentricity_mm as f32).clamp(-shell_r_in * 0.85, shell_r_in * 0.85);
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
        #[cfg(feature = "solidcore-brep")]
        let (brep_pipe_parent, brep_repad_parent) = if use_brep && coil_nozzle_target.is_none() {
            let (pipe_m, repad_m, brep_warns) =
                crate::brep::build_nozzle_brep_meshes(parent, att, crate::mesh_precision());
            for msg in brep_warns {
                scene.modeling_warnings.push(ModelingWarning {
                    node_id: Some(att.id),
                    part_name: att.name.clone(),
                    code: "BREP_NOZZLE_DEGRADED",
                    message: msg,
                    severity: ModelingWarningSeverity::Warning,
                });
            }
            (pipe_m, repad_m)
        } else {
            (None, None)
        };
        #[cfg(not(feature = "solidcore-brep"))]
        let (brep_pipe_parent, brep_repad_parent): (Option<CadMesh>, Option<CadMesh>) = {
            let _ = use_brep;
            (None, None)
        };

        let mut world_mesh = CadMesh::default();
        if let Some(ref bp) = brep_pipe_parent {
            world_mesh.append_transformed(bp, parent_to_world);
        } else {
            world_mesh.append_transformed(&pipe_local, xform);
        }
        let mut aabb = world_mesh.compute_aabb();
        let radial_unit = xform.transform_vector3(Vec3::Z).normalize_or_zero();
        let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 85.0));
        let explode_pipe = parent_explode + radial_unit * 260.0;

        let pipe_vol =
            formulas::cylinder_solid_volume_m3(*dn_mm, *wall_thickness_mm, pipe_len + elbow_len_mm);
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
                type_label: att.kind.nozzle_flange_label().to_string(),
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
                mesh: flg_world.into(),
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
                type_label: "垫片".to_string(),
                spec: format!("DN{dn_mm:.0} 垫片"),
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
                mesh: gasket_world.into(),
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
                mesh: blind_world.into(),
                aabb: blind_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
        }

        if let Some((mech_mesh, mech_spec)) = mechanism_local {
            let mut mech_world = CadMesh::default();
            mech_world.append_transformed(&mech_mesh, xform);
            let mech_aabb = mech_world.compute_aabb();
            aabb.union(&mech_aabb);
            scene.summary.triangle_count += mech_world.indices.len() / 3;
            let sk = "启闭机构";
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some(sk.to_string()),
                name: format!("{}-启闭机构", att.name),
                type_label: "人孔启闭机构（示意）".to_string(),
                spec: mech_spec,
                is_shell: false,
                visual: PartVisual {
                    r: 132,
                    g: 146,
                    b: 162,
                    alpha: att.visual.alpha,
                    visible: att.visual.visible && doc.is_subpart_visible(att.id, sk),
                },
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + radial_unit * 565.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: mech_world.into(),
                aabb: mech_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
        }

        if let Some((bolt_unit, bolt_xy, bolts_spec_str)) = bolts_local {
            let unit_aabb = bolt_unit.compute_aabb();
            let mut bolts_aabb = Aabb::empty();
            let mut instances = Vec::with_capacity(bolt_xy.len());
            let rgba = [
                224.0 / 255.0,
                196.0 / 255.0,
                66.0 / 255.0,
                f32::from(att.visual.alpha) / 255.0,
            ];
            for (bx, by) in bolt_xy {
                let bxform = xform * Mat4::from_translation(Vec3::new(bx, by, 0.0));
                bolts_aabb.union(&transform_aabb(&unit_aabb, bxform));
                instances.push(InstanceRaw {
                    model: bxform.to_cols_array_2d(),
                    color: rgba,
                });
            }
            aabb.union(&bolts_aabb);
            scene.summary.instance_count += instances.len();
            let sk = "螺柱/螺母组";
            scene.instanced_fasteners.push(InstancedFastenerBatch {
                node_id: att.id,
                sub_part_key: Some(sk.to_string()),
                name: format!("{}-螺柱/螺母组", att.name),
                type_label: "紧固件".to_string(),
                spec: bolts_spec_str,
                assembly_stage: 3,
                unit_mesh: bolt_unit.into(),
                instances: instances.into(),
                explode_offset_mm: parent_explode + radial_unit * 595.0,
                visible: att.visual.visible && doc.is_subpart_visible(att.id, sk),
                mfg_stage: att.mfg.stage,
                aabb: bolts_aabb,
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
                mesh: elbow_world.into(),
                aabb: elbow_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
        }

        if let Some(repad) = repad_local {
            let mut repad_world = CadMesh::default();
            if let Some(ref br) = brep_repad_parent {
                repad_world.append_transformed(br, parent_to_world);
            } else {
                repad_world.append_transformed(&repad, xform);
            }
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
                mesh: repad_world.into(),
                aabb: repad_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
        }

        scene.total_aabb.union(&aabb);
        let pipe_sk = if *is_manhole {
            "人孔筒节"
        } else {
            "接管"
        };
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
            mesh: world_mesh.into(),
            aabb,
            props,
            nozzle_label: Some((tip_world, att.name.clone())),
        });
    }
}
