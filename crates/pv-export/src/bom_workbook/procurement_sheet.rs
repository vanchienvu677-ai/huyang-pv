//! 「采购汇总」工作表：分类合并键明细 + 表尾重量守恒核对公式（临时运输鞍座口径显式区分）

use super::{ExcelBomSnapshot, ExcelProcurementRow, WorkbookLayout};
use crate::error::ExportError;
use crate::xlsx_writer::{XlsxCell, XlsxSheet, xlsx_col_letter};

/// 净重列（0 起列下标，H 列）
pub(crate) const WEIGHT_COL: usize = 7;
/// 采购来源列（0 起列下标，B 列）
const SOURCE_COL: usize = 1;
/// 投料重列（I 列）
const BLANK_COL: usize = 8;
/// 总列数
const COL_COUNT: usize = 16;

/// 表头（顺序即交付列序）
const HEADERS: [&str; COL_COUNT] = [
    "物料大类",
    "采购来源",
    "标准/图号",
    "材质",
    "采购规格",
    "单位",
    "数量",
    "净重(kg)",
    "投料重(kg)",
    "材料利用率(%)",
    "累计净长 Lnet(m)",
    "支数",
    "净长余量(m)",
    "占整机净重(%)",
    "询价门禁",
    "关联件号",
];

/// 列宽
const COL_WIDTHS: [f64; COL_COUNT] = [
    18.0, 16.0, 18.0, 10.0, 20.0, 6.0, 6.0, 12.0, 12.0, 12.0, 14.0, 6.0, 12.0, 12.0, 10.0, 16.0,
];

/// 采购汇总工作表装配结果
pub(crate) struct ProcurementSheetResult {
    /// 工作表
    pub sheet: XlsxSheet,
    /// 「纳入采购主单净重合计」公式行号（1 起）
    pub included_total_row: usize,
}

fn or_dash(s: &str) -> &str {
    let t = s.trim();
    if t.is_empty() { "—" } else { t }
}

/// 关联件号列表文本（如 `1, 5, 6`）
fn item_nos_text(row: &ExcelProcurementRow) -> String {
    if row.bom_item_nos.is_empty() {
        return "—".to_string();
    }
    row.bom_item_nos
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ")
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

/// 追加表尾行并合并 A..G 标签单元格
fn push_tail_row(sheet: &mut XlsxSheet, label: &str, value: XlsxCell) -> usize {
    let row = sheet.push_row(tail_row(label, value));
    sheet.merge_row(row, 0, WEIGHT_COL - 1);
    row
}

/// 装配「采购汇总」工作表
///
/// # Errors
/// 工作表名非法或数值含非有限浮点时返回 [`ExportError`]。
pub(crate) fn build(
    snapshot: &ExcelBomSnapshot,
    rows: &[ExcelProcurementRow],
    layout: WorkbookLayout,
) -> Result<ProcurementSheetResult, ExportError> {
    let mut sheet = XlsxSheet::new("采购汇总", COL_WIDTHS.to_vec())?;

    // 第 1 行：标题
    let title = format!(
        "材料采购汇总（{} {}）",
        or_dash(&snapshot.equipment_tag),
        or_dash(&snapshot.equipment_name)
    );
    let mut title_cells = vec![XlsxCell::title(title)];
    title_cells.extend(std::iter::repeat_n(XlsxCell::blank(), COL_COUNT - 1));
    let title_row = sheet.push_row(title_cells);
    sheet.merge_row(title_row, 0, COL_COUNT - 1);

    // 第 2 行：表头
    sheet.push_row(HEADERS.iter().map(|h| XlsxCell::section(*h)).collect());

    // 跨 Sheet 联动：设备 BOM 总净重（占比列与守恒核对共用）
    let col_w = xlsx_col_letter(WEIGHT_COL);
    let col_src = xlsx_col_letter(SOURCE_COL);
    let col_blank = xlsx_col_letter(BLANK_COL);
    let bom_total_ref = format!(
        "'设备 BOM'!{}{}",
        xlsx_col_letter(layout.bom_weight_col),
        layout.bom_kept_total_row
    );

    // 第 3 行起：采购明细行
    for row in rows {
        let r = sheet.row_count() + 1;
        // 材料利用率：投料重已知时输出净重/投料真实公式，否则「—」
        let utilization = row.blank_weight_kg.map_or_else(
            || XlsxCell::text("—"),
            |blank| {
                if blank > 0.0 {
                    XlsxCell::formula(format!(
                        "IF({col_blank}{r}>0,ROUND({col_w}{r}/{col_blank}{r}*100,2),\"—\")"
                    ))
                } else {
                    XlsxCell::text("—")
                }
            },
        );
        let net_len_cell = if row.total_net_length_m > 0.0 {
            XlsxCell::num(row.total_net_length_m)
        } else {
            XlsxCell::text("—")
        };
        let margin_cell = row
            .pipe_length_margin_m
            .map_or_else(|| XlsxCell::text("—"), XlsxCell::num);
        let qty_value = row.purchase_qty.unwrap_or_else(|| f64::from(row.quantity));
        sheet.push_row(vec![
            XlsxCell::text(or_dash(&row.material_class)),
            XlsxCell::text(row.source.label()),
            XlsxCell::text(or_dash(&row.standard)),
            XlsxCell::text(or_dash(&row.material)),
            XlsxCell::text(or_dash(&row.spec)),
            XlsxCell::text(row.unit.symbol()),
            XlsxCell::num(qty_value),
            XlsxCell::num(row.net_weight_kg),
            row.blank_weight_kg
                .map_or_else(|| XlsxCell::text("—"), XlsxCell::num),
            utilization,
            net_len_cell,
            XlsxCell::num(f64::from(row.pipe_piece_count)),
            margin_cell,
            XlsxCell::formula(format!(
                "IF({bom_total_ref}>0,ROUND({col_w}{r}/{bom_total_ref}*100,2),0)"
            )),
            XlsxCell::text(if row.requires_inquiry {
                "逐项询价"
            } else {
                "—"
            }),
            XlsxCell::text(item_nos_text(row)),
        ]);
    }
    let last_data_row = sheet.row_count();

    // 表尾：全量合计 / 临时工装显式剔除 / 纳入合计 / 与设备 BOM 总净重守恒核对
    let included_total_row: usize;
    if rows.is_empty() {
        let row = push_tail_row(
            &mut sheet,
            "采购净重合计（全量）",
            XlsxCell::text("—（无采购行）"),
        );
        included_total_row = row;
        push_tail_row(&mut sheet, "临时工装/运输附件净重", XlsxCell::text("—"));
        push_tail_row(&mut sheet, "纳入采购主单净重合计", XlsxCell::text("—"));
    } else {
        let row_all = push_tail_row(
            &mut sheet,
            "采购净重合计（全量，含临时工装）",
            XlsxCell::formula_bold(format!(
                "SUM({col_w}{first}:{col_w}{last})",
                first = 3,
                last = last_data_row,
            )),
        );
        let row_temp = push_tail_row(
            &mut sheet,
            "其中临时工装/运输附件（不计入采购主单与整机净重）",
            XlsxCell::formula_bold(format!(
                "SUMIF({col_src}3:{col_src}{last},\"{label}\",{col_w}3:{col_w}{last})",
                last = last_data_row,
                label = super::ExcelProcurementSource::TemporaryTooling.label(),
            )),
        );
        let included_row = push_tail_row(
            &mut sheet,
            "纳入采购主单净重合计（剔除临时工装）",
            XlsxCell::formula_bold(format!(
                "SUMIF({col_src}3:{col_src}{last},\"<>{label}\",{col_w}3:{col_w}{last})",
                last = last_data_row,
                label = super::ExcelProcurementSource::TemporaryTooling.label(),
            )),
        );
        included_total_row = included_row;
        push_tail_row(
            &mut sheet,
            "纳入采购主单投料重合计（不含临时工装）",
            XlsxCell::formula_bold(format!(
                "SUMIF({col_src}3:{col_src}{last},\"<>{label}\",{col_blank}3:{col_blank}{last})",
                last = last_data_row,
                label = super::ExcelProcurementSource::TemporaryTooling.label(),
            )),
        );
        push_tail_row(
            &mut sheet,
            "与设备 BOM 总净重守恒核对（容差 0.01 kg）",
            XlsxCell::formula_bold(format!(
                "IF(AND(ABS({col_w}{r}-{bom_total_ref})<0.01,ABS({col_w}{r_all}-{col_w}{r}-{col_w}{r_temp})<0.01),\"守恒 OK\",\"守恒 FAIL\")",
                r = included_row,
                r_all = row_all,
                r_temp = row_temp,
            )),
        );
    }

    Ok(ProcurementSheetResult {
        sheet,
        included_total_row,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bom_workbook::ExcelProcurementUnit;

    fn layout() -> WorkbookLayout {
        WorkbookLayout {
            bom_kept_total_row: 8,
            bom_weight_col: 9,
            procurement_included_row: 0,
            procurement_weight_col: WEIGHT_COL,
        }
    }

    #[test]
    fn procurement_sheet_links_cross_sheet_total() -> Result<(), ExportError> {
        let snap = ExcelBomSnapshot {
            equipment_tag: "V-1201".to_string(),
            equipment_name: "卧式储罐".to_string(),
            total_weight_kg: 890.5,
            ..ExcelBomSnapshot::default()
        };
        let rows = vec![ExcelProcurementRow {
            material_class: "钢板".to_string(),
            source: crate::bom_workbook::ExcelProcurementSource::ShopMade,
            standard: "GB/T 713".to_string(),
            material: "Q345R".to_string(),
            spec: "3204×3000×10".to_string(),
            unit: ExcelProcurementUnit::Sheet,
            quantity: 1,
            purchase_qty: None,
            net_weight_kg: 890.5,
            blank_weight_kg: Some(962.3),
            total_net_length_m: 0.0,
            pipe_piece_count: 0,
            pipe_length_margin_m: None,
            requires_inquiry: false,
            bom_item_nos: vec![1],
        }];
        let result = build(&snap, &rows, layout())?;
        assert_eq!(result.sheet.name(), "采购汇总");
        assert!(result.included_total_row > 3);
        Ok(())
    }

    #[test]
    fn empty_rows_guard_tail_formulas() -> Result<(), ExportError> {
        let snap = ExcelBomSnapshot::default();
        let result = build(&snap, &[], layout())?;
        assert_eq!(result.sheet.row_count(), 2 + 3);
        Ok(())
    }
}
