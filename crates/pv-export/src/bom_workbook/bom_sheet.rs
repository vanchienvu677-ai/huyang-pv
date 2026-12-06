//! 「设备 BOM」工作表：全量唯一件号 + 表尾总净重公式汇总与重量守恒校验行

use super::ExcelBomSnapshot;
use crate::error::ExportError;
use crate::xlsx_writer::{XlsxCell, XlsxSheet, xlsx_col_letter};

/// 净重列（0 起列下标，J 列）
pub(crate) const WEIGHT_COL: usize = 9;
/// 纳入整机净重列（0 起列下标，M 列）
const INCLUDED_COL: usize = 12;
/// 总列数
const COL_COUNT: usize = 14;

/// 表头（顺序即交付列序）
const HEADERS: [&str; COL_COUNT] = [
    "件号",
    "位号",
    "类别",
    "名称",
    "标准/型号",
    "规格",
    "材质",
    "数量",
    "单重(kg)",
    "净重(kg)",
    "采购来源",
    "标准符合性",
    "纳入整机净重",
    "备注",
];

/// 列宽
const COL_WIDTHS: [f64; COL_COUNT] = [
    6.0, 8.0, 16.0, 18.0, 18.0, 20.0, 10.0, 6.0, 10.0, 12.0, 16.0, 10.0, 10.0, 20.0,
];

/// 设备 BOM 工作表装配结果（跨 Sheet 公式锚点回传）
pub(crate) struct BomSheetResult {
    /// 工作表
    pub sheet: XlsxSheet,
    /// 「总净重（剔除临时工装）」公式行号（1 起）
    pub kept_total_row: usize,
}

/// 空文本占位符（保持全框线观感）
fn or_dash(s: &str) -> &str {
    let t = s.trim();
    if t.is_empty() { "—" } else { t }
}

/// 备注列文本（备注 + 备件数提示合并）
fn remarks_text(line: &super::ExcelBomLine) -> String {
    let base = line.remarks.trim();
    if line.spare_quantity > 0 {
        if base.is_empty() {
            format!("备件 {} 件", line.spare_quantity)
        } else {
            format!("{base}；备件 {} 件", line.spare_quantity)
        }
    } else {
        base.to_string()
    }
}

/// 表尾行（标签落在 A 列，值落在净重列，右侧补齐框线）
fn tail_row(label: &str, value: XlsxCell) -> Vec<XlsxCell> {
    let mut cells = Vec::with_capacity(COL_COUNT);
    cells.push(XlsxCell::text(label));
    for _ in 1..WEIGHT_COL {
        cells.push(XlsxCell::blank());
    }
    cells.push(value);
    for _ in WEIGHT_COL + 1..COL_COUNT {
        cells.push(XlsxCell::blank_styled(crate::xlsx_writer::STYLE_NUM_BOLD));
    }
    cells
}

/// 追加表尾行并合并 A..I 标签单元格
fn push_tail_row(sheet: &mut XlsxSheet, label: &str, value: XlsxCell) -> usize {
    let row = sheet.push_row(tail_row(label, value));
    sheet.merge_row(row, 0, WEIGHT_COL - 1);
    row
}

/// 装配「设备 BOM」工作表
///
/// # Errors
/// 工作表名非法或数值含非有限浮点时返回 [`ExportError`]。
pub(crate) fn build(snapshot: &ExcelBomSnapshot) -> Result<BomSheetResult, ExportError> {
    let mut sheet = XlsxSheet::new("设备 BOM", COL_WIDTHS.to_vec())?;

    // 第 1 行：标题（合并 A..N）
    let title = format!(
        "设备 BOM 明细（{} {}）",
        or_dash(&snapshot.equipment_tag),
        or_dash(&snapshot.equipment_name)
    );
    let mut title_cells = vec![XlsxCell::title(title)];
    title_cells.extend(std::iter::repeat_n(XlsxCell::blank(), COL_COUNT - 1));
    let title_row = sheet.push_row(title_cells);
    sheet.merge_row(title_row, 0, COL_COUNT - 1);

    // 第 2 行：表头
    sheet.push_row(HEADERS.iter().map(|h| XlsxCell::section(*h)).collect());

    // 第 3 行起：明细行（件号/顺序严格与快照一致）
    let first_data_row = sheet.row_count() + 1;
    for line in &snapshot.lines {
        sheet.push_row(vec![
            XlsxCell::num(f64::from(line.item_no)),
            XlsxCell::text(or_dash(line.nozzle_tag.as_deref().unwrap_or(""))),
            XlsxCell::text(or_dash(&line.category_label)),
            XlsxCell::text(or_dash(&line.name)),
            XlsxCell::text(or_dash(&line.standard_or_drawing)),
            XlsxCell::text(or_dash(&line.spec)),
            XlsxCell::text(or_dash(&line.material)),
            XlsxCell::num(f64::from(line.quantity)),
            XlsxCell::num(line.unit_weight_kg),
            XlsxCell::num(line.total_weight_kg),
            XlsxCell::text(line.procurement_source.label()),
            XlsxCell::text(line.standard_mark.label()),
            XlsxCell::text(if line.is_temporary_tooling {
                "否"
            } else {
                "是"
            }),
            XlsxCell::text(remarks_text(line)),
        ]);
    }
    let last_data_row = sheet.row_count();

    // 表尾：总净重公式汇总 + 重量守恒校验行（引用快照锚点显性化漂移）
    let col_w = xlsx_col_letter(WEIGHT_COL);
    let col_inc = xlsx_col_letter(INCLUDED_COL);
    let kept_total_row: usize;
    let empty = snapshot.lines.is_empty();
    if empty {
        let row = push_tail_row(
            &mut sheet,
            "总净重（剔除临时工装）",
            XlsxCell::text("—（无明细行）"),
        );
        kept_total_row = row;
        push_tail_row(&mut sheet, "临时工装/运输附件净重", XlsxCell::text("—"));
        push_tail_row(&mut sheet, "全量明细净重合计", XlsxCell::text("—"));
    } else {
        let sumif = |criteria: &str| {
            format!(
                "SUMIF({col_inc}{first}:{col_inc}{last},\"{criteria}\",{col_w}{first}:{col_w}{last})",
                first = first_data_row,
                last = last_data_row,
            )
        };
        let kept_formula = sumif("是");
        let temp_formula = sumif("否");
        let full_formula = format!(
            "SUM({col_w}{first}:{col_w}{last})",
            first = first_data_row,
            last = last_data_row
        );

        let row_kept = push_tail_row(
            &mut sheet,
            "总净重（剔除临时工装，与 BOM 快照口径一致）",
            XlsxCell::formula_bold(kept_formula),
        );
        kept_total_row = row_kept;
        let row_temp = push_tail_row(
            &mut sheet,
            "临时工装/运输附件净重（不计入整机净重）",
            XlsxCell::formula_bold(temp_formula),
        );
        let row_anchor_kept = push_tail_row(
            &mut sheet,
            "快照总净重（校验锚点）",
            XlsxCell::num_bold(snapshot.total_weight_kg),
        );
        let row_anchor_temp = push_tail_row(
            &mut sheet,
            "快照临时工装净重（校验锚点）",
            XlsxCell::num_bold(snapshot.temp_tooling_weight_kg),
        );
        push_tail_row(
            &mut sheet,
            "重量守恒校验（公式合计 = 快照锚点，容差 0.01 kg）",
            XlsxCell::formula_bold(format!(
                "IF(AND(ABS({col_w}{r_kept}-{col_w}{r_a})<0.01,ABS({col_w}{r_temp}-{col_w}{r_b})<0.01),\"守恒 OK\",\"守恒 FAIL\")",
                r_kept = row_kept,
                r_temp = row_temp,
                r_a = row_anchor_kept,
                r_b = row_anchor_temp,
            )),
        );
        let row_full = push_tail_row(
            &mut sheet,
            "全量明细净重合计（含临时工装）",
            XlsxCell::formula_bold(full_formula),
        );
        push_tail_row(
            &mut sheet,
            "全量合计守恒校验（纳入 + 临时 = 全量）",
            XlsxCell::formula_bold(format!(
                "IF(ABS({col_w}{r_full}-{col_w}{r_kept}-{col_w}{r_temp})<0.01,\"守恒 OK\",\"守恒 FAIL\")",
                r_full = row_full,
                r_kept = row_kept,
                r_temp = row_temp,
            )),
        );
    }

    Ok(BomSheetResult {
        sheet,
        kept_total_row,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bom_workbook::{ExcelBomLine, ExcelProcurementSource, ExcelStandardMark};

    fn sample_snapshot() -> ExcelBomSnapshot {
        let lines = vec![
            ExcelBomLine {
                line_id: 1,
                item_no: 1,
                node_id: 101,
                standard_or_drawing: "GB/T 25198-2023".to_string(),
                name: "筒体".to_string(),
                spec: "Φ1200×10 L=3000".to_string(),
                cutting_size: "3204×3000×10".to_string(),
                material: "Q345R".to_string(),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: 890.5,
                total_weight_kg: 890.5,
                blank_weight_kg: Some(962.3),
                net_length_m: None,
                inner_area_m2: 11.3,
                outer_area_m2: 11.3,
                internal_volume_m3: 3.4,
                bolt_count: None,
                process_route: "下料→卷圆→纵缝焊→校圆".to_string(),
                remarks: String::new(),
                section: "一、主体承压构件".to_string(),
                category_label: "主承压钢板".to_string(),
                is_nozzle_part: false,
                nozzle_tag: None,
                procurement_source: ExcelProcurementSource::ShopMade,
                standard_mark: ExcelStandardMark::Exact,
                is_temporary_tooling: false,
            },
            ExcelBomLine {
                line_id: 11,
                item_no: 2,
                node_id: 111,
                standard_or_drawing: "JB/T 4712".to_string(),
                name: "鞍座 B".to_string(),
                spec: "DN1200 120°".to_string(),
                cutting_size: "—".to_string(),
                material: "Q235B".to_string(),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: 120.0,
                total_weight_kg: 120.0,
                blank_weight_kg: None,
                net_length_m: None,
                inner_area_m2: 0.0,
                outer_area_m2: 1.2,
                internal_volume_m3: 0.0,
                bolt_count: None,
                process_route: String::new(),
                remarks: "运输鞍座(临时)".to_string(),
                section: "三、支座、吊耳及结构附件".to_string(),
                category_label: "鞍座".to_string(),
                is_nozzle_part: false,
                nozzle_tag: None,
                procurement_source: ExcelProcurementSource::TemporaryTooling,
                standard_mark: ExcelStandardMark::ModifiedFromStandard,
                is_temporary_tooling: true,
            },
        ];
        ExcelBomSnapshot {
            equipment_tag: "V-1201".to_string(),
            equipment_name: "卧式储罐".to_string(),
            lines,
            total_weight_kg: 890.5,
            temp_tooling_weight_kg: 120.0,
        }
    }

    #[test]
    fn bom_sheet_emits_item_numbers_and_conservation_formulas() -> Result<(), ExportError> {
        let snap = sample_snapshot();
        let result = build(&snap)?;
        assert_eq!(result.sheet.name(), "设备 BOM");
        // 明细行从第 3 行开始：标题 + 表头 + 2 行明细 + 7 行表尾校验
        assert_eq!(result.sheet.row_count(), 2 + 2 + 7);
        assert!(result.kept_total_row > 0);
        Ok(())
    }

    #[test]
    fn empty_snapshot_produces_guarded_tail_rows() -> Result<(), ExportError> {
        let snap = ExcelBomSnapshot::default();
        let result = build(&snap)?;
        // 标题 + 表头 + 3 条占位表尾
        assert_eq!(result.sheet.row_count(), 2 + 3);
        Ok(())
    }
}
