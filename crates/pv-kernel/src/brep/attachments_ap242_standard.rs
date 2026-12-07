//! Analytic SolidCore bodies for common pressure-vessel attachments.

mod platform;
mod supports;

use super::{main_shell_geom_info, mat4_to_rigid_col_major_f64};
use crate::attachments::stiffening_ring_profile;
use glam::Mat4;
use pv_model::{Attachment, AttachmentExtraSpec, AttachmentKind, MainComponent, MainComponentKind};
use solidcore_ops::sweep::{Curve, revolve};
use solidcore_ops::{Body, make_box};
use std::f64::consts::TAU;

pub(super) fn transform_body(body: Body, transform: Mat4) -> Result<Body, String> {
    body.transform(&mat4_to_rigid_col_major_f64(transform))
        .map_err(|error| error.to_string())?;
    Ok(body)
}

pub(super) fn box_body(center: [f64; 3], size: [f64; 3]) -> Result<Body, String> {
    make_box(
        [
            center[0] - size[0] * 0.5,
            center[1] - size[1] * 0.5,
            center[2] - size[2] * 0.5,
        ],
        size,
    )
    .map_err(|error| error.to_string())
}

pub(super) fn revolved_profile(
    points: &[(f64, f64)],
    start: f64,
    sweep: f64,
) -> Result<Body, String> {
    if points.len() < 3 {
        return Err("回转截面至少需要三个顶点".to_string());
    }
    let curves: Vec<Curve> = (0..points.len())
        .map(|index| {
            let (r0, z0) = points[index];
            let (r1, z1) = points[(index + 1) % points.len()];
            Curve::Line {
                start: [r0, 0.0, z0],
                end: [r1, 0.0, z1],
            }
        })
        .collect();
    let angle = sweep.abs().clamp(1.0e-4, TAU);
    let body = revolve(&curves, [0.0; 3], [0.0, 0.0, 1.0], angle, true)
        .map_err(|error| format!("解析回转实体构造失败：{error}"))?;
    if start.abs() < 1.0e-7 {
        Ok(body)
    } else {
        transform_body(body, Mat4::from_rotation_z(start as f32))
    }
}

pub(super) fn shell_radial_slope(kind: &MainComponentKind) -> f64 {
    match kind {
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            length_mm,
            ..
        } if *length_mm > 1.0 => (d2_mm - d1_mm) / (2.0 * length_mm),
        _ => 0.0,
    }
}

pub(super) fn stiffening_ring_body(
    mc: &MainComponent,
    axial_offset: f64,
    height: f64,
    thickness: f64,
    section: &pv_model::StiffeningRingSection,
) -> Result<Body, String> {
    let (shell_ri, shell_thk, _) = main_shell_geom_info(&mc.kind, axial_offset);
    let root_radius = if section.on_inside {
        shell_ri
    } else {
        shell_ri + shell_thk
    };
    let direction = if section.on_inside { -1.0 } else { 1.0 };
    let profile = stiffening_ring_profile(height as f32, thickness as f32, section);
    let slope = shell_radial_slope(&mc.kind);
    let revolved: Vec<(f64, f64)> = profile
        .into_iter()
        .map(|(radial_offset, axial_offset)| {
            (
                root_radius
                    + slope * f64::from(axial_offset)
                    + direction * f64::from(radial_offset),
                f64::from(axial_offset),
            )
        })
        .collect();
    let body = revolved_profile(&revolved, 0.0, TAU)?;
    transform_body(
        body,
        Mat4::from_translation(glam::Vec3::new(0.0, 0.0, axial_offset as f32)),
    )
}

pub(super) struct ShellSectorSpec {
    inner_start: f64,
    outer_start: f64,
    inner_end: f64,
    outer_end: f64,
    z_start: f64,
    z_end: f64,
    start_angle: f64,
    sweep_angle: f64,
}

pub(super) fn shell_sector(spec: ShellSectorSpec) -> Result<Body, String> {
    revolved_profile(
        &[
            (spec.inner_start, spec.z_start),
            (spec.outer_start, spec.z_start),
            (spec.outer_end, spec.z_end),
            (spec.inner_end, spec.z_end),
        ],
        spec.start_angle,
        spec.sweep_angle,
    )
}

pub(super) fn shell_pad(
    shell_radius: f64,
    pad_thickness: f64,
    circumferential_width: f64,
    axial_width: f64,
    center_z: f64,
    angle: f64,
) -> Result<Body, String> {
    let mid_radius = shell_radius + pad_thickness * 0.5;
    let sweep =
        (circumferential_width / mid_radius.max(40.0)).clamp(0.02, std::f64::consts::PI * 0.8);
    shell_sector(ShellSectorSpec {
        inner_start: shell_radius,
        outer_start: shell_radius + pad_thickness,
        inner_end: shell_radius,
        outer_end: shell_radius + pad_thickness,
        z_start: center_z - axial_width * 0.5,
        z_end: center_z + axial_width * 0.5,
        start_angle: angle - sweep * 0.5,
        sweep_angle: sweep,
    })
}

pub(crate) fn build_standard_attachment_bodies_ap242(
    mc: &MainComponent,
    att: &Attachment,
    extra: &AttachmentExtraSpec,
) -> Result<Option<Vec<(String, Body)>>, String> {
    let result = match &att.kind {
        AttachmentKind::StiffeningRing {
            axial_offset_mm,
            height_mm,
            thickness_mm,
            section,
        } => Some(vec![(
            att.name.clone(),
            stiffening_ring_body(mc, *axial_offset_mm, *height_mm, *thickness_mm, section)?,
        )]),
        AttachmentKind::InsulationSupportRing { .. } => {
            Some(supports::insulation_ring_bodies(mc, att, extra)?)
        }
        AttachmentKind::SupportLug {
            axial_offset_mm,
            count,
            start_angle_deg,
            ..
        } => Some(supports::ear_lug_bodies(
            mc,
            &att.name,
            *axial_offset_mm,
            *count,
            *start_angle_deg,
            extra,
        )?),
        AttachmentKind::SupportLeg { .. } => Some(supports::support_leg_bodies(mc, att)?),
        AttachmentKind::LiftingLug { .. } => Some(supports::lifting_lug_bodies(mc, att)?),
        AttachmentKind::Platform {
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            is_horizontal_vessel,
        } if !is_horizontal_vessel => Some(platform::platform_bodies(
            mc,
            &att.name,
            *elevation_mm,
            *start_angle_deg,
            *sweep_angle_deg,
            *width_mm,
            *guardrail_height_mm,
        )?),
        AttachmentKind::Ladder {
            is_spiral: false, ..
        } => Some(platform::straight_ladder_bodies(mc, att)?),
        AttachmentKind::GroundLug { .. } => Some(supports::ground_lug_bodies(mc, att)?),
        _ => None,
    };
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::{MfgStatus, PartVisual, StiffeningRingSection};

    fn component() -> MainComponent {
        MainComponent {
            id: 1,
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 2000.0,
                thickness_mm: 12.0,
                length_mm: 4000.0,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        }
    }

    fn attachment(kind: AttachmentKind) -> Attachment {
        Attachment {
            id: 2,
            name: "测试附件".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind,
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        }
    }

    #[test]
    fn stiffening_ring_profile_exports_as_closed_revolved_body() -> Result<(), String> {
        let att = attachment(AttachmentKind::StiffeningRing {
            axial_offset_mm: 1000.0,
            height_mm: 80.0,
            thickness_mm: 10.0,
            section: StiffeningRingSection {
                profile_kind: "T型钢".to_string(),
                flange_width_mm: 80.0,
                flange_thickness_mm: 10.0,
                ..Default::default()
            },
        });
        let bodies = build_standard_attachment_bodies_ap242(
            &component(),
            &att,
            &AttachmentExtraSpec::default(),
        )?
        .ok_or_else(|| "加强圈应有解析 B-Rep 构造器".to_string())?;
        assert_eq!(bodies.len(), 1);
        assert!(bodies[0].1.to_record().is_ok());
        Ok(())
    }

    #[test]
    fn insulation_rings_and_platform_return_analytic_bodies() -> Result<(), String> {
        let parent = component();
        let ring = attachment(AttachmentKind::InsulationSupportRing {
            axial_start_mm: 100.0,
            ring_count: 2,
            ring_spacing_mm: 500.0,
            ring_width_mm: 80.0,
            ring_thickness_mm: 8.0,
        });
        let rings = build_standard_attachment_bodies_ap242(
            &parent,
            &ring,
            &AttachmentExtraSpec::default(),
        )?
        .ok_or_else(|| "保温支承圈应有解析 B-Rep 构造器".to_string())?;
        assert_eq!(rings.len(), 2);
        assert!(rings.iter().all(|(_, body)| body.to_record().is_ok()));

        let platform = attachment(AttachmentKind::Platform {
            elevation_mm: 2500.0,
            start_angle_deg: 0.0,
            sweep_angle_deg: 180.0,
            width_mm: 900.0,
            guardrail_height_mm: 1050.0,
            is_horizontal_vessel: false,
        });
        let parts = build_standard_attachment_bodies_ap242(
            &parent,
            &platform,
            &AttachmentExtraSpec::default(),
        )?
        .ok_or_else(|| "立式环绕平台应有解析 B-Rep 构造器".to_string())?;
        assert!(parts.len() > 4);
        assert!(parts.iter().all(|(_, body)| body.to_record().is_ok()));
        Ok(())
    }
}
