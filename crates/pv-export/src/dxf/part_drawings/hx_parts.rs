//! 换热器部件图：管板零件图、折流板零件制造图、管箱分程隔板下料图。
//!
//! 由原 `part_drawings.rs` 机械拆分而来（提交1 纯重构，零行为变化）。

use std::f64::consts::PI;

use super::common::{draw_part_notes, setup_part_sheet_frame};
use super::{PartDrawOverrides, TubeBundleBrief};
use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::PvDocument;
use pv_model::TubeLayoutPattern;
use pv_standards::{
    GB151_CURRENT_STANDARD, TubeBundleGrade, find_gb151_tube_pitch,
    find_gb151_tubesheet_hole_tolerance, gb151_baffle_hole, gb151_baffle_min_thickness_mm,
    gb151_baffle_outer_diameter, gb151_ligament_widths, gb151_project_standard,
};

/// 管板零件图（布管孔位、法兰螺栓孔、分程槽及管孔公差）。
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
    let standard = gb151_project_standard(&doc.meta.design_code);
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
        standard,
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
    // 布管孔位：统一消费共享孔表（与内核布管 / 下料展开 / 正式 BOM 全链路同源，
    // 消灭部件图自带网格的 220 孔截断与排列口径分歧）；无管束附件时退回局部网格
    // TI 级整支独立判定 → I 级精确核 → 其余 II 级：统一消费 pv-model 共享级别解析
    // （历史 contains("I级") 会把 II级/III级 误判为 I级）
    let grade = pv_model::bundle_grade_from_label(&ts_meta.tubesheet_grade);
    let hole = bundle
        .filter(|_| standard == GB151_CURRENT_STANDARD)
        .and_then(|_| find_gb151_tubesheet_hole_tolerance(tube_od, grade));
    let hole_table = doc.first_tube_hole_table();
    let hole_r = hole.map_or(tube_od, |t| t.tubesheet_hole_dia_mm) * 0.5;
    if let Some(tbl) = &hole_table {
        for e in &tbl.entries {
            sheet.add_circle(
                "PV_OUTLINE",
                cx + e.x_mm,
                cy + e.y_mm,
                e.drilled_dia_mm * 0.5,
            );
        }
    } else {
        let dy = if is_tri { pitch * 0.866_025_4 } else { pitch };
        let max_rows = ((r_otl / dy).ceil() as i32).min(12);
        let max_cols = ((r_otl / pitch).ceil() as i32).min(12);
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
                let hx = (col as f64) * pitch + x_shift;
                if hx.hypot(hy) + hole_r <= r_otl {
                    sheet.add_circle("PV_OUTLINE", cx + hx, cy + hy, hole_r);
                }
            }
        }
    }

    let groove_w = if ts_meta.tubesheet_groove_width_mm > 2.0 {
        ts_meta.tubesheet_groove_width_mm
    } else {
        12.0
    };
    let groove_d = if ts_meta.tubesheet_groove_depth_mm > 1.0 {
        ts_meta.tubesheet_groove_depth_mm
    } else {
        5.0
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
        TubeBundleGrade::GradeTI => "TI 级",
        TubeBundleGrade::GradeI => "I 级",
        TubeBundleGrade::GradeII => "II 级",
    };
    let mut notes = vec![hole.map_or_else(
        || format!("管孔直径及公差待按 {standard} 和设计文件确认，图示孔位仅供参考。"),
        |t| {
            format!(
                "钢制 {grade_lbl}管束管孔 Φ{:.2} ({:+.2}/{:+.2}) mm（{standard}）。",
                t.tubesheet_hole_dia_mm,
                t.tubesheet_hole_upper_tol_mm,
                t.tubesheet_hole_lower_tol_mm,
            )
        },
    )];
    if let Some((allowed, minimum)) =
        hole.and_then(|t| gb151_ligament_widths(t, pitch, thickness_mm))
    {
        notes.push(format!("管中心距 t={pitch:.1} mm，孔桥允许宽度≥{allowed:.2} mm，最小宽度≥{minimum:.2} mm（9.4.5）。"));
    }
    if bundle.is_some()
        && standard == GB151_CURRENT_STANDARD
        && let Some(row) = find_gb151_tube_pitch(tube_od)
    {
        notes.push(format!(
            "分程隔板槽两侧相邻管中心距参考值 {:.0} mm（表 7-2）。",
            row.partition_adjacent_pitch_mm
        ));
    }
    notes.push(if ts_meta.tubesheet_groove_width_mm > 2.0 && ts_meta.tubesheet_groove_depth_mm > 1.0 {
        format!("分程隔板槽宽 {groove_w:.0} mm，槽深 {groove_d:.0} mm，槽面积约 {groove_area_mm2:.0} mm²。")
    } else {
        "分程隔板槽宽、槽深待按垫片及设计文件确定。".to_string()
    });
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 38.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 折流板零件制造图（单弓形切口及尺寸公差）。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_baffle_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    shell_di_mm: f64,
    tube_od_mm: f64,
    _pitch_mm: f64,
    cut_ratio: f64,
    unsupported_span_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let standard = gb151_project_standard(&doc.meta.design_code);
    let dn = (standard == GB151_CURRENT_STANDARD).then_some(shell_di_mm);
    let outer = dn.and_then(gb151_baffle_outer_diameter);
    let baffle_od = outer.map_or(shell_di_mm, |(diameter, _)| diameter);
    let min_thk = dn.and_then(|d| gb151_baffle_min_thickness_mm(d, unsupported_span_mm));
    let hole = dn
        .and_then(|_| gb151_baffle_hole(tube_od_mm, unsupported_span_mm, TubeBundleGrade::GradeII));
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
        standard,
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
        outer.map_or_else(
            || "外径待确认".into(),
            |(od, tol)| format!("Φ{od:.1} (0/-{tol:.1})"),
        ),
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
        format!("单弓形折流板  共 {quantity} 块"),
    );

    let notes = vec![
        "折流板外径按一般情况查表。管材成壳或浮头结构按表 7-28 注及设计文件确认。".to_string(),
        min_thk.map_or_else(
            || "折流板最小厚度待设计确认。".into(),
            |t| format!("折流板最小名义厚度 {t:.0} mm（{standard} 表 7-29）。"),
        ),
        hole.map_or_else(
            || "折流板管孔尺寸及允许偏差待设计确认。".into(),
            |(d, t)| format!("钢制 II 级管束折流板管孔 Φ{d:.2} (+{t:.2}/0) mm（表 7-32）。"),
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
        gb151_project_standard(&doc.meta.design_code),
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

/// 浮头钩圈组件零件图（GB/T 151-2014 浮头式换热器：整圆环板 + 卡爪示意）
///
/// 钩圈内径按浮头管板外径滑配合、外径按外头盖法兰内径推导（参数化推导，
/// 不引入无官方依据数值；卡爪数量与尺寸以总图技术要求为准，图面仅示意）。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_hook_ring_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    od_mm: f64,
    thickness_mm: f64,
    kind_label: &str,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let ring_od = od_mm.max(300.0);
    // 钩圈内径 = 钩住管板的外径滑配合（留 2mm 直径间隙，工艺配作口径）
    let ring_id = (ring_od - 2.0).max(ring_od * 0.55);
    let r_o = ring_od * 0.5;
    let r_i = ring_id * 0.5;

    let auto_scale = (ring_od / 170.0).clamp(2.0, 20.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A2);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        part_name,
        material,
        quantity,
        gb151_project_standard(&doc.meta.design_code),
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.44;
    let cy = iy0 + (iy1 - iy0) * 0.60;

    // 环板俯视：外圆 + 内圆 + 四象限中心线
    sheet.add_circle("PV_OUTLINE", cx, cy, r_o);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_i);
    sheet.add_line("PV_CENTER", cx - r_o * 1.15, cy, cx + r_o * 1.15, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_o * 1.15, cx, cy + r_o * 1.15);
    // 卡爪示意（沿内圆均布 4 处内凸弧块）
    for i in 0..4 {
        let a = std::f64::consts::TAU * (i as f64) / 4.0;
        let px = cx + (r_i) * a.cos();
        let py = cy + (r_i) * a.sin();
        sheet.add_arc(
            "PV_OUTLINE",
            px,
            py,
            r_i * 0.10,
            (a.to_degrees() + 90.0).rem_euclid(360.0),
            (a.to_degrees() + 270.0).rem_euclid(360.0),
        );
    }
    // 直径标注
    sheet.add_horizontal_dim(
        cx - r_o,
        cx + r_o,
        cy + r_o,
        cy + r_o + 14.0 * scale,
        th,
        format!("Φ{ring_od:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - r_i,
        cx + r_i,
        cy - r_i,
        cy - r_i - 12.0 * scale,
        th,
        format!("Φ{ring_id:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_o - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("{kind_label}  环板厚 δ={thickness_mm:.0}mm"),
    );

    let notes = vec![
        format!(
            "钩圈按浮头管板外径滑配合下料，内径 Φ{ring_id:.0}（配作），板厚 δ={thickness_mm:.0}mm。"
        ),
        "钩圈与浮头盖螺栓紧固后与管板背面前后钩紧，卡爪数量与断面尺寸按设备总图技术要求执行。"
            .to_string(),
        "加工后整体平面度 ≤2mm，吊装孔边缘倒角去毛刺。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix1 - 110.0 * scale,
        iy1 - 10.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 浮头盖详图（GB/T 151-2014 浮头结构成套拆图）
///
/// 浮头盖为浮头换热器热端封头构件：碟形/椭圆形盖板 + 与浮头管板配合的
/// 管板侧止口搭接带 + 与钩圈紧固的螺栓孔圈。本图按全剖截面（盖板拱高 +
/// 止口搭接 + 垫片位）与螺栓孔俯视分布圆两视图出图。
///
/// 推导口径（纯参数化，不引入无官方依据数值）：
/// - 盖板外径取钩圈内径滑配合口径（同钩圈环板外径 −2mm 配作间隙）；
/// - 管板侧止口外径按浮头管板外径 −2mm 配作，止口搭接深度按
///   max(12, 0.5×盖板厚)（结构与工艺常用搭接口径）；
/// - 钩圈连接螺栓孔分布圆按盖板外径与止口外径的中带推导，孔数取 4 的
///   倍数（跨中心线对称），孔径按 max(20, 0.06×PCD) 圆整 2mm；
/// - 垫片位外/内径按止口外径 + 螺栓孔净带推导。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_floating_head_cover_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    od_mm: f64,
    thickness_mm: f64,
    spigot_od_mm: f64,
    spigot_depth_mm: f64,
    bolt_pcd_mm: f64,
    bolt_count: u32,
    gasket_od_mm: f64,
    gasket_id_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let cover_od = od_mm.max(300.0);
    let cover_t = thickness_mm.max(16.0);
    let spigot_od = spigot_od_mm.max(cover_od * 0.6);
    let spigot_depth = spigot_depth_mm.max(12.0);
    let pcd = bolt_pcd_mm.max((cover_od + spigot_od) * 0.5);
    let r_o = cover_od * 0.5;
    let r_pcd = pcd * 0.5;
    let bolt_d = ((pcd * 0.06).max(20.0) / 2.0).round() * 2.0;
    let bolt_r = (bolt_d * 0.5).min((r_o - r_pcd) * 0.42).max(8.0);

    let auto_scale = (cover_od / 170.0).clamp(2.0, 20.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A2);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        part_name,
        material,
        quantity,
        gb151_project_standard(&doc.meta.design_code),
        over.lang,
    );
    let th = 3.0 * scale;
    // 左：螺栓孔俯视分布
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let cy = iy0 + (iy1 - iy0) * 0.58;
    sheet.add_circle("PV_OUTLINE", cx, cy, r_o);
    sheet.add_circle("PV_OUTLINE", cx, cy, spigot_od * 0.5);
    sheet.add_circle("PV_CENTER", cx, cy, r_pcd);
    sheet.add_line("PV_CENTER", cx - r_o * 1.12, cy, cx + r_o * 1.12, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_o * 1.12, cx, cy + r_o * 1.12);
    let n_bolts = bolt_count.max(8);
    for k in 0..n_bolts {
        let ang = ((k as f64) + 0.5) * (std::f64::consts::TAU / f64::from(n_bolts));
        sheet.add_circle(
            "PV_HOLE",
            cx + r_pcd * ang.cos(),
            cy + r_pcd * ang.sin(),
            bolt_r,
        );
    }
    sheet.add_horizontal_dim(
        cx - r_o,
        cx + r_o,
        cy + r_o,
        cy + r_o + 14.0 * scale,
        th,
        format!("D=Φ{cover_od:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - r_pcd,
        cx + r_pcd,
        cy - r_o,
        cy - r_o - 12.0 * scale,
        th * 0.9,
        format!("BCD=Φ{pcd:.0} ({n_bolts}×Φ{bolt_d:.0})"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_o - 24.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        "浮头盖螺栓孔俯视图",
    );

    // 右：全剖截面（盖板拱形 + 管板侧止口搭接 + 垫片位）
    let sx = ix0 + (ix1 - ix0) * 0.72;
    let crown_h = (cover_od * 0.18).clamp(spigot_depth * 1.2, cover_od * 0.25);
    // 盖板拱形轮廓（折线近似碟形盖：水平法兰带 → 拱肩 → 顶板）
    let r_spigot = spigot_od * 0.5;
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (sx - spigot_depth, cy + r_spigot),
            (sx - spigot_depth, cy + r_o * 0.96),
            (sx + cover_t, cy + r_o * 0.96),
            (sx + cover_t + crown_h * 0.5, cy + r_o * 0.72),
            (sx + cover_t + crown_h, cy + r_spigot * 0.35),
            (sx + cover_t + crown_h, cy - r_spigot * 0.35),
            (sx + cover_t + crown_h * 0.5, cy - r_o * 0.72),
            (sx + cover_t, cy - r_o * 0.96),
            (sx - spigot_depth, cy - r_o * 0.96),
            (sx - spigot_depth, cy - r_spigot),
        ],
        false,
    );
    // 管板侧止口搭接带（左侧内凹矩形）
    sheet.add_rect(
        "PV_OUTLINE",
        sx - spigot_depth,
        cy - r_spigot,
        spigot_depth,
        (r_o * 0.96 - r_spigot) * 2.0,
    );
    // 垫片位（法兰带外缘窄条，上下两段示意）
    let gk_half_od = gasket_od_mm * 0.5;
    let gk_band = ((gasket_od_mm - gasket_id_mm) * 0.5).max(2.0);
    sheet.add_rect(
        "PV_GASKET",
        sx - spigot_depth - 3.0 * scale,
        cy - gk_half_od,
        3.0 * scale,
        gk_band,
    );
    sheet.add_rect(
        "PV_GASKET",
        sx - spigot_depth - 3.0 * scale,
        cy + gasket_id_mm * 0.5,
        3.0 * scale,
        gk_band,
    );
    sheet.add_line(
        "PV_CENTER",
        sx - spigot_depth - 14.0 * scale,
        cy,
        sx + cover_t + crown_h + 14.0 * scale,
        cy,
    );
    sheet.add_horizontal_dim(
        sx + cover_t,
        sx + cover_t + crown_h,
        cy - r_o,
        cy - r_o - 12.0 * scale,
        th,
        format!("拱高 {crown_h:.0}"),
    );
    sheet.add_horizontal_dim(
        sx,
        sx + cover_t,
        cy + r_o,
        cy + r_o + 10.0 * scale,
        th * 0.9,
        format!("δ={cover_t:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        sx + crown_h * 0.5,
        cy - r_o - 24.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        "浮头盖全剖视图",
    );

    let notes = vec![
        format!(
            "浮头盖盖板 Φ{cover_od:.0}×{cover_t:.0}mm，管板侧止口 Φ{spigot_od:.0}（配作）搭接深 {spigot_depth:.0}mm。"
        ),
        format!(
            "钩圈连接螺栓孔 {n_bolts}×Φ{bolt_d:.0} 沿 Φ{pcd:.0} 分布圆均布、跨中心线对称，与钩圈卡爪位配钻。"
        ),
        format!(
            "垫片位 Φ{gasket_od_mm:.0}/Φ{gasket_id_mm:.0}，密封面 Ra3.2；浮头盖与钩圈、浮头管板组装后整体水压试验。"
        ),
        "盖板锻件按 NB/T 47008-2017 II 级供货，拼接对接焊缝 100% RT 检测合格。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix1 - 118.0 * scale,
        iy1 - 10.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 入口防冲板 / 出口破涡器零件图（GB/T 151-2014 / HG/T 20583 内件）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_impingement_plate_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    kind_label: &str,
    size_mm: f64,
    thickness_mm: f64,
    shell_dia_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let plate_w = size_mm.max(150.0);
    let shell_r = (shell_dia_mm * 0.5).max(plate_w * 0.5);
    // 防冲板下料宽 = 特征尺寸 + 两侧折边 40mm（工艺配作口径，折边量以总图为准）
    let blank_w = plate_w + 80.0;
    // 壳体内壁弧板包络高度（正交管口投影近似，弦高由勾股定理推导）
    let chord_half = plate_w * 0.5;
    let sagitta = shell_r
        - (shell_r * shell_r - chord_half * chord_half)
            .max(0.0)
            .sqrt();

    let auto_scale = (blank_w / 170.0).clamp(2.0, 20.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        part_name,
        material,
        quantity,
        gb151_project_standard(&doc.meta.design_code),
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.42;
    let base_y = iy0 + (iy1 - iy0) * 0.42;
    // 图面几何统一经 vm()（mm → 图纸 mm×scale）换算，与图框定位规则一致
    let vm = |v: f64| v * scale;

    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (cx - vm(blank_w * 0.5), base_y + vm(40.0)),
            (cx - vm(blank_w * 0.5 - 40.0), base_y + vm(52.0)),
            (cx + vm(blank_w * 0.5 - 40.0), base_y + vm(52.0)),
            (cx + vm(blank_w * 0.5), base_y + vm(40.0)),
            (cx + vm(blank_w * 0.5), base_y),
            (cx - vm(blank_w * 0.5), base_y),
        ],
        true,
    );
    // 壳体内壁贴合弧示意（点划线）
    sheet.add_arc(
        "PV_CENTER",
        cx,
        base_y - vm(shell_r - 20.0),
        vm(shell_r),
        55.0,
        125.0,
    );
    // 尺寸标注
    sheet.add_horizontal_dim(
        cx - vm(blank_w * 0.5),
        cx + vm(blank_w * 0.5),
        base_y,
        base_y - vm(14.0),
        th,
        format!("下料宽 {blank_w:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - vm(plate_w * 0.5),
        cx + vm(plate_w * 0.5),
        base_y + vm(52.0),
        base_y + vm(64.0),
        th,
        format!("特征宽 {plate_w:.0}"),
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + vm(52.0),
        cx + vm(blank_w * 0.5 + 16.0),
        cx + vm(blank_w * 0.5 + 30.0),
        th,
        format!("折边 40×{thickness_mm:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - vm(26.0),
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("{kind_label}  板厚 δ={thickness_mm:.0}mm  弦高约 {sagitta:.0}"),
    );

    let notes = vec![
        format!(
            "{kind_label}按接管正下方壳体内壁配作下料，特征宽 {plate_w:.0}mm、板厚 δ={thickness_mm:.0}mm。"
        ),
        "防冲板两侧折边 40mm 与壳体内壁贴合满焊，焊后清除飞溅并做 PT 检测。".to_string(),
        "破涡器十字板按对称布置焊接，开口面积以总图管口表为准。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix1 - 110.0 * scale,
        iy1 - 10.0 * scale,
        scale,
        &notes,
    );
    sheet
}
