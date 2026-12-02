//! 自定义件加工图与衬里法兰翻边加工图
//!
//! - `CustomPart`（企业非标件 / 外购件）：按几何形态（长方体 / 圆柱管 /
//!   回转截面）出主视图与侧视线框 + 特征表；
//! - 衬里法兰翻边加工图：消费 `pv_lining::compute_extended_bolt_length`
//!   （翻边侧数 × 衬里厚度加长并按 HG/T 20613 螺柱系列圆整），出翻边
//!   剖面示意与螺栓加长参数表（`LiningSpec.extend_bolts` 启用时触发）。

use super::PartDrawOverrides;
use super::common::{draw_part_notes, setup_part_sheet_frame};
use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_lining::BoltExtensionResult;
use pv_model::{CustomPartShape, PvDocument};

/// 企业非标自定义件加工图（Box / Cylinder / 回转截面形态主视 + 侧视线框与特征表）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_custom_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    shape: &CustomPartShape,
    enterprise_no: &str,
    remark: &str,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    // 主特征尺寸（决定比例）
    let (dim_x, dim_y, dim_z, shape_label) = match shape {
        CustomPartShape::Box {
            length_mm,
            width_mm,
            height_mm,
        } => (*length_mm, *width_mm, *height_mm, "长方体"),
        CustomPartShape::Cylinder {
            od_mm, length_mm, ..
        } => (*length_mm, *od_mm, *od_mm, "圆柱/管"),
        CustomPartShape::RevolvedProfile { profile_rz_mm } => {
            let max_r = profile_rz_mm
                .iter()
                .map(|p| p[0].abs())
                .fold(1.0_f64, f64::max);
            let max_z = profile_rz_mm
                .iter()
                .map(|p| p[1].abs())
                .fold(1.0_f64, f64::max);
            (max_z * 2.0, max_r * 2.0, max_r * 2.0, "回转截面")
        }
        // 外部网格 / B-Rep 底模件无参数化几何，出图留扩展点
        CustomPartShape::ExternalMesh { .. } | CustomPartShape::ImportedBrep { .. } => {
            (400.0, 300.0, 300.0, "外部模型")
        }
    };
    let feature_mm = dim_x.max(dim_y).max(dim_z).max(100.0);
    let auto_scale = (feature_mm / 160.0).clamp(1.0, 10.0).ceil();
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
        "企业非标(按图)",
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.40;
    let base_y = iy0 + (iy1 - iy0) * 0.26;

    // 主视图
    let w = vm(dim_x * 0.5);
    let h = vm(dim_z * 0.5);
    match shape {
        CustomPartShape::Box { .. } => {
            sheet.add_rect("PV_OUTLINE", cx - w, base_y, w * 2.0, h);
        }
        CustomPartShape::Cylinder { od_mm, .. } => {
            let r = vm(od_mm * 0.5);
            sheet.add_rect("PV_OUTLINE", cx - w, base_y, w * 2.0, r * 2.0);
            sheet.add_line(
                "PV_CENTER",
                cx - w * 1.15,
                base_y + r,
                cx + w * 1.15,
                base_y + r,
            );
        }
        CustomPartShape::RevolvedProfile { profile_rz_mm } => {
            let max_r = profile_rz_mm
                .iter()
                .map(|p| p[0].abs())
                .fold(1.0_f64, f64::max);
            let max_z = profile_rz_mm
                .iter()
                .map(|p| p[1].abs())
                .fold(1.0_f64, f64::max);
            let pts: Vec<(f64, f64)> = profile_rz_mm
                .iter()
                .map(|p| (cx + vm(p[1] * 0.5), base_y + vm(p[0] / max_r * max_z * 0.5)))
                .collect();
            sheet.add_polyline("PV_OUTLINE", pts, false);
        }
        _ => {
            // 外部网格 / B-Rep 件画占位框与「见图 3D 模型」说明
            sheet.add_rect("PV_OUTLINE", cx - w, base_y, w * 2.0, h);
            sheet.add_line("PV_CENTER", cx - w, base_y, cx + w, base_y + h);
            sheet.add_line("PV_CENTER", cx - w, base_y + h, cx + w, base_y);
        }
    }
    sheet.add_horizontal_dim(
        cx - w,
        cx + w,
        base_y,
        base_y - vm(14.0),
        th,
        format!("{dim_x:.0}"),
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + h,
        cx + w + vm(20.0),
        cx + w + vm(34.0),
        th,
        format!("{dim_z:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - vm(28.0),
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("{shape_label}  企业图号 {enterprise_no}"),
    );

    // 特征表（形态参数）
    let rows: Vec<(String, String)> = match shape {
        CustomPartShape::Box {
            length_mm,
            width_mm,
            height_mm,
        } => vec![
            ("长 L".into(), format!("{length_mm:.1}")),
            ("宽 W".into(), format!("{width_mm:.1}")),
            ("高 H".into(), format!("{height_mm:.1}")),
        ],
        CustomPartShape::Cylinder {
            od_mm,
            id_mm,
            length_mm,
        } => vec![
            ("外径 OD".into(), format!("{od_mm:.1}")),
            ("内径 ID".into(), format!("{id_mm:.1}")),
            ("长 L".into(), format!("{length_mm:.1}")),
        ],
        CustomPartShape::RevolvedProfile { profile_rz_mm } => vec![
            ("截面点数".into(), format!("{}", profile_rz_mm.len())),
            ("最大半径".into(), format!("{:.1}", dim_y * 0.5)),
        ],
        CustomPartShape::ExternalMesh { mesh_path, .. } => {
            vec![("网格文件".into(), mesh_path.clone())]
        }
        CustomPartShape::ImportedBrep {
            source_file,
            features,
            ..
        } => vec![
            ("B-Rep 底模".into(), source_file.clone()),
            ("回放特征数".into(), format!("{}", features.len())),
        ],
    };
    let row_h = 7.0 * scale;
    let table_x = ix1 - 132.0 * scale;
    let table_y0 = iy1 - 46.0 * scale - (rows.len() as f64 + 1.0) * row_h;
    let table_w = 124.0 * scale;
    let table_h = (rows.len() as f64 + 1.0) * row_h;
    sheet.add_rect("PV_TABLE", table_x, table_y0, table_w, table_h);
    for r in 0..=rows.len() {
        let ry = table_y0 + r as f64 * row_h;
        sheet.add_line("PV_TABLE", table_x, ry, table_x + table_w, ry);
    }
    let col = table_x + table_w * 0.45;
    sheet.add_line("PV_TABLE", col, table_y0, col, table_y0 + table_h);
    sheet.add_text(
        "PV_TABLE",
        table_x + 2.0 * scale,
        table_y0 + table_h - row_h * 0.68,
        th * 0.9,
        0.0,
        TextAlign::Left,
        "特征",
    );
    sheet.add_text(
        "PV_TABLE",
        col + 2.0 * scale,
        table_y0 + table_h - row_h * 0.68,
        th * 0.9,
        0.0,
        TextAlign::Left,
        "数值",
    );
    for (i, (name, val)) in rows.iter().enumerate() {
        let ry = table_y0 + (rows.len() - 1 - i) as f64 * row_h;
        sheet.add_text(
            "PV_TEXT",
            table_x + 2.0 * scale,
            ry + row_h * 0.32,
            th * 0.85,
            0.0,
            TextAlign::Left,
            name,
        );
        sheet.add_text(
            "PV_TEXT",
            col + 2.0 * scale,
            ry + row_h * 0.32,
            th * 0.85,
            0.0,
            TextAlign::Left,
            val,
        );
    }

    let mut notes = vec![
        "本件为企业非标按图加工件：全部尺寸以本图特征表与标注为准，公差按 GB/T 1804-m。"
            .to_string(),
    ];
    if !remark.trim().is_empty() {
        notes.push(format!("工程备注：{}", remark.trim()));
    }
    notes.push("未注表面粗糙度 Ra12.5；焊缝与检测要求按设备总图技术要求执行。".to_string());
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy1 - 8.0 * scale,
        scale,
        &notes,
    );
    let _ = (iy0, ix1);
    sheet
}

/// 衬里法兰翻边加工图（翻边剖面示意 + 螺栓加长参数表）
///
/// 翻边口径：衬里在配对法兰密封面处向外翻边包覆，螺栓长度加长量 =
/// `翻边侧数 × 衬里厚度`，并按 HG/T 20613 螺柱系列向上圆整。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_lining_flange_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    lining_label: &str,
    lining_thickness_mm: f64,
    bolt_ext: &BoltExtensionResult,
    quantity: u32,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(4.0);
    let vm = |v: f64| v * scale;
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        part_name,
        &format!("衬里 {lining_label}"),
        quantity,
        "HG/T 20613-2009",
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.40;
    let base_y = iy0 + (iy1 - iy0) * 0.30;

    // 翻边剖面示意：法兰盘 + 螺柱 + 衬里翻边包覆线
    let fl_w = vm(60.0);
    let fl_h = vm(24.0);
    sheet.add_rect("PV_OUTLINE", cx - fl_w * 0.5, base_y + fl_h, fl_w, fl_h);
    sheet.add_rect("PV_OUTLINE", cx - fl_w * 0.5, base_y, fl_w * 0.32, fl_h);
    // 衬里翻边（法兰面外侧包覆折线）
    sheet.add_polyline(
        "PV_LINING",
        vec![
            (cx - fl_w * 0.5 - vm(10.0), base_y + fl_h + vm(6.0)),
            (cx - fl_w * 0.5 - vm(10.0), base_y + fl_h + vm(2.0)),
            (cx + fl_w * 0.5 + vm(10.0), base_y + fl_h + vm(2.0)),
            (cx + fl_w * 0.5 + vm(10.0), base_y + fl_h + vm(6.0)),
        ],
        false,
    );
    // 螺柱（穿过法兰中心示意竖线 + 加长段）
    let bolt_top = base_y + fl_h * 2.0 + vm(18.0);
    sheet.add_line("PV_HOLE", cx, base_y, cx, bolt_top);
    sheet.add_line(
        "PV_WELD",
        cx - vm(3.0),
        bolt_top - vm(bolt_ext.added_length_mm * 0.5).max(vm(6.0)),
        cx + vm(3.0),
        bolt_top - vm(bolt_ext.added_length_mm * 0.5).max(vm(6.0)),
    );
    sheet.add_vertical_dim(
        base_y + fl_h * 2.0,
        bolt_top,
        cx + fl_w * 0.5 + vm(24.0),
        cx + fl_w * 0.5 + vm(38.0),
        th,
        format!(
            "螺栓 {}(原{:.0}+{:.0})",
            bolt_ext.recommended_bolt_length_mm,
            bolt_ext.base_bolt_length_mm,
            bolt_ext.added_length_mm
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - vm(24.0),
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!(
            "{lining_label} 翻边厚 {lining_thickness_mm:.1}mm  螺栓加长 {0:.1}mm×翻边侧数",
            bolt_ext.added_length_mm
        ),
    );

    let notes = vec![
        format!(
            "衬里在配对法兰密封面处翻边包覆，翻边圆角半径按衬里体系最小圆角半径执行，翻边厚 {lining_thickness_mm:.1}mm。"
        ),
        format!(
            "紧固螺栓由原 {}mm 加长至推荐 {}mm（加长 {:.1}mm，按 HG/T 20613 螺柱长度系列圆整）。",
            bolt_ext.base_bolt_length_mm,
            bolt_ext.recommended_bolt_length_mm,
            bolt_ext.added_length_mm
        ),
        "衬里翻边面不得有接缝与修补痕迹；安装后按衬里体系规定电压做电火花针孔检测。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix1 - 118.0 * scale,
        iy1 - 8.0 * scale,
        scale,
        &notes,
    );
    let _ = (iy0, ix1);
    sheet
}
