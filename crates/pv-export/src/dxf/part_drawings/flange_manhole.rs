//! 法兰与人孔部件图：设备/接管法兰（螺栓孔正视图+半剖密封面）、人孔/手孔成套详图（HG/T 21515~21535）
//!
//! 由原 `part_drawings.rs` 机械拆分而来（提交1 纯重构，零行为变化）。

use std::f64::consts::PI;

use super::PartDrawOverrides;
use super::common::{draw_part_notes, setup_part_sheet_frame};
use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::PvDocument;
use pv_standards::{StandardsCatalog, oblong_manhole_short_axis_mm};

/// 3. 法兰 / 人孔部件图（A3：螺栓孔均布正视图 + 半剖密封面图）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_flange_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    id_mm: f64,
    od_mm: f64,
    thickness_mm: f64,
    facing: &str,
    std_ref: &str,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let auto_scale = (od_mm / 160.0).clamp(2.0, 20.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} (部件图)"),
        material,
        quantity,
        std_ref,
        over.lang,
    );
    let th = 3.0 * scale;
    let r_out = od_mm * 0.5;
    let r_in = (id_mm * 0.5).min(r_out * 0.78);
    let r_bcd = (r_out + r_in) * 0.54;
    let r_rf = r_in + (r_bcd - r_in) * 0.62;
    let bolt_count = if od_mm >= 900.0 {
        24
    } else if od_mm >= 550.0 {
        16
    } else {
        12
    };
    let bolt_r = ((r_out - r_bcd) * 0.28).clamp(9.0, 18.0);

    // 左侧正视图
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let cy = iy0 + (iy1 - iy0) * 0.58;
    sheet.add_circle("PV_OUTLINE", cx, cy, r_out);
    sheet.add_circle("PV_CENTER", cx, cy, r_bcd);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_rf);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_in);
    sheet.add_line("PV_CENTER", cx - r_out * 1.1, cy, cx + r_out * 1.1, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_out * 1.1, cx, cy + r_out * 1.1);
    for k in 0..bolt_count {
        let ang = ((k as f64) + 0.5) * (2.0 * PI / (bolt_count as f64));
        sheet.add_circle(
            "PV_OUTLINE",
            cx + r_bcd * ang.cos(),
            cy + r_bcd * ang.sin(),
            bolt_r,
        );
    }
    sheet.add_horizontal_dim(
        cx - r_out,
        cx + r_out,
        cy - r_out,
        cy - r_out - 12.0 * scale,
        th,
        format!("D=Φ{od_mm:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - r_bcd,
        cx + r_bcd,
        cy + r_out,
        cy + r_out + 10.0 * scale,
        th * 0.9,
        format!(
            "BCD=Φ{:.0} ({bolt_count}×Φ{:.0})",
            r_bcd * 2.0,
            bolt_r * 2.0
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_out - 22.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        "法兰正视图",
    );

    // 右侧全剖截面图
    let sx = ix0 + (ix1 - ix0) * 0.70;
    let flg_t = thickness_mm.max(24.0);
    let rf_h = (flg_t * 0.12).clamp(2.0, 5.0);
    // 上下法兰实体截面
    sheet.add_rect("PV_OUTLINE", sx, cy + r_in, flg_t, r_out - r_in);
    sheet.add_rect("PV_OUTLINE", sx, cy - r_out, flg_t, r_out - r_in);
    // 突面密封台
    sheet.add_rect("PV_OUTLINE", sx - rf_h, cy + r_in, rf_h, r_rf - r_in);
    sheet.add_rect("PV_OUTLINE", sx - rf_h, cy - r_rf, rf_h, r_rf - r_in);
    sheet.add_line(
        "PV_CENTER",
        sx - 14.0 * scale,
        cy,
        sx + flg_t + 14.0 * scale,
        cy,
    );
    sheet.add_horizontal_dim(
        sx,
        sx + flg_t,
        cy - r_out,
        cy - r_out - 12.0 * scale,
        th,
        format!("C={flg_t:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        sx + flg_t * 0.5,
        cy - r_out - 22.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        format!("剖视图 ({facing} 密封面)"),
    );

    let notes = vec![
        format!("密封面型式 {facing}，表面粗糙度 Ra3.2~6.3μm，严禁存在径向沟槽或划痕。"),
        format!("螺栓孔均布跨主轴中心线对称布置，共 {bolt_count} 孔，位置度 Φ1.0mm。"),
        "锻件按 NB/T 47008-2017 II/III级供货，100% UT 检验合格。".to_string(),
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

/// 3B. 人孔 / 手孔成套部件详图，仅在标准表存在精确规格时输出尺寸图
#[allow(clippy::too_many_arguments)]
pub(super) fn build_manhole_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    is_handhole: bool,
    dn_mm: f64,
    pn_mpa: f64,
    has_repad: bool,
    mh_std_hint: &str,
    mh_face_hint: &str,
    flange_face_fallback: &str,
    open_dir: &str,
    custom_h1_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let std_opt = if mh_std_hint.trim().is_empty() {
        None
    } else {
        Some(mh_std_hint.trim())
    };
    let face_opt = if !mh_face_hint.trim().is_empty() {
        Some(mh_face_hint.trim())
    } else if !flange_face_fallback.trim().is_empty() {
        Some(flange_face_fallback.trim())
    } else {
        None
    };
    let requested_dn = dn_mm.round().max(100.0) as u32;
    let candidate = StandardsCatalog::find_manhole_handhole_exact(
        is_handhole,
        std_opt,
        face_opt,
        requested_dn,
        pn_mpa,
    );
    let rec = candidate.filter(|r| {
        r.dn_mm == requested_dn
            && (!is_handhole || (f64::from(requested_dn) - dn_mm).abs() <= 1e-6)
            && (r.pn_mpa - pn_mpa).abs() <= 1e-6
            // 用户显式指定人孔标准时强制一致；未指定（查表降级链按 DN/PN/密封面
            // 精确命中）时放行，避免「无 hint 即作废命中」误入尺寸待定兜底图
            && std_opt.is_none_or(|standard| {
                r.standard.eq_ignore_ascii_case(standard)
                    || r.series_code.eq_ignore_ascii_case(standard)
            })
            && face_opt.is_none_or(|facing| r.facing.eq_ignore_ascii_case(facing))
    });
    let Some(rec) = rec else {
        let paper = over.paper.unwrap_or(PaperSize::A3);
        let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
            paper,
            over.forced_scale.unwrap_or(1.0),
            doc,
            part_no,
            &format!("{part_name} (尺寸待定)"),
            material,
            quantity,
            "标准规格未匹配",
            over.lang,
        );
        let text_x = (ix0 + ix1) * 0.5;
        let text_y = iy0 + (iy1 - iy0) * 0.68;
        sheet.add_text(
            "PV_TEXT",
            text_x,
            text_y,
            5.0,
            0.0,
            TextAlign::Center,
            format!(
                "未收录标准尺寸：{} DN{} PN{:.3}MPa",
                if mh_std_hint.trim().is_empty() {
                    "未指定标准"
                } else {
                    mh_std_hint.trim()
                },
                requested_dn,
                pn_mpa
            ),
        );
        sheet.add_text(
            "PV_TEXT",
            text_x,
            text_y - 12.0,
            5.0,
            0.0,
            TextAlign::Center,
            "尺寸未定，本图不可用于制造",
        );
        return sheet;
    };

    if let Some(row) = pv_standards::HANDHOLE_TABLE_ROWS
        .iter()
        .find(|row| std::ptr::eq(&row.assembly, rec))
    {
        let paper = over.paper.unwrap_or(PaperSize::A3);
        let (mut sheet, (ix0, iy0, _, iy1)) = setup_part_sheet_frame(
            paper,
            over.forced_scale.unwrap_or(1.0),
            doc,
            part_no,
            part_name,
            material,
            quantity,
            rec.standard,
            over.lang,
        );
        let mut data = vec![
            format!(
                "{} 表 2.0.3（印刷 {} / PDF {}）",
                rec.standard, row.printed_page, row.pdf_page
            ),
            format!(
                "DN {} / PN {} MPa  {}  {}",
                rec.dn_mm, rec.pn_mpa, rec.open_mechanism, rec.facing
            ),
            format!(
                "筒节 Φ{} × {} mm，盖 Φ{} × {} mm，H1 {} mm",
                rec.neck_od_mm,
                rec.neck_thk_mm,
                row.cover_od_mm,
                rec.cover_thk_mm,
                rec.total_height_mm
            ),
        ];
        if rec.flange_od_mm > 0.0 {
            data.push(format!(
                "法兰或座圈 Φ{} × {} mm，定位圆 Φ{} mm",
                rec.flange_od_mm, rec.flange_thk_mm, rec.bolt_circle_mm
            ));
        }
        if !rec.bolt_spec.is_empty() {
            data.push(if rec.bolt_length_mm > 0.0 {
                format!("紧固件 {}，长 {} mm", rec.bolt_spec, rec.bolt_length_mm)
            } else {
                format!("紧固件 {}", rec.bolt_spec)
            });
        }
        data.push(format!(
            "表列成套质量 {} kg（{}）",
            rec.mass_kg, row.material_classes
        ));
        data.push("手孔选型尺寸，制造详图见对应分册。".to_string());
        for (i, line) in data.into_iter().enumerate() {
            sheet.add_text(
                "PV_TEXT",
                ix0 + 12.0,
                iy0 + (iy1 - iy0) * 0.80 - i as f64 * 10.0,
                3.5,
                0.0,
                TextAlign::Left,
                line,
            );
        }
        return sheet;
    }

    let std_ref = rec.standard;
    let mech = rec.open_mechanism;
    let facing = rec.facing;
    let od_mm = rec.flange_od_mm;
    let bcd_mm = rec.bolt_circle_mm;
    let bolt_count = rec.bolt_count.clamp(6, 28);
    let bolt_hole_mm = rec.bolt_hole_dia_mm;
    let bolt_spec = rec.bolt_spec;
    let bolt_len_mm = rec.bolt_length_mm;
    let flg_thk = rec.flange_thk_mm.max(16.0);
    let cover_thk = rec.cover_thk_mm.max(14.0);
    let h1_mm = if custom_h1_mm > 50.0 {
        custom_h1_mm
    } else {
        rec.total_height_mm
    };
    let h3_arm_mm = rec.h3_arm_mm;
    let h4_face_mm = rec.h4_face_mm;
    let neck_thk = rec.neck_thk_mm.max(6.0);
    let repad_od = rec.repad_od_mm;
    let gasket_std = rec.gasket_std;
    let mass_kg = rec.mass_kg;

    // 标准表 h3_arm_mm 为从壳体基线至吊臂顶端的外廓总高 H3（应大于 H1）
    let h3_total_mm = if h3_arm_mm > h1_mm + 20.0 {
        h3_arm_mm
    } else {
        0.0
    };
    let span = od_mm
        .max(h3_total_mm.max(h1_mm + cover_thk + 120.0))
        .max(420.0);
    let scale = (span / 150.0).clamp(2.0, 15.0).ceil();
    let kind_lbl = if is_handhole {
        "手孔部件详图"
    } else {
        "人孔部件详图"
    };
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} ({kind_lbl})"),
        material,
        quantity,
        std_ref,
        over.lang,
    );
    let th = 3.0 * scale;
    let r_out = od_mm * 0.5;
    let r_in = (dn_mm * 0.5).min(r_out * 0.78);
    let r_neck_o = (r_in + neck_thk).min(r_out * 0.84);
    let r_bcd = (bcd_mm * 0.5).clamp(r_neck_o + 10.0, r_out - 14.0);
    let r_rf = (r_in + (r_bcd - r_in) * 0.62).max(r_neck_o + 4.0);

    // 左侧：主视图（筒体基线 + 补强圈 + 接管/锥颈 + 法兰 + 密封台阶 + 盲盖 + 1:1 启闭机构）
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let base_y = iy0 + (iy1 - iy0) * 0.34;
    let shell_span = r_out * 1.25;
    sheet.add_line(
        "PV_OUTLINE",
        cx - shell_span,
        base_y,
        cx + shell_span,
        base_y,
    );
    if has_repad || repad_od > 1.0 {
        let rp_r = (if repad_od > 1.0 {
            repad_od * 0.5
        } else {
            r_out * 1.05
        })
        .min(shell_span * 0.95);
        let rp_t = rec.repad_thk_mm.max(8.0);
        sheet.add_rect("PV_OUTLINE", cx - rp_r, base_y, rp_r - r_neck_o, rp_t);
        sheet.add_rect("PV_OUTLINE", cx + r_neck_o, base_y, rp_r - r_neck_o, rp_t);
    }

    let flg_top_y = base_y + h1_mm;
    let flg_bot_y = flg_top_y - flg_thk;
    let hub_h = (h4_face_mm - flg_thk).clamp(0.0, (flg_bot_y - base_y) * 0.55);
    let hub_bot_y = flg_bot_y - hub_h;
    let r_hub_top = (r_neck_o + hub_h * 0.28).min(r_bcd - 12.0);

    sheet.add_line(
        "PV_OUTLINE",
        cx - r_neck_o,
        base_y,
        cx - r_neck_o,
        hub_bot_y,
    );
    sheet.add_line(
        "PV_OUTLINE",
        cx + r_neck_o,
        base_y,
        cx + r_neck_o,
        hub_bot_y,
    );
    if hub_h > 2.0 {
        sheet.add_line(
            "PV_OUTLINE",
            cx - r_neck_o,
            hub_bot_y,
            cx - r_hub_top,
            flg_bot_y,
        );
        sheet.add_line(
            "PV_OUTLINE",
            cx + r_neck_o,
            hub_bot_y,
            cx + r_hub_top,
            flg_bot_y,
        );
    }
    sheet.add_line("PV_HIDDEN", cx - r_in, base_y, cx - r_in, flg_top_y);
    sheet.add_line("PV_HIDDEN", cx + r_in, base_y, cx + r_in, flg_top_y);

    sheet.add_rect("PV_OUTLINE", cx - r_out, flg_bot_y, od_mm, flg_thk);
    let rf_h = if facing.eq_ignore_ascii_case("FF") {
        0.0
    } else {
        4.0
    };
    if rf_h > 0.0 {
        sheet.add_rect("PV_WELD", cx - r_rf, flg_top_y, r_rf * 2.0, rf_h);
    }
    let cover_bot_y = flg_top_y + rf_h;
    let cover_top_y = cover_bot_y + cover_thk;
    sheet.add_rect("PV_OUTLINE", cx - r_out, cover_bot_y, od_mm, cover_thk);

    for s in [-1.0_f64, 1.0_f64] {
        let bx = cx + s * r_bcd;
        sheet.add_line("PV_CENTER", bx, flg_bot_y - 18.0, bx, cover_top_y + 22.0);
    }
    let dir_sign = if open_dir.contains("左") {
        -1.0_f64
    } else {
        1.0_f64
    };
    let is_davit = mech.contains("吊盖") || mech.contains("吊柱");
    let is_handwheel = mech.contains("快开") || mech.contains("手轮");
    let is_atm_blind = mech.contains("常压") && !is_handwheel;
    let davit_arm_y = if h3_total_mm > 0.0 {
        (base_y + h3_total_mm).max(cover_top_y + 75.0)
    } else {
        cover_top_y + 115.0
    };
    let center_top_y = if is_davit {
        davit_arm_y + 20.0
    } else if is_handwheel {
        cover_top_y + 105.0
    } else {
        cover_top_y + 52.0
    };
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 18.0 * scale,
        cx,
        center_top_y + 14.0 * scale,
    );

    if is_davit {
        let sleeve_x = cx + dir_sign * (r_out + 24.0);
        let arm_y = davit_arm_y;
        sheet.add_rect("PV_OUTLINE", sleeve_x - 16.0, flg_bot_y - 45.0, 32.0, 95.0);
        sheet.add_polyline(
            "PV_OUTLINE",
            vec![
                (cx + dir_sign * r_neck_o, flg_bot_y - 45.0),
                (sleeve_x - dir_sign * 16.0, flg_bot_y - 45.0),
                (sleeve_x - dir_sign * 16.0, flg_bot_y),
            ],
            false,
        );
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (sleeve_x, flg_bot_y + 50.0),
                (sleeve_x, arm_y),
                (cx, arm_y),
                (cx, cover_top_y),
            ],
            false,
        );
        sheet.add_rect("PV_OUTLINE", cx - 14.0, arm_y + 2.0, 28.0, 14.0);
        for s in [-1.0_f64, 1.0_f64] {
            let hx = cx + s * (r_in * 0.62);
            sheet.add_polyline(
                "PV_OUTLINE",
                vec![
                    (hx - 18.0, cover_top_y),
                    (hx - 18.0, cover_top_y + 28.0),
                    (hx + 18.0, cover_top_y + 28.0),
                    (hx + 18.0, cover_top_y),
                ],
                false,
            );
        }
    } else if is_handwheel {
        let hw_y = cover_top_y + 85.0;
        sheet.add_rect("PV_OUTLINE", cx - 10.0, cover_top_y, 20.0, 85.0);
        sheet.add_rect("PV_WELD", cx - r_in * 0.55, hw_y, r_in * 1.1, 16.0);
        let hx = cx + dir_sign * (r_out + 18.0);
        sheet.add_rect(
            "PV_OUTLINE",
            hx - 12.0,
            flg_bot_y,
            24.0,
            flg_thk + rf_h + cover_thk,
        );
    } else if is_atm_blind {
        for s in [-1.0_f64, 1.0_f64] {
            let hx = cx + s * (r_in * 0.55);
            sheet.add_polyline(
                "PV_WELD",
                vec![
                    (hx - 24.0, cover_top_y),
                    (hx - 24.0, cover_top_y + 36.0),
                    (hx + 24.0, cover_top_y + 36.0),
                    (hx + 24.0, cover_top_y),
                ],
                false,
            );
        }
    } else {
        let hx = cx + dir_sign * (r_out + 22.0);
        sheet.add_rect(
            "PV_OUTLINE",
            hx - 14.0,
            flg_bot_y - 8.0,
            28.0,
            flg_thk + rf_h + cover_thk + 16.0,
        );
        sheet.add_line(
            "PV_WELD",
            cx + dir_sign * r_out,
            cover_bot_y + cover_thk * 0.5,
            hx,
            cover_bot_y + cover_thk * 0.5,
        );
        sheet.add_line("PV_CENTER", hx, flg_bot_y - 22.0, hx, cover_top_y + 26.0);
        let ux = cx - dir_sign * (r_in * 0.62);
        sheet.add_polyline(
            "PV_OUTLINE",
            vec![
                (ux - 22.0, cover_top_y),
                (ux - 22.0, cover_top_y + 34.0),
                (ux + 22.0, cover_top_y + 34.0),
                (ux + 22.0, cover_top_y),
            ],
            false,
        );
    }

    let requests_oblong = std_ref.contains("21526") || mech.contains("长圆");
    let requested_dn = dn_mm.round().max(0.0) as u32;
    let oblong_b_in = if requests_oblong && (dn_mm - f64::from(requested_dn)).abs() < 1e-6 {
        oblong_manhole_short_axis_mm(requested_dn).map(f64::from)
    } else {
        None
    };
    let is_oblong = oblong_b_in.is_some();
    let oblong_b_in = oblong_b_in.unwrap_or(dn_mm);
    let oblong_half_flat = if is_oblong {
        ((dn_mm - oblong_b_in) * 0.5).max(30.0)
    } else {
        0.0
    };
    let dim_d_lbl = if is_oblong {
        format!(
            "A×B={od_mm:.0}×{:.0} ({dn_mm:.0}×{oblong_b_in:.0})",
            (od_mm - 2.0 * oblong_half_flat).max(oblong_b_in + 60.0)
        )
    } else {
        format!("D=Φ{od_mm:.0} (DN{dn_mm:.0})")
    };

    sheet.add_horizontal_dim(
        cx - r_out,
        cx + r_out,
        base_y,
        base_y - 14.0 * scale,
        th,
        dim_d_lbl,
    );
    sheet.add_vertical_dim(
        base_y,
        flg_top_y,
        cx - r_out,
        cx - r_out - 16.0 * scale,
        th,
        format!("H1={h1_mm:.0}"),
    );
    if is_davit && h3_total_mm > 0.0 {
        sheet.add_vertical_dim(
            base_y,
            davit_arm_y,
            cx + r_out,
            cx + r_out + 20.0 * scale,
            th * 0.9,
            format!("H3={h3_total_mm:.0}"),
        );
    }
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 24.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        format!("主视图 ({mech} · {facing} · H4={h4_face_mm:.0})"),
    );

    // 右侧：俯视图（圆形或 HG/T 21526 长圆跑道型外廓 + BCD 均布螺栓孔 + 吊臂/转轴投影）
    let rx = ix0 + (ix1 - ix0) * 0.72;
    let ry = iy0 + (iy1 - iy0) * 0.56;
    let bolt_r = (bolt_hole_mm * 0.5).clamp(7.0, 18.0);
    if is_oblong {
        let hf = oblong_half_flat;
        let ob_r_out = (r_out - hf).max(oblong_b_in * 0.5 + 24.0);
        let ob_r_in = oblong_b_in * 0.5;
        let ob_r_bcd = (r_bcd - hf).clamp(ob_r_in + 14.0, ob_r_out - 14.0);
        let ob_r_rf = (ob_r_in + (ob_r_bcd - ob_r_in) * 0.62).max(ob_r_in + 10.0);

        let add_racetrack = |s: &mut DrawingSheet, layer: &'static str, r: f64| {
            s.add_arc(layer, rx, ry + hf, r, 0.0, 180.0);
            s.add_arc(layer, rx, ry - hf, r, 180.0, 360.0);
            s.add_line(layer, rx - r, ry - hf, rx - r, ry + hf);
            s.add_line(layer, rx + r, ry - hf, rx + r, ry + hf);
        };
        add_racetrack(&mut sheet, "PV_OUTLINE", ob_r_out);
        add_racetrack(&mut sheet, "PV_CENTER", ob_r_bcd);
        add_racetrack(&mut sheet, "PV_OUTLINE", ob_r_rf);
        add_racetrack(&mut sheet, "PV_HIDDEN", ob_r_in);
        sheet.add_line(
            "PV_CENTER",
            rx - ob_r_out * 1.15,
            ry,
            rx + ob_r_out * 1.15,
            ry,
        );
        sheet.add_line(
            "PV_CENTER",
            rx,
            ry - (ob_r_out + hf) * 1.12,
            rx,
            ry + (ob_r_out + hf) * 1.12,
        );

        let straight_len = 2.0 * hf;
        let arc_len = PI * ob_r_bcd;
        let perim = 2.0 * straight_len + 2.0 * arc_len;
        let step = perim / f64::from(bolt_count);
        for k in 0..bolt_count {
            let mut s = ((f64::from(k) + 0.5) * step) % perim;
            let (bx, by) = if s < straight_len {
                (ob_r_bcd, -hf + s)
            } else {
                s -= straight_len;
                if s < arc_len {
                    let a = (s / arc_len) * PI;
                    (ob_r_bcd * a.cos(), hf + ob_r_bcd * a.sin())
                } else {
                    s -= arc_len;
                    if s < straight_len {
                        (-ob_r_bcd, hf - s)
                    } else {
                        s -= straight_len;
                        let a = PI + (s / arc_len) * PI;
                        (ob_r_bcd * a.cos(), -hf + ob_r_bcd * a.sin())
                    }
                }
            };
            sheet.add_circle("PV_OUTLINE", rx + bx, ry + by, bolt_r);
        }
        let px = rx + dir_sign * (ob_r_out + 22.0);
        sheet.add_circle("PV_WELD", px, ry, 18.0);
        sheet.add_horizontal_dim(
            rx - ob_r_bcd,
            rx + ob_r_bcd,
            ry + ob_r_out + hf,
            ry + ob_r_out + hf + 12.0 * scale,
            th * 0.9,
            format!(
                "螺栓中心线 {:.0}×{:.0} ({bolt_count}×Φ{bolt_hole_mm:.0})",
                bcd_mm,
                (bcd_mm - 2.0 * hf).max(oblong_b_in + 20.0)
            ),
        );
    } else {
        sheet.add_circle("PV_OUTLINE", rx, ry, r_out);
        sheet.add_circle("PV_CENTER", rx, ry, r_bcd);
        sheet.add_circle("PV_OUTLINE", rx, ry, r_rf);
        sheet.add_circle("PV_HIDDEN", rx, ry, r_in);
        sheet.add_line("PV_CENTER", rx - r_out * 1.12, ry, rx + r_out * 1.12, ry);
        sheet.add_line("PV_CENTER", rx, ry - r_out * 1.12, rx, ry + r_out * 1.12);
        for k in 0..bolt_count {
            let ang = ((k as f64) + 0.5) * (2.0 * PI / f64::from(bolt_count));
            sheet.add_circle(
                "PV_OUTLINE",
                rx + r_bcd * ang.cos(),
                ry + r_bcd * ang.sin(),
                bolt_r,
            );
        }
        if is_davit {
            let px = rx + dir_sign * (r_out + 24.0);
            sheet.add_circle("PV_OUTLINE", px, ry, 20.0);
            sheet.add_line("PV_WELD", px, ry, rx, ry);
            sheet.add_circle("PV_WELD", rx, ry, 18.0);
        } else if is_handwheel {
            sheet.add_circle("PV_WELD", rx, ry, r_in * 0.52);
            sheet.add_line("PV_WELD", rx - r_in * 0.52, ry, rx + r_in * 0.52, ry);
            sheet.add_line("PV_WELD", rx, ry - r_in * 0.52, rx, ry + r_in * 0.52);
        } else if !is_atm_blind {
            let px = rx + dir_sign * (r_out + 22.0);
            sheet.add_circle("PV_WELD", px, ry, 18.0);
        }
        sheet.add_horizontal_dim(
            rx - r_bcd,
            rx + r_bcd,
            ry + r_out,
            ry + r_out + 12.0 * scale,
            th * 0.9,
            format!("BCD=Φ{bcd_mm:.0} ({bolt_count}×Φ{bolt_hole_mm:.0})"),
        );
    }
    sheet.add_text(
        "PV_TEXT",
        rx,
        ry - r_out - 14.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        format!(
            "俯视图 (开盖方向:{})",
            if open_dir.trim().is_empty() {
                "按方位图"
            } else {
                open_dir.trim()
            }
        ),
    );

    let pn_lbl = if pn_mpa > 0.0 {
        format!("PN{pn_mpa:.1}MPa")
    } else {
        "常压".to_string()
    };
    let wt_lbl = if mass_kg > 0.1 {
        format!("，成套参考总重 {mass_kg:.1}kg")
    } else {
        String::new()
    };
    let notes = if requests_oblong && !is_oblong {
        vec![format!(
            "警告：HG/T 21526 标准表未收录 DN{dn_mm:.0} 的长圆规格，本图几何仅为占位示意，禁止用于制造。"
        )]
    } else {
        // 规格剥离数量尾缀（库内 bolt_spec 复合「M27×20」），长度单列：
        // 「20 套 M27×120 双头螺柱」避免「M27×20×120」数量/规格歧义
        let bolt_thread = bolt_spec.split('×').next().unwrap_or(bolt_spec);
        vec![
            format!(
                "本{kind_lbl}按 {std_ref} 制造与检验，公称直径 DN{dn_mm:.0}，公称压力 {pn_lbl}，型式 {mech}（{facing} 密封面）{wt_lbl}。"
            ),
            format!(
                "紧固件：{bolt_count} 套 {bolt_thread}×{bolt_len_mm:.0} 双头螺柱及配套螺母，垫片按 {gasket_std} 配套供货，对角均匀紧固。"
            ),
            format!(
                "法兰密封面粗糙度 Ra3.2~6.3μm，法兰厚 C={flg_thk:.0}mm，盲盖厚 δc={cover_thk:.0}mm，接管与法兰对接焊缝 100% MT/PT 检测 I级合格。"
            ),
        ]
    };
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 34.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 设备法兰垫片下料环板零件图（NB/T 47024~47026-2012：内/外圆 + 厚度标注）
///
/// 径向扩径非标垫片按扩径后内外径下料（`radial_expand_mm` 为内外径同步扩大量）。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_gasket_ring_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    od_mm: f64,
    id_mm: f64,
    thickness_mm: f64,
    gasket_std: &str,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let ring_od = od_mm.max(120.0);
    let ring_id = id_mm.clamp(ring_od * 0.3, ring_od - 20.0);
    let r_o = ring_od * 0.5;
    let r_i = ring_id * 0.5;
    let auto_scale = (ring_od / 170.0).clamp(2.0, 20.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper, scale, doc, part_no, part_name, material, quantity, gasket_std, over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.42;
    let cy = iy0 + (iy1 - iy0) * 0.58;

    sheet.add_circle("PV_OUTLINE", cx, cy, r_o);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_i);
    sheet.add_line("PV_CENTER", cx - r_o * 1.15, cy, cx + r_o * 1.15, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_o * 1.15, cx, cy + r_o * 1.15);
    sheet.add_horizontal_dim(
        cx - r_o,
        cx + r_o,
        cy + r_o,
        cy + r_o + 14.0 * scale,
        th,
        format!("Φ{ring_od:.1}"),
    );
    sheet.add_horizontal_dim(
        cx - r_i,
        cx + r_i,
        cy - r_i,
        cy - r_i - 12.0 * scale,
        th,
        format!("Φ{ring_id:.1}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_o - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("垫片环板  厚 δ={thickness_mm:.1}mm"),
    );
    let notes = vec![
        format!(
            "垫片按 {gasket_std} 下料，内径 Φ{ring_id:.1} / 外径 Φ{ring_od:.1}，厚 δ={thickness_mm:.1}mm。"
        ),
        "垫片面应平整无划痕，非金属垫片禁止对接拼接；缠绕垫带内外加强环随环供货。".to_string(),
        "安装前与法兰密封面配检，压缩率与回弹率按 NB/T 47024~47026 出厂证明执行。".to_string(),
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
