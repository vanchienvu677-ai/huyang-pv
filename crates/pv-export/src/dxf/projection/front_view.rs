//! GB/T 14692 主视图单装配点解析正交投影

use super::{
    BreakViewPlan, NozzleFrontMode, cone_local_outer_radius, draw_symmetric_segment,
    front_view_side_sign, is_axial_head_mount, lookup_bom_item_no, main_outer_diameter_mm,
    nozzle_front_mode, platform_visible_sides, resolve_balloon_positions,
};
use crate::dto::ExportBomTable;
use crate::dxf::details::{WeldingDetailKind, roman_detail_index, select_welding_details_for_doc};
use crate::dxf::layout::NativeDimensionSpec;
use crate::dxf::layout::symbols::{draw_elevation_symbol, draw_roughness_symbol};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{BalloonOrder, DimAndBalloonStyle};
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, Orientation, PvDocument};
use std::f64::consts::PI;

#[allow(clippy::too_many_arguments)]
pub(super) fn project_assembly_front_view(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    bom: &ExportBomTable,
    ap: &pv_model::AssemblyPoint,
    center_x: f64,
    center_y: f64,
    is_primary: bool,
    text_h: f64,
    plan: Option<&BreakViewPlan>,
    native_dims: &mut Vec<NativeDimensionSpec>,
    dim_style: &DimAndBalloonStyle,
) {
    let is_vertical = matches!(ap.orientation, Orientation::Vertical);
    let total_len: f64 = ap
        .main_chain
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            if pv_model::is_skirt_nested_bottom_head(prev, m) {
                0.0
            } else {
                m.kind.axial_advance_mm()
            }
        })
        .sum();
    // 断开画法：图面绘制长按断开映射缩短，标注文本仍写真实总长（HG/T 20580）
    let drawn_len = plan.map_or(total_len, |p| p.total_drawn_len(total_len));
    let half_len = drawn_len * 0.5;
    let has_lining = doc.lining.kind != LiningKind::None && doc.lining.thickness_mm > 0.0;

    // 真实轴向坐标 → 图面轴向坐标（无断开时恒等）
    let map_z = |z: f64| -> f64 {
        match plan {
            Some(p) => p.axial(z),
            None => z,
        }
    };

    // 局部 (axial_z, radial_r) -> 图纸 (x, y)
    let to_xy = |z: f64, r: f64| -> (f64, f64) {
        if is_vertical {
            (center_x + r, center_y - half_len + map_z(z))
        } else {
            (center_x - half_len + map_z(z), center_y + r)
        }
    };

    // 主中心轴线（超出两端各 120mm）
    let (ax0, ay0) = to_xy(-120.0, 0.0);
    let (ax1, ay1) = to_xy(total_len + 120.0, 0.0);
    sheet.add_line("PV_CENTER", ax0, ay0, ax1, ay1);

    let mut chain_cursor = 0.0_f64;
    let mut max_od = 0.0_f64;
    let mut course_spans: Vec<(f64, f64)> = Vec::new();
    let mut saddle_zs: Vec<f64> = Vec::new();
    let mut nozzle_elevs: Vec<(f64, String)> = Vec::new();
    let mut part_balloons: Vec<(f64, f64, u32)> = Vec::new();

    for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
        let prev = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
        let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev, mc);
        let adv = mc.kind.axial_advance_mm();
        let cursor = if nested_in_skirt {
            chain_cursor - adv
        } else {
            chain_cursor
        };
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
                draw_symmetric_segment(
                    sheet,
                    "PV_OUTLINE",
                    &to_xy,
                    cursor,
                    cursor + length_mm,
                    ro,
                    ro,
                );
                draw_symmetric_segment(
                    sheet,
                    "PV_HIDDEN",
                    &to_xy,
                    cursor,
                    cursor + length_mm,
                    ri,
                    ri,
                );
                if has_lining {
                    let rl = (ri - doc.lining.thickness_mm).max(ri * 0.9);
                    draw_symmetric_segment(
                        sheet,
                        "PV_LINING",
                        &to_xy,
                        cursor,
                        cursor + length_mm,
                        rl,
                        rl,
                    );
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
                // 折边锥壳半顶角原生标注（外轮廓斜线与轴线夹角，评审 P2-6：Angular 分支此前无产出点）
                if is_primary {
                    let r1o = r1i + thickness_mm;
                    let r2o = r2i + thickness_mm;
                    let d_r = r1o - r2o;
                    if d_r.abs() > 1.0 && *length_mm > 1.0 {
                        // 外轮廓斜线与轴线的交点（虚拟锥顶）：r(t)=r1o+t·(r2o−r1o)=0
                        let t_apex = r1o / d_r;
                        let (vx, vy) = to_xy(cursor + t_apex * length_mm, 0.0);
                        let (p1x, p1y) = to_xy(cursor, r1o);
                        let (ax, ay) = to_xy(cursor + length_mm, 0.0);
                        let (apx, apy) = to_xy(cursor + length_mm * 0.5, r1o * 0.42);
                        let half_angle_deg = (d_r.abs() / length_mm).atan().to_degrees();
                        native_dims.push(NativeDimensionSpec::Angular {
                            line1: [[vx, vy], [p1x, p1y]],
                            line2: [[vx, vy], [ax, ay]],
                            arc_point: [apx, apy],
                            text: format!("{half_angle_deg:.1}°"),
                        });
                    }
                }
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

                // SEC-07: 封头切线基准线 (T.L.) 显式点划线与文字标注
                let (tl0x, tl0y) = to_xy(map_z(sf), -ro - 45.0);
                let (tl1x, tl1y) = to_xy(map_z(sf), ro + 45.0);
                sheet.add_line("PV_CENTER", tl0x, tl0y, tl1x, tl1y);
                let (tlt_x, tlt_y) = to_xy(map_z(sf), ro + 55.0);
                sheet.add_text(
                    "PV_TEXT",
                    tlt_x,
                    tlt_y,
                    text_h * 0.72,
                    0.0,
                    TextAlign::Left,
                    "T.L.",
                );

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
                draw_symmetric_segment(
                    sheet,
                    "PV_OUTLINE",
                    &to_xy,
                    cursor,
                    cursor + height_mm,
                    ro,
                    ro,
                );
                draw_symmetric_segment(
                    sheet,
                    "PV_HIDDEN",
                    &to_xy,
                    cursor,
                    cursor + height_mm,
                    ri,
                    ri,
                );
            }
            MainComponentKind::Gasket { thickness_mm, .. } => {
                // E2：垫片径向扩大持久化后，2D 投影外径按扩径后有效值绘制
                let (_, eff_outer_mm) = mc
                    .kind
                    .gasket_effective_diameters_mm()
                    .unwrap_or((0.0, 0.0));
                let ro = eff_outer_mm * 0.5;
                draw_symmetric_segment(
                    sheet,
                    "PV_OUTLINE",
                    &to_xy,
                    cursor,
                    cursor + thickness_mm,
                    ro,
                    ro,
                );
            }
            MainComponentKind::Tubesheet {
                outer_diameter_mm,
                thickness_mm,
                ..
            }
            | MainComponentKind::FlatCover {
                outer_diameter_mm,
                thickness_mm,
            } => {
                let ro = outer_diameter_mm * 0.5;
                draw_symmetric_segment(
                    sheet,
                    "PV_OUTLINE",
                    &to_xy,
                    cursor,
                    cursor + thickness_mm,
                    ro,
                    ro,
                );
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
                // 圆形特征半径原生标注直出（评审 P2-6：Radius 分支此前无产出点）
                if is_primary {
                    native_dims.push(NativeDimensionSpec::Radius {
                        center: [cx, cy],
                        point: [cx + ro, cy],
                        text: format!("R{ro:.0}"),
                    });
                }
            }
            MainComponentKind::Skirt {
                top_diameter_mm,
                bottom_diameter_mm,
                thickness_mm,
                height_mm,
                base_ring_od_mm,
                base_ring_thickness_mm,
                anchor_bolt_count,
                ..
            } => {
                let r_bot = bottom_diameter_mm * 0.5 + thickness_mm;
                let r_top = top_diameter_mm * 0.5 + thickness_mm;
                draw_symmetric_segment(
                    sheet,
                    "PV_OUTLINE",
                    &to_xy,
                    cursor,
                    cursor + height_mm,
                    r_bot,
                    r_top,
                );
                // 基础环与地脚螺栓座正投影
                if *base_ring_od_mm > bottom_diameter_mm + 2.0 * thickness_mm
                    && *base_ring_thickness_mm > 0.0
                {
                    let r_br = base_ring_od_mm * 0.5;
                    draw_symmetric_segment(
                        sheet,
                        "PV_OUTLINE",
                        &to_xy,
                        cursor,
                        cursor + base_ring_thickness_mm,
                        r_br,
                        r_br,
                    );
                    if *anchor_bolt_count > 0 {
                        let chair_h = (base_ring_thickness_mm * 7.5).clamp(160.0, 280.0);
                        draw_symmetric_segment(
                            sheet,
                            "PV_OUTLINE",
                            &to_xy,
                            cursor + base_ring_thickness_mm,
                            cursor + base_ring_thickness_mm + chair_h,
                            r_br,
                            r_br,
                        );
                    }
                }
            }
            MainComponentKind::TankBottom {
                diameter_mm,
                plate_thickness_mm,
                ..
            } => {
                let ro = diameter_mm * 0.5;
                draw_symmetric_segment(
                    sheet,
                    "PV_OUTLINE",
                    &to_xy,
                    cursor,
                    cursor + plate_thickness_mm,
                    ro,
                    ro,
                );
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
                sheet.add_polyline(
                    "PV_OUTLINE",
                    vec![(p0x, p0y), (ptx, pty), (p1x, p1y)],
                    false,
                );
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
                let ri = inner_diameter_mm * 0.5;
                let ro = ri + thickness_mm;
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

                // 内壁虚线轮廓与切线 TL 标记
                let inner_dome_h = (dome_h - thickness_mm).max(dome_h * 0.85);
                let mut ipts = Vec::with_capacity(21);
                for i in 0..=20 {
                    let theta = PI - (i as f64 / 20.0) * PI;
                    ipts.push(to_xy(
                        map_z(sf + inner_dome_h * theta.sin()),
                        ri * theta.cos(),
                    ));
                }
                sheet.add_polyline("PV_HIDDEN", ipts, false);
                if sf > 0.5 {
                    let (tl0x, tl0y) = to_xy(map_z(sf), -ro - 30.0);
                    let (tl1x, tl1y) = to_xy(map_z(sf), ro + 30.0);
                    sheet.add_line("PV_CENTER", tl0x, tl0y, tl1x, tl1y);
                }
                if has_lining {
                    let rl = (ri - doc.lining.thickness_mm).max(ri * 0.9);
                    let dl = (inner_dome_h - doc.lining.thickness_mm).max(inner_dome_h * 0.85);
                    let mut lpts = Vec::with_capacity(19);
                    for i in 0..=16 {
                        let theta = PI - (i as f64 / 16.0) * PI;
                        lpts.push(to_xy(map_z(sf + dl * theta.sin()), rl * theta.cos()));
                    }
                    sheet.add_polyline("PV_LINING", lpts, false);
                }
            }
            MainComponentKind::ExpansionJoint {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
                wave_count,
                wave_height_mm,
                ..
            } => {
                let ri = inner_diameter_mm * 0.5;
                let ro = ri + thickness_mm;
                let r_peak = ro + wave_height_mm;
                let n = (*wave_count).clamp(1, 16);
                let end_stub = (length_mm * 0.16).min(120.0);
                let z_b0 = cursor + end_stub;
                let z_b1 = cursor + length_mm - end_stub;
                let pitch = ((z_b1 - z_b0).max(20.0)) / f64::from(n);

                // 左右两端短接管与内壁虚线
                draw_symmetric_segment(sheet, "PV_OUTLINE", &to_xy, cursor, z_b0, ro, ro);
                draw_symmetric_segment(
                    sheet,
                    "PV_OUTLINE",
                    &to_xy,
                    z_b1,
                    cursor + length_mm,
                    ro,
                    ro,
                );
                draw_symmetric_segment(
                    sheet,
                    "PV_HIDDEN",
                    &to_xy,
                    cursor,
                    cursor + length_mm,
                    ri,
                    ri,
                );

                // 上下两侧 U 形波纹轮廓多段线（GB/T 16749-2018）
                for side in [-1.0_f64, 1.0_f64] {
                    let mut wpts = Vec::with_capacity((n as usize) * 4 + 2);
                    wpts.push(to_xy(z_b0, side * ro));
                    for w in 0..n {
                        let zw0 = z_b0 + f64::from(w) * pitch;
                        wpts.push(to_xy(zw0 + pitch * 0.22, side * r_peak));
                        wpts.push(to_xy(zw0 + pitch * 0.78, side * r_peak));
                        wpts.push(to_xy(zw0 + pitch, side * ro));
                    }
                    sheet.add_polyline("PV_OUTLINE", wpts, false);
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
                    pn_mpa,
                    ..
                } => {
                    let r_pipe = dn_mm * 0.5 + wall_thickness_mm;
                    let local_r = cone_local_outer_radius(&mc.kind, *axial_offset_mm, parent_r);
                    if let Some(dir_z) = is_axial_head_mount(&mc.kind, *axial_offset_mm) {
                        // 封头/罐顶轴向中心接管：沿容器主轴向伸出，而非横甩至侧壁
                        let z_start = if dir_z > 0.0 { cursor + adv } else { cursor };
                        let stub = (*projection_mm).clamp(150.0, 900.0);
                        let z_end = z_start + dir_z * stub;
                        let (a0x, a0y) = to_xy(z_start, -r_pipe);
                        let (a1x, a1y) = to_xy(z_end, -r_pipe);
                        let (b0x, b0y) = to_xy(z_start, r_pipe);
                        let (b1x, b1y) = to_xy(z_end, r_pipe);
                        sheet.add_line("PV_OUTLINE", a0x, a0y, a1x, a1y);
                        sheet.add_line("PV_OUTLINE", b0x, b0y, b1x, b1y);
                        if *pn_mpa > 0.0 {
                            let flg_r = r_pipe * 1.45;
                            let (f0x, f0y) = to_xy(z_end, -flg_r);
                            let (f1x, f1y) = to_xy(z_end, flg_r);
                            sheet.add_line("PV_OUTLINE", f0x, f0y, f1x, f1y);
                        } else {
                            sheet.add_line("PV_OUTLINE", a1x, a1y, b1x, b1y);
                        }
                        let (tx, ty) = to_xy(z_end + dir_z * (text_h * 1.8), 0.0);
                        sheet.add_text(
                            "PV_NOZZLE_TAG",
                            tx,
                            ty,
                            text_h,
                            0.0,
                            TextAlign::Center,
                            &att.name,
                        );
                    } else {
                        let z_noz = cursor + axial_offset_mm;
                        nozzle_elevs.push((z_noz, att.name.clone()));
                        match nozzle_front_mode(is_vertical, *angle_deg) {
                            NozzleFrontMode::FrontFace | NozzleFrontMode::BackFace => {
                                let is_back = matches!(
                                    nozzle_front_mode(is_vertical, *angle_deg),
                                    NozzleFrontMode::BackFace
                                );
                                let layer = if is_back { "PV_HIDDEN" } else { "PV_OUTLINE" };
                                let (cx_n, cy_n) = to_xy(z_noz, 0.0);
                                sheet.add_circle(layer, cx_n, cy_n, r_pipe);
                                sheet.add_circle("PV_HIDDEN", cx_n, cy_n, (dn_mm * 0.5).max(8.0));
                                if *pn_mpa > 0.0 {
                                    sheet.add_circle(layer, cx_n, cy_n, r_pipe * 1.45);
                                }
                                let cr = r_pipe * 1.65;
                                sheet.add_line("PV_CENTER", cx_n - cr, cy_n, cx_n + cr, cy_n);
                                sheet.add_line("PV_CENTER", cx_n, cy_n - cr, cx_n, cy_n + cr);
                                let tag_lbl = if is_back {
                                    format!("{}(背)", att.name)
                                } else {
                                    att.name.clone()
                                };
                                sheet.add_text(
                                    "PV_NOZZLE_TAG",
                                    cx_n + cr * 0.75,
                                    cy_n + cr * 0.75,
                                    text_h * 0.9,
                                    0.0,
                                    TextAlign::Left,
                                    tag_lbl,
                                );
                            }
                            NozzleFrontMode::Side(sign) => {
                                let r0 = sign * local_r;
                                let r1 = sign * projection_mm.max(local_r + 120.0);
                                let (a0x, a0y) = to_xy(z_noz - r_pipe, r0);
                                let (a1x, a1y) = to_xy(z_noz - r_pipe, r1);
                                let (b0x, b0y) = to_xy(z_noz + r_pipe, r0);
                                let (b1x, b1y) = to_xy(z_noz + r_pipe, r1);
                                sheet.add_line("PV_OUTLINE", a0x, a0y, a1x, a1y);
                                sheet.add_line("PV_OUTLINE", b0x, b0y, b1x, b1y);
                                if *pn_mpa > 0.0 {
                                    let flg_r = r_pipe * 1.45;
                                    let (f0x, f0y) = to_xy(z_noz - flg_r, r1);
                                    let (f1x, f1y) = to_xy(z_noz + flg_r, r1);
                                    sheet.add_line("PV_OUTLINE", f0x, f0y, f1x, f1y);
                                } else {
                                    sheet.add_line("PV_OUTLINE", a1x, a1y, b1x, b1y);
                                }
                                let (c0x, c0y) = to_xy(z_noz, r0 * 0.9);
                                let (c1x, c1y) = to_xy(z_noz, r1 + sign * 40.0);
                                sheet.add_line("PV_CENTER", c0x, c0y, c1x, c1y);
                                if *has_repad {
                                    let (p0x, p0y) = to_xy(z_noz - r_pipe * 1.55, r0);
                                    let (p1x, p1y) = to_xy(z_noz + r_pipe * 1.55, r0);
                                    sheet.add_line("PV_HATCH", p0x, p0y, p1x, p1y);
                                    // SEC-16: 补强圈显式标注 M10×1 检漏信号孔
                                    let (mx, my) =
                                        to_xy(z_noz + r_pipe * 1.65, r0 + sign * (text_h * 0.65));
                                    sheet.add_text(
                                        "PV_TEXT",
                                        mx,
                                        my,
                                        text_h * 0.58,
                                        0.0,
                                        TextAlign::Left,
                                        "M10x1",
                                    );
                                }
                                let (tx, ty) = to_xy(z_noz, r1 + sign * (text_h * 1.6));
                                sheet.add_text(
                                    "PV_NOZZLE_TAG",
                                    tx,
                                    ty,
                                    text_h,
                                    0.0,
                                    TextAlign::Center,
                                    &att.name,
                                );
                            }
                        }
                    }
                }
                AttachmentKind::Saddle {
                    axial_offset_mm,
                    center_height_mm,
                    width_mm,
                    ..
                } => {
                    let z_s = cursor + axial_offset_mm;
                    saddle_zs.push(z_s);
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
                    section,
                } => {
                    let zr = cursor + axial_offset_mm;
                    let ht = (thickness_mm * 0.5).max(5.0);
                    let ro_ring = if section.on_inside {
                        (parent_r - height_mm).max(50.0)
                    } else {
                        parent_r + height_mm
                    };
                    for side in [-1.0_f64, 1.0_f64] {
                        let r0 = side * parent_r;
                        let r1 = side * ro_ring;
                        sheet.add_polyline(
                            "PV_OUTLINE",
                            vec![
                                to_xy(zr - ht, r0),
                                to_xy(zr - ht, r1),
                                to_xy(zr + ht, r1),
                                to_xy(zr + ht, r0),
                            ],
                            false,
                        );
                    }
                }
                AttachmentKind::Platform {
                    elevation_mm,
                    start_angle_deg,
                    sweep_angle_deg,
                    width_mm,
                    guardrail_height_mm,
                    is_horizontal_vessel,
                } => {
                    // P3：消费已序列化的平台细部配置（托架角度序列、绝热层间隙、顶平台内径、卧式包络、铺板型式与活载荷标注）
                    let plat_spec = doc.get_platform_spec(att.id);
                    let has_explicit_plat = doc
                        .meta
                        .extra_params
                        .contains_key(&format!("__plat.{}", att.id));
                    let insul_gap = if has_explicit_plat {
                        plat_spec.insulation_thickness_mm.clamp(0.0, 300.0)
                            + plat_spec.thermal_block_mm.clamp(0.0, 150.0)
                    } else {
                        0.0
                    };
                    if *is_horizontal_vessel && plat_spec.horiz_has_bounds {
                        let z_a = cursor
                            + plat_spec
                                .horiz_axial_start_mm
                                .min(plat_spec.horiz_axial_end_mm);
                        let z_b = cursor
                            + plat_spec
                                .horiz_axial_start_mm
                                .max(plat_spec.horiz_axial_end_mm)
                                .max(z_a - cursor + 400.0);
                        let y_deck = elevation_mm.max(parent_r + 40.0);
                        let (p0x, p0y) = to_xy(z_a, y_deck);
                        let (p1x, p1y) = to_xy(z_b, y_deck);
                        let (p2x, p2y) = to_xy(z_b, y_deck + guardrail_height_mm);
                        let (p3x, p3y) = to_xy(z_a, y_deck + guardrail_height_mm);
                        sheet.add_polyline(
                            "PV_OUTLINE",
                            vec![(p0x, p0y), (p1x, p1y), (p2x, p2y), (p3x, p3y)],
                            true,
                        );
                        let (m0x, m0y) = to_xy(z_a, y_deck + guardrail_height_mm * 0.52);
                        let (m1x, m1y) = to_xy(z_b, y_deck + guardrail_height_mm * 0.52);
                        sheet.add_line("PV_OUTLINE", m0x, m0y, m1x, m1y);
                        let (lx, ly) = to_xy(
                            0.5 * (z_a + z_b),
                            y_deck + guardrail_height_mm + text_h * 0.8,
                        );
                        sheet.add_text(
                            "PV_DIM",
                            lx,
                            ly,
                            text_h * 0.78,
                            0.0,
                            TextAlign::Center,
                            format!(
                                "{} · {} · 活载荷{:.0}kN/m²",
                                plat_spec.platform_kind.trim(),
                                plat_spec.deck_type.trim(),
                                plat_spec.load_kn_m2
                            ),
                        );
                    } else {
                        let z_p = cursor + elevation_mm;
                        let is_top_ring =
                            plat_spec.is_top_platform && plat_spec.top_inner_radius_mm > 50.0;
                        let r_inner = if is_top_ring {
                            plat_spec.top_inner_radius_mm
                        } else {
                            parent_r + insul_gap
                        };
                        let r_outer = r_inner + *width_mm;
                        let (draw_left, draw_right) =
                            platform_visible_sides(*start_angle_deg, *sweep_angle_deg);
                        let brk_span = (r_outer - parent_r).max(*width_mm);
                        let brk_drop = (brk_span * 0.72).clamp(420.0, 900.0);
                        for (visible, side) in [(draw_left, -1.0_f64), (draw_right, 1.0_f64)] {
                            if !visible {
                                continue;
                            }
                            let r_shell = side * parent_r;
                            let r0 = side * r_inner;
                            let r1 = side * r_outer;
                            let (a0x, a0y) = to_xy(z_p, r0);
                            let (a1x, a1y) = to_xy(z_p, r1);
                            let (a2x, a2y) = to_xy(z_p + guardrail_height_mm, r1);
                            let (a3x, a3y) = to_xy(z_p + guardrail_height_mm, r0);
                            sheet.add_polyline(
                                "PV_OUTLINE",
                                vec![(a0x, a0y), (a1x, a1y), (a2x, a2y), (a3x, a3y)],
                                is_top_ring,
                            );
                            let (m0x, m0y) = to_xy(z_p + guardrail_height_mm * 0.52, r0);
                            let (m1x, m1y) = to_xy(z_p + guardrail_height_mm * 0.52, r1);
                            sheet.add_line("PV_OUTLINE", m0x, m0y, m1x, m1y);
                            let (k0x, k0y) = to_xy(z_p + 100.0, r0);
                            let (k1x, k1y) = to_xy(z_p + 100.0, r1);
                            sheet.add_line("PV_OUTLINE", k0x, k0y, k1x, k1y);
                            if !is_top_ring {
                                let (b0x, b0y) = to_xy(z_p - brk_drop, r_shell);
                                sheet.add_line("PV_OUTLINE", b0x, b0y, a1x, a1y);
                            }
                        }
                        // 托架角度序列（参考同类化工 CAD 软件的托架角度参数）：主视图按方位角余弦投影绘制斜撑，
                        // 只绘可见侧（投影 x 与侧向一致），替代旧的单斜撑示意
                        let explicit_brk_degs: Vec<f64> = plat_spec
                            .bracket_angles
                            .split('*')
                            .filter_map(|t| t.trim().parse::<f64>().ok())
                            .collect();
                        if explicit_brk_degs.len() >= 2 {
                            for a in &explicit_brk_degs {
                                let c = a.to_radians().cos();
                                if c.abs() < 0.08 {
                                    continue;
                                }
                                let foot_r = parent_r * c;
                                let tip_r = r_outer * c;
                                let (fx, fy) = to_xy(z_p - brk_drop * 0.6, foot_r);
                                let (tx2, ty2) = to_xy(z_p, tip_r);
                                sheet.add_line("PV_HIDDEN", fx, fy, tx2, ty2);
                            }
                        }
                        let lbl_side = if draw_right { 1.0 } else { -1.0 };
                        let (tx, ty) = to_xy(
                            z_p + guardrail_height_mm + text_h * 0.6,
                            lbl_side * (0.5 * (r_inner + r_outer)),
                        );
                        sheet.add_text(
                            "PV_DIM",
                            tx,
                            ty,
                            text_h * 0.85,
                            0.0,
                            TextAlign::Center,
                            format!("EL{:.0}", z_p),
                        );
                        // 铺板型式与活载荷标注（HG/T 21543 平台表参数，弹窗可编辑）
                        let spec_note = format!(
                            "{} · {} · 活载荷{:.0}kN/m²",
                            plat_spec.platform_kind.trim(),
                            plat_spec.deck_type.trim(),
                            plat_spec.load_kn_m2
                        );
                        let (nx, ny) = to_xy(
                            z_p + guardrail_height_mm + text_h * 1.5,
                            lbl_side * (0.5 * (r_inner + r_outer)),
                        );
                        sheet.add_text(
                            "PV_DIM",
                            nx,
                            ny,
                            text_h * 0.7,
                            0.0,
                            TextAlign::Center,
                            spec_note,
                        );
                    }
                }
                AttachmentKind::Ladder {
                    start_elevation_mm,
                    end_elevation_mm,
                    width_mm,
                    is_spiral,
                    has_safety_cage,
                    ..
                } => {
                    let z0 = cursor + start_elevation_mm;
                    let z1 = cursor + end_elevation_mm;
                    // P3：消费已序列化的直梯细部配置（盘梯旋向/坡度、跨变径/卧式坐标、护笼开关与梯宽标注）
                    let lad_spec = doc.get_ladder_spec(att.id);
                    if *is_spiral {
                        // 螺旋盘梯立面斜向绕塔折线示意（旋向决定折线起始侧，坡度影响圈数）
                        let r_base = if lad_spec.start_shell_radius_mm > 50.0 {
                            lad_spec.start_shell_radius_mm + 180.0
                        } else {
                            parent_r + 180.0
                        };
                        let r_out = r_base + width_mm;
                        let height = (z1 - z0).abs().max(1.0);
                        let turns = if lad_spec.slope_or_span_hint > 10.0 {
                            let tan_s = lad_spec
                                .slope_or_span_hint
                                .clamp(15.0, 65.0)
                                .to_radians()
                                .tan()
                                .max(0.25);
                            let arc_len = height / tan_s;
                            let circ = (2.0 * PI * (r_base + width_mm * 0.5)).max(500.0);
                            ((arc_len / circ) * 2.0).ceil().clamp(1.0, 12.0) as usize
                        } else {
                            ((height / 3200.0).ceil() as usize).clamp(1, 6)
                        };
                        let first_side = if lad_spec.ccw_spiral {
                            1.0_f64
                        } else {
                            -1.0_f64
                        };
                        let mut pts = Vec::with_capacity(turns + 1);
                        for k in 0..=turns {
                            let t = k as f64 / turns as f64;
                            let z = z0 + (z1 - z0) * t;
                            let side = if k % 2 == 0 { first_side } else { -first_side };
                            pts.push(to_xy(z, side * r_out));
                        }
                        sheet.add_polyline("PV_HIDDEN", pts, false);
                    } else if lad_spec.is_horizontal_vessel {
                        // 卧式容器直梯：按 horiz_z_mm 轴向定位绘制立面梯段
                        let z_h = cursor + lad_spec.horiz_z_mm;
                        let y0 = (*start_elevation_mm).max(parent_r);
                        let y1 = (*end_elevation_mm).max(y0 + 300.0);
                        let (l0x, l0y) = to_xy(z_h - width_mm * 0.5, y0);
                        let (l1x, l1y) = to_xy(z_h - width_mm * 0.5, y1);
                        let (r0x, r0y) = to_xy(z_h + width_mm * 0.5, y0);
                        let (r1x, r1y) = to_xy(z_h + width_mm * 0.5, y1);
                        sheet.add_line("PV_HIDDEN", l0x, l0y, l1x, l1y);
                        sheet.add_line("PV_HIDDEN", r0x, r0y, r1x, r1y);
                    } else {
                        let r_start = if lad_spec.start_shell_radius_mm > 50.0 {
                            lad_spec.start_shell_radius_mm + width_mm * 0.5
                        } else {
                            parent_r + width_mm * 0.5
                        };
                        let r_end = if lad_spec.end_shell_radius_mm > 50.0 {
                            lad_spec.end_shell_radius_mm + width_mm * 0.5
                        } else {
                            r_start
                        };
                        let (l0x, l0y) = to_xy(z0, r_start);
                        let (l1x, l1y) = to_xy(z1, r_end);
                        sheet.add_line("PV_HIDDEN", l0x, l0y, l1x, l1y);
                        // 护笼（GB 4053 直梯 H>3m 配护笼）：沿梯身按约 1.5m 间距绘笼箍短线
                        if *has_safety_cage {
                            let cage_h = (z1 - z0).abs();
                            let hoops = ((cage_h / 1500.0).floor() as usize).clamp(1, 12);
                            for k in 1..=hoops {
                                let frac = (k as f64) / (hoops as f64 + 1.0);
                                let z_h = z0 + cage_h * frac;
                                let r_mid = r_start + (r_end - r_start) * frac;
                                let (h0x, h0y) = to_xy(z_h, r_mid - width_mm * 0.38);
                                let (h1x, h1y) = to_xy(z_h, r_mid + width_mm * 0.38);
                                sheet.add_line("PV_HIDDEN", h0x, h0y, h1x, h1y);
                            }
                        }
                    }
                    let cage_tag = if *has_safety_cage && !*is_spiral {
                        " 护笼"
                    } else {
                        ""
                    };
                    let (lbl_z, lbl_r) = if lad_spec.is_horizontal_vessel && !*is_spiral {
                        (cursor + lad_spec.horiz_z_mm, *end_elevation_mm + text_h)
                    } else {
                        (z1 + text_h * 0.8, parent_r + width_mm + text_h)
                    };
                    let (ltx, lty) = to_xy(lbl_z, lbl_r);
                    sheet.add_text(
                        "PV_DIM",
                        ltx,
                        lty,
                        text_h * 0.7,
                        0.0,
                        TextAlign::Left,
                        format!(
                            "{} W={:.0}{}",
                            if *is_spiral { "盘梯" } else { "直梯" },
                            width_mm,
                            cage_tag
                        ),
                    );
                }
                AttachmentKind::SightGlass {
                    dn_mm,
                    slot_length_mm,
                    projection_mm,
                    axial_offset_mm,
                    angle_deg,
                    ..
                } => {
                    let z_sg = cursor + axial_offset_mm;
                    let sign = front_view_side_sign(is_vertical, *angle_deg);
                    let half_span = if *slot_length_mm > 1.0 {
                        slot_length_mm * 0.5
                    } else {
                        (dn_mm * 0.5).max(30.0)
                    };
                    let r0 = sign * parent_r;
                    let r1 = sign * projection_mm.max(parent_r + 90.0);
                    let (a0x, a0y) = to_xy(z_sg - half_span, r0);
                    let (a1x, a1y) = to_xy(z_sg - half_span, r1);
                    let (b0x, b0y) = to_xy(z_sg + half_span, r0);
                    let (b1x, b1y) = to_xy(z_sg + half_span, r1);
                    sheet.add_line("PV_OUTLINE", a0x, a0y, a1x, a1y);
                    sheet.add_line("PV_OUTLINE", b0x, b0y, b1x, b1y);
                    // 视镜压盖法兰盘
                    let flg_span = half_span * 1.35;
                    let (f0x, f0y) = to_xy(z_sg - flg_span, r1);
                    let (f1x, f1y) = to_xy(z_sg + flg_span, r1);
                    sheet.add_line("PV_OUTLINE", f0x, f0y, f1x, f1y);
                    let (c0x, c0y) = to_xy(z_sg, r0 * 0.9);
                    let (c1x, c1y) = to_xy(z_sg, r1 + sign * 35.0);
                    sheet.add_line("PV_CENTER", c0x, c0y, c1x, c1y);
                    let (tx, ty) = to_xy(z_sg, r1 + sign * (text_h * 1.5));
                    sheet.add_text(
                        "PV_NOZZLE_TAG",
                        tx,
                        ty,
                        text_h * 0.9,
                        0.0,
                        TextAlign::Center,
                        format!("{}(DN{dn_mm:.0})", att.name),
                    );
                }
                AttachmentKind::TowerInternal {
                    internal_kind,
                    axial_start_mm,
                    layer_count,
                    tray_spacing_mm,
                    layer_thickness_mm,
                    diameter_mm,
                    tray_start_no,
                    tray_no_step,
                    support_ring_width_mm,
                    support_ring_thickness_mm,
                    downcomer_thickness_mm,
                    packing_material,
                    packing_bulk_density_kg_m3,
                } => {
                    let r_int = (diameter_mm * 0.5).min(parent_r - 8.0);
                    let ring_w = support_ring_width_mm.clamp(0.0, 150.0);
                    for i in 0..(*layer_count).min(30) {
                        let z_t = cursor + axial_start_mm + f64::from(i) * tray_spacing_mm;
                        let (a0, b0) = to_xy(z_t, -r_int);
                        let (a1, b1) = to_xy(z_t, r_int);
                        sheet.add_line("PV_HIDDEN", a0, b0, a1, b1);
                        if ring_w > 1.0 && *support_ring_thickness_mm > 0.5 && i > 0 {
                            let z_ring = z_t - support_ring_thickness_mm.clamp(4.0, 30.0);
                            for side in [-1.0_f64, 1.0_f64] {
                                let (r0x, r0y) = to_xy(z_ring, side * r_int);
                                let (r1x, r1y) = to_xy(z_ring, side * (r_int - ring_w));
                                sheet.add_line("PV_HIDDEN", r0x, r0y, r1x, r1y);
                            }
                        }
                        if *internal_kind == pv_model::TowerInternalKind::SieveTray {
                            // 「起始编号 + 编号增加值」口径（参考同类化工 CAD 软件）：塔盘图面编号标注于塔盘线外侧
                            let (nx, ny) = to_xy(z_t, r_int + 25.0);
                            sheet.add_text(
                                "PV_TEXT",
                                nx,
                                ny,
                                text_h * 0.7,
                                0.0,
                                TextAlign::Left,
                                format!(
                                    "#{}",
                                    pv_model::tray_number(*tray_start_no, *tray_no_step, i)
                                ),
                            );
                            if *downcomer_thickness_mm > 0.5 {
                                let side = if i % 2 == 0 { 1.0_f64 } else { -1.0_f64 };
                                let (d0x, d0y) = to_xy(z_t, side * r_int * 0.65);
                                let (d1x, d1y) =
                                    to_xy(z_t - tray_spacing_mm * 0.72, side * r_int * 0.65);
                                sheet.add_line("PV_HIDDEN", d0x, d0y, d1x, d1y);
                            }
                        }
                        if *layer_thickness_mm >= 40.0 {
                            let (c0, d0) = to_xy(z_t + layer_thickness_mm, -r_int);
                            let (c1, d1) = to_xy(z_t + layer_thickness_mm, r_int);
                            sheet.add_line("PV_HIDDEN", c0, d0, c1, d1);
                            // 填料/除沫器交叉对角示意线
                            sheet.add_line("PV_HATCH", a0, b0, c1, d1);
                            sheet.add_line("PV_HATCH", a1, b1, c0, d0);
                            if i == 0
                                && *internal_kind == pv_model::TowerInternalKind::StructuredPacking
                                && (!packing_material.trim().is_empty()
                                    || *packing_bulk_density_kg_m3 > 0.0)
                            {
                                let pack_note = if !packing_material.trim().is_empty()
                                    && *packing_bulk_density_kg_m3 > 0.0
                                {
                                    format!(
                                        "{}({:.0}kg/m³)",
                                        packing_material.trim(),
                                        packing_bulk_density_kg_m3
                                    )
                                } else if !packing_material.trim().is_empty() {
                                    packing_material.trim().to_string()
                                } else {
                                    format!("堆密度{packing_bulk_density_kg_m3:.0}kg/m³")
                                };
                                let (px, py) = to_xy(z_t + layer_thickness_mm * 0.5, r_int + 25.0);
                                sheet.add_text(
                                    "PV_TEXT",
                                    px,
                                    py,
                                    text_h * 0.68,
                                    0.0,
                                    TextAlign::Left,
                                    pack_note,
                                );
                            }
                        }
                    }
                }
                AttachmentKind::SupportLug {
                    axial_offset_mm, ..
                } => {
                    // NB/T 47065.3-2018 对称耳式支座投影（立筋+底板）
                    let z_lug = cursor + axial_offset_mm;
                    let lug_out = 160.0;
                    let lug_h = 240.0;
                    for side in [-1.0_f64, 1.0_f64] {
                        let r0 = side * parent_r;
                        let r1 = side * (parent_r + lug_out);
                        sheet.add_polyline(
                            "PV_OUTLINE",
                            vec![
                                to_xy(z_lug + lug_h, r0),
                                to_xy(z_lug + lug_h * 0.15, r1),
                                to_xy(z_lug, r1),
                                to_xy(z_lug, r0),
                            ],
                            false,
                        );
                    }
                }
                AttachmentKind::SupportLeg {
                    leg_height_mm,
                    section_size_mm,
                    axial_offset_mm,
                    has_repad,
                    ..
                } => {
                    // NB/T 47065.2-2018 对称 A/C 型支腿投影（立柱+地脚底板+可选垫板）
                    let z_top = cursor + axial_offset_mm;
                    let z_bot = z_top - leg_height_mm;
                    let w_leg = section_size_mm.clamp(60.0, 260.0);
                    let r_mid = parent_r + w_leg * 0.35;
                    for side in [-1.0_f64, 1.0_f64] {
                        let r_in = side * (r_mid - w_leg * 0.5);
                        let r_out = side * (r_mid + w_leg * 0.5);
                        sheet.add_polyline(
                            "PV_OUTLINE",
                            vec![
                                to_xy(z_top, r_in),
                                to_xy(z_bot, r_in),
                                to_xy(z_bot, r_out),
                                to_xy(z_top, r_out),
                            ],
                            false,
                        );
                        // 地脚底板
                        let bp_in = side * (r_mid - w_leg * 0.9);
                        let bp_out = side * (r_mid + w_leg * 0.9);
                        let (p0x, p0y) = to_xy(z_bot, bp_in);
                        let (p1x, p1y) = to_xy(z_bot, bp_out);
                        sheet.add_line("PV_OUTLINE", p0x, p0y, p1x, p1y);
                        if *has_repad {
                            let (rp0x, rp0y) = to_xy(z_top + 60.0, side * parent_r);
                            let (rp1x, rp1y) = to_xy(z_top - 180.0, side * parent_r);
                            sheet.add_line("PV_HATCH", rp0x, rp0y, rp1x, rp1y);
                        }
                    }
                }
                AttachmentKind::LiftingLug {
                    axial_offset_mm,
                    projection_mm,
                    ..
                } => {
                    // HG/T 21574-2018 对称吊耳/轴耳投影（耳板+销孔中心线）
                    let z_lift = cursor + axial_offset_mm;
                    let proj = projection_mm.clamp(110.0, 450.0);
                    let half_h = (proj * 0.42).clamp(50.0, 140.0);
                    for side in [-1.0_f64, 1.0_f64] {
                        let r0 = side * parent_r;
                        let r1 = side * (parent_r + proj);
                        sheet.add_polyline(
                            "PV_OUTLINE",
                            vec![
                                to_xy(z_lift - half_h, r0),
                                to_xy(z_lift - half_h * 0.7, r1),
                                to_xy(z_lift + half_h * 0.7, r1),
                                to_xy(z_lift + half_h, r0),
                            ],
                            false,
                        );
                        let (hcx, hcy) = to_xy(z_lift, side * (parent_r + proj * 0.65));
                        sheet.add_circle("PV_OUTLINE", hcx, hcy, (half_h * 0.28).max(12.0));
                    }
                }
                AttachmentKind::SphereColumns {
                    column_od_mm,
                    drop_height_mm,
                    ..
                } => {
                    // GB/T 12337-2014 球罐赤道支柱主视图投影
                    let z_eq = cursor + parent_r;
                    let z_bot = z_eq - drop_height_mm;
                    let hw = (column_od_mm * 0.5).clamp(80.0, 350.0);
                    for side in [-1.0_f64, 1.0_f64] {
                        let r_c = side * (parent_r - hw * 0.3);
                        sheet.add_polyline(
                            "PV_OUTLINE",
                            vec![
                                to_xy(z_eq, r_c - hw),
                                to_xy(z_bot, r_c - hw),
                                to_xy(z_bot, r_c + hw),
                                to_xy(z_eq, r_c + hw),
                            ],
                            false,
                        );
                    }
                }
                AttachmentKind::PreWeldClip { .. } => {}
                AttachmentKind::NameplateAndGround {
                    axial_offset_mm,
                    angle_deg,
                    insulation_thickness_mm,
                    ..
                } => {
                    let z_np = cursor + axial_offset_mm;
                    let sign = front_view_side_sign(is_vertical, *angle_deg);
                    let standoff = (insulation_thickness_mm + 45.0).clamp(45.0, 260.0);
                    let r0 = sign * parent_r;
                    let r1 = sign * (parent_r + standoff);
                    sheet.add_polyline(
                        "PV_OUTLINE",
                        vec![
                            to_xy(z_np - 70.0, r0),
                            to_xy(z_np - 70.0, r1),
                            to_xy(z_np + 70.0, r1),
                            to_xy(z_np + 70.0, r0),
                        ],
                        false,
                    );
                }
                AttachmentKind::LevelGauge {
                    center_distance_mm,
                    projection_mm,
                    axial_offset_mm,
                    angle_deg,
                    has_drain_valve,
                    has_heat_tracing,
                    has_remote_transmitter,
                    ..
                } => {
                    let z0 = cursor + axial_offset_mm;
                    let z1 = z0 + center_distance_mm;
                    let sign = front_view_side_sign(is_vertical, *angle_deg);
                    let r0 = sign * parent_r;
                    let r1 = sign * projection_mm.max(parent_r + 180.0);
                    // 上下引出管与主体测量筒
                    let (a0x, a0y) = to_xy(z0, r0);
                    let (a1x, a1y) = to_xy(z0, r1);
                    let (b0x, b0y) = to_xy(z1, r0);
                    let (b1x, b1y) = to_xy(z1, r1);
                    sheet.add_line("PV_OUTLINE", a0x, a0y, a1x, a1y);
                    sheet.add_line("PV_OUTLINE", b0x, b0y, b1x, b1y);
                    let (c0x, c0y) = to_xy(z0 - 60.0, r1);
                    let (c1x, c1y) = to_xy(z1 + 60.0, r1);
                    sheet.add_line("PV_OUTLINE", c0x, c0y, c1x, c1y);
                    if *has_drain_valve {
                        let (dv0x, dv0y) = to_xy(z0 - 60.0, r1);
                        let (dv1x, dv1y) = to_xy(z0 - 150.0, r1);
                        sheet.add_line("PV_OUTLINE", dv0x, dv0y, dv1x, dv1y);
                    }
                    if *has_heat_tracing {
                        let (ht0x, ht0y) = to_xy(z0 - 40.0, r1 - sign * 28.0);
                        let (ht1x, ht1y) = to_xy(z1 + 40.0, r1 - sign * 28.0);
                        sheet.add_line("PV_HIDDEN", ht0x, ht0y, ht1x, ht1y);
                    }
                    if *has_remote_transmitter {
                        let (lt_x, lt_y) = to_xy(z1 - 25.0, r1 + sign * 42.0);
                        sheet.add_circle("PV_OUTLINE", lt_x, lt_y, 26.0);
                    }
                    let (tx, ty) = to_xy(0.5 * (z0 + z1), r1 + sign * (text_h * 1.8));
                    let mut opts = String::new();
                    if *has_remote_transmitter {
                        opts.push_str("(LT)");
                    }
                    if *has_heat_tracing {
                        opts.push_str("[伴热]");
                    }
                    sheet.add_text(
                        "PV_NOZZLE_TAG",
                        tx,
                        ty,
                        text_h * 0.9,
                        0.0,
                        TextAlign::Center,
                        format!("{}{}", att.name, opts),
                    );
                }
                AttachmentKind::Handhole {
                    dn_mm,
                    projection_mm,
                    axial_offset_mm,
                    angle_deg,
                    ..
                } => {
                    let z_h = cursor + axial_offset_mm;
                    let r_pipe = dn_mm * 0.5 + 8.0;
                    let sign = front_view_side_sign(is_vertical, *angle_deg);
                    let r0 = sign * parent_r;
                    let r1 = sign * projection_mm.max(parent_r + 120.0);
                    let (a0x, a0y) = to_xy(z_h - r_pipe, r0);
                    let (a1x, a1y) = to_xy(z_h - r_pipe, r1);
                    let (b0x, b0y) = to_xy(z_h + r_pipe, r0);
                    let (b1x, b1y) = to_xy(z_h + r_pipe, r1);
                    sheet.add_line("PV_OUTLINE", a0x, a0y, a1x, a1y);
                    sheet.add_line("PV_OUTLINE", b0x, b0y, b1x, b1y);
                    let (f0x, f0y) = to_xy(z_h - r_pipe * 1.4, r1);
                    let (f1x, f1y) = to_xy(z_h + r_pipe * 1.4, r1);
                    sheet.add_line("PV_OUTLINE", f0x, f0y, f1x, f1y);
                    let (tx, ty) = to_xy(z_h, r1 + sign * (text_h * 1.5));
                    sheet.add_text(
                        "PV_NOZZLE_TAG",
                        tx,
                        ty,
                        text_h * 0.9,
                        0.0,
                        TextAlign::Center,
                        &att.name,
                    );
                }
                AttachmentKind::InsulationSupportRing {
                    axial_start_mm,
                    ring_count,
                    ring_spacing_mm,
                    ring_width_mm,
                    ..
                } => {
                    for i in 0..(*ring_count).min(24) {
                        let zr = cursor + axial_start_mm + f64::from(i) * ring_spacing_mm;
                        for side in [-1.0_f64, 1.0_f64] {
                            let (p0x, p0y) = to_xy(zr, side * parent_r);
                            let (p1x, p1y) = to_xy(zr, side * (parent_r + ring_width_mm));
                            sheet.add_line("PV_OUTLINE", p0x, p0y, p1x, p1y);
                        }
                    }
                }
                AttachmentKind::HelicalStrake {
                    axial_start_mm,
                    height_mm,
                    pitch_mm,
                    starts,
                    width_mm,
                    start_angle_deg,
                    ..
                } => {
                    let n_starts = (*starts).clamp(1, 6);
                    let turns = (*height_mm / (*pitch_mm).max(500.0)).max(0.25);
                    let steps = ((turns * 32.0).ceil() as usize).clamp(16, 128);
                    let r_out = parent_r + width_mm;
                    for s in 0..n_starts {
                        let s_ang = start_angle_deg.to_radians()
                            + (f64::from(s) / f64::from(n_starts)) * 2.0 * PI;
                        let mut seg_pts: Vec<(f64, f64)> = Vec::new();
                        for k in 0..=steps {
                            let f = k as f64 / steps as f64;
                            let ang = s_ang + f * turns * 2.0 * PI;
                            let z = cursor + axial_start_mm + f * height_mm;
                            if ang.cos() >= 0.0 {
                                seg_pts.push(to_xy(z, r_out * ang.sin()));
                            } else if seg_pts.len() >= 2 {
                                sheet.add_polyline(
                                    "PV_OUTLINE",
                                    std::mem::take(&mut seg_pts),
                                    false,
                                );
                            } else {
                                seg_pts.clear();
                            }
                        }
                        if seg_pts.len() >= 2 {
                            sheet.add_polyline("PV_OUTLINE", seg_pts, false);
                        }
                    }
                }
                AttachmentKind::InternalBaffleOrPipe {
                    axial_offset_mm,
                    angle_deg,
                    size_mm,
                    ..
                } => {
                    let z_b = cursor + axial_offset_mm;
                    let sign = front_view_side_sign(is_vertical, *angle_deg);
                    let r_in = sign * (parent_r - 90.0).max(20.0);
                    let hs = (size_mm * 0.5).min(parent_r * 0.8);
                    let (p0x, p0y) = to_xy(z_b - hs, r_in);
                    let (p1x, p1y) = to_xy(z_b + hs, r_in);
                    sheet.add_line("PV_HIDDEN", p0x, p0y, p1x, p1y);
                }
                AttachmentKind::BracketSupport {
                    support_height_mm,
                    base_width_mm,
                    axial_offset_mm,
                    ..
                } => {
                    let z_top = cursor + axial_offset_mm;
                    let z_bot = z_top - support_height_mm;
                    let hw = base_width_mm * 0.5;
                    for side in [-1.0_f64, 1.0_f64] {
                        let r_c = side * (parent_r * 0.82);
                        sheet.add_polyline(
                            "PV_OUTLINE",
                            vec![
                                to_xy(z_top, r_c - hw * 0.6),
                                to_xy(z_bot, r_c - hw),
                                to_xy(z_bot, r_c + hw),
                                to_xy(z_top, r_c + hw * 0.6),
                            ],
                            false,
                        );
                    }
                }
                AttachmentKind::SafetyReliefDevice {
                    dn_mm,
                    outlet_dn_mm,
                    projection_mm,
                    axial_offset_mm,
                    angle_deg,
                    axial_datum,
                    ..
                }
                | AttachmentKind::BreatherAndArrestor {
                    dn_mm,
                    outlet_dn_mm,
                    projection_mm,
                    axial_offset_mm,
                    angle_deg,
                    axial_datum,
                    ..
                } => {
                    let eff_axial =
                        ap.resolve_attachment_axial_mm(mc.id, *axial_offset_mm, *axial_datum);
                    let z_n = cursor + eff_axial;
                    let r_p = (dn_mm * 0.5 + 6.0).max(16.0);
                    let sign = front_view_side_sign(is_vertical, *angle_deg);
                    let r0 = sign * parent_r;
                    let r1 = sign * projection_mm.max(parent_r + 140.0);
                    let (a0x, a0y) = to_xy(z_n - r_p, r0);
                    let (a1x, a1y) = to_xy(z_n - r_p, r1);
                    let (b0x, b0y) = to_xy(z_n + r_p, r0);
                    let (b1x, b1y) = to_xy(z_n + r_p, r1);
                    sheet.add_line("PV_OUTLINE", a0x, a0y, a1x, a1y);
                    sheet.add_line("PV_OUTLINE", b0x, b0y, b1x, b1y);
                    let (f0x, f0y) = to_xy(z_n - r_p * 1.6, r1);
                    let (f1x, f1y) = to_xy(z_n + r_p * 1.6, r1);
                    sheet.add_line("PV_OUTLINE", f0x, f0y, f1x, f1y);
                    let tag = if *outlet_dn_mm > 0.0 {
                        format!("{}(DN{dn_mm:.0}/DN{outlet_dn_mm:.0})", att.name)
                    } else {
                        att.name.clone()
                    };
                    let (tx, ty) = to_xy(z_n, r1 + sign * (text_h * 1.6));
                    sheet.add_text(
                        "PV_NOZZLE_TAG",
                        tx,
                        ty,
                        text_h * 0.9,
                        0.0,
                        TextAlign::Center,
                        tag,
                    );
                }
                AttachmentKind::DrainAndVentSet {
                    dn_mm,
                    outlet_dn_mm,
                    projection_mm,
                    axial_offset_mm,
                    angle_deg,
                    has_siphon_or_elbow,
                    elbow_drop_height_mm,
                    has_skirt_sleeve,
                    axial_datum,
                    ..
                } => {
                    let r_p = (dn_mm * 0.5 + 6.0).max(16.0);
                    let r_out_p = if *outlet_dn_mm > 0.0 {
                        (outlet_dn_mm * 0.5 + 6.0).max(16.0)
                    } else {
                        r_p
                    };
                    let sign = front_view_side_sign(is_vertical, *angle_deg);
                    let is_bottom_head = matches!(
                        mc.kind,
                        MainComponentKind::EllipticalHead { flipped: true, .. }
                            | MainComponentKind::SphericalDishedHead { flipped: true, .. }
                    );
                    let tag = if *outlet_dn_mm > 0.0 {
                        format!("{}(DN{dn_mm:.0}/DN{outlet_dn_mm:.0})", att.name)
                    } else {
                        att.name.clone()
                    };
                    if is_bottom_head && *has_siphon_or_elbow {
                        // 下封头中心向下引出 + 90° 弯头水平穿裙座引出（优先使用 elbow_drop_height_mm）
                        let drop_h = if *elbow_drop_height_mm > 10.0 {
                            elbow_drop_height_mm.clamp(120.0, 3000.0)
                        } else if *axial_offset_mm > 80.0 {
                            axial_offset_mm.clamp(180.0, 950.0)
                        } else {
                            380.0
                        };
                        let z_elbow = cursor - drop_h;
                        let r_end = sign * projection_mm.max(parent_r + 220.0);
                        let (v0x, v0y) = to_xy(cursor, -r_p);
                        let (v1x, v1y) = to_xy(z_elbow, -r_p);
                        let (v2x, v2y) = to_xy(cursor, r_p);
                        let (v3x, v3y) = to_xy(z_elbow, r_p);
                        sheet.add_line("PV_OUTLINE", v0x, v0y, v1x, v1y);
                        sheet.add_line("PV_OUTLINE", v2x, v2y, v3x, v3y);
                        let (h0x, h0y) = to_xy(z_elbow - r_out_p, 0.0);
                        let (h1x, h1y) = to_xy(z_elbow - r_out_p, r_end);
                        let (h2x, h2y) = to_xy(z_elbow + r_out_p, 0.0);
                        let (h3x, h3y) = to_xy(z_elbow + r_out_p, r_end);
                        sheet.add_line("PV_OUTLINE", h0x, h0y, h1x, h1y);
                        sheet.add_line("PV_OUTLINE", h2x, h2y, h3x, h3y);
                        if *has_skirt_sleeve {
                            let sr = sign * parent_r;
                            let slv_r = r_out_p + 18.0;
                            let (s0x, s0y) = to_xy(z_elbow - slv_r, sr - sign * 60.0);
                            let (s1x, s1y) = to_xy(z_elbow - slv_r, sr + sign * 60.0);
                            let (s2x, s2y) = to_xy(z_elbow + slv_r, sr - sign * 60.0);
                            let (s3x, s3y) = to_xy(z_elbow + slv_r, sr + sign * 60.0);
                            sheet.add_line("PV_OUTLINE", s0x, s0y, s1x, s1y);
                            sheet.add_line("PV_OUTLINE", s2x, s2y, s3x, s3y);
                        }
                        // 出口法兰与位号
                        let (f0x, f0y) = to_xy(z_elbow - r_out_p * 1.6, r_end);
                        let (f1x, f1y) = to_xy(z_elbow + r_out_p * 1.6, r_end);
                        sheet.add_line("PV_OUTLINE", f0x, f0y, f1x, f1y);
                        let (tx, ty) = to_xy(z_elbow, r_end + sign * (text_h * 1.6));
                        sheet.add_text(
                            "PV_NOZZLE_TAG",
                            tx,
                            ty,
                            text_h * 0.9,
                            0.0,
                            TextAlign::Center,
                            tag,
                        );
                    } else {
                        let eff_axial =
                            ap.resolve_attachment_axial_mm(mc.id, *axial_offset_mm, *axial_datum);
                        let z_n = cursor + eff_axial;
                        let r0 = sign * parent_r;
                        let r1 = sign * projection_mm.max(parent_r + 140.0);
                        let (a0x, a0y) = to_xy(z_n - r_p, r0);
                        let (a1x, a1y) = to_xy(z_n - r_p, r1);
                        let (b0x, b0y) = to_xy(z_n + r_p, r0);
                        let (b1x, b1y) = to_xy(z_n + r_p, r1);
                        sheet.add_line("PV_OUTLINE", a0x, a0y, a1x, a1y);
                        sheet.add_line("PV_OUTLINE", b0x, b0y, b1x, b1y);
                        if *has_siphon_or_elbow && *elbow_drop_height_mm > 10.0 {
                            let drop_h = elbow_drop_height_mm.clamp(120.0, 3000.0);
                            let (e0x, e0y) = to_xy(z_n, r1 - sign * r_out_p);
                            let (e1x, e1y) = to_xy(z_n - drop_h, r1 - sign * r_out_p);
                            let (e2x, e2y) = to_xy(z_n, r1 + sign * r_out_p);
                            let (e3x, e3y) = to_xy(z_n - drop_h, r1 + sign * r_out_p);
                            sheet.add_line("PV_OUTLINE", e0x, e0y, e1x, e1y);
                            sheet.add_line("PV_OUTLINE", e2x, e2y, e3x, e3y);
                            let (f0x, f0y) = to_xy(z_n - drop_h, r1 - sign * r_out_p * 1.6);
                            let (f1x, f1y) = to_xy(z_n - drop_h, r1 + sign * r_out_p * 1.6);
                            sheet.add_line("PV_OUTLINE", f0x, f0y, f1x, f1y);
                        } else {
                            let (f0x, f0y) = to_xy(z_n - r_out_p * 1.6, r1);
                            let (f1x, f1y) = to_xy(z_n + r_out_p * 1.6, r1);
                            sheet.add_line("PV_OUTLINE", f0x, f0y, f1x, f1y);
                            // GB/T 131 法兰密封面（机加工面）表面粗糙度符号：
                            // HG/T 20592 突面密封面 Ra3.2 为常规要求（TODO(溯源): 逐 DN 复核 Ra 档位）
                            let (gfx, gfy) = to_xy(z_n + r_out_p * 1.6 + 14.0, r1 + sign * 4.0);
                            draw_roughness_symbol(sheet, gfx, gfy, text_h * 0.62, Some("Ra3.2"));
                        }
                        let (tx, ty) = to_xy(z_n, r1 + sign * (text_h * 1.6));
                        sheet.add_text(
                            "PV_NOZZLE_TAG",
                            tx,
                            ty,
                            text_h * 0.9,
                            0.0,
                            TextAlign::Center,
                            tag,
                        );
                    }
                }
                AttachmentKind::ExternalJacketOrCoil {
                    axial_start_mm,
                    jacket_length_mm,
                    gap_or_pipe_dn_mm,
                    ..
                } => {
                    let z0 = cursor + axial_start_mm;
                    let z1 = z0 + jacket_length_mm;
                    let ro_j = parent_r + gap_or_pipe_dn_mm.clamp(25.0, 180.0);
                    draw_symmetric_segment(sheet, "PV_OUTLINE", &to_xy, z0, z1, ro_j, ro_j);
                }
                AttachmentKind::AgitatorAssembly {
                    shaft_length_mm,
                    impeller_diameter_mm,
                    axial_mount_mm,
                    ..
                } => {
                    let z_top = cursor + axial_mount_mm;
                    let z_bot = z_top - shaft_length_mm;
                    let (s0x, s0y) = to_xy(z_top + 380.0, 0.0);
                    let (s1x, s1y) = to_xy(z_bot, 0.0);
                    sheet.add_line("PV_CENTER", s0x, s0y, s1x, s1y);
                    let hi = (impeller_diameter_mm * 0.5).min(parent_r * 0.85);
                    let (i0x, i0y) = to_xy(z_bot + 180.0, -hi);
                    let (i1x, i1y) = to_xy(z_bot + 180.0, hi);
                    sheet.add_line("PV_HIDDEN", i0x, i0y, i1x, i1y);
                }
                AttachmentKind::CustomPart {
                    shape,
                    axial_offset_mm,
                    angle_deg,
                    radial_offset_mm,
                    ..
                } => {
                    let ext = shape.bounding_extents_mm();
                    let sign = front_view_side_sign(is_vertical, *angle_deg);
                    let r_mid = if *radial_offset_mm > 1.0 {
                        *radial_offset_mm
                    } else {
                        parent_r + ext[0] * 0.5
                    };
                    let half_z = (ext[2] * 0.5).max(15.0);
                    let half_r = (ext[0] * 0.5).max(15.0);
                    let z_c = cursor + *axial_offset_mm;
                    let r0 = sign * (r_mid - half_r).max(parent_r * 0.5);
                    let r1 = sign * (r_mid + half_r);
                    let (p0x, p0y) = to_xy(z_c - half_z, r0);
                    let (p1x, p1y) = to_xy(z_c + half_z, r0);
                    let (p2x, p2y) = to_xy(z_c + half_z, r1);
                    let (p3x, p3y) = to_xy(z_c - half_z, r1);
                    sheet.add_line("PV_OUTLINE", p0x, p0y, p1x, p1y);
                    sheet.add_line("PV_OUTLINE", p1x, p1y, p2x, p2y);
                    sheet.add_line("PV_OUTLINE", p2x, p2y, p3x, p3y);
                    sheet.add_line("PV_OUTLINE", p3x, p3y, p0x, p0y);
                    let (tx, ty) = to_xy(z_c, r1 + sign * (text_h * 1.4));
                    sheet.add_text(
                        "PV_NOZZLE_TAG",
                        tx,
                        ty,
                        text_h * 0.85,
                        0.0,
                        TextAlign::Center,
                        &att.name,
                    );
                }
                AttachmentKind::CathodicAnode {
                    count,
                    anode_length_mm,
                    axial_start_mm,
                    axial_spacing_mm,
                    ..
                } => {
                    for i in 0..(*count).min(12) {
                        let z0 = cursor + axial_start_mm + f64::from(i) * axial_spacing_mm;
                        let (p0x, p0y) = to_xy(z0, parent_r - 45.0);
                        let (p1x, p1y) = to_xy(z0 + anode_length_mm, parent_r - 45.0);
                        sheet.add_line("PV_HIDDEN", p0x, p0y, p1x, p1y);
                    }
                }
            }
        }

        if is_primary {
            if adv >= 60.0
                || matches!(
                    mc.kind,
                    MainComponentKind::EquipmentFlange { .. }
                        | MainComponentKind::Tubesheet { .. }
                        | MainComponentKind::FlatCover { .. }
                )
            {
                let item_no = lookup_bom_item_no(bom, &mc.name).unwrap_or((mc_idx + 1) as u32);
                if !part_balloons.iter().any(|b| b.2 == item_no) {
                    part_balloons.push((cursor + adv * 0.5, od * 0.5, item_no));
                }
            }
            // 主要结构附属件同步挂载动态件号（鞍座/支腿/耳座/吊耳/管束/加强圈/平台/直梯）
            for att in &mc.attachments {
                let anchor_zr = match &att.kind {
                    AttachmentKind::Saddle {
                        axial_offset_mm,
                        center_height_mm,
                        ..
                    } => Some((cursor + axial_offset_mm, (*center_height_mm).max(parent_r))),
                    AttachmentKind::SupportLeg {
                        axial_offset_mm, ..
                    }
                    | AttachmentKind::SupportLug {
                        axial_offset_mm, ..
                    }
                    | AttachmentKind::BracketSupport {
                        axial_offset_mm, ..
                    }
                    | AttachmentKind::LiftingLug {
                        axial_offset_mm, ..
                    }
                    | AttachmentKind::StiffeningRing {
                        axial_offset_mm, ..
                    } => Some((cursor + axial_offset_mm, parent_r)),
                    AttachmentKind::TubeBundle {
                        axial_start_mm,
                        length_mm,
                        outer_limit_dia_mm,
                        ..
                    } => Some((
                        cursor + axial_start_mm + length_mm * 0.5,
                        outer_limit_dia_mm * 0.5,
                    )),
                    AttachmentKind::Platform {
                        elevation_mm,
                        width_mm,
                        ..
                    } => Some((cursor + elevation_mm, parent_r + width_mm * 0.5)),
                    _ => None,
                };
                if let Some((az, ar)) = anchor_zr
                    && let Some(item_no) = lookup_bom_item_no(bom, &att.name)
                    && !part_balloons.iter().any(|b| b.2 == item_no)
                {
                    part_balloons.push((az, ar, item_no));
                }
            }
        }

        if !nested_in_skirt {
            if adv >= 500.0 {
                course_spans.push((chain_cursor, chain_cursor + adv));
            }
            chain_cursor += adv;
        }
    }

    if !is_primary {
        return;
    }

    // 动态件号指引线（GB/T 4458.2：严格同步 BOM 真实序号 + 按 balloon_order 排序规则布排）
    part_balloons.sort_by(|a, b| a.0.total_cmp(&b.0));
    let rail_r = max_od * 0.5 + text_h * 4.4;
    let min_balloon_gap = (text_h * 2.6).max(80.0);
    let taken: Vec<(f64, f64, u32)> = part_balloons.iter().take(20).copied().collect();
    // 件号排序规则（DimAndBalloonStyle.balloon_order）：
    // ByCategory 左右分侧交替防重叠；Clockwise 右侧自下而上、左侧自上而下（绕设备顺时针）；
    // BottomToTop 不分侧、全部引至右侧齐排轨自下而上逐级排序
    // 出图比例由字高关系反推（text_h = dim_style.text_height_mm × scale）
    let draw_scale = text_h / dim_style.text_height_mm.max(0.1);
    let leader_len = dim_style.leader_len_mm.max(1.0) * draw_scale;
    let arrow_len = dim_style.arrow_len_mm.max(0.0) * draw_scale;
    let draw_balloon_side =
        |sheet: &mut DrawingSheet, group: &[(f64, f64, u32)], side: f64, reverse_left: bool| {
            let anchors: Vec<(f64, u32)> = group.iter().map(|&(z, _, id)| (z, id)).collect();
            let mut solved = resolve_balloon_positions(&anchors, min_balloon_gap);
            if reverse_left {
                // 顺时针绕设备：左侧标签列自上而下分配（布局列仍升序）
                solved.reverse();
            }
            for (orig, &(label_z, item_no)) in group.iter().zip(solved.iter()) {
                let (px, py) = to_xy(orig.0, side * orig.1);
                let (mut tx, mut ty) = to_xy(label_z, side * rail_r);
                // 引线水平基准段长度（DimAndBalloonStyle.leader_len_mm）真实生效：
                // 引线起点到落点距离不足该值时沿原方向外推
                let (dx0, dy0) = (tx - px, ty - py);
                let d0 = (dx0 * dx0 + dy0 * dy0).sqrt();
                if d0 > 1e-6 && d0 < leader_len {
                    let k = leader_len / d0;
                    tx = px + dx0 * k;
                    ty = py + dy0 * k;
                }
                // GB/T 4458.4 实心箭头（长度 = DimAndBalloonStyle.arrow_len_mm），指向被注件
                draw_leader_arrow(sheet, px, py, tx, ty, arrow_len);
                sheet.add_leader_balloon(px, py, tx, ty, text_h * 0.85, format!("{item_no}"));
            }
        };
    match dim_style.balloon_order {
        BalloonOrder::BottomToTop => {
            draw_balloon_side(sheet, &taken, 1.0, false);
        }
        BalloonOrder::Clockwise => {
            let mut side_groups: [Vec<(f64, f64, u32)>; 2] = [Vec::new(), Vec::new()];
            for (idx, &entry) in taken.iter().enumerate() {
                side_groups[idx % 2].push(entry);
            }
            draw_balloon_side(sheet, &side_groups[0], 1.0, false);
            draw_balloon_side(sheet, &side_groups[1], -1.0, true);
        }
        BalloonOrder::ByCategory => {
            let mut side_groups: [Vec<(f64, f64, u32)>; 2] = [Vec::new(), Vec::new()];
            for (idx, &entry) in taken.iter().enumerate() {
                side_groups[idx % 2].push(entry);
            }
            draw_balloon_side(sheet, &side_groups[0], 1.0, false);
            draw_balloon_side(sheet, &side_groups[1], -1.0, false);
        }
    }

    // 管口中心标高引出标注（按轴向位置去重，避免高密管口文字重叠；
    // 标高文本始终显示真实毫米值，断开画法只缩短图形长度）
    nozzle_elevs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut last_el = f64::NEG_INFINITY;
    let min_el_gap = (text_h * 2.8).max(160.0);
    for (z_el, _) in &nozzle_elevs {
        if (*z_el - last_el).abs() < min_el_gap {
            continue;
        }
        last_el = *z_el;
        if is_vertical {
            let rx = center_x + max_od * 0.5 + text_h * 3.0;
            let ey = center_y - half_len + map_z(*z_el);
            sheet.add_line("PV_DIM", center_x + max_od * 0.5, ey, rx + text_h * 1.4, ey);
            // GB/T 4458.3 标高符号（EL 45° 直角三角形 + 横线 + 数值）
            draw_elevation_symbol(sheet, rx, ey, text_h * 0.78);
            sheet.add_text(
                "PV_DIM",
                rx + text_h * 4.6,
                ey - text_h * 0.35,
                text_h * 0.78,
                0.0,
                TextAlign::Left,
                format!("EL{z_el:.0}"),
            );
        }
    }

    // 超长设备断开缩短画法：断开区间两端绘双折线断开符号（HG/T 20580）
    // 立式轴向落 y、符号横跨壳体中轴；卧式轴向经 map_z 落 x、符号竖直居中（评审 P2-5）
    if let Some(p) = plan
        && is_primary
    {
        let br = max_od * 0.5;
        for zb in [p.break_start_mm, p.break_end_mm] {
            if is_vertical {
                let by = center_y - half_len + map_z(zb);
                draw_break_symbol(sheet, center_x, by, br, true, text_h);
            } else {
                let bx = center_x - half_len + map_z(zb);
                draw_break_symbol(sheet, bx, center_y, br, false, text_h);
            }
        }
        let note_y = if is_vertical {
            center_y - half_len + map_z(0.5 * (p.break_start_mm + p.break_end_mm))
        } else {
            center_y
        };
        sheet.add_text(
            "PV_TEXT",
            center_x,
            note_y
                + (if is_vertical {
                    text_h * 1.6
                } else {
                    max_od * 0.5 + text_h * 2.0
                }),
            text_h * 0.85,
            0.0,
            TextAlign::Center,
            "断开（图形缩短，尺寸为真实值）",
        );
    }

    // 总长 / 总高、筒节分段尺寸链与卧式双鞍座中心距标注
    // （尺寸链分层：内层筒节分段 → 中层管口标高 → 外层切线/总长）
    let offset = max_od * 0.5 + text_h * 7.5;
    if is_vertical {
        if course_spans.len() >= 2 {
            let seg_dim_x = center_x - max_od * 0.5 - text_h * 3.8;
            for &(z0, z1) in &course_spans {
                let y0 = center_y - half_len + map_z(z0);
                let y1 = center_y - half_len + map_z(z1);
                sheet.add_vertical_dim(
                    y0,
                    y1,
                    center_x - max_od * 0.5,
                    seg_dim_x,
                    text_h * 0.85,
                    format!("{:.0}", z1 - z0),
                );
                native_dims.push(NativeDimensionSpec::Linear {
                    p1: [center_x - max_od * 0.5, y0],
                    p2: [center_x - max_od * 0.5, y1],
                    line_point: [seg_dim_x, 0.5 * (y0 + y1)],
                    rotation_deg: 90.0,
                    text: format!("{:.0}", z1 - z0),
                });
            }
        }
        let y_bot = center_y - half_len;
        let y_top = center_y + half_len;
        sheet.add_vertical_dim(
            y_bot,
            y_top,
            center_x - max_od * 0.5,
            center_x - offset,
            text_h,
            format!("{total_len:.0}"),
        );
        native_dims.push(NativeDimensionSpec::Linear {
            p1: [center_x - max_od * 0.5, y_bot],
            p2: [center_x - max_od * 0.5, y_top],
            line_point: [center_x - offset, center_y],
            rotation_deg: 90.0,
            text: format!("{total_len:.0}"),
        });
        let phi = format!("Φ{max_od:.0}");
        sheet.add_horizontal_dim(
            center_x - max_od * 0.5,
            center_x + max_od * 0.5,
            center_y - half_len,
            center_y - half_len - text_h * 4.0,
            text_h,
            &phi,
        );
        native_dims.push(NativeDimensionSpec::Diameter {
            center: [center_x, center_y],
            chord_point: [center_x + max_od * 0.5, center_y],
            text: phi,
        });
    } else {
        if saddle_zs.len() >= 2 {
            saddle_zs.sort_by(|a, b| a.total_cmp(b));
            if let (Some(&zs0), Some(&zs1)) = (saddle_zs.first(), saddle_zs.last())
                && (zs1 - zs0) > 100.0
            {
                let x0 = center_x - half_len + map_z(zs0);
                let x1 = center_x - half_len + map_z(zs1);
                sheet.add_horizontal_dim(
                    x0,
                    x1,
                    center_y - max_od * 0.5,
                    center_y - max_od * 0.5 - text_h * 3.8,
                    text_h * 0.85,
                    format!("鞍距 {:.0}", zs1 - zs0),
                );
                native_dims.push(NativeDimensionSpec::Linear {
                    p1: [x0, center_y - max_od * 0.5],
                    p2: [x1, center_y - max_od * 0.5],
                    line_point: [0.5 * (x0 + x1), center_y - max_od * 0.5 - text_h * 3.8],
                    rotation_deg: 0.0,
                    text: format!("鞍距 {:.0}", zs1 - zs0),
                });
            }
        }
        let x_left = center_x - half_len;
        let x_right = center_x + half_len;
        sheet.add_horizontal_dim(
            x_left,
            x_right,
            center_y - max_od * 0.5,
            center_y - offset,
            text_h,
            format!("{total_len:.0}"),
        );
        native_dims.push(NativeDimensionSpec::Linear {
            p1: [x_left, center_y - max_od * 0.5],
            p2: [x_right, center_y - max_od * 0.5],
            line_point: [center_x, center_y - offset],
            rotation_deg: 0.0,
            text: format!("{total_len:.0}"),
        });
        let phi = format!("Φ{max_od:.0}");
        sheet.add_vertical_dim(
            center_y - max_od * 0.5,
            center_y + max_od * 0.5,
            center_x - half_len,
            center_x - half_len - text_h * 4.5,
            text_h,
            &phi,
        );
        native_dims.push(NativeDimensionSpec::Diameter {
            center: [center_x, center_y],
            chord_point: [center_x, center_y + max_od * 0.5],
            text: phi,
        });
    }

    // 主视图局部放大索引圈（I / II / III...），与详图区 `I处放大` 严格一一联动
    draw_front_view_detail_callouts(sheet, doc, ap, &to_xy, max_od, text_h, has_lining);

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

/// 件号引线实心箭头（GB/T 4458.4 机械实心箭头）
///
/// `(tip_x, tip_y)` 为箭头尖（指向被注件），`(tail_x, tail_y)` 为引线落点方向参考；
/// 长度由 `DimAndBalloonStyle.arrow_len_mm` 控制（评审 P2-2：样式字段真实生效）。
fn draw_leader_arrow(
    sheet: &mut DrawingSheet,
    tip_x: f64,
    tip_y: f64,
    tail_x: f64,
    tail_y: f64,
    len: f64,
) {
    if len <= 0.0 {
        return;
    }
    let dx = tip_x - tail_x;
    let dy = tip_y - tail_y;
    let d = (dx * dx + dy * dy).sqrt();
    if d < 1e-6 {
        return;
    }
    let (ux, uy) = (dx / d, dy / d);
    let (nx, ny) = (-uy, ux);
    let (base_x, base_y) = (tip_x - ux * len, tip_y - uy * len);
    let half = len * 0.22;
    sheet.add_polyline(
        "PV_DIM",
        vec![
            (tip_x, tip_y),
            (base_x + nx * half, base_y + ny * half),
            (base_x - nx * half, base_y - ny * half),
        ],
        true,
    );
}

/// 断开缩短画法双折线符号（HG/T 20580）：横跨筒体的两条平行锯齿折线
///
/// 立式：符号以壳体中轴 `(cx, cy)` 对称水平横跨直径 `[cx−r, cx+r]`，
/// 两条折线沿法向（竖直）分开 1.8·h；卧式：符号竖直横跨直径，两线沿法向（水平）分开。
/// 基点一律取中轴，两线沿**法向**错开（评审 P2-5：沿自身方向平移会导致两线几乎重叠）。
fn draw_break_symbol(
    sheet: &mut DrawingSheet,
    cx: f64,
    cy: f64,
    radius: f64,
    is_vertical: bool,
    text_h: f64,
) {
    // dir = 折线延伸方向（横跨筒体直径）；n = 单位法向；两线沿 n 对称分开 gap
    let (dir, gap) = if is_vertical {
        ((1.0_f64, 0.0_f64), text_h * 0.9)
    } else {
        ((0.0_f64, 1.0_f64), text_h * 0.9)
    };
    let tooth = radius * 0.08;
    for sign in [-1.0_f64, 1.0] {
        let (nx, ny) = (dir.1 * sign * gap, -dir.0 * sign * gap);
        let (sx, sy) = (cx - dir.0 * radius + nx, cy - dir.1 * radius + ny);
        let (qx, qy) = (
            cx - dir.0 * radius * 0.5 + nx,
            cy - dir.1 * radius * 0.5 + ny,
        );
        let (mx, my) = (cx + nx, cy + ny);
        let (rx, ry) = (
            cx + dir.0 * radius * 0.5 + nx,
            cy + dir.1 * radius * 0.5 + ny,
        );
        let (ex, ey) = (cx + dir.0 * radius + nx, cy + dir.1 * radius + ny);
        // Z 形锯齿：1/4 与 3/4 处沿法向偏 ±tooth（三段式五点折线）
        sheet.add_polyline(
            "PV_OUTLINE",
            vec![
                (sx, sy),
                (qx + dir.1 * tooth, qy - dir.0 * tooth),
                (mx, my),
                (rx - dir.1 * tooth, ry + dir.0 * tooth),
                (ex, ey),
            ],
            false,
        );
    }
}

/// 在主视图对应焊缝/管口/支座/管板真实位置标注局部放大圆圈与罗马数字（`I`、`II`、`III`...）
#[allow(clippy::too_many_arguments)]
fn draw_front_view_detail_callouts<F>(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    ap: &pv_model::AssemblyPoint,
    to_xy: &F,
    max_od: f64,
    text_h: f64,
    has_lining: bool,
) where
    F: Fn(f64, f64) -> (f64, f64),
{
    let details = select_welding_details_for_doc(doc);
    let mut chain_cursor = 0.0_f64;
    let mut seam_anchor: Option<(f64, f64)> = None;
    let mut nozzle_anchor: Option<(f64, f64)> = None;
    let mut skirt_anchor: Option<(f64, f64)> = None;
    let mut tubesheet_anchor: Option<(f64, f64)> = None;
    let mut saddle_anchor: Option<(f64, f64)> = None;
    let mut vert_support_anchor: Option<(f64, f64)> = None;
    let mut unequal_anchor: Option<(f64, f64)> = None;
    let mut lining_anchor: Option<(f64, f64)> = None;
    let mut prev_shell_thk: Option<f64> = None;

    for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
        let prev = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
        let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev, mc);
        let adv = mc.kind.axial_advance_mm();
        let cursor = if nested_in_skirt {
            chain_cursor - adv
        } else {
            chain_cursor
        };
        let od = main_outer_diameter_mm(&mc.kind);
        let r = od * 0.5;

        let cur_thk = match mc.kind {
            MainComponentKind::Cylinder { thickness_mm, .. }
            | MainComponentKind::EllipticalHead { thickness_mm, .. }
            | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
            | MainComponentKind::Cone { thickness_mm, .. } => Some(thickness_mm),
            _ => None,
        };
        if let Some(c) = cur_thk {
            if let Some(p) = prev_shell_thk {
                if seam_anchor.is_none() {
                    seam_anchor = Some((cursor, r));
                }
                if unequal_anchor.is_none() && (p - c).abs() >= 2.0 {
                    unequal_anchor = Some((cursor, -r));
                }
            }
            prev_shell_thk = Some(c);
        }

        match mc.kind {
            MainComponentKind::Skirt { height_mm, .. } if skirt_anchor.is_none() => {
                skirt_anchor = Some((cursor + height_mm, r));
            }
            MainComponentKind::Tubesheet { .. } if tubesheet_anchor.is_none() => {
                tubesheet_anchor = Some((cursor + adv * 0.5, r));
            }
            MainComponentKind::Cylinder { length_mm, .. }
                if has_lining && lining_anchor.is_none() =>
            {
                // 防腐内衬翻边/通气检测孔局部放大锚点取主筒节上部 1/3 处
                lining_anchor = Some((cursor + length_mm * 0.35, r));
            }
            _ => {}
        }

        for att in &mc.attachments {
            match att.kind {
                AttachmentKind::Nozzle {
                    axial_offset_mm, ..
                } if nozzle_anchor.is_none() => {
                    nozzle_anchor = Some((cursor + axial_offset_mm, r));
                }
                AttachmentKind::Saddle {
                    axial_offset_mm, ..
                } if saddle_anchor.is_none() => {
                    saddle_anchor = Some((cursor + axial_offset_mm, -r));
                }
                AttachmentKind::SupportLeg {
                    axial_offset_mm, ..
                }
                | AttachmentKind::SupportLug {
                    axial_offset_mm, ..
                }
                | AttachmentKind::BracketSupport {
                    axial_offset_mm, ..
                } if vert_support_anchor.is_none() => {
                    vert_support_anchor = Some((cursor + axial_offset_mm, -r));
                }
                _ => {}
            }
        }

        if !nested_in_skirt {
            chain_cursor += adv;
        }
    }

    let circle_r = (max_od * 0.065).clamp(text_h * 1.15, text_h * 2.2);
    for (idx, kind) in details.iter().enumerate() {
        let anchor = match *kind {
            WeldingDetailKind::AbButtWeld => seam_anchor,
            WeldingDetailKind::NozzleShellWeld { .. } => nozzle_anchor,
            WeldingDetailKind::SkirtHeadLapWeld => skirt_anchor,
            WeldingDetailKind::TubesheetShellTubeWeld => tubesheet_anchor,
            WeldingDetailKind::SaddleShellWeld => saddle_anchor,
            WeldingDetailKind::EarOrLegSupportWeld => vert_support_anchor,
            WeldingDetailKind::UnequalThicknessTaperWeld => unequal_anchor,
            WeldingDetailKind::LiningFlangeFlare { .. } => lining_anchor,
            _ => None,
        };
        let Some((az, ar)) = anchor else {
            continue;
        };
        let (cx, cy) = to_xy(az, ar);
        let sign = if ar >= 0.0 { 1.0 } else { -1.0 };
        let (lx, ly) = to_xy(az + circle_r * 1.1, ar + sign * circle_r * 1.65);
        sheet.add_circle("PV_DIM", cx, cy, circle_r);
        sheet.add_line("PV_DIM", cx, cy + sign * circle_r * 0.7, lx, ly);
        sheet.add_text(
            "PV_DIM",
            lx + text_h * 0.25,
            ly + text_h * 0.15,
            text_h * 0.85,
            0.0,
            TextAlign::Left,
            roman_detail_index(idx),
        );
    }
}
