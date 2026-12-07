//! 制造图构件下料数据采集与封头/锥壳/管板/条料排板绘制

use super::{
    CollectedFabricationItems, ConeBlankItem, HeadBlankItem, RingBlankItem, ShellUnfoldCourse,
    StripBlankItem, TubesheetBlankItem, UnfoldOpening, calc_stiffening_ring_intermittent_weld,
};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_geom::formulas::elliptical_head_blank_diameter_mm;
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, MainComponent, MainComponentKind, PvDocument};
use std::f64::consts::PI;

/// 条件图文本便捷入口（层固定 `PV_TEXT`、旋转 0，收拢 9 参调用样板）
fn put_text(sheet: &mut DrawingSheet, x: f64, y: f64, h: f64, s: impl Into<String>) {
    sheet.add_text("PV_TEXT", x, y, h, 0.0, TextAlign::Center, s);
}

pub(super) fn collect_fabrication_items(
    doc: &PvDocument,
    scene: &EvaluatedScene,
) -> CollectedFabricationItems {
    let mut courses = Vec::new();
    let mut heads = Vec::new();
    let mut rings = Vec::new();
    let mut cones = Vec::new();
    let mut tubesheets = Vec::new();
    let mut strips = Vec::new();
    let mut all_openings = Vec::new();

    for ap in &doc.assemblies {
        let mut chain_cursor = 0.0_f64;
        for (idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested = pv_model::is_skirt_nested_bottom_head(prev, mc);
            let adv = mc.kind.axial_advance_mm();
            let elev_start = if nested {
                chain_cursor - adv
            } else {
                chain_cursor
            };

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
                    let openings = collect_course_openings(
                        mc,
                        *inner_diameter_mm,
                        *thickness_mm,
                        unfold_len,
                        elev_start,
                    );
                    all_openings.extend(openings.clone());

                    // 采集筒节上的抗风圈 / 加强环 / 螺旋抗风板下料
                    for att in &mc.attachments {
                        match &att.kind {
                            AttachmentKind::StiffeningRing {
                                height_mm,
                                thickness_mm: ring_t,
                                section,
                                ..
                            } => {
                                let (ring_id, ring_od) = if section.on_inside {
                                    (
                                        (inner_diameter_mm - 2.0 * height_mm).max(50.0),
                                        *inner_diameter_mm,
                                    )
                                } else {
                                    let shell_od = inner_diameter_mm + 2.0 * thickness_mm;
                                    (shell_od, shell_od + 2.0 * height_mm)
                                };
                                let contact_dia = if section.on_inside { ring_od } else { ring_id };
                                let weld_spec = calc_stiffening_ring_intermittent_weld(
                                    contact_dia,
                                    *thickness_mm,
                                    section.on_inside,
                                );
                                rings.push(RingBlankItem {
                                    name: att.name.clone(),
                                    material: att.material.clone(),
                                    inner_diameter_mm: ring_id,
                                    outer_diameter_mm: ring_od,
                                    thickness_mm: *ring_t,
                                    bolt_circle_mm: None,
                                    bolt_count: 0,
                                    intermittent_weld: Some(weld_spec),
                                });
                            }
                            AttachmentKind::HelicalStrake {
                                height_mm,
                                pitch_mm,
                                starts,
                                width_mm,
                                thickness_mm: strake_t,
                                ..
                            } => {
                                let turns = (*height_mm / (*pitch_mm).max(500.0)).max(0.25);
                                let r_shell = (inner_diameter_mm + 2.0 * thickness_mm) * 0.5;
                                let single_len = height_mm.hypot(turns * 2.0 * PI * r_shell);
                                strips.push(StripBlankItem {
                                    name: att.name.clone(),
                                    material: att.material.clone(),
                                    width_mm: *width_mm,
                                    thickness_mm: *strake_t,
                                    length_mm: single_len,
                                    count: (*starts).max(1),
                                    process_note: "数控下料→螺旋煨弯→双面角焊".to_string(),
                                });
                            }
                            _ => {}
                        }
                    }

                    courses.push(ShellUnfoldCourse {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        inner_diameter_mm: *inner_diameter_mm,
                        thickness_mm: *thickness_mm,
                        length_mm: *length_mm,
                        unfold_length_mm: unfold_len,
                        elev_start_mm: elev_start,
                        openings,
                    });
                }
                MainComponentKind::Skirt {
                    bottom_diameter_mm,
                    thickness_mm,
                    height_mm,
                    base_ring_od_mm,
                    base_ring_thickness_mm,
                    anchor_bolt_count,
                    anchor_bolt_circle_mm,
                    ..
                } => {
                    let unfold_len = PI * (bottom_diameter_mm + thickness_mm);
                    let mut openings = collect_course_openings(
                        mc,
                        *bottom_diameter_mm,
                        *thickness_mm,
                        unfold_len,
                        elev_start,
                    );
                    // 检查紧随裙座的套入下封头是否有穿裙座底排液弯管（如 N3）
                    if let Some(next_mc) = ap.main_chain.get(idx + 1)
                        && pv_model::is_skirt_nested_bottom_head(Some(mc), next_mc)
                    {
                        for att in &next_mc.attachments {
                            if let AttachmentKind::DrainAndVentSet {
                                dn_mm,
                                axial_offset_mm,
                                angle_deg,
                                has_siphon_or_elbow: true,
                                ..
                            } = att.kind
                            {
                                let drop_h = if axial_offset_mm > 80.0 {
                                    axial_offset_mm.clamp(180.0, 950.0)
                                } else {
                                    380.0
                                };
                                let head_bottom_z =
                                    (*height_mm - next_mc.kind.axial_advance_mm()).max(0.0);
                                let hole_z = (head_bottom_z - drop_h).max(200.0);
                                let ang = angle_deg.rem_euclid(360.0);
                                let arc_s = unfold_len * (ang / 360.0);
                                let sleeve_dia = dn_mm + 58.0;
                                openings.push(UnfoldOpening {
                                    tag: format!("{}(穿裙套管)", att.name),
                                    parent_name: mc.name.clone(),
                                    hole_dia_mm: sleeve_dia,
                                    angle_deg: ang,
                                    arc_s_mm: arc_s,
                                    local_z_mm: hole_z,
                                    global_el_mm: elev_start + hole_z,
                                    has_repad: true,
                                    note: "SH/T3096 穿裙座加强套管".to_string(),
                                });
                            }
                        }
                    }
                    all_openings.extend(openings.clone());

                    if *base_ring_od_mm > bottom_diameter_mm + 2.0 * thickness_mm
                        && *base_ring_thickness_mm > 0.0
                    {
                        let radial_out =
                            (base_ring_od_mm - (bottom_diameter_mm + 2.0 * thickness_mm)) * 0.5;
                        let inner_d = (bottom_diameter_mm - 2.0 * radial_out.clamp(40.0, 140.0))
                            .max(bottom_diameter_mm * 0.84);
                        rings.push(RingBlankItem {
                            name: format!("{}-基础环", mc.name),
                            material: mc.material.clone(),
                            inner_diameter_mm: inner_d,
                            outer_diameter_mm: *base_ring_od_mm,
                            thickness_mm: *base_ring_thickness_mm,
                            bolt_circle_mm: (*anchor_bolt_count > 0)
                                .then_some(*anchor_bolt_circle_mm),
                            bolt_count: *anchor_bolt_count,
                            intermittent_weld: None,
                        });
                    }

                    courses.push(ShellUnfoldCourse {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        inner_diameter_mm: *bottom_diameter_mm,
                        thickness_mm: *thickness_mm,
                        length_mm: *height_mm,
                        unfold_length_mm: unfold_len,
                        elev_start_mm: elev_start,
                        openings,
                    });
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
                    heads.push(HeadBlankItem {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        thickness_mm: *thickness_mm,
                        blank_diameter_mm: blank_d,
                    });
                }
                MainComponentKind::SphericalDishedHead {
                    head_kind,
                    inner_diameter_mm,
                    thickness_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let dome_h = pv_model::spherical_head_dome_height_mm(
                        *head_kind,
                        *inner_diameter_mm,
                        *crown_radius_mm,
                        *knuckle_radius_mm,
                    );
                    let r_in = inner_diameter_mm * 0.5;
                    let blank_d = 2.0 * (r_in * r_in + dome_h * dome_h).sqrt()
                        + 2.0 * straight_flange_mm
                        + thickness_mm;
                    heads.push(HeadBlankItem {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        thickness_mm: *thickness_mm,
                        blank_diameter_mm: blank_d,
                    });
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let r_sm = 0.5 * (d1_mm.min(*d2_mm) + thickness_mm);
                    let r_lg = 0.5 * (d1_mm.max(*d2_mm) + thickness_mm);
                    let dr = (r_lg - r_sm).abs();
                    let slant = length_mm.hypot(dr);
                    if dr > 10.0 && slant > 10.0 {
                        let r_out = slant * r_lg / dr;
                        let r_in = (r_out - slant).max(10.0);
                        let sweep_deg = ((360.0 * r_lg) / r_out).clamp(15.0, 350.0);
                        let half_rad = (sweep_deg * 0.5).to_radians();
                        let chord_span = (2.0 * r_out * half_rad.sin()).clamp(900.0, 4200.0);
                        cones.push(ConeBlankItem {
                            name: mc.name.clone(),
                            material: mc.material.clone(),
                            thickness_mm: *thickness_mm,
                            r_in_mm: r_in,
                            r_out_mm: r_out,
                            sweep_deg,
                            chord_span_mm: chord_span,
                        });
                    }
                }
                MainComponentKind::Tubesheet {
                    outer_diameter_mm,
                    thickness_mm,
                    tube_od_mm,
                    tube_pitch_mm,
                    hole_count,
                } => {
                    // 孔位与孔径统一取共享孔表（与内核布管 / 部件图全链路同源）
                    let ts_table = doc.first_tube_hole_table();
                    tubesheets.push(TubesheetBlankItem {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        outer_diameter_mm: *outer_diameter_mm,
                        thickness_mm: *thickness_mm,
                        tube_od_mm: *tube_od_mm,
                        tube_pitch_mm: *tube_pitch_mm,
                        hole_count: *hole_count,
                        hole_table: ts_table.map(|t| (t.drilled_points(), t.drilled_dia_mm)),
                    });
                }
                _ => {}
            }

            if !nested {
                chain_cursor += adv;
            }
        }
    }

    CollectedFabricationItems {
        courses,
        heads,
        rings,
        cones,
        tubesheets,
        strips,
        all_openings,
    }
}

pub(super) fn draw_cone_sector_blank(
    sheet: &mut DrawingSheet,
    cb: &ConeBlankItem,
    bx: f64,
    base_y: f64,
    text_h: f64,
) {
    let max_r = 2200.0_f64;
    let k = if cb.r_out_mm > max_r {
        max_r / cb.r_out_mm
    } else {
        1.0
    };
    let ro = cb.r_out_mm * k;
    let ri = cb.r_in_mm * k;
    let half = cb.sweep_deg * 0.5;
    let a0 = 90.0 - half;
    let a1 = 90.0 + half;
    let cx = bx + cb.chord_span_mm * 0.5;
    let cy = base_y + (ro - ri).max(400.0) * 0.3;

    sheet.add_arc("PV_OUTLINE", cx, cy, ro, a0, a1);
    sheet.add_arc("PV_OUTLINE", cx, cy, ri, a0, a1);
    for deg in [a0, a1] {
        let rad = deg.to_radians();
        sheet.add_line(
            "PV_OUTLINE",
            cx + ri * rad.cos(),
            cy + ri * rad.sin(),
            cx + ro * rad.cos(),
            cy + ro * rad.sin(),
        );
    }
    let mid_y = cy + 0.5 * (ri + ro);
    let t1 = format!("{} 锥壳扇形下料", cb.name);
    put_text(sheet, cx, mid_y + text_h * 0.5, text_h * 0.82, t1);
    let t2 = format!(
        "R={:.0}/r={:.0} θ={:.1}° δ={:.0} {}",
        cb.r_out_mm, cb.r_in_mm, cb.sweep_deg, cb.thickness_mm, cb.material
    );
    put_text(sheet, cx, mid_y - text_h * 1.0, text_h * 0.72, t2);
}

pub(super) fn draw_tubesheet_layout_blank(
    sheet: &mut DrawingSheet,
    tb: &TubesheetBlankItem,
    bx: f64,
    base_y: f64,
    text_h: f64,
) {
    let ro = tb.outer_diameter_mm * 0.5;
    let dl_r = (ro - 55.0).max(ro * 0.78);
    let cx = bx + ro;
    let cy = base_y + ro;
    sheet.add_circle("PV_OUTLINE", cx, cy, ro);
    sheet.add_circle("PV_CENTER", cx, cy, dl_r);
    sheet.add_line("PV_CENTER", cx - ro - 80.0, cy, cx + ro + 80.0, cy);
    sheet.add_line("PV_CENTER", cx, cy - ro - 80.0, cx, cy + ro + 80.0);

    // 管孔：优先按共享孔表全量绘制（与内核布管 / 部件图同源，无 96 孔截断）；
    // 无管束附件时退回 30° 正三角示意网格
    if let Some((points, drilled_dia)) = tb
        .hole_table
        .as_ref()
        .filter(|(points, _)| !points.is_empty())
    {
        let hole_r = (drilled_dia * 0.5).max(2.0);
        for &(hx, hy) in points {
            sheet.add_circle("PV_HIDDEN", cx + hx, cy + hy, hole_r);
        }
    } else {
        let pitch = tb.tube_pitch_mm.max(16.0);
        let hole_r = (tb.tube_od_mm * 0.5).clamp(4.0, pitch * 0.42);
        let row_dy = pitch * 0.866_025_4;
        let max_rows = ((dl_r / row_dy).floor() as i32).min(12);
        let mut drawn = 0_usize;
        'holes: for ry_idx in -max_rows..=max_rows {
            let y = (ry_idx as f64) * row_dy;
            let x_off = if ry_idx.rem_euclid(2) != 0 {
                pitch * 0.5
            } else {
                0.0
            };
            let max_cols = ((dl_r / pitch).floor() as i32).min(12);
            for rx_idx in -max_cols..=max_cols {
                let x = (rx_idx as f64) * pitch + x_off;
                if x.hypot(y) + hole_r <= dl_r {
                    sheet.add_circle("PV_HIDDEN", cx + x, cy + y, hole_r);
                    drawn += 1;
                    if drawn >= 96 {
                        break 'holes;
                    }
                }
            }
        }
    }

    let t1 = format!(
        "{} 管板布管下料 Φ{:.0}×δ{:.0}",
        tb.name, tb.outer_diameter_mm, tb.thickness_mm
    );
    put_text(sheet, cx, cy - ro - text_h * 1.8, text_h * 0.82, t1);
    let (drilled_lbl, hole_total) = tb
        .hole_table
        .as_ref()
        .map_or((tb.tube_od_mm, tb.hole_count), |(pts, dia)| {
            (*dia, pts.len() as u32)
        });
    let t2 = format!(
        "管孔Φ{drilled_lbl:.1} 管距{:.0} 共{hole_total}孔 {}",
        tb.tube_pitch_mm, tb.material
    );
    put_text(sheet, cx, cy - ro - text_h * 3.4, text_h * 0.72, t2);
}

pub(super) fn draw_strip_blank(
    sheet: &mut DrawingSheet,
    sb: &StripBlankItem,
    bx: f64,
    by: f64,
    text_h: f64,
    scale: f64,
) {
    let w = (800.0 * scale).clamp(400.0, 1600.0);
    let h = (sb.width_mm * 2.0).clamp(200.0, 600.0);
    let cx = bx + w * 0.5;
    let cy = by + h * 0.5;

    sheet.add_line("PV_OUTLINE", bx, by, bx + w, by);
    sheet.add_line("PV_OUTLINE", bx + w, by, bx + w, by + h);
    sheet.add_line("PV_OUTLINE", bx + w, by + h, bx, by + h);
    sheet.add_line("PV_OUTLINE", bx, by + h, bx, by);

    put_text(sheet, cx, cy + text_h * 0.4, text_h * 0.82, &sb.name);
    let lbl = format!(
        "{}条 {:.0}×{:.0} L={:.0}mm {} ({})",
        sb.count, sb.width_mm, sb.thickness_mm, sb.length_mm, sb.material, sb.process_note
    );
    put_text(sheet, cx, cy - text_h * 1.1, text_h * 0.76, lbl);
}

pub(super) fn collect_course_openings(
    mc: &MainComponent,
    inner_diameter_mm: f64,
    _thickness_mm: f64,
    unfold_len: f64,
    elev_start_mm: f64,
) -> Vec<UnfoldOpening> {
    let mut out = Vec::new();
    for att in &mc.attachments {
        match att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                wall_thickness_mm,
                axial_offset_mm,
                angle_deg,
                has_repad,
                pn_mpa,
                ..
            } => {
                let hole_d = dn_mm + 2.0 * wall_thickness_mm;
                let ang = angle_deg.rem_euclid(360.0);
                let ratio = dn_mm / inner_diameter_mm.max(1.0);
                let note = if ratio > 0.5 {
                    format!("马鞍大开孔 d/Di={ratio:.2}")
                } else if pn_mpa <= 0.0 {
                    "无焊法兰套管".to_string()
                } else if has_repad {
                    "带补强圈".to_string()
                } else {
                    "常规开孔".to_string()
                };
                out.push(UnfoldOpening {
                    tag: att.name.clone(),
                    parent_name: mc.name.clone(),
                    hole_dia_mm: hole_d,
                    angle_deg: ang,
                    arc_s_mm: unfold_len * (ang / 360.0),
                    local_z_mm: axial_offset_mm,
                    global_el_mm: elev_start_mm + axial_offset_mm,
                    has_repad,
                    note,
                });
            }
            AttachmentKind::Handhole {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            }
            | AttachmentKind::SightGlass {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            }
            | AttachmentKind::SafetyReliefDevice {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            }
            | AttachmentKind::BreatherAndArrestor {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            }
            | AttachmentKind::DrainAndVentSet {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let ang = angle_deg.rem_euclid(360.0);
                out.push(UnfoldOpening {
                    tag: att.name.clone(),
                    parent_name: mc.name.clone(),
                    hole_dia_mm: dn_mm + 16.0,
                    angle_deg: ang,
                    arc_s_mm: unfold_len * (ang / 360.0),
                    local_z_mm: axial_offset_mm,
                    global_el_mm: elev_start_mm + axial_offset_mm,
                    has_repad: false,
                    note: att.kind.type_label().to_string(),
                });
            }
            AttachmentKind::LevelGauge {
                dn_mm,
                center_distance_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let ang = angle_deg.rem_euclid(360.0);
                for (suffix, z_loc) in [
                    ("下口", axial_offset_mm),
                    ("上口", axial_offset_mm + center_distance_mm),
                ] {
                    out.push(UnfoldOpening {
                        tag: format!("{}-{suffix}", att.name),
                        parent_name: mc.name.clone(),
                        hole_dia_mm: dn_mm + 12.0,
                        angle_deg: ang,
                        arc_s_mm: unfold_len * (ang / 360.0),
                        local_z_mm: z_loc,
                        global_el_mm: elev_start_mm + z_loc,
                        has_repad: false,
                        note: "液位计引出".to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    out
}
