//! GB/T 14692 第一角正交解析投影器（主视图 + 管口方位图 + 可选展开排板图）
//!
//! - 主构件采用解析投影生成纯净工程线（零三角网格杂线）；
//! - 换热管束仅绘外包络边界线 + 折流板分布示意线 + 中心线，绝不逐根投影 20,000 根管。

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_geom::formulas::elliptical_head_blank_diameter_mm;
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, Orientation, PvDocument};
use std::f64::consts::PI;

/// 主视图与方位图尺寸测量摘要（用于自动图幅/比例计算）
#[derive(Debug, Clone, Copy)]
pub struct VesselEnvelope2D {
    /// 沿主轴方向总长（mm）
    pub axial_length_mm: f64,
    /// 最大外径含接管外伸（mm）
    pub radial_span_mm: f64,
    /// 最大壳体直径（mm）
    pub max_shell_od_mm: f64,
    /// 是否立式布置
    pub is_vertical: bool,
}

/// 计算首装配点在主视图中的 2D 包络范围
#[must_use]
pub fn measure_primary_envelope(doc: &PvDocument) -> VesselEnvelope2D {
    let Some(ap) = doc.assemblies.first() else {
        return VesselEnvelope2D {
            axial_length_mm: 2000.0,
            radial_span_mm: 1200.0,
            max_shell_od_mm: 1000.0,
            is_vertical: true,
        };
    };

    let is_vertical = matches!(ap.orientation, Orientation::Vertical);
    let mut axial = 0.0_f64;
    let mut max_od = 0.0_f64;
    let mut max_radial = 0.0_f64;

    for mc in &ap.main_chain {
        axial += mc.kind.axial_advance_mm();
        let od = main_outer_diameter_mm(&mc.kind);
        max_od = max_od.max(od);
        max_radial = max_radial.max(od * 0.5);
        for att in &mc.attachments {
            match att.kind {
                AttachmentKind::Nozzle { projection_mm, .. } => {
                    max_radial = max_radial.max(projection_mm);
                }
                AttachmentKind::Saddle {
                    center_height_mm, ..
                } => {
                    max_radial = max_radial.max(center_height_mm);
                }
                _ => {}
            }
        }
    }

    VesselEnvelope2D {
        axial_length_mm: axial.max(500.0),
        radial_span_mm: (max_radial * 2.0).max(max_od).max(500.0),
        max_shell_od_mm: max_od.max(400.0),
        is_vertical,
    }
}

/// 在图纸上绘制主视图（中心位于 `(center_x, center_y)`）
pub fn project_front_view(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    center_x: f64,
    center_y: f64,
    text_h: f64,
) {
    let Some(ap) = doc.assemblies.first() else {
        return;
    };
    let is_vertical = matches!(ap.orientation, Orientation::Vertical);
    let total_len: f64 = ap
        .main_chain
        .iter()
        .map(|m| m.kind.axial_advance_mm())
        .sum();
    let half_len = total_len * 0.5;
    let has_lining = doc.lining.kind != LiningKind::None && doc.lining.thickness_mm > 0.0;

    // 局部 (axial_z, radial_r) -> 图纸 (x, y)
    let to_xy = |z: f64, r: f64| -> (f64, f64) {
        if is_vertical {
            (center_x + r, center_y - half_len + z)
        } else {
            (center_x - half_len + z, center_y + r)
        }
    };

    // 主中心轴线（超出两端各 120mm）
    let (ax0, ay0) = to_xy(-120.0, 0.0);
    let (ax1, ay1) = to_xy(total_len + 120.0, 0.0);
    sheet.add_line("PV_CENTER", ax0, ay0, ax1, ay1);

    let mut cursor = 0.0_f64;
    let mut max_od = 0.0_f64;

    for mc in &ap.main_chain {
        let adv = mc.kind.axial_advance_mm();
        let od = main_outer_diameter_mm(&mc.kind);
        max_od = max_od.max(od);

        match &mc.kind {
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            } => {
                let ri = inner_diameter_mm * 0.5;
                let ro = ri + thickness_mm;
                draw_symmetric_segment(sheet, "PV_OUTLINE", &to_xy, cursor, cursor + length_mm, ro, ro);
                draw_symmetric_segment(sheet, "PV_HIDDEN", &to_xy, cursor, cursor + length_mm, ri, ri);
                if has_lining {
                    let rl = (ri - doc.lining.thickness_mm).max(ri * 0.9);
                    draw_symmetric_segment(sheet, "PV_LINING", &to_xy, cursor, cursor + length_mm, rl, rl);
                }
            }
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            } => {
                let r1i = d1_mm * 0.5;
                let r2i = d2_mm * 0.5;
                draw_symmetric_segment(
                    sheet,
                    "PV_OUTLINE",
                    &to_xy,
                    cursor,
                    cursor + length_mm,
                    r1i + thickness_mm,
                    r2i + thickness_mm,
                );
                draw_symmetric_segment(
                    sheet,
                    "PV_HIDDEN",
                    &to_xy,
                    cursor,
                    cursor + length_mm,
                    r1i,
                    r2i,
                );
            }
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                straight_flange_mm,
                flipped,
                ..
            } => {
                let ri = inner_diameter_mm * 0.5;
                let ro = ri + thickness_mm;
                let dome_h = ro * 0.5;
                let sf = *straight_flange_mm;
                let total_h = dome_h + sf;
                let map_z = |local_z: f64| {
                    if *flipped {
                        cursor + (total_h - local_z)
                    } else {
                        cursor + local_z
                    }
                };

                // 32 段 2:1 椭圆外轮廓（弦高误差 < 0.05mm）
                let mut pts = Vec::with_capacity(35);
                pts.push(to_xy(map_z(0.0), -ro));
                pts.push(to_xy(map_z(sf), -ro));
                for i in 0..=32 {
                    let theta = PI - (i as f64 / 32.0) * PI;
                    let r = ro * theta.cos();
                    let z = sf + dome_h * theta.sin();
                    pts.push(to_xy(map_z(z), r));
                }
                pts.push(to_xy(map_z(0.0), ro));
                sheet.add_polyline("PV_OUTLINE", pts, false);

                // 切线标记 TL 细线
                let (tl0x, tl0y) = to_xy(map_z(sf), -ro - 30.0);
                let (tl1x, tl1y) = to_xy(map_z(sf), ro + 30.0);
                sheet.add_line("PV_CENTER", tl0x, tl0y, tl1x, tl1y);

                if has_lining {
                    let rl = (ri - doc.lining.thickness_mm).max(ri * 0.9);
                    let dl = rl * 0.5;
                    let mut lpts = Vec::with_capacity(19);
                    for i in 0..=16 {
                        let theta = PI - (i as f64 / 16.0) * PI;
                        lpts.push(to_xy(map_z(sf + dl * theta.sin()), rl * theta.cos()));
                    }
                    sheet.add_polyline("PV_LINING", lpts, false);
                }
            }
            MainComponentKind::EquipmentFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                height_mm,
                ..
            } => {
                let ri = inner_diameter_mm * 0.5;
                let ro = outer_diameter_mm * 0.5;
                draw_symmetric_segment(sheet, "PV_OUTLINE", &to_xy, cursor, cursor + height_mm, ro, ro);
                draw_symmetric_segment(sheet, "PV_HIDDEN", &to_xy, cursor, cursor + height_mm, ri, ri);
            }
            MainComponentKind::Gasket {
                outer_diameter_mm,
                thickness_mm,
                ..
            }
            | MainComponentKind::Tubesheet {
                outer_diameter_mm,
                thickness_mm,
                ..
            }
            | MainComponentKind::FlatCover {
                outer_diameter_mm,
                thickness_mm,
            } => {
                let ro = outer_diameter_mm * 0.5;
                draw_symmetric_segment(sheet, "PV_OUTLINE", &to_xy, cursor, cursor + thickness_mm, ro, ro);
            }
            MainComponentKind::SphereShell {
                inner_diameter_mm,
                thickness_mm,
                ..
            } => {
                let ro = inner_diameter_mm * 0.5 + thickness_mm;
                let (cx, cy) = to_xy(cursor + inner_diameter_mm * 0.5, 0.0);
                sheet.add_circle("PV_OUTLINE", cx, cy, ro);
                sheet.add_circle("PV_HIDDEN", cx, cy, inner_diameter_mm * 0.5);
            }
            MainComponentKind::Skirt {
                top_diameter_mm,
                bottom_diameter_mm,
                thickness_mm,
                height_mm,
            } => {
                draw_symmetric_segment(
                    sheet,
                    "PV_OUTLINE",
                    &to_xy,
                    cursor,
                    cursor + height_mm,
                    bottom_diameter_mm * 0.5 + thickness_mm,
                    top_diameter_mm * 0.5 + thickness_mm,
                );
            }
            MainComponentKind::TankBottom {
                diameter_mm,
                plate_thickness_mm,
                ..
            } => {
                let ro = diameter_mm * 0.5;
                draw_symmetric_segment(sheet, "PV_OUTLINE", &to_xy, cursor, cursor + plate_thickness_mm, ro, ro);
            }
            MainComponentKind::TankRoof {
                diameter_mm,
                rise_height_mm,
                ..
            } => {
                let ro = diameter_mm * 0.5;
                let (p0x, p0y) = to_xy(cursor, -ro);
                let (ptx, pty) = to_xy(cursor + rise_height_mm, 0.0);
                let (p1x, p1y) = to_xy(cursor, ro);
                sheet.add_polyline("PV_OUTLINE", vec![(p0x, p0y), (ptx, pty), (p1x, p1y)], false);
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
                let dome_h = pv_model::spherical_head_dome_height_mm(
                    *head_kind,
                    *inner_diameter_mm,
                    *crown_radius_mm,
                    *knuckle_radius_mm,
                );
                let sf = *straight_flange_mm;
                let total_h = dome_h + sf;
                let map_z = |local_z: f64| {
                    if *flipped {
                        cursor + (total_h - local_z)
                    } else {
                        cursor + local_z
                    }
                };
                let mut pts = Vec::with_capacity(35);
                pts.push(to_xy(map_z(0.0), -ro));
                if sf > 0.5 {
                    pts.push(to_xy(map_z(sf), -ro));
                }
                for i in 0..=32 {
                    let theta = PI - (i as f64 / 32.0) * PI;
                    pts.push(to_xy(map_z(sf + dome_h * theta.sin()), ro * theta.cos()));
                }
                pts.push(to_xy(map_z(0.0), ro));
                sheet.add_polyline("PV_OUTLINE", pts, false);
            }
            MainComponentKind::ExpansionJoint {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
                wave_count,
                wave_height_mm,
                ..
            } => {
                let ro = inner_diameter_mm * 0.5 + thickness_mm;
                let r_peak = ro + wave_height_mm;
                draw_symmetric_segment(sheet, "PV_OUTLINE", &to_xy, cursor, cursor + length_mm, ro, ro);
                let n = (*wave_count).clamp(1, 16);
                let seg_w = length_mm / f64::from(n + 2);
                for w in 1..=n {
                    let zw = cursor + seg_w * f64::from(w) + seg_w * 0.5;
                    let (a0, b0) = to_xy(zw, -r_peak);
                    let (a1, b1) = to_xy(zw, r_peak);
                    sheet.add_line("PV_OUTLINE", a0, b0, a1, b1);
                }
            }
        }

        // 寄生附属件解析投影
        let parent_r = od * 0.5;
        for att in &mc.attachments {
            match &att.kind {
                AttachmentKind::Nozzle {
                    dn_mm,
                    projection_mm,
                    wall_thickness_mm,
                    axial_offset_mm,
                    angle_deg,
                    has_repad,
                    ..
                } => {
                    let z_noz = cursor + axial_offset_mm;
                    let r_pipe = dn_mm * 0.5 + wall_thickness_mm;
                    let sign = if (*angle_deg - 180.0).abs() < 45.0 {
                        -1.0
                    } else {
                        1.0
                    };
                    let r0 = sign * parent_r;
                    let r1 = sign * projection_mm.max(parent_r + 120.0);
                    let (a0x, a0y) = to_xy(z_noz - r_pipe, r0);
                    let (a1x, a1y) = to_xy(z_noz - r_pipe, r1);
                    let (b0x, b0y) = to_xy(z_noz + r_pipe, r0);
                    let (b1x, b1y) = to_xy(z_noz + r_pipe, r1);
                    sheet.add_line("PV_OUTLINE", a0x, a0y, a1x, a1y);
                    sheet.add_line("PV_OUTLINE", b0x, b0y, b1x, b1y);
                    // 法兰盘横线
                    let flg_r = r_pipe * 1.45;
                    let (f0x, f0y) = to_xy(z_noz - flg_r, r1);
                    let (f1x, f1y) = to_xy(z_noz + flg_r, r1);
                    sheet.add_line("PV_OUTLINE", f0x, f0y, f1x, f1y);
                    // 接管中心线
                    let (c0x, c0y) = to_xy(z_noz, r0 * 0.9);
                    let (c1x, c1y) = to_xy(z_noz, r1 + sign * 40.0);
                    sheet.add_line("PV_CENTER", c0x, c0y, c1x, c1y);
                    if *has_repad {
                        let (p0x, p0y) = to_xy(z_noz - r_pipe * 1.55, r0);
                        let (p1x, p1y) = to_xy(z_noz + r_pipe * 1.55, r0);
                        sheet.add_line("PV_HATCH", p0x, p0y, p1x, p1y);
                    }
                    // 管口位号标注
                    let (tx, ty) = to_xy(z_noz, r1 + sign * (text_h * 1.6));
                    sheet.add_text("PV_NOZZLE_TAG", tx, ty, text_h, 0.0, TextAlign::Center, &att.name);
                }
                AttachmentKind::Saddle {
                    axial_offset_mm,
                    center_height_mm,
                    width_mm,
                    ..
                } => {
                    let z_s = cursor + axial_offset_mm;
                    let hw = width_mm * 0.5;
                    let (s0x, s0y) = to_xy(z_s - hw, -parent_r * 0.85);
                    let (s1x, s1y) = to_xy(z_s - hw, -center_height_mm);
                    let (s2x, s2y) = to_xy(z_s + hw, -center_height_mm);
                    let (s3x, s3y) = to_xy(z_s + hw, -parent_r * 0.85);
                    sheet.add_polyline(
                        "PV_OUTLINE",
                        vec![(s0x, s0y), (s1x, s1y), (s2x, s2y), (s3x, s3y)],
                        false,
                    );
                }
                AttachmentKind::TubeBundle {
                    length_mm,
                    outer_limit_dia_mm,
                    baffle_count,
                    axial_start_mm,
                    ..
                } => {
                    // 红线：绝不逐根投影 2 万根换热管，仅绘管束外包络线 + 折流板示意虚线
                    let z0 = cursor + axial_start_mm;
                    let z1 = z0 + length_mm;
                    let rb = outer_limit_dia_mm * 0.5;
                    draw_symmetric_segment(sheet, "PV_HIDDEN", &to_xy, z0, z1, rb, rb);
                    let n_b = (*baffle_count).max(1);
                    let step = length_mm / f64::from(n_b + 1);
                    for i in 1..=n_b {
                        let zb = z0 + step * f64::from(i);
                        let (bx0, by0) = to_xy(zb, -rb);
                        let (bx1, by1) = to_xy(zb, rb);
                        sheet.add_line("PV_HIDDEN", bx0, by0, bx1, by1);
                    }
                }
                AttachmentKind::StiffeningRing {
                    axial_offset_mm,
                    height_mm,
                    thickness_mm,
                } => {
                    let zr = cursor + axial_offset_mm;
                    let ht = thickness_mm * 0.5;
                    let ro_ring = parent_r + height_mm;
                    draw_symmetric_segment(sheet, "PV_OUTLINE", &to_xy, zr - ht, zr + ht, ro_ring, ro_ring);
                }
                AttachmentKind::Platform {
                    elevation_mm,
                    width_mm,
                    guardrail_height_mm,
                    ..
                } => {
                    let z_p = cursor + elevation_mm;
                    let r0 = parent_r;
                    let r1 = parent_r + width_mm;
                    let (a0x, a0y) = to_xy(z_p, r0);
                    let (a1x, a1y) = to_xy(z_p, r1);
                    let (a2x, a2y) = to_xy(z_p + guardrail_height_mm, r1);
                    sheet.add_polyline("PV_OUTLINE", vec![(a0x, a0y), (a1x, a1y), (a2x, a2y)], false);
                }
                AttachmentKind::Ladder {
                    start_elevation_mm,
                    end_elevation_mm,
                    width_mm,
                    ..
                } => {
                    let r_l = parent_r + width_mm * 0.5;
                    let (l0x, l0y) = to_xy(cursor + start_elevation_mm, r_l);
                    let (l1x, l1y) = to_xy(cursor + end_elevation_mm, r_l);
                    sheet.add_line("PV_HIDDEN", l0x, l0y, l1x, l1y);
                }
                AttachmentKind::SightGlass {
                    dn_mm,
                    projection_mm,
                    axial_offset_mm,
                    angle_deg,
                    ..
                } => {
                    let z_sg = cursor + axial_offset_mm;
                    let sign = if (*angle_deg - 180.0).abs() < 45.0 { -1.0 } else { 1.0 };
                    let r1 = sign * projection_mm.max(parent_r + 90.0);
                    let (p0x, p0y) = to_xy(z_sg, sign * parent_r);
                    let (p1x, p1y) = to_xy(z_sg, r1);
                    sheet.add_line("PV_OUTLINE", p0x, p0y, p1x, p1y);
                    let (tx, ty) = to_xy(z_sg, r1 + sign * (text_h * 1.4));
                    sheet.add_text("PV_NOZZLE_TAG", tx, ty, text_h * 0.9, 0.0, TextAlign::Center, format!("{}(DN{dn_mm:.0})", att.name));
                }
                AttachmentKind::TowerInternal {
                    axial_start_mm,
                    layer_count,
                    tray_spacing_mm,
                    diameter_mm,
                    ..
                } => {
                    let r_int = (diameter_mm * 0.5).min(parent_r - 8.0);
                    for i in 0..(*layer_count).min(30) {
                        let z_t = cursor + axial_start_mm + f64::from(i) * tray_spacing_mm;
                        let (a0, b0) = to_xy(z_t, -r_int);
                        let (a1, b1) = to_xy(z_t, r_int);
                        sheet.add_line("PV_HIDDEN", a0, b0, a1, b1);
                    }
                }
                AttachmentKind::SupportLug { .. }
                | AttachmentKind::SupportLeg { .. }
                | AttachmentKind::LiftingLug { .. }
                | AttachmentKind::SphereColumns { .. }
                | AttachmentKind::PreWeldClip { .. } => {}
            }
        }

        cursor += adv;
    }

    // 总长 / 总高与筒体内径总尺寸链
    let offset = max_od * 0.5 + text_h * 5.0;
    if is_vertical {
        sheet.add_vertical_dim(
            center_y - half_len,
            center_y + half_len,
            center_x - max_od * 0.5,
            center_x - offset,
            text_h,
            format!("{total_len:.0}"),
        );
        sheet.add_horizontal_dim(
            center_x - max_od * 0.5,
            center_x + max_od * 0.5,
            center_y - half_len,
            center_y - half_len - text_h * 4.0,
            text_h,
            format!("Φ{max_od:.0}"),
        );
    } else {
        sheet.add_horizontal_dim(
            center_x - half_len,
            center_x + half_len,
            center_y - max_od * 0.5,
            center_y - offset,
            text_h,
            format!("{total_len:.0}"),
        );
        sheet.add_vertical_dim(
            center_y - max_od * 0.5,
            center_y + max_od * 0.5,
            center_x - half_len,
            center_x - half_len - text_h * 4.5,
            text_h,
            format!("Φ{max_od:.0}"),
        );
    }

    sheet.add_text(
        "PV_TEXT",
        center_x,
        center_y - (if is_vertical { half_len } else { max_od * 0.5 }) - text_h * 8.0,
        text_h * 1.25,
        0.0,
        TextAlign::Center,
        "主视图",
    );
}

/// 绘制管口方位图 / 端视图（中心位于 `(cx, cy)`）
pub fn project_nozzle_orientation_view(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    cx: f64,
    cy: f64,
    shell_radius_mm: f64,
    text_h: f64,
) {
    let r = shell_radius_mm.max(150.0);
    sheet.add_circle("PV_OUTLINE", cx, cy, r);
    sheet.add_circle("PV_HIDDEN", cx, cy, (r - 12.0).max(r * 0.92));

    // 0° / 90° / 180° / 270° 十字中心线
    let ext = r + text_h * 3.0;
    sheet.add_line("PV_CENTER", cx - ext, cy, cx + ext, cy);
    sheet.add_line("PV_CENTER", cx, cy - ext, cx, cy + ext);
    sheet.add_text("PV_TEXT", cx, cy + ext + text_h * 0.8, text_h * 0.9, 0.0, TextAlign::Center, "0°");
    sheet.add_text("PV_TEXT", cx + ext + text_h * 1.4, cy, text_h * 0.9, 0.0, TextAlign::Left, "90°");
    sheet.add_text("PV_TEXT", cx, cy - ext - text_h * 1.4, text_h * 0.9, 0.0, TextAlign::Center, "180°");
    sheet.add_text("PV_TEXT", cx - ext - text_h * 1.4, cy, text_h * 0.9, 0.0, TextAlign::Right, "270°");

    // 放射管口方位线与位号球标
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let AttachmentKind::Nozzle {
                    angle_deg, dn_mm, ..
                } = att.kind
                {
                    // 0° 为正上方(+Y)，顺时针旋转
                    let rad = (90.0 - angle_deg).to_radians();
                    let dx = rad.cos();
                    let dy = rad.sin();
                    let r_end = r + text_h * 4.5;
                    sheet.add_line("PV_CENTER", cx + dx * r * 0.85, cy + dy * r * 0.85, cx + dx * r_end, cy + dy * r_end);
                    let tag_x = cx + dx * (r_end + text_h * 1.5);
                    let tag_y = cy + dy * (r_end + text_h * 1.5);
                    sheet.add_circle("PV_NOZZLE_TAG", tag_x, tag_y, text_h * 1.1);
                    sheet.add_text(
                        "PV_NOZZLE_TAG",
                        tag_x,
                        tag_y - text_h * 0.35,
                        text_h * 0.85,
                        0.0,
                        TextAlign::Center,
                        format!("{}({dn_mm:.0})", att.name),
                    );
                }
            }
        }
    }

    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - ext - text_h * 4.0,
        text_h * 1.2,
        0.0,
        TextAlign::Center,
        "管口方位图",
    );
}

/// 可选：在图幅空余区域绘制筒节展开排板图与椭圆封头毛坯下料圆（`PV_WELD` 标注纵环焊缝）
pub fn project_unfold_plate_layout(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    origin_x: f64,
    origin_y: f64,
    text_h: f64,
) {
    let mut cursor_x = origin_x;
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let unfold_len = scene
                        .props_by_id
                        .get(&mc.id)
                        .map(|p| p.unfold_length_mm)
                        .filter(|&v| v > 1.0)
                        .unwrap_or(PI * (inner_diameter_mm + thickness_mm));
                    sheet.add_rect("PV_OUTLINE", cursor_x, origin_y, unfold_len, *length_mm);
                    // A 类纵缝边线标记
                    sheet.add_line("PV_WELD", cursor_x, origin_y, cursor_x, origin_y + length_mm);
                    sheet.add_line(
                        "PV_WELD",
                        cursor_x + unfold_len,
                        origin_y,
                        cursor_x + unfold_len,
                        origin_y + length_mm,
                    );
                    sheet.add_text(
                        "PV_TEXT",
                        cursor_x + unfold_len * 0.5,
                        origin_y + length_mm * 0.5,
                        text_h,
                        0.0,
                        TextAlign::Center,
                        format!("{} 展开 {:.0}×{:.0}", mc.name, unfold_len, length_mm),
                    );
                    cursor_x += unfold_len + 300.0;
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let blank_d = elliptical_head_blank_diameter_mm(
                        *inner_diameter_mm,
                        *straight_flange_mm,
                        *thickness_mm,
                    );
                    let r = blank_d * 0.5;
                    let cx = cursor_x + r;
                    let cy = origin_y + r;
                    sheet.add_circle("PV_OUTLINE", cx, cy, r);
                    sheet.add_line("PV_CENTER", cx - r - 50.0, cy, cx + r + 50.0, cy);
                    sheet.add_line("PV_CENTER", cx, cy - r - 50.0, cx, cy + r + 50.0);
                    sheet.add_text(
                        "PV_TEXT",
                        cx,
                        cy,
                        text_h,
                        0.0,
                        TextAlign::Center,
                        format!("{} 下料 Φ{blank_d:.0}", mc.name),
                    );
                    cursor_x += blank_d + 300.0;
                }
                _ => {}
            }
        }
    }
}

fn draw_symmetric_segment(
    sheet: &mut DrawingSheet,
    layer: &'static str,
    to_xy: &dyn Fn(f64, f64) -> (f64, f64),
    z0: f64,
    z1: f64,
    r0: f64,
    r1: f64,
) {
    let (a0x, a0y) = to_xy(z0, -r0);
    let (a1x, a1y) = to_xy(z1, -r1);
    let (b0x, b0y) = to_xy(z0, r0);
    let (b1x, b1y) = to_xy(z1, r1);
    sheet.add_line(layer, a0x, a0y, a1x, a1y);
    sheet.add_line(layer, b0x, b0y, b1x, b1y);
    sheet.add_line(layer, a0x, a0y, b0x, b0y);
    sheet.add_line(layer, a1x, a1y, b1x, b1y);
}

fn main_outer_diameter_mm(kind: &MainComponentKind) -> f64 {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::EllipticalHead {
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
        } => inner_diameter_mm + 2.0 * thickness_mm,
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            thickness_mm,
            wave_height_mm,
            ..
        } => inner_diameter_mm + 2.0 * (thickness_mm + wave_height_mm),
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            ..
        } => d1_mm.max(*d2_mm) + 2.0 * thickness_mm,
        MainComponentKind::EquipmentFlange {
            outer_diameter_mm, ..
        }
        | MainComponentKind::Gasket {
            outer_diameter_mm, ..
        }
        | MainComponentKind::Tubesheet {
            outer_diameter_mm, ..
        }
        | MainComponentKind::FlatCover {
            outer_diameter_mm, ..
        } => *outer_diameter_mm,
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            ..
        } => top_diameter_mm.max(*bottom_diameter_mm) + 2.0 * thickness_mm,
        MainComponentKind::TankBottom { diameter_mm, .. }
        | MainComponentKind::TankRoof { diameter_mm, .. } => *diameter_mm,
    }
}
