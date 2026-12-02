//! 梯子与平台部件图（排梁与分段图，HG/T 21543 / GB 4053）
//!
//! - 平台：按包角展开弧带（弧长 `L = R·θ`），绘走道格栅分块、护栏立柱
//!   均布（护栏高默认 1050mm）与托架支耳分段，附排梁分段线；
//! - 直梯：正视图（梯宽 + 踏步间距 + 护笼圈均布）；螺旋盘梯按起点/终点
//!   标高展开为斜置条带（展开长 = sqrt(弧长² + 高差²)，勾股定理推导）。

use super::PartDrawOverrides;
use super::common::{draw_part_notes, setup_part_sheet_frame};
use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::PvDocument;

/// 平台排梁分段图（HG/T 21543：弧带展开 + 格栅分块 + 护栏立柱 + 托架支耳）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_platform_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    shell_r_mm: f64,
    sweep_angle_deg: f64,
    walk_width_mm: f64,
    guardrail_height_mm: f64,
    elevation_mm: f64,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    // 展开推导：平台弧带外缘弧长 L = (R + 走道宽) · θ(弧度)
    let theta = sweep_angle_deg.to_radians();
    let r_outer = shell_r_mm + walk_width_mm;
    let arc_len = r_outer * theta;
    let auto_scale = (arc_len / 300.0).clamp(1.0, 8.0).ceil();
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
        "HG/T 21543-2014",
        over.lang,
    );
    let th = 3.0 * scale;
    let band_x0 = ix0 + 40.0 * scale;
    let band_x1 = ix1 - 40.0 * scale;
    let band_w = band_x1 - band_x0;
    let band_y0 = iy0 + (iy1 - iy0) * 0.40;
    let band_h = vm(walk_width_mm.max(500.0) * 0.30);

    // 弧带展开矩形（外缘为格栅走道外边）
    sheet.add_rect("PV_OUTLINE", band_x0, band_y0, band_w, band_h);
    // 内缘线（与壳体连接侧）
    sheet.add_line("PV_OUTLINE", band_x0, band_y0, band_x0, band_y0 + band_h);
    // 格栅分块（沿弧长按 1m 等分示意）
    let chunk_n = (arc_len / 1000.0).ceil().max(2.0);
    let chunk_w = band_w / chunk_n;
    for i in 1..chunk_n as u32 {
        let cx_line = band_x0 + chunk_w * (i as f64);
        sheet.add_line("PV_TABLE", cx_line, band_y0, cx_line, band_y0 + band_h);
    }
    // 护栏立柱均布（护栏高默认 1050mm，立柱间距 ≤1.5m）
    let post_pitch = (arc_len / (arc_len / 1500.0).floor().max(2.0)).max(400.0);
    let post_px = band_w * post_pitch / arc_len;
    let n_posts = ((arc_len / post_pitch).floor() as u32).max(2);
    for i in 0..=n_posts {
        let px = band_x0 + post_px * (i as f64);
        sheet.add_line(
            "PV_OUTLINE",
            px,
            band_y0 + band_h,
            px,
            band_y0 + band_h + vm(guardrail_height_mm * 0.28),
        );
    }
    // 护栏横杆（两条）
    sheet.add_line(
        "PV_OUTLINE",
        band_x0,
        band_y0 + band_h + vm(guardrail_height_mm * 0.24),
        band_x1,
        band_y0 + band_h + vm(guardrail_height_mm * 0.24),
    );
    sheet.add_line(
        "PV_OUTLINE",
        band_x0,
        band_y0 + band_h + vm(guardrail_height_mm * 0.28),
        band_x1,
        band_y0 + band_h + vm(guardrail_height_mm * 0.28),
    );
    // 标注
    sheet.add_horizontal_dim(
        band_x0,
        band_x1,
        band_y0 - 8.0 * scale,
        band_y0 - 20.0 * scale,
        th,
        format!("展开弧长 {arc_len:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        band_x0,
        band_y0 + band_h + vm(guardrail_height_mm * 0.28) + 6.0 * scale,
        th,
        0.0,
        TextAlign::Left,
        format!(
            "包角 {sweep_angle_deg:.0}°  壳体半径 {shell_r_mm:.0}  走道宽 {walk_width_mm:.0}  护栏高 {guardrail_height_mm:.0}  立柱间距 {post_pitch:.0}"
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        band_x0,
        band_y0 - 32.0 * scale,
        th,
        0.0,
        TextAlign::Left,
        format!("平台标高 EL{elevation_mm:.0}（{quantity} 处分段托架均布）"),
    );

    let notes = vec![
        format!(
            "平台走道格栅分 {chunk_n:.0} 块沿弧长均布，格栅板型号按 HG/T 21543 选型表（G 系列扁钢格栅）。"
        ),
        format!(
            "护栏立柱 {n_posts} 根均布、间距 ≤1500mm，横杆两道（上杆距走道面 {guardrail_height_mm:.0}mm），踢脚板高 100mm。"
        ),
        "托架支耳分段与壳体角焊缝焊脚 ≥6mm，平台载荷 ≥2.5kN/m²（检修平台）按 HG/T 21543 校核。"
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

/// 直梯 / 螺旋盘梯部件图（GB 4053：正视图 + 踏步 + 护笼；盘梯展开斜置条带）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_ladder_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    start_elevation_mm: f64,
    end_elevation_mm: f64,
    width_mm: f64,
    is_spiral: bool,
    shell_r_mm: f64,
    has_safety_cage: bool,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let height_mm = (end_elevation_mm - start_elevation_mm).max(500.0);
    // 盘梯展开：起点/终点沿筒壁弧走，展开长 = sqrt(弧长² + 高差²)（勾股定理）
    let run_len = if is_spiral {
        let arc = shell_r_mm * (120.0_f64.to_radians().max(0.6));
        (arc * arc + height_mm * height_mm).sqrt()
    } else {
        height_mm / 0.366_f64.max(0.2)
    };
    let step_pitch = if is_spiral { 250.0 } else { 300.0 };
    let n_steps = ((run_len / step_pitch).floor() as u32).max(2);
    let auto_scale = (height_mm / 250.0).clamp(2.0, 10.0).ceil();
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
        "GB 4053.1~4053.3",
        over.lang,
    );
    let th = 3.0 * scale;
    let base_x = ix0 + (ix1 - ix0) * 0.38;
    let base_y = iy0 + (iy1 - iy0) * 0.18;
    let top_y = iy0 + (iy1 - iy0) * 0.78;
    let ladder_w = vm(width_mm.max(400.0) * 0.22);

    // 梯段两侧边梁（直梯竖直；盘梯微倾斜示意）
    sheet.add_line("PV_OUTLINE", base_x, base_y, base_x, top_y);
    sheet.add_line(
        "PV_OUTLINE",
        base_x + ladder_w,
        base_y,
        base_x + ladder_w,
        top_y,
    );
    // 踏步均布
    let step_dy = (top_y - base_y) / f64::from(n_steps);
    for i in 1..n_steps {
        let sy = base_y + step_dy * (i as f64);
        sheet.add_line("PV_OUTLINE", base_x, sy, base_x + ladder_w, sy);
    }
    // 护笼圈（直梯带护笼：竖向间距 ≤1500mm 圈示意）
    if has_safety_cage && !is_spiral {
        let cage_span = top_y - base_y;
        let n_cages = (cage_span / vm(1500.0 * 0.10)).floor().max(1.0);
        for i in 0..=n_cages as u32 {
            let cy_line = base_y + cage_span * (i as f64 / n_cages);
            sheet.add_line(
                "PV_CENTER",
                base_x - vm(30.0),
                cy_line,
                base_x + ladder_w + vm(30.0),
                cy_line,
            );
        }
    }
    // 标注
    sheet.add_vertical_dim(
        base_y,
        top_y,
        base_x - vm(24.0),
        base_x - vm(38.0),
        th,
        format!("H={height_mm:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        base_x + ladder_w + vm(24.0),
        base_y + (top_y - base_y) * 0.5,
        th,
        0.0,
        TextAlign::Left,
        format!(
            "{}  梯宽 {width_mm:.0}  踏步 {n_steps} 档×间距 {step_pitch:.0}  EL{start_elevation_mm:.0}→EL{end_elevation_mm:.0}",
            if is_spiral { "螺旋盘梯" } else { "直梯" }
        ),
    );

    let notes = vec![
        format!(
            "梯段高 {height_mm:.0}mm，踏步间距 {step_pitch:.0}mm（GB 4053 要求 ≤300mm）、梯宽 {width_mm:.0}mm。"
        ),
        if has_safety_cage {
            "护笼圈竖向间距 ≤1500mm、笼内径 ≥650mm；梯段高度 >3m 时设置防坠装置与休息平台。"
                .to_string()
        } else {
            "本梯段未带护笼：高度 ≤3m 的短梯段按 GB 4053.1 豁免，超高须增设护笼或防坠器。"
                .to_string()
        },
        "梯子与壳体连接件全部为螺栓可拆式或带垫板角焊，焊缝按 NB/T 47013 PT 检测。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix1 - 118.0 * scale,
        iy1 - 8.0 * scale,
        scale,
        &notes,
    );
    let _ = ix1;
    sheet
}
