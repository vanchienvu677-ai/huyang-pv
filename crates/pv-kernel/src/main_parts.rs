//! 主构件几何生成（筒体/封头/锥壳/法兰/裙座/球壳/膨胀节）与装配坐标系

use crate::mesh_builders::{
    ShellOpening, collect_disc_openings, collect_head_radial_openings,
    collect_polar_head_opening_radius, collect_shell_openings, collect_shell_openings_with_skip,
    collect_sphere_openings, equipment_flange_bolt_layout, infer_standard_metric_dia_from_hole_mm,
    make_box, make_eccentric_hollow_frustum, make_elliptical_head, make_expansion_joint_mesh,
    make_hollow_frustum, make_hollow_frustum_with_openings, make_perforated_disc_with_openings,
    make_perforated_flange_ring, make_solid_cylinder, make_spherical_dished_head,
    make_standard_anchor_bolt_assembly, make_uv_sphere_with_openings, parse_metric_bolt_dia_mm,
};
use crate::{bolt_hole_angle_deg, scale_radial_segs};
use glam::{Mat4, Quat, Vec3};
use pv_geom::{CadMesh, MeshVertex, PhysicalProps, formulas};
use pv_model::{
    AssemblyPoint, AttachmentKind, InternalBaffleKind, MainComponent, MainComponentKind,
    MainPartExtraMeta, PvDocument, spherical_head_dome_height_mm,
};
use std::f32::consts::TAU;
use std::f64::consts::PI;

/// 管板兼作法兰时的相邻法兰螺栓孔布局与分程隔板槽上下文
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub(crate) struct TubesheetBoltContext {
    /// 螺栓孔数量
    pub n_bolts: u32,
    /// 螺栓节圆半径（mm）
    pub bcd_r_mm: f32,
    /// 螺栓通孔半径（mm）
    pub hole_r_mm: f32,
    /// 管程分程隔板槽 `(方位角 deg, 是否位于 z=thk 端面, 是否 4 程十字)`
    pub pass_groove_face: Option<(f32, bool, bool)>,
}

/// 若管板外径延伸至相邻设备法兰螺栓孔节圆之外（兼作法兰结构），自动解析配对螺栓孔布局与分程隔板槽位置
pub(crate) fn resolve_tubesheet_bolt_context(
    doc: &PvDocument,
    ap: &AssemblyPoint,
    mc_idx: usize,
) -> Option<TubesheetBoltContext> {
    let mc = ap.main_chain.get(mc_idx)?;
    let MainComponentKind::Tubesheet {
        outer_diameter_mm, ..
    } = &mc.kind
    else {
        return None;
    };
    let ts_r = (*outer_diameter_mm * 0.5) as f32;
    let chain = &ap.main_chain;

    let mut matched_flange: Option<(u32, f32, f32)> = None;
    let lo = mc_idx.saturating_sub(2);
    let hi = (mc_idx + 2).min(chain.len().saturating_sub(1));
    for idx in lo..=hi {
        if idx == mc_idx {
            continue;
        }
        if idx.abs_diff(mc_idx) == 2 {
            let mid = (idx + mc_idx) / 2;
            if !matches!(
                chain.get(mid).map(|m| &m.kind),
                Some(MainComponentKind::Gasket { .. })
            ) {
                continue;
            }
        }
        let Some(nbr) = chain.get(idx) else {
            continue;
        };
        if let MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm: flg_od,
            bolt_count,
            ..
        } = &nbr.kind
        {
            let ri = (*inner_diameter_mm * 0.5) as f32;
            let ro = (*flg_od * 0.5) as f32;
            let (n_bolts, default_bcd_r, default_hole_r) =
                equipment_flange_bolt_layout(ri, ro, *bolt_count);
            let meta = doc.get_main_extra_meta(nbr.id);
            let bcd_r = if meta.flange_bcd_mm > 0.0 {
                (meta.flange_bcd_mm * 0.5) as f32
            } else {
                default_bcd_r
            };
            let hole_r = meta
                .flange_bolt_dia_mm
                .filter(|v| *v > 0.0)
                .map(|d| (d as f32 * 0.5 + 1.5).clamp(7.0, 35.0))
                .unwrap_or(default_hole_r);
            if n_bolts >= 4 && ts_r >= bcd_r + hole_r + 1.5 {
                matched_flange = Some((n_bolts, bcd_r, hole_r));
                break;
            }
        }
    }

    let (n_bolts, bcd_r_mm, hole_r_mm) = matched_flange?;

    let mut pass_groove_face: Option<(f32, bool, bool)> = None;
    for (idx, item) in chain.iter().enumerate() {
        for att in &item.attachments {
            if let AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ChannelPassPartition,
                angle_deg,
                ..
            } = &att.kind
            {
                let extra = doc.get_attachment_extra(att.id);
                let is_four_pass = extra.sub_mode.contains('4') || extra.sub_mode.contains('十');
                let on_top_face = idx > mc_idx;
                pass_groove_face = Some((*angle_deg as f32, on_top_face, is_four_pass));
                break;
            }
        }
        if pass_groove_face.is_some() {
            break;
        }
    }

    Some(TubesheetBoltContext {
        n_bolts,
        bcd_r_mm,
        hole_r_mm,
        pass_groove_face,
    })
}

/// 计算装配点局部坐标系到世界空间的旋转四元数（统一承接标准立/卧/斜及自定义 `AssemblyFrame`）
pub(crate) fn assembly_frame_quat(ap: &AssemblyPoint) -> Quat {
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
pub(crate) fn build_clad_inner_mesh(mc: &MainComponent, clad_thk_mm: f64) -> Option<CadMesh> {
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
                (*crown_radius_mm as f32 - ct).max(ri * 1.6),
                (*knuckle_radius_mm as f32 - ct).max(ri * 0.12),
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

#[cfg(test)]
pub(crate) fn build_main_component_with_meta(
    mc: &MainComponent,
    end_radial_offset_mm: [f64; 2],
    meta: &MainPartExtraMeta,
    tubesheet_ctx: Option<TubesheetBoltContext>,
) -> (CadMesh, PhysicalProps, bool) {
    build_main_component_with_skip(mc, end_radial_offset_mm, meta, tubesheet_ctx, &[])
}

/// 同 `build_main_component_with_meta`，并支持跳过盘管配套接管的主壳开孔
pub(crate) fn build_main_component_with_skip(
    mc: &MainComponent,
    end_radial_offset_mm: [f64; 2],
    meta: &MainPartExtraMeta,
    tubesheet_ctx: Option<TubesheetBoltContext>,
    skip_opening_ids: &[pv_model::NodeId],
) -> (CadMesh, PhysicalProps, bool) {
    if let MainComponentKind::Tubesheet {
        outer_diameter_mm,
        thickness_mm,
        tube_od_mm,
        hole_count,
        ..
    } = &mc.kind
        && let Some(ctx) = tubesheet_ctx
    {
        let rho = mc.density_kg_m3;
        let r = (*outer_diameter_mm * 0.5) as f32;
        let thk = (*thickness_mm as f32).max(6.0);
        let r_core = (ctx.bcd_r_mm - ctx.hole_r_mm - 4.0)
            .max(r * 0.45)
            .min(r - 8.0);
        let mut mesh = make_solid_cylinder(r_core, thk, 48);
        let bolt_ring = make_perforated_flange_ring(
            r_core,
            r,
            0.0,
            thk,
            ctx.bcd_r_mm,
            ctx.hole_r_mm,
            ctx.n_bolts,
            true,
        );
        mesh.append_transformed(&bolt_ring, Mat4::IDENTITY);

        // 管程侧密封面台阶（RF / MFM / TG，显式指定于 MainPartExtraMeta 时生成）
        let facing = meta.tubesheet_facing.trim().to_ascii_uppercase();
        if matches!(facing.as_str(), "RF" | "MFM" | "TG") {
            let rf_h = if facing == "RF" { 3.0_f32 } else { 5.0_f32 };
            let rf_r = (ctx.bcd_r_mm - ctx.hole_r_mm - 2.0).max(r_core * 0.85);
            let on_top = ctx.pass_groove_face.is_some_and(|(_, top, _)| top);
            let z_rf = if on_top { thk } else { -rf_h };
            let rf_disc = make_hollow_frustum(
                (rf_r - 22.0).max(r_core * 0.65),
                rf_r,
                (rf_r - 22.0).max(r_core * 0.65),
                rf_r,
                z_rf,
                z_rf + rf_h,
                48,
                true,
            );
            mesh.append_transformed(&rf_disc, Mat4::IDENTITY);
        }

        // 壳程侧对接焊颈（GB/T 151 附录 a~e 焊接缩颈，tubesheet_shell_hub_height_mm > 0 时生成）
        let mut hub_vol = 0.0_f64;
        if meta.tubesheet_shell_hub_height_mm > 1.0 {
            let hub_h = (meta.tubesheet_shell_hub_height_mm as f32).clamp(10.0, 120.0);
            let hub_ro = (r_core * 0.96).max(60.0);
            let hub_ri = (hub_ro - 14.0).max(hub_ro * 0.88);
            let channel_on_top = ctx.pass_groove_face.is_some_and(|(_, top, _)| top);
            let (hz0, hz1) = if channel_on_top {
                (-hub_h, 0.0)
            } else {
                (thk, thk + hub_h)
            };
            let hub = make_hollow_frustum(hub_ri, hub_ro, hub_ri, hub_ro, hz0, hz1, 48, true);
            mesh.append_transformed(&hub, Mat4::IDENTITY);
            hub_vol = PI
                * ((f64::from(hub_ro) / 1000.0).powi(2) - (f64::from(hub_ri) / 1000.0).powi(2))
                * (f64::from(hub_h) / 1000.0);
        }

        // 管箱侧端面叠加分程隔板槽轮廓硬边（零 Z-fighting，三维/投影图均清晰可见）
        if let Some((angle_deg, on_top_face, is_four_pass)) = ctx.pass_groove_face {
            let z_face = if on_top_face { thk } else { 0.0 };
            let span = (r_core - 6.0).max(20.0);
            let half_slot = if meta.tubesheet_groove_width_mm > 2.0 {
                (meta.tubesheet_groove_width_mm as f32 * 0.5).clamp(4.0, 12.0)
            } else {
                6.0_f32
            };
            let add_slot = |mesh: &mut CadMesh, ang_rad: f32| {
                let (s, c) = ang_rad.sin_cos();
                for dy in [-half_slot, half_slot] {
                    let p0 = [(-span) * c - dy * s, (-span) * s + dy * c, z_face];
                    let p1 = [span * c - dy * s, span * s + dy * c, z_face];
                    mesh.edge_positions.extend_from_slice(&[p0, p1]);
                }
            };
            let base_rad = angle_deg.to_radians();
            add_slot(&mut mesh, base_rad);
            if is_four_pass {
                add_slot(&mut mesh, base_rad + std::f32::consts::FRAC_PI_2);
            }
        }

        // 精确扣除管孔 + 周边螺栓通孔体积，并计入可选对接焊颈体积
        let gross_vol = PI * (*outer_diameter_mm / 2000.0).powi(2) * (*thickness_mm / 1000.0);
        let tube_holes_vol =
            f64::from(*hole_count) * PI * (*tube_od_mm / 2000.0).powi(2) * (*thickness_mm / 1000.0);
        let bolt_holes_vol = f64::from(ctx.n_bolts)
            * PI
            * (f64::from(ctx.hole_r_mm) / 1000.0).powi(2)
            * (*thickness_mm / 1000.0);
        let solid_vol =
            (gross_vol - tube_holes_vol - bolt_holes_vol).max(gross_vol * 0.25) + hub_vol;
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
        return (mesh, props, false);
    }
    if let MainComponentKind::Cone {
        d1_mm,
        d2_mm,
        thickness_mm,
        length_mm,
    } = &mc.kind
        && (end_radial_offset_mm[0].abs() > 0.5 || end_radial_offset_mm[1].abs() > 0.5)
    {
        let rho = mc.density_kg_m3;
        let r1i = (*d1_mm * 0.5) as f32;
        let r2i = (*d2_mm * 0.5) as f32;
        let t = *thickness_mm as f32;
        let mesh = make_eccentric_hollow_frustum(
            r1i,
            r1i + t,
            r2i,
            r2i + t,
            0.0,
            *length_mm as f32,
            end_radial_offset_mm[0] as f32,
            end_radial_offset_mm[1] as f32,
            48,
            true,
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
            unfold_length_mm: (*d1_mm + *d2_mm) * 0.5 * PI,
        };
        return (mesh, props, true);
    }
    if let MainComponentKind::Cone {
        d1_mm,
        d2_mm,
        thickness_mm,
        length_mm,
    } = &mc.kind
        && toriconical_has_folds(meta)
    {
        let r1i = (*d1_mm * 0.5) as f32;
        let r2i = (*d2_mm * 0.5) as f32;
        let openings = collect_shell_openings_with_skip(mc, 0.5 * (r1i + r2i), skip_opening_ids);
        let (mesh, props) = build_toriconical_cone_shell_and_props(
            *d1_mm,
            *d2_mm,
            *thickness_mm,
            *length_mm,
            meta,
            mc.density_kg_m3,
            &openings,
        );
        return (mesh, props, true);
    }
    if let MainComponentKind::EquipmentFlange {
        inner_diameter_mm,
        outer_diameter_mm,
        height_mm,
        bolt_count,
        flipped,
        ..
    } = &mc.kind
        && (meta.flange_ring_thickness_mm.is_some_and(|v| v > 0.0)
            || meta.flange_bcd_mm > 0.0
            || meta.flange_facing_f1_mm.is_some_and(|v| v > 0.0))
    {
        let rho = mc.density_kg_m3;
        let ri = (*inner_diameter_mm * 0.5) as f32;
        let ro = (*outer_diameter_mm * 0.5) as f32;
        let h = (*height_mm as f32).max(20.0);
        let ring_t = meta
            .flange_ring_thickness_mm
            .filter(|v| *v > 0.0)
            .map(|v| (v as f32).clamp(12.0, h * 0.92))
            .unwrap_or(h * 0.55);
        let rem_h = (h - ring_t).max(0.0);
        let h1 = meta
            .flange_straight_height_h1_mm
            .filter(|v| *v > 0.0)
            .map(|v| (v as f32).min(rem_h))
            .unwrap_or(0.0);
        let h2 = meta
            .flange_neck_height_h2_mm
            .filter(|v| *v > 0.0)
            .map(|v| (v as f32).min((rem_h - h1).max(0.0)))
            .unwrap_or((rem_h - h1).max(0.0));
        let (n_bolts, default_bcd_r, default_hole_r) =
            equipment_flange_bolt_layout(ri, ro, *bolt_count);
        let bcd_r = if meta.flange_bcd_mm > 0.0 {
            (meta.flange_bcd_mm * 0.5) as f32
        } else {
            default_bcd_r
        };
        let hole_r = meta
            .flange_bolt_dia_mm
            .filter(|v| *v > 0.0)
            .map(|d| (d as f32 * 0.5 + 1.5).clamp(7.0, 35.0))
            .unwrap_or(default_hole_r);
        let rf_f1 = meta
            .flange_facing_f1_mm
            .filter(|v| *v > 0.0)
            .map(|v| (v as f32).clamp(1.0, 10.0))
            .unwrap_or(0.0);
        let rf_r = meta
            .flange_facing_d_mm
            .filter(|v| *v > *inner_diameter_mm)
            .map(|d| ((d * 0.5) as f32).min((bcd_r - hole_r - 2.0).max(ri + 6.0)))
            .unwrap_or(((ri + bcd_r - hole_r) * 0.5).max(ri + 6.0));
        let neck_base_r = ri + (ro - ri) * 0.35;
        let neck_top_r = ri + (ro - ri) * 0.22;
        let mesh = if *flipped {
            let mut out = CadMesh::default();
            if h1 > 0.5 {
                let straight =
                    make_hollow_frustum(ri, neck_top_r, ri, neck_top_r, 0.0, h1, 40, true);
                out.append_transformed(&straight, Mat4::IDENTITY);
            }
            if h2 > 0.5 {
                let neck =
                    make_hollow_frustum(ri, neck_top_r, ri, neck_base_r, h1, h1 + h2, 40, true);
                out.append_transformed(&neck, Mat4::IDENTITY);
            }
            let ring_z0 = (h - ring_t).max(0.0);
            let ring =
                make_perforated_flange_ring(ri, ro, ring_z0, h, bcd_r, hole_r, n_bolts, true);
            out.append_transformed(&ring, Mat4::IDENTITY);
            if rf_f1 > 0.5 && rf_r > ri + 2.0 {
                let rf = make_hollow_frustum(ri, rf_r, ri, rf_r, h, h + rf_f1, 40, true);
                out.append_transformed(&rf, Mat4::IDENTITY);
            }
            out
        } else {
            let mut out = CadMesh::default();
            if rf_f1 > 0.5 && rf_r > ri + 2.0 {
                let rf = make_hollow_frustum(ri, rf_r, ri, rf_r, -rf_f1, 0.0, 40, true);
                out.append_transformed(&rf, Mat4::IDENTITY);
            }
            let ring =
                make_perforated_flange_ring(ri, ro, 0.0, ring_t, bcd_r, hole_r, n_bolts, true);
            out.append_transformed(&ring, Mat4::IDENTITY);
            if h2 > 0.5 {
                let neck = make_hollow_frustum(
                    ri,
                    neck_base_r,
                    ri,
                    neck_top_r,
                    ring_t,
                    ring_t + h2,
                    40,
                    false,
                );
                out.append_transformed(&neck, Mat4::IDENTITY);
            }
            if h1 > 0.5 {
                let straight = make_hollow_frustum(
                    ri,
                    neck_top_r,
                    ri,
                    neck_top_r,
                    ring_t + h2,
                    (ring_t + h2 + h1).min(h),
                    40,
                    false,
                );
                out.append_transformed(&straight, Mat4::IDENTITY);
            }
            out
        };
        let ring_vol = PI
            * ((*outer_diameter_mm / 2000.0).powi(2) - (*inner_diameter_mm / 2000.0).powi(2))
            * (f64::from(ring_t) / 1000.0);
        let hole_vol = f64::from(n_bolts)
            * PI
            * (f64::from(hole_r) / 1000.0).powi(2)
            * (f64::from(ring_t) / 1000.0);
        let neck_vol = PI
            * (((f64::from(neck_base_r + neck_top_r) * 0.5) / 1000.0).powi(2)
                - (*inner_diameter_mm / 2000.0).powi(2))
            * (f64::from(h1 + h2) / 1000.0);
        let solid_vol = (ring_vol - hole_vol).max(0.0) + neck_vol.max(0.0);
        let outer_area = PI * (*outer_diameter_mm / 1000.0) * (*height_mm / 1000.0)
            + 0.5
                * PI
                * ((*outer_diameter_mm / 1000.0).powi(2)
                    - (*inner_diameter_mm / 2000.0).powi(2) * 4.0);
        let props = PhysicalProps {
            weight_kg: solid_vol * rho,
            solid_volume_m3: solid_vol,
            internal_volume_m3: formulas::cylinder_internal_volume_m3(
                *inner_diameter_mm,
                *height_mm,
            ),
            outer_area_m2: outer_area,
            inner_area_m2: PI * (*inner_diameter_mm / 1000.0) * (*height_mm / 1000.0),
            cg_offset_mm: if *flipped {
                *height_mm * 0.55
            } else {
                *height_mm * 0.45
            },
            cg_world_mm: [0.0; 3],
            unfold_length_mm: *outer_diameter_mm,
        };
        return (mesh, props, false);
    }
    build_main_component_inner(mc, skip_opening_ids)
}

fn build_main_component_inner(
    mc: &MainComponent,
    skip_opening_ids: &[pv_model::NodeId],
) -> (CadMesh, PhysicalProps, bool) {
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
            let openings = collect_shell_openings_with_skip(mc, ri, skip_opening_ids);
            let mesh =
                make_hollow_frustum_with_openings(ri, ro, ri, ro, 0.0, len, 48, true, &openings);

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
            let inner_area = formulas::elliptical_head_2to1_surface_area_m2(
                *inner_diameter_mm,
                *straight_flange_mm,
            );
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
            let openings =
                collect_shell_openings_with_skip(mc, 0.5 * (r1i + r2i), skip_opening_ids);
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
                let ring =
                    make_perforated_flange_ring(ri, ro, h * 0.45, h, bcd_r, hole_r, n_bolts, true);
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
                cg_offset_mm: if *flipped {
                    *height_mm * 0.55
                } else {
                    *height_mm * 0.45
                },
                cg_world_mm: [0.0; 3],
                unfold_length_mm: *outer_diameter_mm,
            };
            (mesh, props, false)
        }
        MainComponentKind::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
            radial_expand_mm,
        } => {
            // E2：径向扩大随模型持久化，几何按扩径后内外径计算
            let eff_inner_mm = inner_diameter_mm + radial_expand_mm;
            let eff_outer_mm = outer_diameter_mm + radial_expand_mm;
            let mesh = make_hollow_frustum(
                (eff_inner_mm * 0.5) as f32,
                (eff_outer_mm * 0.5) as f32,
                (eff_inner_mm * 0.5) as f32,
                (eff_outer_mm * 0.5) as f32,
                0.0,
                *thickness_mm as f32,
                40,
                true,
            );
            let solid_vol = PI
                * (((eff_outer_mm / 2000.0).powi(2) - (eff_inner_mm / 2000.0).powi(2))
                    * (*thickness_mm / 1000.0));
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: PI * (eff_outer_mm / 1000.0) * (*thickness_mm / 1000.0),
                inner_area_m2: 0.0,
                cg_offset_mm: *thickness_mm * 0.5,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: eff_outer_mm,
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
            anchor_bolt_size,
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
            let (mut solid_vol, _, mut outer_area, inner_area) = formulas::cone_props(
                *bottom_diameter_mm,
                *top_diameter_mm,
                *thickness_mm,
                *height_mm,
            );

            // 基础环 + 地脚螺栓座 + 径向筋板（NB/T 47041-2014，几何由 build_skirt_chair_mesh 独立输出以支持子件显隐，物理算量保持同源累加）
            let skirt_od = *bottom_diameter_mm + 2.0 * *thickness_mm;
            if *base_ring_od_mm > skirt_od && *base_ring_thickness_mm > 0.0 {
                let br_ro = (*base_ring_od_mm * 0.5) as f32;
                let radial_out = (br_ro - (r1 + t)).max(35.0);
                let br_ri = (r1 - radial_out.clamp(40.0, 140.0)).max(r1 * 0.85);
                let br_t = (*base_ring_thickness_mm as f32).clamp(12.0, 80.0);
                let br_area_m2 = PI
                    * ((f64::from(br_ro) / 1000.0).powi(2) - (f64::from(br_ri) / 1000.0).powi(2));
                let br_side_m2 = 2.0
                    * PI
                    * ((f64::from(br_ro) + f64::from(br_ri)) / 1000.0)
                    * (f64::from(br_t) / 1000.0);
                solid_vol += br_area_m2 * (f64::from(br_t) / 1000.0);
                outer_area += br_area_m2 * 2.0 + br_side_m2;

                if let Some(chair) = pv_model::skirt_chair_steel_for_bolt(
                    *bottom_diameter_mm,
                    skirt_od,
                    *base_ring_od_mm,
                    *base_ring_thickness_mm,
                    *anchor_bolt_count,
                    *anchor_bolt_circle_mm,
                    Some(anchor_bolt_size.as_str()),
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
            let rib_count = if *diameter_mm >= 4000.0 {
                16usize
            } else {
                12usize
            };
            let slant_len = (r_base * r_base + h * h).sqrt();
            let slope_ang = h.atan2(r_base);
            let rib_box = make_box(
                slant_len * 0.92,
                (t * 1.4).max(10.0),
                (t * 4.5).clamp(32.0, 80.0),
            );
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
                *crown_radius_mm as f32,
                *knuckle_radius_mm as f32,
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
            let inner_vol = (PI * h_m / 6.0) * (3.0 * r_in_m * r_in_m + h_m * h_m)
                + PI * r_in_m * r_in_m * sf_m;
            let total_h = dome_h + *straight_flange_mm;
            let props = PhysicalProps {
                weight_kg: solid_vol * rho,
                solid_volume_m3: solid_vol,
                internal_volume_m3: inner_vol,
                outer_area_m2: outer_area,
                inner_area_m2: inner_area,
                cg_offset_mm: total_h * 0.52,
                cg_world_mm: [0.0; 3],
                unfold_length_mm: (2.0 * (r_in_m * r_in_m + h_m * h_m).sqrt() + 2.0 * sf_m)
                    * 1000.0,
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
            let end_vol =
                formulas::cylinder_solid_volume_m3(*inner_diameter_mm, *thickness_mm, end_len_mm);
            let developed_bellows_len_mm =
                f64::from(waves) * (PI * *wave_height_mm + (*wave_pitch_mm * 0.5));
            let d_mean_mm = *inner_diameter_mm + *wave_height_mm;
            let bellows_vol = PI
                * (d_mean_mm / 1000.0)
                * (bellows_thk_mm / 1000.0)
                * (developed_bellows_len_mm / 1000.0);
            let solid_vol = end_vol + bellows_vol;
            let inner_vol = formulas::cylinder_internal_volume_m3(*inner_diameter_mm, *length_mm);
            let outer_area =
                PI * ((d_mean_mm + *wave_height_mm) / 1000.0) * (developed_bellows_len_mm / 1000.0)
                    + PI * ((*inner_diameter_mm + 2.0 * *thickness_mm) / 1000.0)
                        * (end_len_mm / 1000.0);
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
pub(crate) fn shell_local_inner_radius_mm(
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

/// 返回主承压壳体/裙座/罐顶的真实名义壁厚（mm），非壳体端盖返回 0.0
pub(crate) fn shell_wall_thickness_mm(kind: &MainComponentKind) -> f64 {
    match kind {
        MainComponentKind::Cylinder { thickness_mm, .. }
        | MainComponentKind::Cone { thickness_mm, .. }
        | MainComponentKind::EllipticalHead { thickness_mm, .. }
        | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
        | MainComponentKind::SphereShell { thickness_mm, .. }
        | MainComponentKind::Skirt { thickness_mm, .. }
        | MainComponentKind::TankRoof { thickness_mm, .. }
        | MainComponentKind::ExpansionJoint { thickness_mm, .. } => thickness_mm.max(0.0),
        _ => 0.0,
    }
}

/// 返回端盖/封头外表面在给定径向偏心半径处的局部轴向高度、全长及是否反向朝向（供极轴与偏心接管贴合及外法向拉伸）
pub(crate) fn axial_head_outer_surface_z_mm(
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
            let surf_z = (*straight_flange_mm
                + (dome_h + *thickness_mm) * (1.0 - ratio * ratio).sqrt())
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
pub(crate) fn build_skirt_chair_mesh(mc: &MainComponent) -> Option<CadMesh> {
    let MainComponentKind::Skirt {
        bottom_diameter_mm,
        thickness_mm,
        base_ring_od_mm,
        base_ring_thickness_mm,
        anchor_bolt_count,
        anchor_bolt_size,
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
    if let Some(chair) = pv_model::skirt_chair_steel_for_bolt(
        *bottom_diameter_mm,
        skirt_od,
        *base_ring_od_mm,
        *base_ring_thickness_mm,
        *anchor_bolt_count,
        *anchor_bolt_circle_mm,
        Some(anchor_bolt_size.as_str()),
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
        let cap_w = (chair.cap_width_mm as f32).max(rib_span_y * 2.0 + rib_t);
        let anchor_dia_mm = pv_standards::StandardsCatalog::find_anchor_bolt(anchor_bolt_size)
            .map(|s| s.dia_mm)
            .or_else(|| parse_metric_bolt_dia_mm(anchor_bolt_size))
            .unwrap_or_else(|| {
                infer_standard_metric_dia_from_hole_mm((rib_span_y * 0.48).clamp(24.0, 52.0))
            });
        let seat_z = if chair_kind == "单环板" {
            br_t
        } else {
            br_t + chair_h + cap_t
        };
        let bolt_mesh = make_standard_anchor_bolt_assembly(anchor_dia_mm, seat_z, 0.0);
        let rib_mesh = make_box(rib_w, rib_t, chair_h);
        let cap_mesh = make_box(rib_w, cap_w, cap_t);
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

/// 判断锥壳扩展参数是否配置了直边高度或大小端折边过渡半径（G1）
fn toriconical_has_folds(meta: &MainPartExtraMeta) -> bool {
    meta.cone_r1_mm > 0.5
        || meta.cone_r2_mm > 0.5
        || meta.cone_kind.contains("折边")
        || meta.cone_h1_mm.is_some_and(|v| v > 0.5)
        || meta.cone_h2_mm.is_some_and(|v| v > 0.5)
}

fn push_cone_quad(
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
    mesh.vertices.extend_from_slice(&[
        MeshVertex {
            position: p0.to_array(),
            normal: n0.to_array(),
        },
        MeshVertex {
            position: p1.to_array(),
            normal: n1.to_array(),
        },
        MeshVertex {
            position: p2.to_array(),
            normal: n2.to_array(),
        },
        MeshVertex {
            position: p3.to_array(),
            normal: n3.to_array(),
        },
    ]);
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// 生成带直边与圆弧折边过渡的锥壳轮廓环 `(z_mm, r_in_mm, r_out_mm)` 序列及对应分段物理量
#[allow(clippy::too_many_arguments)]
fn build_toriconical_cone_shell_and_props(
    d1_mm: f64,
    d2_mm: f64,
    thickness_mm: f64,
    length_mm: f64,
    meta: &MainPartExtraMeta,
    rho: f64,
    openings: &[ShellOpening],
) -> (CadMesh, PhysicalProps) {
    let l_total = length_mm.max(20.0);
    let t = thickness_mm.max(2.0);
    let (start_d, end_d) = if meta.cone_flipped.unwrap_or(false) {
        (d2_mm, d1_mm)
    } else {
        (d1_mm, d2_mm)
    };
    let r1 = (start_d * 0.5).max(10.0);
    let r2 = (end_d * 0.5).max(10.0);
    let mut h1 = meta.cone_h1_mm.unwrap_or(0.0).max(0.0);
    let mut h2 = meta.cone_h2_mm.unwrap_or(0.0).max(0.0);
    if h1 + h2 > l_total * 0.55 {
        let scale = (l_total * 0.55) / (h1 + h2).max(1.0);
        h1 *= scale;
        h2 *= scale;
    }

    let z_a = h1;
    let z_b = l_total - h2;
    let cone_span = (z_b - z_a).max(10.0);
    let dr = r2 - r1;
    let alpha = dr.abs().atan2(cone_span);
    let dir = if dr >= 0.0 { 1.0 } else { -1.0 };

    // 大小端折边过渡圆弧半径：显式传入或“折边”型式给定工程最小弯折半径（单折边常规优先大端）
    let mut f1 = if meta.cone_r1_mm > 0.5 {
        meta.cone_r1_mm
    } else if meta.cone_kind.contains("双折边") || (meta.cone_kind.contains("单折边") && r1 >= r2)
    {
        (0.06 * start_d.max(end_d)).max(t * 2.0)
    } else {
        0.0
    };
    let mut f2 = if meta.cone_r2_mm > 0.5 {
        meta.cone_r2_mm
    } else if meta.cone_kind.contains("双折边") || (meta.cone_kind.contains("单折边") && r2 > r1)
    {
        (0.06 * start_d.max(end_d)).max(t * 2.0)
    } else {
        0.0
    };
    if alpha < 1e-3 {
        f1 = 0.0;
        f2 = 0.0;
    } else {
        let max_z_proj = cone_span * 0.7;
        let dz_req = (f1 + f2) * alpha.sin();
        if dz_req > max_z_proj && dz_req > 1e-6 {
            let s = max_z_proj / dz_req;
            f1 *= s;
            f2 *= s;
        }
        let max_r_proj = dr.abs() * 0.7;
        let dr_req = (f1 + f2) * (1.0 - alpha.cos());
        if dr_req > max_r_proj && dr_req > 1e-6 {
            let s = max_r_proj / dr_req;
            f1 *= s;
            f2 *= s;
        }
    }

    // 构造分段 (z, r_in, cos_slope) 节点序列
    let mut profile: Vec<(f64, f64, f64)> = Vec::with_capacity(20);
    profile.push((0.0, r1, 1.0));
    if h1 > 0.5 {
        profile.push((h1, r1, 1.0));
    }
    let arc_steps = 6_usize;
    if f1 > 0.5 {
        for s in 1..=arc_steps {
            let th = alpha * (s as f64 / arc_steps as f64);
            let z = z_a + f1 * th.sin();
            let r = r1 + dir * f1 * (1.0 - th.cos());
            profile.push((z, r, th.cos().max(0.45)));
        }
    }
    if f2 > 0.5 {
        for s in 0..=arc_steps {
            let frac = 1.0 - (s as f64 / arc_steps as f64);
            let th = alpha * frac;
            let z = z_b - f2 * th.sin();
            let r = r2 - dir * f2 * (1.0 - th.cos());
            profile.push((z, r, th.cos().max(0.45)));
        }
    } else {
        profile.push((z_b, r2, alpha.cos().max(0.45)));
    }
    if h2 > 0.5 {
        profile.push((l_total, r2, 1.0));
    }

    let mut solid_vol = 0.0_f64;
    let mut inner_vol = 0.0_f64;
    let mut outer_area = 0.0_f64;
    let mut inner_area = 0.0_f64;
    let mut moment_z = 0.0_f64;
    let mut mid_arc_len_mm = 0.0_f64;
    let mut rings: Vec<(f32, f32, f32)> = Vec::with_capacity(profile.len());
    for &(z, rin, cos_th) in &profile {
        let thk_radial = if (z - 0.0).abs() < 1e-4 || (z - l_total).abs() < 1e-4 {
            t
        } else {
            (t / cos_th).clamp(t, t * 1.8)
        };
        rings.push((z as f32, rin as f32, (rin + thk_radial) as f32));
    }

    for pair in rings.windows(2) {
        let (z0, ri0, ro0) = (
            f64::from(pair[0].0),
            f64::from(pair[0].1),
            f64::from(pair[0].2),
        );
        let (z1, ri1, ro1) = (
            f64::from(pair[1].0),
            f64::from(pair[1].1),
            f64::from(pair[1].2),
        );
        let dz = (z1 - z0).max(0.0);
        if dz <= 1e-6 {
            continue;
        }
        let rm0 = 0.5 * (ri0 + ro0);
        let rm1 = 0.5 * (ri1 + ro1);
        mid_arc_len_mm += dz.hypot(rm1 - rm0);
        let r_mid_in = 0.5 * (ri0 + ri1);
        let r_mid_out = 0.5 * (ro0 + ro1);
        let t_seg = 0.5 * ((ro0 - ri0) + (ro1 - ri1));
        let (sv, iv, oa, ia) = formulas::cone_props(2.0 * ri0, 2.0 * ri1, t_seg, dz);
        solid_vol += sv;
        inner_vol += iv;
        outer_area += oa;
        inner_area += ia;
        moment_z += sv * (0.5 * (z0 + z1));
        let _ = (r_mid_in, r_mid_out);
    }

    let mesh = if openings.is_empty() {
        let segs = scale_radial_segs(48);
        let mut out_mesh = CadMesh::default();
        for pair in rings.windows(2) {
            let (z0, ri0, ro0) = pair[0];
            let (z1, ri1, ro1) = pair[1];
            let dz = z1 - z0;
            if dz <= 1e-5 {
                continue;
            }
            let dro = ro1 - ro0;
            let dri = ri1 - ri0;
            for i in 0..segs {
                let a0 = (i as f32 / segs as f32) * TAU;
                let a1 = ((i + 1) as f32 / segs as f32) * TAU;
                let (c0, s0) = (a0.cos(), a0.sin());
                let (c1, s1) = (a1.cos(), a1.sin());
                let o00 = Vec3::new(ro0 * c0, ro0 * s0, z0);
                let o01 = Vec3::new(ro0 * c1, ro0 * s1, z0);
                let o11 = Vec3::new(ro1 * c1, ro1 * s1, z1);
                let o10 = Vec3::new(ro1 * c0, ro1 * s0, z1);
                let no0 = Vec3::new(c0 * dz, s0 * dz, -dro).normalize_or_zero();
                let no1 = Vec3::new(c1 * dz, s1 * dz, -dro).normalize_or_zero();
                push_cone_quad(&mut out_mesh, o00, o01, o11, o10, no0, no1, no1, no0);

                let i00 = Vec3::new(ri0 * c0, ri0 * s0, z0);
                let i01 = Vec3::new(ri0 * c1, ri0 * s1, z0);
                let i11 = Vec3::new(ri1 * c1, ri1 * s1, z1);
                let i10 = Vec3::new(ri1 * c0, ri1 * s0, z1);
                let ni0 = Vec3::new(-c0 * dz, -s0 * dz, dri).normalize_or_zero();
                let ni1 = Vec3::new(-c1 * dz, -s1 * dz, dri).normalize_or_zero();
                push_cone_quad(&mut out_mesh, i00, i10, i11, i01, ni0, ni0, ni1, ni1);
            }
        }
        // 首尾闭合环面及轮廓线
        if let (Some(&(z_s, ri_s, ro_s)), Some(&(z_e, ri_e, ro_e))) = (rings.first(), rings.last())
        {
            let segs = scale_radial_segs(48);
            for i in 0..segs {
                let a0 = (i as f32 / segs as f32) * TAU;
                let a1 = ((i + 1) as f32 / segs as f32) * TAU;
                let (c0, s0) = (a0.cos(), a0.sin());
                let (c1, s1) = (a1.cos(), a1.sin());
                let p_i0 = Vec3::new(ri_s * c0, ri_s * s0, z_s);
                let p_i1 = Vec3::new(ri_s * c1, ri_s * s1, z_s);
                let p_o1 = Vec3::new(ro_s * c1, ro_s * s1, z_s);
                let p_o0 = Vec3::new(ro_s * c0, ro_s * s0, z_s);
                push_cone_quad(
                    &mut out_mesh,
                    p_i0,
                    p_i1,
                    p_o1,
                    p_o0,
                    -Vec3::Z,
                    -Vec3::Z,
                    -Vec3::Z,
                    -Vec3::Z,
                );
                let q_i0 = Vec3::new(ri_e * c0, ri_e * s0, z_e);
                let q_i1 = Vec3::new(ri_e * c1, ri_e * s1, z_e);
                let q_o1 = Vec3::new(ro_e * c1, ro_e * s1, z_e);
                let q_o0 = Vec3::new(ro_e * c0, ro_e * s0, z_e);
                push_cone_quad(
                    &mut out_mesh,
                    q_i0,
                    q_o0,
                    q_o1,
                    q_i1,
                    Vec3::Z,
                    Vec3::Z,
                    Vec3::Z,
                    Vec3::Z,
                );
                out_mesh.edge_positions.extend_from_slice(&[
                    p_o0.to_array(),
                    p_o1.to_array(),
                    q_o0.to_array(),
                    q_o1.to_array(),
                ]);
            }
        }
        out_mesh
    } else {
        let mut out_mesh = CadMesh::default();
        let seg_total = rings.len().saturating_sub(1);
        for (idx, pair) in rings.windows(2).enumerate() {
            let (z0, ri0, ro0) = pair[0];
            let (z1, ri1, ro1) = pair[1];
            if (z1 - z0) <= 1e-5 {
                continue;
            }
            let seg = make_hollow_frustum_with_openings(
                ri0,
                ro0,
                ri1,
                ro1,
                z0,
                z1,
                48,
                idx == 0 || idx + 1 == seg_total,
                openings,
            );
            out_mesh.append_transformed(&seg, Mat4::IDENTITY);
        }
        out_mesh
    };

    let props = PhysicalProps {
        weight_kg: solid_vol * rho,
        solid_volume_m3: solid_vol,
        internal_volume_m3: inner_vol,
        outer_area_m2: outer_area,
        inner_area_m2: inner_area,
        cg_offset_mm: if solid_vol > 1e-9 {
            moment_z / solid_vol
        } else {
            l_total * 0.5
        },
        cg_world_mm: [0.0; 3],
        unfold_length_mm: if mid_arc_len_mm > 1.0 {
            (0.5 * (inner_area + outer_area) * 1.0e6) / mid_arc_len_mm
        } else {
            PI * ((r1 + r2) + t)
        },
    };
    (mesh, props)
}

#[cfg(test)]
mod t2b_g1_tests {
    use super::*;
    use pv_model::{MfgStatus, PartVisual};

    #[test]
    fn test_g1_toriconical_fold_radii_affect_3d_geometry() {
        let mc = MainComponent {
            id: 42,
            name: "双折边锥壳".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cone {
                d1_mm: 800.0,
                d2_mm: 1600.0,
                thickness_mm: 14.0,
                length_mm: 900.0,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        };

        // 严格控制变量：基准与折边组均保持相同的直边 h1=40mm / h2=40mm，唯一差异为 r1/r2=0 vs (150, 220)
        let plain_with_h_meta = MainPartExtraMeta {
            cone_kind: "正锥".to_string(),
            cone_r1_mm: 0.0,
            cone_r2_mm: 0.0,
            cone_h1_mm: Some(40.0),
            cone_h2_mm: Some(40.0),
            ..Default::default()
        };
        let (plain_mesh, plain_props, _) =
            build_main_component_with_meta(&mc, [0.0; 2], &plain_with_h_meta, None);

        let folded_meta = MainPartExtraMeta {
            cone_kind: "双折边".to_string(),
            cone_r1_mm: 150.0,
            cone_r2_mm: 220.0,
            cone_h1_mm: Some(40.0),
            cone_h2_mm: Some(40.0),
            ..Default::default()
        };
        let (folded_mesh, folded_props, _) =
            build_main_component_with_meta(&mc, [0.0; 2], &folded_meta, None);

        assert!(
            folded_mesh.vertices.len() > plain_mesh.vertices.len(),
            "带过渡圆弧折边后的 3D 网格顶点数应多于 r1=r2=0 同直边锥壳：{} vs {}",
            folded_mesh.vertices.len(),
            plain_mesh.vertices.len()
        );
        assert!(
            (folded_props.weight_kg - plain_props.weight_kg).abs() > 0.5,
            "折边过渡圆弧 r1/r2 应真实影响物理净重：folded={:.2}kg plain={:.2}kg",
            folded_props.weight_kg,
            plain_props.weight_kg
        );
        assert!(
            (folded_props.internal_volume_m3 - plain_props.internal_volume_m3).abs() > 1e-4,
            "折边过渡圆弧 r1/r2 应真实影响内腔容积：folded={:.5} vs plain={:.5}",
            folded_props.internal_volume_m3,
            plain_props.internal_volume_m3
        );
        assert!(
            (folded_props.unfold_length_mm - plain_props.unfold_length_mm).abs() > 0.5,
            "折边过渡圆弧 r1/r2 应真实影响积分展开周长：folded={:.2}mm vs plain={:.2}mm",
            folded_props.unfold_length_mm,
            plain_props.unfold_length_mm
        );
    }
}
