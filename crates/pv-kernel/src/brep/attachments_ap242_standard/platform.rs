use super::super::{main_shell_geom_info, make_hollow_cylinder_body};
use super::{ShellSectorSpec, box_body, shell_sector, transform_body};
use glam::Mat4;
use pv_model::{Attachment, AttachmentKind, MainComponent};
use solidcore_ops::{Body, make_cylinder};

pub(super) fn platform_bodies(
    mc: &MainComponent,
    name: &str,
    elevation: f64,
    start_angle_deg: f64,
    sweep_angle_deg: f64,
    width: f64,
    guardrail_height: f64,
) -> Result<Vec<(String, Body)>, String> {
    let (shell_ri, shell_t, _) = main_shell_geom_info(&mc.kind, elevation);
    let shell_ro = shell_ri + shell_t;
    let inner = shell_ro + 25.0;
    let outer = inner + width.max(400.0);
    let start_degrees = start_angle_deg.rem_euclid(360.0);
    let sweep = sweep_angle_deg.to_radians().clamp(-360.0, 360.0);
    if sweep.abs() < 1.0e-3 {
        return Err("平台包角小于可构造范围".to_string());
    }
    let (start, sweep) = if sweep < 0.0 {
        (start_degrees.to_radians() + sweep, -sweep)
    } else {
        (start_degrees.to_radians(), sweep)
    };
    let rail_height = guardrail_height.max(900.0);
    let mut bodies = vec![(
        format!("{name}_平台踏板"),
        shell_sector(ShellSectorSpec {
            inner_start: inner,
            outer_start: outer,
            inner_end: inner,
            outer_end: outer,
            z_start: elevation - 22.5,
            z_end: elevation + 22.5,
            start_angle: start,
            sweep_angle: sweep,
        })?,
    )];
    for (label, radial_width, vertical_width, center_z) in [
        ("外轨顶杆", 38.0, 38.0, elevation + rail_height),
        ("外轨中杆", 30.0, 30.0, elevation + rail_height * 0.52),
        ("踢脚板", 8.0, 100.0, elevation + 50.0),
    ] {
        let radial_center = outer - 25.0;
        bodies.push((
            format!("{name}_{label}"),
            shell_sector(ShellSectorSpec {
                inner_start: radial_center - radial_width * 0.5,
                outer_start: radial_center + radial_width * 0.5,
                inner_end: radial_center - radial_width * 0.5,
                outer_end: radial_center + radial_width * 0.5,
                z_start: center_z - vertical_width * 0.5,
                z_end: center_z + vertical_width * 0.5,
                start_angle: start,
                sweep_angle: sweep,
            })?,
        ));
    }

    let post_count = ((outer * sweep / 1000.0).ceil() as usize).clamp(2, 64);
    let post_radius = 21.0;
    for index in 0..=post_count {
        let fraction = index as f64 / post_count as f64;
        let angle = start + sweep * fraction;
        let point = [
            (outer - 25.0) * angle.cos(),
            (outer - 25.0) * angle.sin(),
            elevation,
        ];
        let post = make_cylinder([point[0], point[1], point[2]], post_radius, rail_height)
            .map_err(|error| error.to_string())?;
        bodies.push((format!("{name}_护栏立柱{}", index + 1), post));
    }
    Ok(bodies)
}

pub(super) fn straight_ladder_bodies(
    mc: &MainComponent,
    att: &Attachment,
) -> Result<Vec<(String, Body)>, String> {
    let AttachmentKind::Ladder {
        start_elevation_mm,
        end_elevation_mm,
        angle_deg,
        width_mm,
        has_safety_cage,
        has_fall_arrester,
        is_spiral: false,
        ..
    } = &att.kind
    else {
        return Err("附件类型与直梯构造器不匹配".to_string());
    };
    let (start_z, end_z, angle_deg, width, has_cage, has_fall_arrester) = (
        *start_elevation_mm,
        *end_elevation_mm,
        *angle_deg,
        *width_mm,
        *has_safety_cage,
        *has_fall_arrester,
    );
    let name = &att.name;
    let height = end_z - start_z;
    if !height.is_finite() || height <= 0.0 {
        return Err("直梯终止标高必须高于起始标高".to_string());
    }
    let center_z = (start_z + end_z) * 0.5;
    let (shell_ri, shell_t, _) = main_shell_geom_info(&mc.kind, center_z);
    let shell_ro = shell_ri + shell_t;
    let width = width.clamp(300.0, 900.0);
    let rail_spacing = width * 0.5 + 14.0;
    let ladder_radius = shell_ro + 320.0;
    let rotation = Mat4::from_rotation_z((angle_deg as f32).to_radians());
    let mut bodies = Vec::new();

    for (side, label) in [(-1.0_f64, "左导轨"), (1.0, "右导轨")] {
        let rail = box_body(
            [ladder_radius, side * rail_spacing, center_z],
            [48.0, 28.0, height],
        )?;
        bodies.push((format!("{name}_{label}"), transform_body(rail, rotation)?));
    }
    if has_fall_arrester {
        let guide = box_body(
            [ladder_radius + 28.0, 0.0, center_z],
            [35.0, (width - 300.0).clamp(1.0, 45.0), height],
        )?;
        bodies.push((format!("{name}_防坠导轨"), transform_body(guide, rotation)?));
    }

    let rung_count = (height / 300.0).ceil().clamp(1.0, 320.0) as usize;
    for index in 0..rung_count {
        let z = start_z + (index + 1) as f64 * height / rung_count as f64 - 12.0;
        let rung = box_body([ladder_radius, 0.0, z], [24.0, rail_spacing * 2.0, 24.0])?;
        bodies.push((
            format!("{name}_踏棍{}", index + 1),
            transform_body(rung, rotation)?,
        ));
    }

    if has_cage && height > 2200.0 {
        let cage_start = start_z + 2100.0;
        let cage_height = end_z - cage_start;
        let hoop_count = ((cage_height / 1200.0).ceil() as usize).clamp(1, 60);
        let hoop = make_hollow_cylinder_body(340.0, 360.0, 36.0)?;
        for index in 0..=hoop_count {
            let z = cage_start + cage_height * index as f64 / hoop_count as f64;
            let hoop_transform = rotation
                * Mat4::from_translation(glam::Vec3::new(
                    (ladder_radius + 320.0) as f32,
                    0.0,
                    (z - 18.0) as f32,
                ));
            bodies.push((
                format!("{name}_護籠環{}", index + 1),
                transform_body(
                    hoop.copy().map_err(|error| error.to_string())?,
                    hoop_transform,
                )?,
            ));
        }
        let bar_height = cage_height;
        for index in 0..8 {
            let angle = index as f32 * std::f32::consts::TAU / 8.0;
            let bar = box_body(
                [350.0, 0.0, cage_start + bar_height * 0.5],
                [6.0, 30.0, bar_height],
            )?;
            let local_rotation = rotation
                * Mat4::from_translation(glam::Vec3::new((ladder_radius + 320.0) as f32, 0.0, 0.0))
                * Mat4::from_rotation_z(angle);
            bodies.push((
                format!("{name}_护笼纵条{}", index + 1),
                transform_body(bar, local_rotation)?,
            ));
        }
    }
    Ok(bodies)
}
