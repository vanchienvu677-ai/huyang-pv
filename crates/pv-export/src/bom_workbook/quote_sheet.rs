//! 「报价」工作表：14 列费用结构 + 与设备 BOM / 采购汇总的真实公式联动

use super::{ExcelQuoteSummary, WorkbookLayout};
use crate::error::ExportError;
use crate::xlsx_writer::{XlsxCell, XlsxSheet, xlsx_col_letter};

/// 总列数（A 费用项 / B 金额）
const COL_COUNT: usize = 2;
const COL_WIDTHS: [f64; COL_COUNT] = [44.0, 18.0];

/// 报价工作表装配结果
pub(crate) struct QuoteSheetResult {
    /// 工作表
    pub sheet: XlsxSheet,
}

fn or_dash(s: &str) -> &str {
    let t = s.trim();
    if t.is_empty() { "—" } else { t }
}

/// 数值行（有报价数据时数值单元格，无数据时「—」占位）
fn fee_row(label: &str, value: Option<f64>) -> Vec<XlsxCell> {
    let value_cell = value.map_or_else(|| XlsxCell::text("—"), XlsxCell::num);
    vec![XlsxCell::text(label), value_cell]
}

/// 小计行（SUM 公式；引用区间首末行号）
fn subtotal_row(label: &str, first: usize, last: usize) -> Vec<XlsxCell> {
    vec![
        XlsxCell::section(label),
        XlsxCell::formula_bold(format!("SUM(B{first}:B{last})")),
    ]
}

/// 数值行并入工作表（返回行号）
fn push_fee(sheet: &mut XlsxSheet, label: &str, value: Option<f64>) -> usize {
    sheet.push_row(fee_row(label, value))
}

/// 装配「报价」工作表
///
/// # Errors
/// 工作表名非法或数值含非有限浮点时返回 [`ExportError`]。
pub(crate) fn build(
    quote: Option<&ExcelQuoteSummary>,
    layout: WorkbookLayout,
) -> Result<QuoteSheetResult, ExportError> {
    let mut sheet = XlsxSheet::new("报价", COL_WIDTHS.to_vec())?;
    let cols = quote.map(|q| &q.columns);

    // 第 1 行：标题
    let title = match quote {
        Some(q) => format!(
            "报价汇总（{} {}，14 列口径）",
            or_dash(&q.equipment_tag),
            or_dash(&q.equipment_name)
        ),
        None => "报价汇总（未注入报价数据）".to_string(),
    };
    let title_row = sheet.push_row(vec![XlsxCell::title(title), XlsxCell::blank()]);
    sheet.merge_row(title_row, 0, COL_COUNT - 1);

    // 一、基础数据（与设备 BOM / 采购汇总联动：跨 Sheet 引用）
    let sec1 = sheet.push_row(vec![
        XlsxCell::section("一、基础数据（与设备 BOM / 采购汇总联动）"),
        XlsxCell::blank_styled(crate::xlsx_writer::STYLE_SECTION),
    ]);
    sheet.merge_row(sec1, 0, COL_COUNT - 1);
    let bom_ref = format!(
        "'设备 BOM'!{}{}",
        xlsx_col_letter(layout.bom_weight_col),
        layout.bom_kept_total_row
    );
    let proc_ref = format!(
        "'采购汇总'!{}{}",
        xlsx_col_letter(layout.procurement_weight_col),
        layout.procurement_included_row
    );
    let r_bom = sheet.push_row(vec![
        XlsxCell::text("整机净重(kg)（联动设备 BOM 总净重）"),
        XlsxCell::formula(bom_ref),
    ]);
    let r_proc = sheet.push_row(vec![
        XlsxCell::text("采购纳入净重合计(kg)（联动采购汇总）"),
        XlsxCell::formula(proc_ref),
    ]);
    sheet.push_row(vec![
        XlsxCell::text("净重口径核对（容差 0.01 kg）"),
        XlsxCell::formula(format!(
            "IF(ABS(B{r_bom}-B{r_proc})<0.01,\"一致\",\"偏差待查\")"
        )),
    ]);

    // 二、费用分项（分组小计 = 真实 SUM 公式）
    let sec2 = sheet.push_row(vec![
        XlsxCell::section("二、费用分项（元，14 列口径分组）"),
        XlsxCell::blank_styled(crate::xlsx_writer::STYLE_SECTION),
    ]);
    sheet.merge_row(sec2, 0, COL_COUNT - 1);
    let mat_first = push_fee(
        &mut sheet,
        "主材费（第 1 列）",
        cols.map(|c| c.col01_main_material),
    );
    push_fee(
        &mut sheet,
        "外购标准件及附件费（第 2 列）",
        cols.map(|c| c.col02_standard_parts),
    );
    push_fee(
        &mut sheet,
        "湖阳特种防腐内衬费（第 3 列）",
        cols.map(|c| c.col03_lining_cost),
    );
    let mat_last = push_fee(
        &mut sheet,
        "焊材与保护气费（第 4 列）",
        cols.map(|c| c.col04_welding_consumables),
    );
    let r_mat = sheet.push_row(subtotal_row("小计：材料费", mat_first, mat_last));

    let mach_first = push_fee(
        &mut sheet,
        "冷作与机加工费（第 5 列）",
        cols.map(|c| c.col05_cold_machining),
    );
    let mach_last = push_fee(
        &mut sheet,
        "焊接人工费（第 6 列）",
        cols.map(|c| c.col06_welding_labor),
    );
    let r_mach = sheet.push_row(subtotal_row("小计：加工费", mach_first, mach_last));

    let insp_first = push_fee(
        &mut sheet,
        "无损检测与检验试验费（第 7 列）",
        cols.map(|c| c.col07_ndt_inspection),
    );
    let insp_last = push_fee(
        &mut sheet,
        "焊后热处理 PWHT 费（第 8 列）",
        cols.map(|c| c.col08_pwht),
    );
    let r_insp = sheet.push_row(subtotal_row(
        "小计：检验检测与热处理",
        insp_first,
        insp_last,
    ));

    let paint_first = push_fee(
        &mut sheet,
        "表面处理与涂装费（第 9 列）",
        cols.map(|c| c.col09_surface_coating),
    );
    let paint_last = push_fee(
        &mut sheet,
        "包装与运输吊装费（第 10 列）",
        cols.map(|c| c.col10_packing_transport),
    );
    let r_paint = sheet.push_row(subtotal_row(
        "小计：油漆与包装运输",
        paint_first,
        paint_last,
    ));

    let dm_first = push_fee(
        &mut sheet,
        "设计、资料与监检费（第 11 列）",
        cols.map(|c| c.col11_design_mgmt),
    );
    let r_dm = sheet.push_row(subtotal_row("小计：设计资料与监检", dm_first, dm_first));

    // 三、汇总与税率（全部公式联动，锚点行仅作校验参照）
    let sec3 = sheet.push_row(vec![
        XlsxCell::section("三、汇总与税率（公式联动）"),
        XlsxCell::blank_styled(crate::xlsx_writer::STYLE_SECTION),
    ]);
    sheet.merge_row(sec3, 0, COL_COUNT - 1);
    match cols {
        Some(c) => {
            let r_cost = sheet.push_row(vec![
                XlsxCell::section("制造成本小计（不含税，第 12 列）"),
                XlsxCell::formula_bold(format!(
                    "SUM(B{r_mat},B{r_mach},B{r_insp},B{r_paint},B{r_dm})"
                )),
            ]);
            let r_cost_anchor = sheet.push_row(vec![
                XlsxCell::text("第 12 列锚点（校验参照）"),
                XlsxCell::num_bold(c.col12_total_cost),
            ]);
            sheet.push_row(vec![
                XlsxCell::text("成本小计核对（容差 0.01 元）"),
                XlsxCell::formula(format!(
                    "IF(ABS(B{r_cost}-B{r_cost_anchor})<0.01,\"核算一致\",\"偏差待查\")"
                )),
            ]);
            sheet.push_row(vec![
                XlsxCell::text("单吨制造成本（元/吨，联动设备 BOM 净重）"),
                XlsxCell::formula(format!(
                    "IF(B{r_bom}>0,ROUND(B{r_cost}/(B{r_bom}/1000),2),\"—\")"
                )),
            ]);
            let r_profit = sheet.push_row(vec![
                XlsxCell::text("预期利润（第 13 列）"),
                XlsxCell::num(c.col13_profit),
            ]);
            let r_ex_tax = sheet.push_row(vec![
                XlsxCell::section("不含税总报价（第 12 列 + 第 13 列）"),
                XlsxCell::formula_bold(format!("ROUND(B{r_cost}+B{r_profit},2)")),
            ]);
            let r_rate = sheet.push_row(vec![
                XlsxCell::text("增值税率（0.13 = 13%）"),
                XlsxCell::num(c.vat_rate),
            ]);
            sheet.push_row(vec![
                XlsxCell::text("增值税税额"),
                XlsxCell::formula(format!("ROUND(B{r_ex_tax}*B{r_rate},2)")),
            ]);
            let r_total = sheet.push_row(vec![
                XlsxCell::section("含税总报价（第 14 列）"),
                XlsxCell::formula_bold(format!("ROUND(B{r_ex_tax}*(1+B{r_rate}),2)")),
            ]);
            let r_total_anchor = sheet.push_row(vec![
                XlsxCell::text("第 14 列锚点（校验参照）"),
                XlsxCell::num_bold(c.col14_tax_inclusive_total),
            ]);
            sheet.push_row(vec![
                XlsxCell::text("含税总价核对（容差 0.01 元）"),
                XlsxCell::formula(format!(
                    "IF(ABS(B{r_total}-B{r_total_anchor})<0.01,\"核算一致\",\"偏差待查\")"
                )),
            ]);
        }
        None => {
            sheet.push_row(vec![
                XlsxCell::text("制造成本小计（不含税，第 12 列）"),
                XlsxCell::formula_bold(format!(
                    "SUM(B{r_mat},B{r_mach},B{r_insp},B{r_paint},B{r_dm})"
                )),
            ]);
            sheet.push_row(vec![
                XlsxCell::text("说明"),
                XlsxCell::text("未注入报价汇总数据：费用分项为「—」，基础数据联动与公式骨架仍有效"),
            ]);
        }
    }

    // 四、TBD 待核定提示
    let sec4 = sheet.push_row(vec![
        XlsxCell::section("四、TBD 待核定提示"),
        XlsxCell::blank_styled(crate::xlsx_writer::STYLE_SECTION),
    ]);
    sheet.merge_row(sec4, 0, COL_COUNT - 1);
    let tbd_note = match quote {
        None => "未提供报价数据，TBD 状态未知".to_string(),
        Some(q) if q.tbd_columns.is_empty() => "无 TBD 项".to_string(),
        Some(q) => {
            let cols_text = q
                .tbd_columns
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join("、");
            format!("待核定列：第 {cols_text} 列（须逐项询价后补齐）")
        }
    };
    sheet.push_row(vec![XlsxCell::text(tbd_note), XlsxCell::blank()]);

    Ok(QuoteSheetResult { sheet })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bom_workbook::ExcelQuoteColumns;

    fn layout() -> WorkbookLayout {
        WorkbookLayout {
            bom_kept_total_row: 8,
            bom_weight_col: 9,
            procurement_included_row: 6,
            procurement_weight_col: 7,
        }
    }

    #[test]
    fn quote_sheet_without_data_keeps_formula_skeleton() -> Result<(), ExportError> {
        let result = build(None, layout())?;
        assert_eq!(result.sheet.name(), "报价");
        assert!(result.sheet.row_count() > 10);
        Ok(())
    }

    #[test]
    fn quote_sheet_with_columns_builds_anchors() -> Result<(), ExportError> {
        let columns = ExcelQuoteColumns {
            col01_main_material: 1000.0,
            col12_total_cost: 1000.0,
            col13_profit: 100.0,
            vat_rate: 0.13,
            tax_excluded_total: 1100.0,
            vat_amount: 143.0,
            col14_tax_inclusive_total: 1243.0,
            ..ExcelQuoteColumns::default()
        };
        let q = ExcelQuoteSummary {
            equipment_tag: "V-1201".to_string(),
            equipment_name: "卧式储罐".to_string(),
            profile_name: "标准报价".to_string(),
            columns,
            tbd_columns: vec![2, 3],
        };
        let result = build(Some(&q), layout())?;
        assert!(result.sheet.row_count() > 16);
        Ok(())
    }
}
