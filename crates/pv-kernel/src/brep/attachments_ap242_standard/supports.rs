use super::super::main_shell_geom_info;
use super::{
    ShellSectorSpec, box_body, shell_pad, shell_radial_slope, shell_sector, transform_body,
};
use glam::Mat4;
use pv_model::{
    Attachment, AttachmentExtraSpec, AttachmentKind, LegType, LiftingLugKind, MainComponent,
};
use solidcore_ops::boolean::{BooleanOp, boolean};
use solidcore_ops::{Body, make_cylinder};
use std::f64::consts::TAU;

pub(super) fn insulation_ring_bodies(
    mc: &MainComponent,
    att: &Attachment,
    extra: &AttachmentExtraSpec,
) -> Result<Vec<(String, Body)>, String> {
    let AttachmentKind::InsulationSupportRing {
        axial_start_mm,
        ring_count,
        ring_spacing_mm,
        ring_width_mm,
        ring_thickness_mm,
    } = &att.kind
    else {
        return Err("附件类型与保温支承圈构造器不匹配".to_string());
    };
    let (axial_start, count, spacing, width, thickness) = (
        *axial_start_mm,
        *ring_count,
        *ring_spacing_mm,
        *ring_width_mm,
        *ring_thickness_mm,
    );
    let count = count.clamp(1, 32);
    let (base_ri, shell_t, _) = main_shell_geom_info(&mc.kind, axial_start);
    let ring_inner = base_ri + shell_t + 1.5;
    let ring_width = width.max(16.0);
    let axial_thickness = thickness.max(1.0);
    let slope = shell_radial_slope(&mc.kind);
    let requested_segments = extra.insulation_ring_segments;
    let segment_count = (requested_segments >= 2).then_some(requested_segments.clamp(2, 16));
    let mut out = Vec::new();

    for ring_index in 0..count {
        let center_z = axial_start + f64::from(ring_index) * spacing;
        let z0 = center_z - axial_thickness * 0.5;
        let z1 = center_z + axial_thickness * 0.5;
        let inner0 = ring_inner + slope * (z0 - axial_start);
        let inner1 = ring_inner + slope * (z1 - axial_start);
        let interval_count = segment_count.unwrap_or(1);
        for segment in 0..interval_count {
            let (start, sweep) = if segment_count.is_some() {
                let step = TAU / f64::from(interval_count);
                let gap = (15.0 / ring_inner.max(80.0)).min(step * 0.14) * 0.5;
                (f64::from(segment) * step + gap, step - 2.0 * gap)
            } else {
                (0.0, TAU)
            };
            let body = shell_sector(ShellSectorSpec {
                inner_start: inner0,
                outer_start: inner0 + ring_width,
                inner_end: inner1,
                outer_end: inner1 + ring_width,
                z_start: z0,
                z_end: z1,
                start_angle: start,
                sweep_angle: sweep,
            })?;
            out.push((
                format!("{}_圈{}_段{}", att.name, ring_index + 1, segment + 1),
                body,
            ));
        }
    }
    Ok(out)
}

pub(super) fn ear_lug_bodies(
    mc: &MainComponent,
    name: &str,
    axial_offset: f64,
    count: u32,
    start_angle_deg: f64,
    extra: &AttachmentExtraSpec,
) -> Result<Vec<(String, Body)>, String> {
    let (shell_ri, shell_t, _) = main_shell_geom_info(&mc.kind, axial_offset);
    let shell_ro = shell_ri + shell_t;
    let dn = (shell_ri * 2.0).round().max(300.0) as u32;
    let detail = pv_standards::EAR_LUG_DETAIL_STANDARDS
        .iter()
        .find(|row| row.dn_min_mm <= dn && dn <= row.dn_max_mm)
        .or_else(|| pv_standards::EAR_LUG_DETAIL_STANDARDS.first())
        .ok_or_else(|| "耳座标准表中没有可用的几何记录".to_string())?;
    let (arm_gap, _) = detail.arm_layout_mm(extra.insulation_gap_mm);
    let count = count.clamp(2, 8);
    let mut out = Vec::new();
    for index in 0..count {
        let angle = (start_angle_deg + 360.0 * f64::from(index) / f64::from(count)).to_radians();
        let rotation = Mat4::from_rotation_z(angle as f32);
        let tag = format!("{name}_耳座{}", index + 1);
        out.push((
            format!("{tag}_贴壳垫板"),
            transform_body(
                shell_pad(
                    shell_ro,
                    detail.pad_thk_d3_mm,
                    detail.pad_b3_mm,
                    detail.pad_l3_mm,
                    axial_offset,
                    0.0,
                )?,
                rotation,
            )?,
        ));
        let base_x = shell_ro + detail.pad_thk_d3_mm + arm_gap + detail.base_b1_mm * 0.5;
        let base = box_body(
            [base_x, 0.0, axial_offset],
            [detail.base_b1_mm, detail.base_l1_mm, detail.base_thk_d1_mm],
        )?;
        out.push((format!("{tag}_底板"), transform_body(base, rotation)?));
        for side in [-1.0_f64, 1.0] {
            let rib = box_body(
                [
                    shell_ro + detail.pad_thk_d3_mm + detail.rib_l2_mm * 0.5,
                    side * detail.rib_center_half_span_mm(),
                    axial_offset + detail.base_thk_d1_mm + detail.rib_l2_mm * 0.5,
                ],
                [detail.rib_l2_mm, detail.rib_thk_d2_mm, detail.rib_l2_mm],
            )?;
            out.push((
                format!("{tag}_筋板{}", if side < 0.0 { 1 } else { 2 }),
                transform_body(rib, rotation)?,
            ));
        }
    }
    Ok(out)
}

pub(super) fn support_leg_bodies(
    mc: &MainComponent,
    att: &Attachment,
) -> Result<Vec<(String, Body)>, String> {
    let AttachmentKind::SupportLeg {
        leg_type,
        count,
        leg_height_mm,
        section_size_mm,
        axial_offset_mm,
        start_angle_deg,
        has_repad,
    } = &att.kind
    else {
        return Err("附件类型与支腿构造器不匹配".to_string());
    };
    let (leg_type, count, height, section_size, axial_offset, start_angle_deg, has_repad) = (
        *leg_type,
        *count,
        *leg_height_mm,
        *section_size_mm,
        *axial_offset_mm,
        *start_angle_deg,
        *has_repad,
    );
    let name = &att.name;
    let (shell_ri, shell_t, _) = main_shell_geom_info(&mc.kind, axial_offset);
    let shell_ro = shell_ri + shell_t;
    let dn = (shell_ri * 2.0).round().max(300.0) as u32;
    let height = height.clamp(300.0, 4500.0);
    let section = section_size.clamp(60.0, 360.0);
    let standard_code = match leg_type {
        LegType::TypeA => "A",
        LegType::TypeB => "B",
        LegType::TypeC => "C",
    };
    let standard = pv_standards::find_leg_support_detail(standard_code, dn)
        .ok_or_else(|| format!("支腿标准表未覆盖 DN {dn} 的 {standard_code} 型记录"))?;
    let foot_width = standard.base_plate_b_mm.max(section * 1.25);
    let foot_thickness = standard.base_plate_thk_mm.clamp(12.0, 40.0);
    let count = count.clamp(2, 8);
    let pad_t = if has_repad { 12.0 } else { 0.0 };
    let leg_center_x = shell_ro + pad_t + section * 0.35;
    let bottom_z = axial_offset - height;
    let mut out = Vec::new();
    for index in 0..count {
        let angle = (start_angle_deg + 360.0 * f64::from(index) / f64::from(count)).to_radians();
        let rotation = Mat4::from_rotation_z(angle as f32);
        let tag = format!("{name}_支腿{}", index + 1);
        if has_repad {
            out.push((
                format!("{tag}_贴壳垫板"),
                transform_body(
                    shell_pad(
                        shell_ro,
                        pad_t,
                        section * 1.6,
                        (height * 0.32).clamp(180.0, 420.0),
                        axial_offset - height * 0.15,
                        0.0,
                    )?,
                    rotation,
                )?,
            ));
        }
        match leg_type {
            LegType::TypeB => {
                let leg = make_cylinder([leg_center_x, 0.0, bottom_z], section * 0.5, height)
                    .map_err(|error| error.to_string())?;
                out.push((format!("{tag}_钢管"), transform_body(leg, rotation)?));
            }
            LegType::TypeA => {
                for (label, center, size) in [
                    (
                        "角钢横肢",
                        [leg_center_x, -section * 0.42, bottom_z + height * 0.5],
                        [section, 12.0, height],
                    ),
                    (
                        "角钢径肢",
                        [leg_center_x - section * 0.42, 0.0, bottom_z + height * 0.5],
                        [12.0, section, height],
                    ),
                ] {
                    out.push((
                        format!("{tag}_{label}"),
                        transform_body(box_body(center, size)?, rotation)?,
                    ));
                }
            }
            LegType::TypeC => {
                for (label, y, width) in [
                    ("腹板", 0.0, 12.0),
                    ("翼缘一", -section * 0.38, 14.0),
                    ("翼缘二", section * 0.38, 14.0),
                ] {
                    out.push((
                        format!("{tag}_{label}"),
                        transform_body(
                            box_body(
                                [leg_center_x, y, bottom_z + height * 0.5],
                                [section, width, height],
                            )?,
                            rotation,
                        )?,
                    ));
                }
            }
        }
        out.push((
            format!("{tag}_底板"),
            transform_body(
                box_body(
                    [leg_center_x, 0.0, bottom_z],
                    [foot_width, foot_width, foot_thickness],
                )?,
                rotation,
            )?,
        ));
    }
    Ok(out)
}

pub(super) fn lifting_lug_bodies(
    mc: &MainComponent,
    att: &Attachment,
) -> Result<Vec<(String, Body)>, String> {
    let AttachmentKind::LiftingLug {
        lug_kind,
        count,
        rated_load_ton,
        axial_offset_mm,
        start_angle_deg,
        projection_mm,
        head_thk_mm,
        pin_shaft_dia_mm,
        ..
    } = &att.kind
    else {
        return Err("附件类型与吊耳构造器不匹配".to_string());
    };
    let (
        lug_kind,
        count,
        rated_load,
        axial_offset,
        start_angle_deg,
        projection,
        head_thickness,
        pin_diameter,
    ) = (
        *lug_kind,
        *count,
        *rated_load_ton,
        *axial_offset_mm,
        *start_angle_deg,
        *projection_mm,
        *head_thk_mm,
        *pin_shaft_dia_mm,
    );
    let name = &att.name;
    let (shell_ri, shell_t, _) = main_shell_geom_info(&mc.kind, axial_offset);
    let shell_ro = shell_ri + shell_t;
    let count = count.clamp(1, 8);
    let projection = projection.clamp(100.0, 600.0);
    let thickness = (16.0 + rated_load * 0.8).clamp(16.0, 48.0);
    let plate_height = (projection * 1.25).max(head_thickness * 2.0);
    let hole_radius = (pin_diameter * 0.5).max(thickness * 1.2);
    let mut out = Vec::new();
    for index in 0..count {
        let angle = (start_angle_deg + 360.0 * f64::from(index) / f64::from(count)).to_radians();
        let rotation = Mat4::from_rotation_z(angle as f32);
        let tag = format!("{name}_吊耳{}", index + 1);
        let pad = shell_pad(
            shell_ro,
            22.0,
            projection * 1.35,
            plate_height * 1.2,
            axial_offset,
            0.0,
        )?;
        out.push((format!("{tag}_垫板"), transform_body(pad, rotation)?));
        match lug_kind {
            LiftingLugKind::PlateSide | LiftingLugKind::TailLug => {
                let plate_center_x = shell_ro + 22.0 + projection * 0.5;
                let plate = box_body(
                    [plate_center_x, 0.0, axial_offset],
                    [projection, thickness, plate_height],
                )?;
                let cutter = make_cylinder([0.0, 0.0, -thickness], hole_radius, thickness * 2.0)
                    .map_err(|error| error.to_string())?;
                let cutter = transform_body(
                    cutter,
                    Mat4::from_translation(glam::Vec3::new(
                        plate_center_x as f32,
                        0.0,
                        (axial_offset + plate_height * 0.22) as f32,
                    )) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
                )?;
                let plate = boolean(plate, cutter, BooleanOp::Subtract)
                    .map_err(|error| format!("吊耳销孔裁剪失败：{error}"))?
                    .ok_or_else(|| "吊耳销孔裁剪后板体为空".to_string())?;
                out.push((format!("{tag}_耳板"), transform_body(plate, rotation)?));
            }
            LiftingLugKind::TrunnionShaft => {
                let radius = (35.0 + rated_load * 1.8).clamp(38.0, 120.0);
                let shaft = make_cylinder([0.0, 0.0, -projection * 0.5], radius, projection)
                    .map_err(|error| error.to_string())?;
                let shaft = transform_body(
                    shaft,
                    Mat4::from_translation(glam::Vec3::new(
                        shell_ro as f32,
                        0.0,
                        axial_offset as f32,
                    )) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
                )?;
                out.push((format!("{tag}_吊轴"), transform_body(shaft, rotation)?));
            }
            LiftingLugKind::TopPlate => {
                let plate = box_body(
                    [shell_ri * 0.55, 0.0, axial_offset + projection * 0.6],
                    [projection * 0.9, thickness, plate_height],
                )?;
                out.push((format!("{tag}_顶板耳板"), transform_body(plate, rotation)?));
            }
        }
    }
    Ok(out)
}

pub(super) fn ground_lug_bodies(
    mc: &MainComponent,
    att: &Attachment,
) -> Result<Vec<(String, Body)>, String> {
    let AttachmentKind::GroundLug {
        axial_offset_mm,
        angle_deg,
        count,
        effective_length_mm,
        plate_width_mm,
        plate_thickness_mm,
        ..
    } = &att.kind
    else {
        return Err("附件类型与接地板构造器不匹配".to_string());
    };
    let (axial_offset, angle_deg, count, effective_length, width, thickness) = (
        *axial_offset_mm,
        *angle_deg,
        *count,
        *effective_length_mm,
        *plate_width_mm,
        *plate_thickness_mm,
    );
    let name = &att.name;
    let (shell_ri, shell_t, _) = main_shell_geom_info(&mc.kind, axial_offset);
    let shell_ro = shell_ri + shell_t;
    let count = count.max(1);
    let length = effective_length.clamp(40.0, 260.0);
    let width = width.clamp(30.0, 120.0);
    let thickness = thickness.clamp(4.0, 20.0);
    let mut out = Vec::new();
    for index in 0..count {
        let angle = (angle_deg + 360.0 * f64::from(index) / f64::from(count)).to_radians();
        let mut lug = box_body(
            [shell_ro + length * 0.5, 0.0, axial_offset],
            [length, width, thickness],
        )?;
        let hole_radius = pv_model::GROUND_LUG_BOLT_HOLE_DIA_MM * 0.5;
        let hole_x = shell_ro + length - 22.0;
        let hole_half_pitch = (width * 0.5 - hole_radius - 2.5).max(hole_radius + 2.0);
        for hole_y in [-hole_half_pitch, hole_half_pitch] {
            let cutter = make_cylinder(
                [hole_x, hole_y, axial_offset - thickness],
                hole_radius,
                thickness * 2.0,
            )
            .map_err(|error| error.to_string())?;
            lug = boolean(lug, cutter, BooleanOp::Subtract)
                .map_err(|error| format!("接地板螺栓孔裁剪失败：{error}"))?
                .ok_or_else(|| "接地板螺栓孔裁剪后板体为空".to_string())?;
        }
        out.push((
            format!("{name}_接地板{}", index + 1),
            transform_body(lug, Mat4::from_rotation_z(angle as f32))?,
        ));
    }
    Ok(out)
}
