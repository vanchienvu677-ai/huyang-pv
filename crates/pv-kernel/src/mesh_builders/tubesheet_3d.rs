//! 管板三区端面实体生成。

use crate::main_parts::TubesheetBoltContext;
use glam::{Mat4, Vec3};
use pv_geom::{CadMesh, PhysicalProps};
use pv_model::TubesheetEdgeConnection;
use std::f64::consts::PI;

use super::{
    make_box, make_hollow_frustum, make_perforated_disc_with_openings, make_perforated_flange_ring,
    make_solid_cylinder,
};

/// 生成兼作法兰、焊接式、夹持式和双管板的管板端面实体。
pub(crate) fn build_tubesheet_3d(
    outer_diameter_mm: f64,
    thickness_mm: f64,
    tube_od_mm: f64,
    hole_count: u32,
    density_kg_m3: f64,
    ctx: &TubesheetBoltContext,
) -> (CadMesh, PhysicalProps, bool) {
    let r = (outer_diameter_mm * 0.5) as f32;
    let thk = (thickness_mm as f32).max(6.0);
    let has_ring = ctx.has_bolt_ring
        && matches!(
            ctx.edge_connection,
            TubesheetEdgeConnection::FlangeIntegral | TubesheetEdgeConnection::Clamped
        );
    let blind_depth = ctx.blind_hole_depth_mm.clamp(0.0, (thk - 1.0).max(0.0));
    let on_top = ctx.pass_groove_face.is_some_and(|(_, top, _)| top);
    let r_core = if blind_depth > 0.5 && !has_ring {
        r
    } else if has_ring {
        (ctx.bcd_r_mm - ctx.hole_r_mm - 4.0)
            .max(r * 0.45)
            .min(r - 8.0)
    } else {
        (r - 8.0).max(r * 0.78)
    };
    let mut mesh = if blind_depth > 0.5 && !has_ring && ctx.n_bolts >= 4 {
        let hole_r = (ctx.hole_r_mm * 0.58).clamp(3.0, 14.0);
        let holes: Vec<(f32, f32, f32)> = (0..ctx.n_bolts.min(24))
            .map(|bi| {
                let angle = (crate::bolt_hole_angle_deg(ctx.n_bolts, bi) as f32).to_radians();
                (
                    ctx.bcd_r_mm * angle.cos(),
                    ctx.bcd_r_mm * angle.sin(),
                    hole_r,
                )
            })
            .collect();
        let mut plate = CadMesh::default();
        if on_top {
            let perforated = make_perforated_disc_with_openings(r_core, blind_depth, &holes, 64);
            plate.append_transformed(&perforated, Mat4::IDENTITY);
            let solid = make_solid_cylinder(r_core, thk - blind_depth, 64);
            plate.append_transformed(
                &solid,
                Mat4::from_translation(Vec3::new(0.0, 0.0, blind_depth)),
            );
        } else {
            let solid = make_solid_cylinder(r_core, thk - blind_depth, 64);
            plate.append_transformed(&solid, Mat4::IDENTITY);
            let perforated = make_perforated_disc_with_openings(r_core, blind_depth, &holes, 64);
            plate.append_transformed(
                &perforated,
                Mat4::from_translation(Vec3::new(0.0, 0.0, thk - blind_depth)),
            );
        }
        plate
    } else {
        make_solid_cylinder(r_core, thk, 64)
    };
    if has_ring {
        let ring = make_perforated_flange_ring(
            r_core,
            r,
            0.0,
            thk,
            ctx.bcd_r_mm,
            ctx.hole_r_mm,
            ctx.n_bolts,
            true,
        );
        mesh.append_transformed(&ring, Mat4::IDENTITY);
    } else if matches!(ctx.edge_connection, TubesheetEdgeConnection::Welded) {
        let weld = make_hollow_frustum(r_core * 0.98, r, r_core, r, -4.0, 0.0, 48, true);
        mesh.append_transformed(&weld, Mat4::IDENTITY);
    }

    if matches!(
        ctx.edge_connection,
        TubesheetEdgeConnection::DoubleTubesheet
    ) {
        let second = make_hollow_frustum(
            (r_core * 0.72).max(10.0),
            r * 0.94,
            (r_core * 0.72).max(10.0),
            r * 0.94,
            thk,
            thk + (thk * 0.28).clamp(2.0, 18.0),
            56,
            true,
        );
        mesh.append_transformed(&second, Mat4::IDENTITY);
    }

    let face_sign = if on_top { 1.0_f32 } else { -1.0_f32 };
    let face_z = if on_top { thk } else { 0.0 };
    let step_h = match ctx.tubeside_facing {
        1 => 3.0,
        2 | 3 => 5.0,
        _ => 0.0,
    };
    if step_h > 0.0 {
        let rf_r = (ctx.bcd_r_mm - ctx.hole_r_mm - 2.0).max(r_core * 0.85);
        let step = make_hollow_frustum(
            (rf_r - 22.0).max(r_core * 0.65),
            rf_r,
            (rf_r - 22.0).max(r_core * 0.65),
            rf_r,
            face_z,
            face_z + face_sign * step_h,
            56,
            true,
        );
        mesh.append_transformed(&step, Mat4::IDENTITY);
    }

    if ctx.partition_groove {
        let span = (r_core - 8.0).max(20.0);
        let width = ctx.groove_width_mm.clamp(4.0, 32.0);
        let depth = ctx.groove_depth_mm.clamp(1.0, (thk - 1.0).max(1.0));
        if let Some((angle_deg, _, is_four_pass)) = ctx.pass_groove_face {
            let add_slot = |mesh: &mut CadMesh, angle_deg: f32| {
                let angle = angle_deg.to_radians();
                let center = Vec3::new(0.0, 0.0, face_z - face_sign * depth * 0.5);
                let slot = make_box(span * 2.0, width, depth);
                mesh.append_transformed(
                    &slot,
                    Mat4::from_rotation_z(angle) * Mat4::from_translation(center),
                );
            };
            add_slot(&mut mesh, angle_deg);
            if is_four_pass {
                add_slot(&mut mesh, angle_deg + 90.0);
            }
        }
    }

    if ctx.tube_projection_mm > 0.0 {
        let tube_r = (tube_od_mm as f32 * 0.5).clamp(2.0, r_core * 0.18);
        let tube = make_hollow_frustum(
            tube_r * 0.78,
            tube_r,
            tube_r * 0.78,
            tube_r,
            face_z,
            face_z + face_sign * ctx.tube_projection_mm.clamp(1.0, 12.0),
            20,
            true,
        );
        mesh.append_transformed(
            &tube,
            Mat4::from_translation(Vec3::new(r_core * 0.42, 0.0, 0.0)),
        );
    }
    if ctx.tubeside_clad_thk_mm > 0.0 {
        let clad_t = ctx.tubeside_clad_thk_mm.clamp(0.5, thk * 0.45);
        let clad = make_hollow_frustum(
            (r_core * 0.58).max(8.0),
            r_core * 0.94,
            (r_core * 0.58).max(8.0),
            r_core * 0.94,
            face_z - face_sign * clad_t,
            face_z,
            56,
            true,
        );
        mesh.append_transformed(&clad, Mat4::IDENTITY);
    }

    let neck_h = ctx.neck_height_mm.clamp(0.0, 160.0);
    if neck_h > 1.0 || ctx.shellside_neck_kind == 1 || ctx.shellside_neck_kind == 2 {
        let h = neck_h.max(16.0);
        let outer = (r_core * 0.94).max(60.0);
        let fillet = ctx.neck_fillet_r_mm.clamp(0.0, h * 0.45);
        let inner = (outer - 14.0).max(outer * 0.80);
        let z0 = if on_top { -h } else { thk };
        let z1 = if on_top { 0.0 } else { thk + h };
        let neck =
            make_hollow_frustum(inner, outer - fillet * 0.25, inner, outer, z0, z1, 56, true);
        mesh.append_transformed(&neck, Mat4::IDENTITY);
    } else if ctx.shellside_neck_kind == 3 {
        let stop = make_hollow_frustum(
            (r_core * 0.70).max(10.0),
            r * 0.96,
            (r_core * 0.70).max(10.0),
            r * 0.96,
            if on_top { -6.0 } else { thk },
            if on_top { 0.0 } else { thk + 6.0 },
            56,
            true,
        );
        mesh.append_transformed(&stop, Mat4::IDENTITY);
    }

    if ctx.shellside_clad_thk_mm > 0.0 {
        let clad_t = ctx.shellside_clad_thk_mm.clamp(0.5, thk * 0.45);
        let shell_clad = make_hollow_frustum(
            (r_core * 0.58).max(8.0),
            r_core * 0.94,
            (r_core * 0.58).max(8.0),
            r_core * 0.94,
            if on_top { -clad_t } else { thk },
            if on_top { 0.0 } else { thk + clad_t },
            56,
            true,
        );
        mesh.append_transformed(&shell_clad, Mat4::IDENTITY);
    }

    let gross_vol = PI * (outer_diameter_mm / 2000.0).powi(2) * (thickness_mm / 1000.0);
    let tube_holes_vol =
        f64::from(hole_count) * PI * (tube_od_mm / 2000.0).powi(2) * (thickness_mm / 1000.0);
    let bolt_holes_vol = if has_ring {
        f64::from(ctx.n_bolts)
            * PI
            * (f64::from(ctx.hole_r_mm) / 1000.0).powi(2)
            * (thickness_mm / 1000.0)
    } else {
        0.0
    };
    let solid_vol = (gross_vol - tube_holes_vol - bolt_holes_vol).max(gross_vol * 0.25);
    let props = PhysicalProps {
        weight_kg: solid_vol * density_kg_m3,
        solid_volume_m3: solid_vol,
        internal_volume_m3: 0.0,
        outer_area_m2: PI * (outer_diameter_mm / 1000.0) * (thickness_mm / 1000.0),
        inner_area_m2: 0.0,
        cg_offset_mm: thickness_mm * 0.5,
        cg_world_mm: [0.0; 3],
        unfold_length_mm: outer_diameter_mm,
    };
    (mesh, props, false)
}
