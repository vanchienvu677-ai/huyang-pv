//! 超幅自动拆第 2 张续图：焊接节点详图 + BOM 续表 + 完整技术要求
//!
//! 与第 1 张总图并排落位（`origin_x = frame_w + 40·scale`），共用一个 DXF/DWG 文件；
//! 第 1 张保留「总装 + 技术特性表 + 管口表 + 续表指引」，第 2 张承载详图与续表内容。

use super::draw_bom_column;
use crate::dto::{ExportBomTable, ExportTechSummary};
use crate::dxf::details::{WeldingDetailKind, draw_standard_welding_details};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{DrawingLanguage, DxfExportOptions, PaperSize};
use pv_model::PvDocument;

/// 绘制第 2 张续图（含外框、内框、简版标题栏「共 2 张 第 2 张」、
/// 焊接节点详图区、BOM 续表与完整技术要求区）
///
/// `remaining_rows` 为第 1 张 BOM 未画完的剩余行数（从行尾截取续表）；
/// `paper` 为第 1 张图幅，图框边距随 `options.title_block_style` 与幅面分档取值（GB/T 14689.1）。
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_continuation_sheet(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    bom: &ExportBomTable,
    tech: Option<&ExportTechSummary>,
    options: &DxfExportOptions,
    remaining_rows: usize,
    origin_x: f64,
    origin_y: f64,
    frame_w: f64,
    frame_h: f64,
    scale: f64,
    text_h: f64,
    details_list: &[WeldingDetailKind],
    lang: DrawingLanguage,
    paper: PaperSize,
) {
    // 图框边距与第 1 张同风格（同 title_block_style，其余三边 c 按幅面分档，评审 P3-4）
    let (m_l_mm, m_b_mm) = options.title_block_style.margins_mm_for(paper);
    let m_l = m_l_mm * scale;
    let m_b = m_b_mm * scale;
    let ix0 = origin_x + m_l;
    let iy0 = origin_y + m_b;
    let ix1 = origin_x + frame_w - m_l;
    let iy1 = origin_y + frame_h - m_b;
    let inner_w = ix1 - ix0;
    let inner_h = iy1 - iy0;

    // 1. 外框 + 内框（GB/T 14689 图框，与第 1 张同风格）
    sheet.add_rect("PV_FRAME", origin_x, origin_y, frame_w, frame_h);
    sheet.add_rect("PV_FRAME", ix0, iy0, inner_w, inner_h);

    // 2. 分区标题：续图用途说明
    sheet.add_text(
        "PV_TEXT",
        ix0,
        iy1 - text_h * 1.6,
        text_h * 1.15,
        0.0,
        TextAlign::Left,
        lang.pick(
            "第 2 张续图：焊接节点详图 / 零部件明细续表 / 完整技术要求",
            "Sheet 2 (Cont.): Welding Details / BOM Continuation / Full General Notes",
        ),
    );
    sheet.add_line("PV_DIM", ix0, iy1 - text_h * 2.2, ix1, iy1 - text_h * 2.2);

    // 3. 焊接节点详图区（左上，占内框高度约 55%）
    if !details_list.is_empty() {
        let _ = draw_standard_welding_details(
            sheet,
            doc,
            ix0,
            iy0 + inner_h * 0.34,
            scale,
            text_h,
            Some(&options.weld_node_library),
        );
    }

    // 4. BOM 续表（右下区，从行尾截取第 1 张未画完的行）
    if remaining_rows > 0 {
        let row_h = 5.2 * scale;
        let cap = ((inner_h * 0.30 / row_h).floor() as usize).clamp(4, 40);
        let start = bom.rows.len().saturating_sub(remaining_rows);
        let end = (start + cap).min(bom.rows.len());
        if end > start {
            let cont_title = format!(
                "{}：{:.1} kg ({}/{})",
                lang.pick("零部件明细表（续表）", "Parts List (Cont.)"),
                bom.total_weight_kg,
                end - start,
                bom.rows.len()
            );
            let cont_base = iy0 + inner_h * 0.30;
            let _ = draw_bom_column(
                sheet,
                &bom.rows[start..end],
                ix1 - inner_w * 0.46,
                cont_base,
                inner_w * 0.44,
                row_h,
                scale,
                text_h,
                &cont_title,
                lang,
                false,
            );
        }
    }

    // 5. 完整技术要求（右下余区，不设行数上限）
    let notes_x = ix0 + inner_w * 0.55;
    let notes_y = iy0 + inner_h * 0.30 - text_h * 2.0;
    super::nozzle_and_notes::draw_tech_notes(
        sheet,
        doc,
        tech,
        notes_x.max(ix0),
        notes_y.max(iy0 + text_h * 3.0),
        text_h,
        lang,
        usize::MAX,
        false,
    );

    // 6. 简版标题栏（右下角）：图名 + 「共 2 张 第 2 张」，签署栏沿用第 1 张
    let tb_w = (frame_w * 0.34).min(inner_w);
    let tb_h = text_h * 4.2;
    let tb_x = ix1 - tb_w;
    let tb_y = iy0;
    sheet.add_rect("PV_FRAME", tb_x, tb_y, tb_w, tb_h);
    let name_line = format!(
        "{} {}",
        doc.meta.equipment_name,
        lang.pick("续图", "Cont. Sheet")
    );
    sheet.add_text(
        "PV_TEXT",
        tb_x + tb_w * 0.5,
        tb_y + tb_h * 0.72,
        text_h * 0.95,
        0.0,
        TextAlign::Center,
        &name_line,
    );
    sheet.add_text(
        "PV_TEXT",
        tb_x + tb_w * 0.5,
        tb_y + tb_h * 0.42,
        text_h * 0.85,
        0.0,
        TextAlign::Center,
        lang.pick("共 2 张 第 2 张", "Sheet 2 of 2"),
    );
    sheet.add_line(
        "PV_DIM",
        tb_x,
        tb_y + tb_h * 0.60,
        tb_x + tb_w,
        tb_y + tb_h * 0.60,
    );

    // 7. 草稿水印（第 2 张同步覆盖，签署状态由第 1 张同一门控决定）
    let gate = options
        .sei_gate
        .as_ref()
        .map_or_else(crate::sei_gate::SeiComplianceGate::unsigned, Clone::clone);
    if let Some(text) = gate.watermark_text() {
        sheet.add_text(
            "PV_TEXT",
            origin_x + frame_w * 0.5,
            origin_y + frame_h * 0.5,
            text_h * 3.2,
            30.0,
            TextAlign::Center,
            text,
        );
    }
}
