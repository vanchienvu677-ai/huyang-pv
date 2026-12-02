//! 筒节/封头下料零件图：中径展开下料矩形（GB/T 150.4）、封头坯料下料圆（GB/T 25198-2023）
//!
//! 由原 `part_drawings.rs` 机械拆分而来（提交1 纯重构，零行为变化）。

use std::f64::consts::PI;

use super::PartDrawOverrides;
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
    quantity: u32,
    id_mm: f64,
    thickness_mm: f64,
    length_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let unfold_len = PI * (id_mm + thickness_mm);
    let auto_scale = (unfold_len / 240.0)
        .max(length_mm / 150.0)
        .clamp(5.0, 40.0)
        .ceil();
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} (筒节下料零件图)"),
        material,
        quantity,
        "GB/T 150.4-2024",
        over.lang,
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
    quantity: u32,
    id_mm: f64,
    thickness_mm: f64,
    straight_flange_mm: f64,
    head_type_label: &str,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let od_mm = id_mm + 2.0 * thickness_mm;
    let dome_h = id_mm * 0.25;
    let total_h = dome_h + straight_flange_mm + thickness_mm;
    // GB/T 25198-2023 2:1 标准椭圆封头近似展开坯料直径
    let blank_dia_mm = (1.22 * id_mm + 2.0 * straight_flange_mm + 2.0 * thickness_mm).round();
    let auto_scale = (od_mm / 200.0).clamp(3.0, 25.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} (封头零件图)"),
        material,
        quantity,
        "GB/T 25198-2023",
        over.lang,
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

/// 4C. 锥壳 / 折边锥壳下料展开图（A2：扇形环带展开 + 母线实长与展开角标注）
///
/// 展开推导（经典解析几何，纯参数化）：
/// - 按中径展开：大端中径半径 `rm1 = D1/2 + δ/2`，小端中径半径 `rm2 = D2/2 + δ/2`；
/// - 母线实长 `L = sqrt(H² + (rm1 - rm2)²)`；
/// - 半顶角正弦 `sin α = (rm1 - rm2) / L`；
/// - 展开扇形外半径 `R1 = rm1 / sin α`、内半径 `R2 = R1 - L`；
/// - 展开圆心角 `θ = 2π · rm1 / R1 = 2π · sin α`（弧度）。
///
/// 折边锥壳（CHB/CHC）折边段无解析精确展开，按当量直锥近似下料并在技术要求
/// 注明折边段成形补偿由工艺评定控制（不引入无依据数值）。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_cone_blank_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    d1_mm: f64,
    d2_mm: f64,
    thickness_mm: f64,
    length_mm: f64,
    cone_kind_label: &str,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    // 中径展开（含折边当量直锥近似说明）
    let rm1 = d1_mm * 0.5 + thickness_mm * 0.5;
    let rm2 = d2_mm * 0.5 + thickness_mm * 0.5;
    let dr = (rm1 - rm2).abs().max(1.0);
    let slant = (length_mm * length_mm + dr * dr).sqrt();
    let sin_alpha = (dr / slant).clamp(1e-6, 1.0);
    let r_outer = rm1.max(rm2) / sin_alpha;
    let r_inner = (r_outer - slant).max(rm2.min(rm1) / sin_alpha * 0.2);
    let theta_deg = sin_alpha.asin().to_degrees() * 2.0;

    let auto_scale = (r_outer * 2.0 / 380.0).clamp(2.0, 30.0).ceil();
    let paper = over.paper.unwrap_or(PaperSize::A2);
    let scale = over.forced_scale.unwrap_or(auto_scale);
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        &format!("{part_name} ({cone_kind_label}下料展开图)"),
        material,
        quantity,
        "GB/T 150.4-2024",
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.42;
    let cy = iy0 + (iy1 - iy0) * 0.42;

    // 扇形环带（36 等分弧段折线近似）
    let segs = 36;
    let mut pts = Vec::with_capacity(segs * 2 + 2);
    for i in 0..=segs {
        let a = (theta_deg * (i as f64) / (segs as f64)).to_radians();
        pts.push((cx + r_outer * a.cos(), cy + r_outer * a.sin()));
    }
    for i in (0..=segs).rev() {
        let a = (theta_deg * (i as f64) / (segs as f64)).to_radians();
        pts.push((cx + r_inner * a.cos(), cy + r_inner * a.sin()));
    }
    pts.push(pts[0]);
    sheet.add_polyline("PV_OUTLINE", pts, false);
    sheet.add_line("PV_CENTER", cx, cy, cx + r_outer * 1.06, cy);
    sheet.add_line("PV_CENTER", cx - r_outer * 1.06, cy, cx, cy);

    sheet.add_text(
        "PV_TEXT",
        cx + r_outer * (theta_deg * 0.5).to_radians().cos(),
        cy + r_outer * (theta_deg * 0.5).to_radians().sin() - 14.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        format!("展开角 θ={theta_deg:.1}°"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_outer - 20.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!(
            "大端中径 Φ{:.0}  小端中径 Φ{:.0}  母线实长 L={slant:.0}  板厚 δ={thickness_mm:.0}",
            rm1 * 2.0,
            rm2 * 2.0
        ),
    );

    let notes = vec![
        format!(
            "锥壳按中径展开下料：外展开半径 R1={r_outer:.0}，内展开半径 R2={r_inner:.0}，展开角 θ={theta_deg:.1}°。"
        ),
        "大小端 V/X 型坡口按 GB/T 985.1 加工，环缝组对错边量 ≤0.25δ 且 ≤3mm。".to_string(),
        if cone_kind_label.contains("折边") {
            "折边段按当量直锥近似下料，折边成形补偿与直边段翻边由焊接工艺评定控制。".to_string()
        } else {
            "无折边锥壳整圈一次卷制成形，纵缝pre比错边与棱角度要求同筒节。".to_string()
        },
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
