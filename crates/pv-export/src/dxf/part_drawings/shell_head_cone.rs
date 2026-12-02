//! 筒节/封头下料零件图：中径展开下料矩形（GB/T 150.4）、封头坯料下料圆（GB/T 25198-2023）
//!
//! 由原 `part_drawings.rs` 机械拆分而来（提交1 纯重构，零行为变化）。

use std::f64::consts::PI;

use super::common::{draw_part_notes, setup_part_sheet_frame};
use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::PvDocument;

/// 4A. 筒节下料零件图（A3：中径展开下料矩形 + 坡口要求）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_cylinder_blank_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    id_mm: f64,
    thickness_mm: f64,
    length_mm: f64,
) -> DrawingSheet {
    let unfold_len = PI * (id_mm + thickness_mm);
    let scale = (unfold_len / 240.0)
        .max(length_mm / 150.0)
        .clamp(5.0, 40.0)
        .ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A3,
        scale,
        doc,
        part_no,
        &format!("{part_name} (筒节下料零件图)"),
        material,
        1,
        "GB/T 150.4-2024",
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.48;
    let cy = iy0 + (iy1 - iy0) * 0.60;
    let rx0 = cx - unfold_len * 0.5;
    let ry0 = cy - length_mm * 0.5;

    sheet.add_rect("PV_OUTLINE", rx0, ry0, unfold_len, length_mm);
    sheet.add_line(
        "PV_CENTER",
        rx0 - 10.0 * scale,
        cy,
        rx0 + unfold_len + 10.0 * scale,
        cy,
    );
    sheet.add_line(
        "PV_CENTER",
        cx,
        ry0 - 10.0 * scale,
        cx,
        ry0 + length_mm + 10.0 * scale,
    );
    // 对角线检验示意虚线
    sheet.add_line("PV_HIDDEN", rx0, ry0, rx0 + unfold_len, ry0 + length_mm);
    sheet.add_line("PV_HIDDEN", rx0, ry0 + length_mm, rx0 + unfold_len, ry0);

    sheet.add_horizontal_dim(
        rx0,
        rx0 + unfold_len,
        ry0,
        ry0 - 14.0 * scale,
        th,
        format!("展开长 L0=π×({id_mm:.0}+{thickness_mm:.0})={unfold_len:.0}"),
    );
    sheet.add_vertical_dim(
        ry0,
        ry0 + length_mm,
        rx0,
        rx0 - 16.0 * scale,
        th,
        format!("筒节高 H={length_mm:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy + 4.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("下料板厚 δ={thickness_mm:.0}mm  材料:{material}"),
    );

    let bevel = if thickness_mm > 16.0 {
        "双面 X 型坡口 60°±5°（GB/T 985.1）"
    } else {
        "单面 V 型坡口 60°±5°（GB/T 985.1）"
    };
    let notes = vec![
        format!("纵/环焊缝均加工 {bevel}，钝边 2±1mm。"),
        "下料钢板对角线长度差 ≤3mm，卷圆后棱角度 E≤0.1δ+2mm 且 ≤5mm。".to_string(),
        "冷卷后焊缝纵缝错边量 b≤0.25δ 且 ≤3mm，需留足产品焊接试件余料。".to_string(),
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

/// 4B. 封头下料零件图（A3：2:1 椭圆/碟形截面 + 下料坯料圆直径 `Db`）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_head_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    id_mm: f64,
    thickness_mm: f64,
    straight_flange_mm: f64,
    head_type_label: &str,
) -> DrawingSheet {
    let od_mm = id_mm + 2.0 * thickness_mm;
    let dome_h = id_mm * 0.25;
    let total_h = dome_h + straight_flange_mm + thickness_mm;
    // GB/T 25198-2023 2:1 标准椭圆封头近似展开坯料直径
    let blank_dia_mm = (1.22 * id_mm + 2.0 * straight_flange_mm + 2.0 * thickness_mm).round();
    let scale = (od_mm / 200.0).clamp(3.0, 25.0).ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A3,
        scale,
        doc,
        part_no,
        &format!("{part_name} (封头零件图)"),
        material,
        2,
        "GB/T 25198-2023",
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.48;
    let base_y = iy0 + (iy1 - iy0) * 0.46;
    let ro = od_mm * 0.5;
    let ri = id_mm * 0.5;

    // 外轮廓 + 内轮廓
    let mut out_pts = Vec::with_capacity(35);
    out_pts.push((cx - ro, base_y));
    out_pts.push((cx - ro, base_y + straight_flange_mm));
    for i in 0..=32 {
        let theta = PI - (i as f64 / 32.0) * PI;
        out_pts.push((
            cx + ro * theta.cos(),
            base_y + straight_flange_mm + (dome_h + thickness_mm) * theta.sin(),
        ));
    }
    out_pts.push((cx + ro, base_y));
    sheet.add_polyline("PV_OUTLINE", out_pts, false);

    let mut in_pts = Vec::with_capacity(35);
    in_pts.push((cx - ri, base_y));
    in_pts.push((cx - ri, base_y + straight_flange_mm));
    for i in 0..=32 {
        let theta = PI - (i as f64 / 32.0) * PI;
        in_pts.push((
            cx + ri * theta.cos(),
            base_y + straight_flange_mm + dome_h * theta.sin(),
        ));
    }
    in_pts.push((cx + ri, base_y));
    sheet.add_polyline("PV_HIDDEN", in_pts, false);
    sheet.add_line("PV_OUTLINE", cx - ro, base_y, cx - ri, base_y);
    sheet.add_line("PV_OUTLINE", cx + ri, base_y, cx + ro, base_y);
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 12.0 * scale,
        cx,
        base_y + total_h + 14.0 * scale,
    );

    sheet.add_horizontal_dim(
        cx - ri,
        cx + ri,
        base_y,
        base_y - 14.0 * scale,
        th,
        format!("Di=Φ{id_mm:.0}"),
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + total_h,
        cx - ro,
        cx - ro - 16.0 * scale,
        th,
        format!("H={total_h:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y + total_h + 16.0 * scale,
        th * 0.95,
        0.0,
        TextAlign::Center,
        format!("{head_type_label}  名义壁厚δ={thickness_mm:.0}  直边h={straight_flange_mm:.0}  展开坯料Φ≈{blank_dia_mm:.0}"),
    );

    let min_formed = (thickness_mm * 0.88).max(thickness_mm - 2.0);
    let notes = vec![
        format!("封头成形后最小实测厚度 δmin≥{min_formed:.1}mm（GB/T 25198-2023）。"),
        format!("封头直边端面加工坡口（δ={thickness_mm:.0}mm），内表面形状样板间隙 ≤0.0125Di。"),
        "冷成形封头按材料标准及图样要求执行焊后/成形后热处理与 100% 表面无损检测。".to_string(),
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
