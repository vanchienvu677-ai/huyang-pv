//! 吊耳详图 / 加强圈间断焊弧长等分展开图 / 塔盘支撑圈部件图
//!
//! - 吊耳详图消费 `pv_standards` HG/T 21574-2018 SP 侧壁板式吊耳细部几何
//!   （板厚 / 销孔 / 力臂 L1·L3 / 垫板 / 焊脚）；
//! - 加强圈间断焊展开消费 [`crate::dxf::fabrication::calc_stiffening_ring_intermittent_weld`]
//!   （GB/T 150.3 §5.5.4 口径：内圈单侧焊长 ≥1/2 周长、外圈 ≥1/3 周长），
//!   按均布段数绘制展开条带与间断焊段分块；
//! - 塔盘支撑圈按塔盘直径与支撑圈宽出部件图（GB/T 151 塔内件口径）。

use super::PartDrawOverrides;
use super::common::{draw_part_notes, setup_part_sheet_frame};
use crate::dxf::PaperSize;
use crate::dxf::fabrication::calc_stiffening_ring_intermittent_weld;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::PvDocument;
use pv_standards::StandardsCatalog;

/// HG/T 21574-2018 SP 侧壁板式吊耳零件详图（侧板轮廓 + 销孔 + 垫板 + 力臂标注）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_lug_detail_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    rated_load_ton: f64,
    detail: &pv_standards::SpLugDetailRecord,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    // 图面几何：耳板总高 H × 垫板宽 Lsp 决定比例
    let plate_h = detail.plate_h_mm.max(120.0);
    let plate_s = detail.plate_s_mm;
    let pin_d = detail.pin_hole_dia_mm;
    let l3 = detail.arm_l3_mm;
    let pad_w = detail.pad_lsp_mm.max(detail.pad_len_mm).max(120.0);
    let auto_scale = (plate_h / 160.0).clamp(2.0, 10.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let vm = |v: f64| v * scale;
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        part_name,
        material,
        quantity,
        "HG/T 21574-2018",
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.40;
    let base_y = iy0 + (iy1 - iy0) * 0.30;

    // 耳板侧轮廓：矩形板 + 顶部半圆肩 + 销孔
    let top = base_y + vm(plate_h);
    let half_w = vm(pad_w * 0.35);
    let r_pin = vm(pin_d * 0.5);
    let pin_y = top - vm(detail.edge_g_mm.max(pin_d * 0.7));
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (cx - half_w, base_y),
            (cx + half_w, base_y),
            (cx + half_w, top - vm(plate_h * 0.25)),
            (cx + half_w * 0.55, top),
            (cx - half_w * 0.55, top),
            (cx - half_w, top - vm(plate_h * 0.25)),
        ],
        true,
    );
    sheet.add_circle("PV_HOLE", cx, pin_y, r_pin);
    sheet.add_line(
        "PV_CENTER",
        cx - half_w * 1.3,
        pin_y,
        cx + half_w * 1.3,
        pin_y,
    );
    sheet.add_line(
        "PV_CENTER",
        cx,
        top + vm(detail.edge_f_mm.max(20.0)),
        cx,
        base_y,
    );
    // 垫板（底部双矩形示意）
    let pad_thk = detail.pad_thk_mm.max(8.0);
    sheet.add_rect(
        "PV_OUTLINE",
        cx - vm(pad_w * 0.5),
        base_y - vm(pad_thk),
        vm(pad_w),
        vm(pad_thk),
    );
    // 力臂 L3 标注（销孔中心 → 垫板上边缘）
    let pad_top_y = base_y - vm(pad_thk);
    sheet.add_vertical_dim(
        pad_top_y,
        pin_y,
        cx + half_w + vm(30.0),
        cx + half_w + vm(44.0),
        th,
        format!("L3={l3:.0}"),
    );
    sheet.add_vertical_dim(
        pad_top_y,
        top,
        cx - half_w - vm(22.0),
        cx - half_w - vm(36.0),
        th,
        format!("H={plate_h:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - r_pin,
        cx + r_pin,
        top + vm(6.0),
        top + vm(18.0),
        th,
        format!("D={pin_d:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - vm(28.0),
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!(
            "{}  板厚 S={plate_s:.0}  额定 {rated_load_ton:.0} t  共 {quantity} 件",
            detail.code
        ),
    );

    let notes = vec![
        format!(
            "吊耳按 HG/T 21574-2018 {} 制造：板厚 S={plate_s:.0}mm、销孔 D={pin_d:.0}mm、加强环 D1={:.0}×S2={:.0}mm。",
            detail.code, detail.boss_dia_mm, detail.boss_thk_mm
        ),
        format!(
            "垫板 {:.0}×{:.0}×{:.0}mm 与壳体角焊缝焊脚 r={:.0}mm 双面焊；力臂 L1={:.0} / L3={l3:.0}mm。",
            detail.pad_lsp_mm,
            detail.pad_len_mm,
            detail.pad_thk_mm,
            detail.weld_leg_mm,
            detail.arm_l1_mm
        ),
        "吊耳组焊后按 NB/T 47013 渗透检测（PT）I 级合格，吊装前做 1.5 倍额定载荷静载试验。"
            .to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix1 - 118.0 * scale,
        iy1 - 8.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 加强圈间断焊弧长等分展开图（GB/T 150.3 §5.5.4）
///
/// 展开推导：贴合圆周长 `C = π·D`，按内圈单侧焊长 ≥ 0.5C / 外圈 ≥ 0.33C
/// 求单段最小焊长（max(50mm, 4δ) 圆整 5mm）与均布段数，展开条带按段数
/// 等分、焊段块连续布置（双侧交错由「上下交错」技术要求约定）。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_stiffener_weld_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    contact_dia_mm: f64,
    ring_height_mm: f64,
    ring_thickness_mm: f64,
    section_label: &str,
    on_inside: bool,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let weld = calc_stiffening_ring_intermittent_weld(contact_dia_mm, ring_thickness_mm, on_inside);
    let auto_scale = (weld.circumference_mm / 300.0).clamp(1.0, 8.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A2);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let vm = |v: f64| v * scale;
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        part_name,
        material,
        quantity,
        "GB/T 150.3-2024 §5.5.4",
        over.lang,
    );
    let th = 3.0 * scale;
    let band_x0 = ix0 + 40.0 * scale;
    let band_x1 = ix1 - 40.0 * scale;
    let band_w = band_x1 - band_x0;
    let band_y0 = iy0 + (iy1 - iy0) * 0.42;
    let band_h = vm(ring_height_mm.max(60.0) * 0.28);

    // 展开条带（环板展开矩形）+ 断缝示意（两端相接）
    sheet.add_rect("PV_OUTLINE", band_x0, band_y0, band_w, band_h);
    sheet.add_text(
        "PV_TEXT",
        band_x0 - 6.0 * scale,
        band_y0 + band_h + 2.0 * scale,
        th * 0.9,
        0.0,
        TextAlign::Left,
        "展开基准 0°",
    );
    sheet.add_text(
        "PV_TEXT",
        band_x1 - 30.0 * scale,
        band_y0 + band_h + 2.0 * scale,
        th * 0.9,
        0.0,
        TextAlign::Right,
        "360°(断缝)",
    );
    // 间断焊段等分块（沿条带中线连续布置，块长 = 段弧长 / 间距 × 等分宽）
    let seg_n = weld.segment_count;
    let pitch_px = band_w / f64::from(seg_n);
    let seg_px = pitch_px * (weld.segment_arc_mm / weld.pitch_mm).clamp(0.35, 0.95);
    for i in 0..seg_n {
        let sx = band_x0 + pitch_px * (i as f64);
        sheet.add_rect(
            "PV_WELD",
            sx,
            band_y0 + band_h * 0.5 - band_h * 0.22,
            seg_px,
            band_h * 0.44,
        );
    }
    // 焊段尺寸标注（段弧长 + 间距）
    sheet.add_horizontal_dim(
        band_x0,
        band_x0 + seg_px,
        band_y0 - 8.0 * scale,
        band_y0 - 20.0 * scale,
        th,
        format!("焊段 {:.0}", weld.segment_arc_mm),
    );
    sheet.add_horizontal_dim(
        band_x0,
        band_x0 + pitch_px,
        band_y0 + band_h + 10.0 * scale,
        band_y0 + band_h + 22.0 * scale,
        th,
        format!("间距 {:.0}", weld.pitch_mm),
    );
    // 汇总文字
    sheet.add_text(
        "PV_TEXT",
        band_x0,
        band_y0 - 34.0 * scale,
        th,
        0.0,
        TextAlign::Left,
        format!(
            "{}  贴合圆 Φ{:.0}  {}布置  共 {} 段间断焊  段弧长 {:.0}  间断净距 {:.0}  单侧焊长占比 {:.0}%",
            section_label,
            contact_dia_mm,
            if on_inside { "内圈(≥1/2周长)" } else { "外圈(≥1/3周长)" },
            seg_n,
            weld.segment_arc_mm,
            weld.clear_gap_mm,
            weld.single_side_coverage * 100.0
        ),
    );

    let notes = vec![
        format!(
            "加强圈与筒体采用双侧面间断焊：每段焊长 {:.0}mm（≥max(50, 4δ)），相邻焊段中心距 {:.0}mm，间断净距 ≤ 8δ。",
            weld.segment_arc_mm, weld.pitch_mm
        ),
        format!(
            "单侧有效焊长 {:.0}% 周长（{}侧要求 ≥{}%），上下两面对称交错布置、错开不小于 100mm。",
            weld.single_side_coverage * 100.0,
            if on_inside { "内" } else { "外" },
            if on_inside { 50 } else { 33 }
        ),
        "加强圈断缝处与筒体 A/B 类焊缝错开 ≥100mm；圈板拼接焊缝与筒体焊缝间距按 GB/T 150.4 执行。"
            .to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix1 - 118.0 * scale,
        iy1 - 8.0 * scale,
        scale,
        &notes,
    );
    let _ = iy1;
    sheet
}

/// 塔盘支撑圈部件图（GB/T 151-2014 塔内件：圈板俯视环带 + 支承角钢示意）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_tray_support_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    tower_di_mm: f64,
    ring_width_mm: f64,
    ring_thickness_mm: f64,
    layer_count: u32,
    tray_spacing_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let ring_od = tower_di_mm;
    let ring_id = (tower_di_mm - 2.0 * ring_width_mm).max(ring_od * 0.5);
    let r_o = ring_od * 0.5;
    let r_i = ring_id * 0.5;
    let auto_scale = (ring_od / 180.0).clamp(2.0, 12.0).ceil();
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
        "GB/T 151-2014",
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.40;
    let cy = iy0 + (iy1 - iy0) * 0.58;

    // 支撑圈俯视（整圆环带）
    sheet.add_circle("PV_OUTLINE", cx, cy, r_o);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_i);
    sheet.add_line("PV_CENTER", cx - r_o * 1.15, cy, cx + r_o * 1.15, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_o * 1.15, cx, cy + r_o * 1.15);
    // 支承角钢均布示意（8 处短径向线）
    for i in 0..8 {
        let a = std::f64::consts::TAU * (i as f64) / 8.0;
        sheet.add_line(
            "PV_WELD",
            cx + r_i * a.cos(),
            cy + r_i * a.sin(),
            cx + r_o * a.cos(),
            cy + r_o * a.sin(),
        );
    }
    sheet.add_horizontal_dim(
        cx - r_o,
        cx + r_o,
        cy + r_o,
        cy + r_o + 14.0 * scale,
        th,
        format!("Φ{ring_od:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_o - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!(
            "支撑圈宽 {ring_width_mm:.0}×厚 {ring_thickness_mm:.0}  共 {layer_count} 层  板间距 {tray_spacing_mm:.0}"
        ),
    );

    let notes = vec![
        format!(
            "支撑圈内径按塔盘外径与塔圈内壁间隙配作：Φ{ring_id:.0}/Φ{ring_od:.0}，圈宽 {ring_width_mm:.0}mm、厚 {ring_thickness_mm:.0}mm。"
        ),
        format!(
            "共 {layer_count} 层，塔盘间距 {tray_spacing_mm:.0}mm；支撑圈水平度 ≤3mm/m，与塔壁连续角焊焊脚 ≥0.7δ。"
        ),
        "降液板与受液盘连接尺寸按塔盘装配图配钻，圈面不得开孔（溢流堰区除外）。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix1 - 118.0 * scale,
        iy1 - 8.0 * scale,
        scale,
        &notes,
    );
    let _ = iy1;
    sheet
}

/// 按额定起重量取 SP 吊耳细部记录（超表上限返回 None，由调用方留扩展点）
pub(super) fn find_sp_detail(
    rated_load_ton: f64,
) -> Option<&'static pv_standards::SpLugDetailRecord> {
    StandardsCatalog::find_sp_lug_detail(rated_load_ton)
}
