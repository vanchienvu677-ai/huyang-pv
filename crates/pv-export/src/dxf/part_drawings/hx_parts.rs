//! 换热器部件图：管板零件图、折流板零件制造图、管箱分程隔板下料图（GB/T 151-2014）
//!
//! 由原 `part_drawings.rs` 机械拆分而来（提交1 纯重构，零行为变化）。

use std::f64::consts::PI;

use super::common::{draw_part_notes, setup_part_sheet_frame};
use super::{PartDrawOverrides, TubeBundleBrief};
use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::PvDocument;
use pv_model::TubeLayoutPattern;
use pv_standards::{TubeBundleGrade, gb151_hx_tolerance_summary};

/// 1. 管板零件图（A2：布管孔位正视图 + 兼作法兰螺栓孔 + 分程槽 + GB/T 151-2014 I/II 级公差）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_tubesheet_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    od_mm: f64,
    thickness_mm: f64,
    bundle: Option<TubeBundleBrief>,
    ts_meta: &pv_model::MainPartExtraMeta,
    adj_bolts: Option<(u32, f64, f64)>,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let auto_scale = (od_mm / 220.0).clamp(2.0, 20.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A2);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} (管板零件图)"),
        material,
        quantity,
        "GB/T 151-2014",
        over.lang,
    );
    let th = 3.2 * scale;
    let r_out = od_mm * 0.5;
    let r_otl = bundle
        .map(|b| (b.outer_limit_dia_mm * 0.5).min(r_out * 0.86))
        .unwrap_or(r_out * 0.82);

    let cx = ix0 + (ix1 - ix0) * 0.30;
    let cy = iy0 + (iy1 - iy0) * 0.56;
    sheet.add_circle("PV_OUTLINE", cx, cy, r_out);
    if let Some((n_bolts, bcd_mm, hole_dia_mm)) = adj_bolts {
        let r_bcd = bcd_mm * 0.5;
        let bolt_r = (hole_dia_mm * 0.5).clamp(7.0, 24.0);
        sheet.add_circle("PV_CENTER", cx, cy, r_bcd);
        for k in 0..n_bolts {
            let ang = ((k as f64) + 0.5) * (2.0 * PI / f64::from(n_bolts));
            sheet.add_circle(
                "PV_OUTLINE",
                cx + r_bcd * ang.cos(),
                cy + r_bcd * ang.sin(),
                bolt_r,
            );
        }
    } else {
        sheet.add_circle("PV_OUTLINE", cx, cy, r_out * 0.93);
    }
    sheet.add_circle("PV_CENTER", cx, cy, r_otl);
    sheet.add_line("PV_CENTER", cx - r_out * 1.12, cy, cx + r_out * 1.12, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_out * 1.12, cx, cy + r_out * 1.12);

    let (tube_od, pitch, is_tri) = bundle
        .map(|b| {
            (
                b.tube_od_mm,
                b.pitch_mm,
                matches!(
                    b.pattern,
                    TubeLayoutPattern::Triangular30 | TubeLayoutPattern::RotatedTriangular60
                ),
            )
        })
        .unwrap_or((25.0, 32.0, true));

    let grade = if ts_meta.tubesheet_grade.eq_ignore_ascii_case("I")
        || ts_meta.tubesheet_grade.contains("I级")
    {
        TubeBundleGrade::GradeI
    } else {
        TubeBundleGrade::GradeII
    };
    let tol = gb151_hx_tolerance_summary(r_otl * 2.0 + 20.0, tube_od, pitch, 600.0, grade);

    let dy = if is_tri { pitch * 0.866_025_4 } else { pitch };
    let max_rows = ((r_otl / dy).ceil() as i32).min(12);
    let max_cols = ((r_otl / pitch).ceil() as i32).min(12);
    let hole_r = tol.map_or((tube_od * 0.5 + 0.2).max(6.0), |t| {
        (t.tubesheet_hole_dia_mm * 0.5).max(6.0)
    });
    let mut drawn_holes = 0_usize;
    for row in -max_rows..=max_rows {
        let hy = (row as f64) * dy;
        if hy.abs() < pitch * 0.65 {
            continue;
        }
        let x_shift = if is_tri && row.rem_euclid(2) == 1 {
            pitch * 0.5
        } else {
            0.0
        };
        for col in -max_cols..=max_cols {
            if drawn_holes >= 220 {
                break;
            }
            let hx = (col as f64) * pitch + x_shift;
            if hx.hypot(hy) + hole_r <= r_otl {
                sheet.add_circle("PV_OUTLINE", cx + hx, cy + hy, hole_r);
                drawn_holes += 1;
            }
        }
    }

    let groove_w = if ts_meta.tubesheet_groove_width_mm > 2.0 {
        ts_meta.tubesheet_groove_width_mm
    } else {
        tol.map_or(12.0, |t| t.partition_groove_width_mm)
    };
    let groove_d = if ts_meta.tubesheet_groove_depth_mm > 1.0 {
        ts_meta.tubesheet_groove_depth_mm
    } else {
        tol.map_or(5.0, |t| t.partition_groove_depth_mm)
    };
    let groove_half = (groove_w * 0.5).max(5.0);
    sheet.add_line(
        "PV_HIDDEN",
        cx - r_otl,
        cy + groove_half,
        cx + r_otl,
        cy + groove_half,
    );
    sheet.add_line(
        "PV_HIDDEN",
        cx - r_otl,
        cy - groove_half,
        cx + r_otl,
        cy - groove_half,
    );

    sheet.add_horizontal_dim(
        cx - r_out,
        cx + r_out,
        cy - r_out,
        cy - r_out - 14.0 * scale,
        th,
        format!("Φ{od_mm:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - r_otl,
        cx + r_otl,
        cy + r_out,
        cy + r_out + 12.0 * scale,
        th * 0.9,
        format!("布管限定圆 DL=Φ{:.0}", r_otl * 2.0),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_out - 24.0 * scale,
        th * 1.1,
        0.0,
        TextAlign::Center,
        if adj_bolts.is_some() {
            "管板正视图（兼作法兰螺栓孔 · 布管与分程槽）"
        } else {
            "管板正视图（布管与分程槽）"
        },
    );

    let sx = ix0 + (ix1 - ix0) * 0.72;
    let sy_bot = cy - r_out;
    let vis_thk = thickness_mm.max(30.0);
    sheet.add_rect("PV_OUTLINE", sx, sy_bot, vis_thk, od_mm);
    sheet.add_line(
        "PV_CENTER",
        sx - 12.0 * scale,
        cy,
        sx + vis_thk + 12.0 * scale,
        cy,
    );
    let step_d = groove_d.clamp(4.0, 12.0);
    sheet.add_line(
        "PV_OUTLINE",
        sx + step_d,
        sy_bot,
        sx + step_d,
        sy_bot + od_mm * 0.08,
    );
    sheet.add_line(
        "PV_OUTLINE",
        sx + step_d,
        sy_bot + od_mm * 0.92,
        sx + step_d,
        sy_bot + od_mm,
    );
    sheet.add_rect("PV_HIDDEN", sx, cy - groove_half, step_d, groove_half * 2.0);
    sheet.add_horizontal_dim(
        sx,
        sx + vis_thk,
        sy_bot,
        sy_bot - 14.0 * scale,
        th,
        format!("δ={thickness_mm:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        sx + vis_thk * 0.5,
        sy_bot - 24.0 * scale,
        th * 1.1,
        0.0,
        TextAlign::Center,
        "A-A 剖视图",
    );

    let groove_area_mm2 = (r_otl * 2.0) * groove_w;
    let grade_lbl = match grade {
        TubeBundleGrade::GradeI => "I级",
        TubeBundleGrade::GradeII => "II级",
    };
    let notes = if let Some(t) = tol {
        vec![
            format!(
                "换热管孔径 Φ{:.2} (+{:.2}/0)（GB/T 151-2014 {grade_lbl}管束），孔内壁粗糙度 Ra≤12.5μm，严禁纵向划痕。",
                t.tubesheet_hole_dia_mm, t.tubesheet_hole_upper_tol_mm
            ),
            format!(
                "管心距 t={pitch:.1}mm，96% 孔桥宽≥{:.2}mm，4% 允许最小孔桥≥{:.2}mm；隔板槽两侧相邻管距 sn={:.0}mm。",
                t.min_ligament_96pct_mm, t.min_ligament_4pct_mm, t.partition_adjacent_pitch_mm
            ),
            format!(
                "密封面及分程隔板槽底面 Ra3.2，槽宽 {groove_w:.0}mm×槽深 {groove_d:.0}mm（槽面积 Ad≈{groove_area_mm2:.0}mm²），倒角 2×45°。"
            ),
            "管板锻件按 NB/T 47008-2017 III级供货，100% UT 检测按 NB/T 47013.3-2023 I级合格。"
                .to_string(),
        ]
    } else {
        vec![
            format!(
                "换热管孔径 Φ{:.1} H12（GB/T 151-2014 表 21），孔内壁表面粗糙度 Ra≤12.5μm，胀接区严禁有纵向划痕。",
                tube_od + 0.3
            ),
            format!(
                "管中心距 t={pitch:.1}mm，管孔中心距允许偏差 ±0.5mm，任意两孔中心距偏差 ≤1.0mm。"
            ),
            "密封面及分程隔板槽底面表面粗糙度 Ra3.2，槽深 5mm，倒角 2×45°。".to_string(),
            "管板锻件按 NB/T 47008-2017 III级供货，100% UT 检测按 NB/T 47013.3-2023 I级合格。"
                .to_string(),
        ]
    };
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 38.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 1B. 折流板零件制造图（A3：单弓形切口正视图 + GB/T 151-2014 外径下偏差/管孔公差/最小厚度）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_baffle_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    shell_di_mm: f64,
    tube_od_mm: f64,
    pitch_mm: f64,
    cut_ratio: f64,
    unsupported_span_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let tol = gb151_hx_tolerance_summary(
        shell_di_mm,
        tube_od_mm,
        pitch_mm,
        unsupported_span_mm,
        TubeBundleGrade::GradeII,
    );
    let baffle_od = tol.map_or((shell_di_mm - 4.0).max(100.0), |t| t.baffle_od_mm);
    let od_tol = tol.map_or(0.8, |t| t.baffle_od_lower_tol_mm);
    let min_thk = tol.map_or(6.0, |t| t.baffle_min_thickness_mm);
    let hole_d = tol.map_or(tube_od_mm + 0.6, |t| t.baffle_hole_dia_mm);
    let hole_tol = tol.map_or(0.4, |t| t.baffle_hole_upper_tol_mm);
    let cut = cut_ratio.clamp(0.15, 0.45);
    let r = baffle_od * 0.5;
    let y_cut = r * (1.0 - 2.0 * cut);
    let half_chord = (r * r - y_cut * y_cut).max(0.0).sqrt();

    let auto_scale = (baffle_od / 170.0).clamp(2.0, 20.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} (折流板零件图)"),
        material,
        quantity,
        "GB/T 151-2014",
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.44;
    let cy = iy0 + (iy1 - iy0) * 0.58;

    let alpha_deg = (y_cut / r).clamp(-1.0, 1.0).asin().to_degrees();
    sheet.add_arc(
        "PV_OUTLINE",
        cx,
        cy,
        r,
        180.0 - alpha_deg,
        360.0 + alpha_deg,
    );
    sheet.add_line(
        "PV_OUTLINE",
        cx - half_chord,
        cy + y_cut,
        cx + half_chord,
        cy + y_cut,
    );
    sheet.add_line("PV_CENTER", cx - r * 1.12, cy, cx + r * 1.12, cy);
    sheet.add_line("PV_CENTER", cx, cy - r * 1.12, cx, cy + r * 1.12);
    sheet.add_circle("PV_OUTLINE", cx, cy - r * 0.88, 10.0);

    sheet.add_horizontal_dim(
        cx - r,
        cx + r,
        cy - r,
        cy - r - 14.0 * scale,
        th,
        format!("Φ{baffle_od:.1} (0/-{od_tol:.1})"),
    );
    sheet.add_vertical_dim(
        cy - r,
        cy + y_cut,
        cx + r,
        cx + r + 16.0 * scale,
        th,
        format!("保留高 H={:.1} (切口 {:.0}%)", r + y_cut, cut * 100.0),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("单弓形折流板  厚 δ={min_thk:.0}mm  共 {quantity} 块"),
    );

    let notes = vec![
        format!(
            "折流板外径 Φ{baffle_od:.1} (0/-{od_tol:.1})mm，最小板厚 δ≥{min_thk:.0}mm（GB/T 151-2014 6.8.2）。"
        ),
        format!(
            "折流板管孔 Φ{hole_d:.2} (+{hole_tol:.2}/0)mm，两面孔口倒角 1×45° 去毛刺，严禁划伤换热管。"
        ),
        "卧式/立式折流板最低处按图开设排液孔（Φ20），相邻折流板切口 180° 交替组装。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 1C. 管箱分程隔板下料图（A3：贴合 2:1 椭圆封头弧段 + 直筒段轮廓下料图）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_pass_partition_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    channel_di_mm: f64,
    straight_len_mm: f64,
    thickness_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let w = (channel_di_mm - 4.0).max(160.0);
    let dome_h = (channel_di_mm * 0.25 - 2.0).max(40.0);
    let total_h = straight_len_mm + dome_h;
    let auto_scale = (total_h.max(w) / 170.0).clamp(2.0, 20.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} (分程隔板下料图)"),
        material,
        quantity,
        "GB/T 151-2014",
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.45;
    let base_y = iy0 + (iy1 - iy0) * 0.36;
    let half_w = w * 0.5;

    let mut pts = Vec::with_capacity(36);
    pts.push((cx - half_w, base_y + total_h));
    pts.push((cx - half_w, base_y + dome_h));
    for i in 0..=28 {
        let theta = PI + (i as f64 / 28.0) * PI;
        pts.push((
            cx + half_w * theta.cos(),
            base_y + dome_h + dome_h * theta.sin(),
        ));
    }
    pts.push((cx + half_w, base_y + total_h));
    pts.push((cx - half_w, base_y + total_h));
    sheet.add_polyline("PV_OUTLINE", pts, false);
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 12.0 * scale,
        cx,
        base_y + total_h + 12.0 * scale,
    );
    sheet.add_horizontal_dim(
        cx - half_w,
        cx + half_w,
        base_y + total_h,
        base_y + total_h + 12.0 * scale,
        th,
        format!("宽 W={w:.0}"),
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + total_h,
        cx - half_w,
        cx - half_w - 16.0 * scale,
        th,
        format!("总长 L={total_h:.0} (弧高{dome_h:.0}+直段{straight_len_mm:.0})"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 18.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("分程隔板展开轮廓  板厚 δ={thickness_mm:.0}mm"),
    );

    let notes = vec![
        format!(
            "分程隔板按管箱内径 Di={channel_di_mm:.0}mm 与 2:1 椭圆封头内壁配作下料，板厚 δ={thickness_mm:.0}mm。"
        ),
        "隔板与管箱内壁采用双面连续角焊，焊脚 K≥0.7δ；密封端面与管箱法兰密封面加工平齐（Ra3.2）。"
            .to_string(),
        "下料后检查平面度 ≤2mm，焊后按管箱压力进行渗透检测（PT）合格。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}
