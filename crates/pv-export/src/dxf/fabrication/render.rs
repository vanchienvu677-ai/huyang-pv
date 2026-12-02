//! 壳体展开分幅、纵环缝避孔排布、马鞍开孔投影与制造图标题栏/坐标表绘制

use super::{FAB_SCALES, FabricationDxfOptions, ShellUnfoldCourse, UnfoldOpening};
use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use std::f64::consts::TAU;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_shell_unfold_course(
    sheet: &mut DrawingSheet,
    course: &ShellUnfoldCourse,
    x0: f64,
    y0: f64,
    plate_width_mm: f64,
    stagger_mm: f64,
    preferred_base_angle_deg: Option<f64>,
    text_h: f64,
    a_seq: &mut usize,
    b_seq: &mut usize,
) {
    let w = course.unfold_length_mm;
    let h = course.length_mm;
    let r_mid = (course.inner_diameter_mm + course.thickness_mm) * 0.5;

    // 外框下料边界
    sheet.add_rect("PV_OUTLINE", x0, y0, w, h);
    // 左右两端 A 类纵缝边线
    sheet.add_line("PV_WELD", x0, y0, x0, y0 + h);
    sheet.add_line("PV_WELD", x0 + w, y0, x0 + w, y0 + h);

    // 底部 0° / 90° / 180° / 270° / 360° 展开基准方位线（PV_CENTER 在预览与 DXF 中为红色点划线）
    for (deg, lbl) in [
        (0.0, "0°"),
        (90.0, "90°"),
        (180.0, "180°"),
        (270.0, "270°"),
        (360.0, "360°"),
    ] {
        let gx = x0 + w * (deg / 360.0);
        sheet.add_line(
            "PV_CENTER",
            gx,
            y0 - text_h * 1.4,
            gx,
            y0 + h + text_h * 1.4,
        );
        sheet.add_text(
            "PV_TEXT",
            gx,
            y0 - text_h * 2.5,
            text_h * 0.72,
            0.0,
            TextAlign::Center,
            lbl,
        );
    }

    // 顶部方位标尺（与底部 0°→90°→180°→270°→360° 坐标方向严格一致）与 180° 红中线强调标注
    let ruler_y = y0 + h + text_h * 1.5;
    sheet.add_line("PV_DIM", x0, ruler_y, x0 + w, ruler_y);
    for (frac, top_lbl) in [
        (0.0_f64, "0°"),
        (0.25, "90°"),
        (0.50, "180°"),
        (0.75, "270°"),
        (1.00, "360°"),
    ] {
        let rx = x0 + w * frac;
        let tick_layer = if (frac - 0.5).abs() < 1e-6 {
            "PV_CENTER"
        } else {
            "PV_DIM"
        };
        sheet.add_line(
            tick_layer,
            rx,
            ruler_y - text_h * 0.35,
            rx,
            ruler_y + text_h * 0.45,
        );
        sheet.add_text(
            tick_layer,
            rx,
            ruler_y + text_h * 0.65,
            text_h * 0.72,
            0.0,
            TextAlign::Center,
            top_lbl,
        );
    }
    // 180° 贯穿筒节中心红点划线额外伸出标记
    let mid_x = x0 + w * 0.5;
    sheet.add_line(
        "PV_CENTER",
        mid_x,
        y0 - text_h * 1.8,
        mid_x,
        ruler_y + text_h * 0.5,
    );

    // 按钢板幅宽自动分带（B 类环缝自动避让开孔 + 错开 A 类纵缝自动避让开孔）
    let ring_zs = compute_safe_ring_seam_zs(&course.openings, h, plate_width_mm);
    let bands = ring_zs.len() + 1;
    for &bz in &ring_zs {
        *b_seq += 1;
        let by = y0 + bz;
        let hit_opening = ring_seam_conflicts_opening(&course.openings, bz, 50.0);
        sheet.add_line("PV_WELD", x0, by, x0 + w, by);
        let warn_suffix = if hit_opening {
            " (邻近开孔100%RT)"
        } else {
            ""
        };
        sheet.add_text(
            "PV_WELD",
            x0 + w + text_h * 0.6,
            by - text_h * 0.35,
            text_h * 0.68,
            0.0,
            TextAlign::Left,
            format!(
                "B{b_seq}环缝 EL{:.0}{warn_suffix}",
                course.elev_start_mm + bz
            ),
        );
    }

    // 在各板带上布置满足 GB/T 150.4 跨筒节及带间错缝 >= stagger_mm 且自动避让开孔的 A 类纵缝并顺序编号
    let base_offset = preferred_base_angle_deg
        .map(|deg| (deg.rem_euclid(360.0) / 360.0) * w)
        .unwrap_or(w * 0.5)
        .clamp(250.0_f64.min(w * 0.5), (w - 250.0).max(w * 0.5));
    if bands == 1 {
        *a_seq += 1;
        let (seam_offset, has_conflict) =
            choose_safe_long_seam_x(&course.openings, 0.0, h, w, base_offset, None, stagger_mm);
        let sx = x0 + seam_offset;
        sheet.add_line("PV_WELD", sx, y0, sx, y0 + h);
        let lbl = if has_conflict {
            format!("A{a_seq}纵缝(近孔100%RT)")
        } else {
            format!("A{a_seq}纵缝")
        };
        sheet.add_text(
            "PV_WELD",
            sx + text_h * 0.4,
            y0 + h * 0.5,
            text_h * 0.64,
            0.0,
            TextAlign::Left,
            lbl,
        );
    } else {
        let mut band_edges = Vec::with_capacity(bands + 1);
        band_edges.push(0.0);
        band_edges.extend(ring_zs.iter().copied());
        band_edges.push(h);
        let mut prev_seam: Option<f64> = None;
        for b in 0..bands {
            *a_seq += 1;
            let z_lo = band_edges[b];
            let z_hi = band_edges[b + 1];
            let preferred = if b % 2 == 0 {
                base_offset
            } else {
                let shifted = (base_offset + stagger_mm.max(400.0)).rem_euclid(w);
                shifted.clamp(250.0_f64.min(w * 0.5), (w - 250.0).max(w * 0.5))
            };
            let (seam_offset, has_conflict) = choose_safe_long_seam_x(
                &course.openings,
                z_lo,
                z_hi,
                w,
                preferred,
                prev_seam,
                stagger_mm,
            );
            prev_seam = Some(seam_offset);
            let sx = x0 + seam_offset;
            sheet.add_line("PV_WELD", sx, y0 + z_lo, sx, y0 + z_hi);
            let lbl = if has_conflict {
                format!("A{a_seq}纵缝(近孔100%RT)")
            } else {
                format!("A{a_seq}纵缝")
            };
            sheet.add_text(
                "PV_WELD",
                sx + text_h * 0.4,
                y0 + 0.5 * (z_lo + z_hi),
                text_h * 0.62,
                0.0,
                TextAlign::Left,
                lbl,
            );
        }
    }

    // 精确绘制展开板上的每一个开孔（柱-柱马鞍相贯展开曲线）
    for op in &course.openings {
        draw_developed_opening(sheet, op, x0, y0, w, r_mid, text_h);
    }

    // 展开总宽 / 总高尺寸标注
    sheet.add_horizontal_dim(
        x0,
        x0 + w,
        y0 + h,
        y0 + h + text_h * 2.8,
        text_h * 0.85,
        format!("L={w:.0} (π·Dm)"),
    );
    sheet.add_vertical_dim(
        y0,
        y0 + h,
        x0,
        x0 - text_h * 3.0,
        text_h * 0.85,
        format!("H={h:.0} ({bands}幅)"),
    );

    // 筒节排板标题
    sheet.add_text(
        "PV_TEXT",
        x0 + w * 0.5,
        y0 + h + text_h * 5.0,
        text_h * 0.95,
        0.0,
        TextAlign::Center,
        format!(
            "{} 展开排板  Di{:.0}×δ{:.0}  {}  (EL{:.0}~{:.0})",
            course.name,
            course.inner_diameter_mm,
            course.thickness_mm,
            course.material,
            course.elev_start_mm,
            course.elev_start_mm + h
        ),
    );
}

pub(super) fn ring_seam_conflicts_opening(
    openings: &[UnfoldOpening],
    z_seam: f64,
    min_clear: f64,
) -> bool {
    openings.iter().any(|op| {
        let r_eff = op.hole_dia_mm * 0.5 * if op.has_repad { 1.42 } else { 1.0 };
        (z_seam - op.local_z_mm).abs() < r_eff + min_clear
    })
}

/// 计算 B 类环缝标高，在板宽允许范围内自动微调以避开开孔边缘（>= 50mm）
pub(super) fn compute_safe_ring_seam_zs(
    openings: &[UnfoldOpening],
    length_mm: f64,
    plate_width_mm: f64,
) -> Vec<f64> {
    let bands = ((length_mm / plate_width_mm).ceil() as usize).max(1);
    if bands <= 1 {
        return Vec::new();
    }
    let band_h = length_mm / (bands as f64);
    let mut zs = Vec::with_capacity(bands - 1);
    let max_shift = (plate_width_mm - band_h).max(200.0).min(band_h * 0.35);

    for b in 1..bands {
        let nominal = band_h * (b as f64);
        let mut chosen = nominal;
        if ring_seam_conflicts_opening(openings, nominal, 50.0) {
            let steps = (max_shift / 50.0).ceil() as i32;
            'search: for step in 1..=steps {
                let delta = f64::from(step) * 50.0;
                for dir in [1.0_f64, -1.0_f64] {
                    let cand = nominal + dir * delta;
                    let prev_z = zs.last().copied().unwrap_or(0.0);
                    if cand > prev_z + 300.0
                        && cand < length_mm - 300.0
                        && (cand - prev_z) <= plate_width_mm
                        && !ring_seam_conflicts_opening(openings, cand, 50.0)
                    {
                        chosen = cand;
                        break 'search;
                    }
                }
            }
        }
        zs.push(chosen);
    }
    zs
}

pub(super) fn long_seam_conflicts_opening(
    openings: &[UnfoldOpening],
    z_lo: f64,
    z_hi: f64,
    s_seam: f64,
    unfold_w: f64,
) -> bool {
    openings.iter().any(|op| {
        let r_eff = op.hole_dia_mm * 0.5 * if op.has_repad { 1.42 } else { 1.0 };
        if op.local_z_mm + r_eff + 50.0 < z_lo || op.local_z_mm - r_eff - 50.0 > z_hi {
            return false;
        }
        let min_clear = if op.hole_dia_mm >= 600.0 { 100.0 } else { 50.0 };
        let direct = (s_seam - op.arc_s_mm).abs();
        let circ_dist = direct.min((unfold_w - direct).abs());
        circ_dist < r_eff + min_clear
    })
}

/// 为当前板带自动寻找避开所有开孔且与相邻板带错缝 >= stagger_mm 的 A 类纵缝弧长位置
pub(super) fn choose_safe_long_seam_x(
    openings: &[UnfoldOpening],
    z_lo: f64,
    z_hi: f64,
    unfold_w: f64,
    preferred: f64,
    prev_seam: Option<f64>,
    stagger_mm: f64,
) -> (f64, bool) {
    let valid_stagger = |cand: f64| -> bool {
        match prev_seam {
            Some(p) => {
                let d = (cand - p).abs();
                d.min((unfold_w - d).abs()) >= stagger_mm
            }
            None => true,
        }
    };
    let margin = 200.0_f64.min(unfold_w * 0.1);
    if !long_seam_conflicts_opening(openings, z_lo, z_hi, preferred, unfold_w)
        && valid_stagger(preferred)
    {
        return (preferred, false);
    }
    let steps = ((unfold_w * 0.5) / 50.0).ceil() as i32;
    for step in 1..=steps {
        let delta = f64::from(step) * 50.0;
        for dir in [1.0_f64, -1.0_f64] {
            let cand = preferred + dir * delta;
            if cand >= margin
                && cand <= unfold_w - margin
                && valid_stagger(cand)
                && !long_seam_conflicts_opening(openings, z_lo, z_hi, cand, unfold_w)
            {
                return (cand, false);
            }
        }
    }
    (preferred, true)
}

/// 在展开板上绘制柱-柱相贯开孔真实展开曲线（跨 0°/360° 纵缝自动分瓣绕回，杜绝压扁失真）
fn draw_developed_opening(
    sheet: &mut DrawingSheet,
    op: &UnfoldOpening,
    x0: f64,
    y0: f64,
    unfold_w: f64,
    shell_r: f64,
    text_h: f64,
) {
    let r_hole = (op.hole_dia_mm * 0.5).clamp(15.0, shell_r * 0.96);
    let cy = y0 + op.local_z_mm;
    let segs = if op.hole_dia_mm >= 500.0 { 48 } else { 24 };

    let crossed_seam = draw_saddle_loop_split(
        sheet,
        "PV_OUTLINE",
        x0,
        cy,
        unfold_w,
        op.arc_s_mm,
        r_hole,
        shell_r,
        segs,
    );

    if op.has_repad {
        let r_pad = (r_hole * 1.42).min(shell_r * 0.98);
        let _ = draw_saddle_loop_split(
            sheet,
            "PV_HIDDEN",
            x0,
            cy,
            unfold_w,
            op.arc_s_mm,
            r_pad,
            shell_r,
            segs,
        );
    }

    // 十字中心线 + 位号与坐标标注
    let cx = x0 + op.arc_s_mm;
    let cross = (r_hole * 1.25).max(text_h * 1.5);
    sheet.add_line(
        "PV_CENTER",
        (cx - cross).max(x0),
        cy,
        (cx + cross).min(x0 + unfold_w),
        cy,
    );
    sheet.add_line("PV_CENTER", cx, cy - cross, cx, cy + cross);
    let label = if crossed_seam {
        format!("{} Φ{:.0}(跨0°分瓣)", op.tag, op.hole_dia_mm)
    } else {
        format!("{} Φ{:.0}", op.tag, op.hole_dia_mm)
    };
    sheet.add_text(
        "PV_NOZZLE_TAG",
        cx.clamp(x0 + text_h * 2.0, x0 + unfold_w - text_h * 2.0),
        cy + r_hole + text_h * 0.5,
        text_h * 0.78,
        0.0,
        TextAlign::Center,
        label,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_saddle_loop_split(
    sheet: &mut DrawingSheet,
    layer: &'static str,
    x0: f64,
    cy: f64,
    unfold_w: f64,
    arc_s_mm: f64,
    r_curve: f64,
    shell_r: f64,
    segs: usize,
) -> bool {
    let mut raw_pts = Vec::with_capacity(segs + 1);
    let mut crosses = false;
    for i in 0..=segs {
        let phi = (i as f64 / segs as f64) * TAU;
        let ratio = ((r_curve * phi.cos()) / shell_r.max(1.0)).clamp(-0.999, 0.999);
        let ds = shell_r * ratio.asin();
        let dz = r_curve * phi.sin();
        let s = arc_s_mm + ds;
        if s < 0.0 || s > unfold_w {
            crosses = true;
        }
        raw_pts.push((s, cy + dz));
    }

    if !crosses {
        let pts = raw_pts.into_iter().map(|(s, y)| (x0 + s, y)).collect();
        sheet.add_polyline(layer, pts, true);
        return false;
    }

    // 跨 0°/360° 边界时按区段切分为独立开放曲线，避免跨幅连线或压扁
    let mut current: Vec<(f64, f64)> = Vec::new();
    let mut prev_wrapped: Option<f64> = None;
    for (s, y) in raw_pts {
        let sw = s.rem_euclid(unfold_w);
        if let Some(pw) = prev_wrapped
            && (sw - pw).abs() > unfold_w * 0.4
        {
            if current.len() >= 2 {
                sheet.add_polyline(layer, current, false);
            }
            current = Vec::new();
        }
        current.push((x0 + sw, y));
        prev_wrapped = Some(sw);
    }
    if current.len() >= 2 {
        sheet.add_polyline(layer, current, false);
    }
    true
}

pub(super) fn select_fab_paper_and_scale(
    req_w: f64,
    req_h: f64,
    options: &FabricationDxfOptions,
) -> Result<(PaperSize, f64), ExportError> {
    if let (Some(paper), Some(scale)) = (options.paper_size, options.forced_scale) {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(ExportError::InvalidParameter(format!(
                "强制出图比例必须为正数: {scale}"
            )));
        }
        return Ok((paper, scale));
    }

    let papers: &[PaperSize] = match options.paper_size {
        Some(PaperSize::A4) | Some(PaperSize::A3PlusHalf) => &[PaperSize::A4, PaperSize::A3],
        Some(PaperSize::A3) => &[PaperSize::A3],
        Some(PaperSize::A2) | Some(PaperSize::A2PlusHalf) => {
            &[PaperSize::A2, PaperSize::A2PlusHalf]
        }
        Some(PaperSize::A1) | Some(PaperSize::A1PlusHalf) => {
            &[PaperSize::A1, PaperSize::A1PlusHalf]
        }
        Some(PaperSize::A0) | Some(PaperSize::A0PlusQuarter) | Some(PaperSize::A0PlusHalf) => {
            &[PaperSize::A0, PaperSize::A0PlusHalf]
        }
        None => &[PaperSize::A1, PaperSize::A0],
    };

    for &paper in papers {
        let (pw, ph) = paper.dimensions_mm();
        let usable_w = (pw - 235.0).max(200.0);
        let usable_h = (ph - 45.0).max(200.0);
        for &scale in &FAB_SCALES {
            if let Some(forced) = options.forced_scale
                && (scale - forced).abs() > 1e-6
            {
                continue;
            }
            if req_w <= usable_w * scale && req_h <= usable_h * scale {
                return Ok((paper, scale));
            }
        }
    }

    Ok((
        options.paper_size.unwrap_or(PaperSize::A0),
        options.forced_scale.unwrap_or(100.0),
    ))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_fab_title_block(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    scale: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    text_h: f64,
    title_h: f64,
) {
    sheet.add_rect("PV_TABLE", x, y, w, h);
    let row1_y = y + 18.0 * scale;
    let row2_y = y + 36.0 * scale;
    let split_x = x + 70.0 * scale;
    sheet.add_line("PV_TABLE", split_x, row1_y, x + w, row1_y);
    sheet.add_line("PV_TABLE", split_x, row2_y, x + w, row2_y);
    sheet.add_line("PV_TABLE", split_x, y, split_x, y + h);
    let sign_lbl_x = x + 22.0 * scale;
    let sign_date_x = x + 50.0 * scale;
    sheet.add_line("PV_TABLE", sign_lbl_x, y, sign_lbl_x, y + h);
    sheet.add_line("PV_TABLE", sign_date_x, y, sign_date_x, y + h);

    let sign_row_h = h / 4.0;
    for (idx, lbl) in ["审定", "审核", "工艺", "下料"].iter().enumerate() {
        let ry = y + (idx as f64) * sign_row_h;
        if idx > 0 {
            sheet.add_line("PV_TABLE", x, ry, split_x, ry);
        }
        sheet.add_text(
            "PV_TEXT",
            x + 11.0 * scale,
            ry + sign_row_h * 0.30,
            text_h * 0.80,
            0.0,
            TextAlign::Center,
            *lbl,
        );
    }

    sheet.add_text(
        "PV_TEXT",
        split_x + (w - 70.0 * scale) * 0.5,
        row2_y + 7.0 * scale,
        text_h,
        0.0,
        TextAlign::Center,
        &doc.meta.company_name,
    );
    sheet.add_text(
        "PV_TEXT",
        split_x + (w - 70.0 * scale) * 0.5,
        row1_y + 6.0 * scale,
        title_h,
        0.0,
        TextAlign::Center,
        format!("{} 制造排板与开孔下料图", doc.meta.equipment_tag),
    );
    sheet.add_text(
        "PV_TEXT",
        split_x + 4.0 * scale,
        y + 6.0 * scale,
        text_h * 0.82,
        0.0,
        TextAlign::Left,
        format!(
            "比例 1:{scale:.0} | 设备总净重 {:.0}kg | 制造图",
            scene.summary.dry_weight_kg
        ),
    );
}

pub(super) fn draw_opening_coord_table(
    sheet: &mut DrawingSheet,
    openings: &[UnfoldOpening],
    x: f64,
    top_y: f64,
    w: f64,
    scale: f64,
    text_h: f64,
) -> f64 {
    let shown = openings.len().min(32);
    let row_h = if shown > 18 { 4.8 * scale } else { 6.2 * scale };
    let total_h = row_h * ((shown + 2) as f64);
    let bot_y = top_y - total_h;
    let col_hdr_top = top_y - row_h;

    sheet.add_rect("PV_TABLE", x, bot_y, w, total_h);
    sheet.add_line("PV_TABLE", x, col_hdr_top, x + w, col_hdr_top);
    sheet.add_line(
        "PV_TABLE",
        x,
        col_hdr_top - row_h,
        x + w,
        col_hdr_top - row_h,
    );

    sheet.add_text(
        "PV_TEXT",
        x + w * 0.5,
        col_hdr_top + 1.6 * scale,
        text_h * 0.82,
        0.0,
        TextAlign::Center,
        "开孔展开坐标表 (制造下料基准)",
    );

    // 8 列：位号 | 所属筒节 | 开孔Φ | 方位° | 弧长S | 本节Z | 总标高EL | 备注
    let fracs: [f64; 8] = [0.17, 0.15, 0.10, 0.08, 0.11, 0.11, 0.12, 0.16];
    let mut cx = [0.0_f64; 9];
    cx[0] = x;
    for i in 0..8 {
        cx[i + 1] = cx[i] + w * fracs[i];
    }
    for &lx in &cx[1..8] {
        sheet.add_line("PV_TABLE", lx, bot_y, lx, col_hdr_top);
    }

    let hdrs = [
        "位号",
        "所属筒节",
        "孔径Φ",
        "方位",
        "弧长S",
        "本节Z",
        "标高EL",
        "备注",
    ];
    for (ci, h) in hdrs.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            0.5 * (cx[ci] + cx[ci + 1]),
            col_hdr_top - row_h + 1.5 * scale,
            text_h * 0.68,
            0.0,
            TextAlign::Center,
            *h,
        );
    }

    for (i, op) in openings.iter().take(shown).enumerate() {
        let ry = col_hdr_top - row_h * ((i + 2) as f64);
        sheet.add_line("PV_TABLE", x, ry, x + w, ry);
        let short_tag: String = op.tag.chars().take(10).collect();
        let short_par: String = op.parent_name.chars().take(8).collect();
        let short_note: String = op.note.chars().take(12).collect();
        let vals = [
            short_tag,
            short_par,
            format!("{:.0}", op.hole_dia_mm),
            format!("{:.0}°", op.angle_deg),
            format!("{:.0}", op.arc_s_mm),
            format!("{:.0}", op.local_z_mm),
            format!("{:.0}", op.global_el_mm),
            short_note,
        ];
        for (ci, v) in vals.iter().enumerate() {
            sheet.add_text(
                "PV_TEXT",
                0.5 * (cx[ci] + cx[ci + 1]),
                ry + 1.4 * scale,
                text_h * 0.64,
                0.0,
                TextAlign::Center,
                v,
            );
        }
    }

    bot_y
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_fab_tech_notes(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    plate_w: f64,
    stagger: f64,
    x: f64,
    start_y: f64,
    text_h: f64,
    cross_course_min_stagger_mm: Option<f64>,
    cross_course_ok: bool,
) {
    let ndt_note = doc
        .meta
        .extra_params
        .get("无损检测")
        .cloned()
        .unwrap_or_else(|| "A/B类焊缝 20% RT-III，C/D类 100% MT-I".to_string());
    // GB/T 150.4 相邻筒节纵缝错开的实测值与合规结论（由 pv-calc::seam_layout 推荐排版得出）
    let cross_note = match cross_course_min_stagger_mm {
        Some(v) => format!(
            "本设备相邻筒节 A 类纵缝错开弧长实测最小值 {v:.0}mm（要求 >= max(3δ, 100mm)），{}",
            if cross_course_ok {
                "排版已满足 GB/T 150.4"
            } else {
                "存在不合规项，严禁下料"
            }
        ),
        None => "本设备仅 1 节筒节，无相邻筒节纵缝错开要求".to_string(),
    };
    let lines = [
        "制造与排板工艺要求:".to_string(),
        format!(
            "1. 筒节按钢板幅宽 <= {plate_w:.0}mm 分带排板，相邻筒节 A 类纵缝错开弧长 >= {stagger:.0}mm（且 >= 3δ）。"
        ),
        "2. 展开基准弧长按中径 Dm = Di + δ 计算；0° 线为展开左起点，逆时针方向增大。".to_string(),
        "3. 大口径开孔（d/Di > 0.5）按马鞍相贯展开曲线数控下料，严禁与纵环焊缝重合。".to_string(),
        "4. 焊缝坡口按 GB/T 985.1-2008 执行，焊接按 NB/T 47015-2023 执行。".to_string(),
        format!("5. 无损检测：{ndt_note}（NB/T 47013.2~5-2015）。"),
        format!("6. 相邻筒节纵缝错开校核：{cross_note}。"),
    ];
    let step = text_h * 1.55;
    for (i, line) in lines.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            x,
            start_y - step * (i as f64),
            text_h * 0.78,
            0.0,
            TextAlign::Left,
            line,
        );
    }
}
