//! Rev 变更单独立 `.xlsx` 工作簿导出（概览 + BOM 变更明细 + 焊缝/下料影响 + 报价变化）

use super::fields::fmt_num;
use super::{
    AffectedComponent, BomLineChange, ChangeKind, CuttingImpact, ParamChange, RevisionChangeReport,
    WeldChange,
};
use crate::dto::{ExportReport, ExportStats};
use crate::error::ExportError;
use crate::xlsx_writer::{
    STYLE_NUM_BOLD, STYLE_SECTION, XlsxCell, XlsxSheet, build_workbook_xlsx, xlsx_col_letter,
};
use std::path::Path;

/// 字段变更明细文本
fn field_changes_text(changes: &[super::FieldChange]) -> String {
    if changes.is_empty() {
        return "—".to_string();
    }
    changes
        .iter()
        .map(|fc| format!("{}: {} → {}", fc.field, fc.base, fc.target))
        .collect::<Vec<_>>()
        .join("；")
}

/// 行右侧补齐空单元格至指定列数
fn pad_cells(mut cells: Vec<XlsxCell>, col_count: usize) -> Vec<XlsxCell> {
    while cells.len() < col_count {
        cells.push(XlsxCell::blank());
    }
    cells
}

/// 追加全行合并标题
fn push_title_row(sheet: &mut XlsxSheet, title: &str, col_count: usize) {
    let row = sheet.push_row(pad_cells(vec![XlsxCell::title(title)], col_count));
    sheet.merge_row(row, 0, col_count - 1);
}

/// 追加全行合并分区标题
fn push_section_banner(sheet: &mut XlsxSheet, title: &str, col_count: usize) {
    let mut cells = Vec::with_capacity(col_count);
    cells.push(XlsxCell::section(title));
    for _ in 1..col_count {
        cells.push(XlsxCell::blank_styled(STYLE_SECTION));
    }
    let row = sheet.push_row(cells);
    sheet.merge_row(row, 0, col_count - 1);
}

/// `usize` 转 `f64`（计数类字段，远小于 `u32::MAX`）
fn count_to_f64(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// 概览工作表（2 列：项目 / 内容）
fn build_overview_sheet(report: &RevisionChangeReport) -> Result<XlsxSheet, ExportError> {
    let mut sheet = XlsxSheet::new("概览", vec![34.0, 28.0])?;
    push_title_row(&mut sheet, "设计变更对比单（Rev 变更单）", 2);

    let s = &report.bom_summary;
    let mut info = |label: &str, value: XlsxCell| {
        sheet.push_row(vec![XlsxCell::text(label), value]);
    };
    info(
        "设备",
        XlsxCell::text(format!(
            "{} {}",
            report.equipment_tag, report.equipment_name
        )),
    );
    info(
        "基准版次",
        XlsxCell::text(format!("{}（{}）", report.base_rev, report.base_timestamp)),
    );
    info(
        "目标版次",
        XlsxCell::text(format!(
            "{}（{}）",
            report.target_rev, report.target_timestamp
        )),
    );
    info("BOM 新增行数", XlsxCell::num(count_to_f64(s.added_count)));
    info("BOM 删除行数", XlsxCell::num(count_to_f64(s.removed_count)));
    info(
        "BOM 修改行数",
        XlsxCell::num(count_to_f64(s.modified_count)),
    );
    info(
        "BOM 未变化行数",
        XlsxCell::num(count_to_f64(s.unchanged_count)),
    );
    info(
        "受影响构件数",
        XlsxCell::num(count_to_f64(report.affected_components.len())),
    );
    info(
        "受影响焊缝数",
        XlsxCell::num(count_to_f64(report.weld_changes.len())),
    );
    info(
        "受影响下料单条目数",
        XlsxCell::num(count_to_f64(report.cutting_changes.len())),
    );
    info("基准总净重(kg)", XlsxCell::num(s.base_net_weight_kg));
    info("目标总净重(kg)", XlsxCell::num(s.target_net_weight_kg));
    info("总净重差(kg)", XlsxCell::num_bold(s.delta_net_weight_kg));
    info(
        "总投料重差(kg)",
        XlsxCell::num_bold(s.delta_blank_weight_kg),
    );

    if let Some(q) = &report.quote_changes {
        info("基准含税总报价(元)", XlsxCell::num(q.base_tax_included));
        info("目标含税总报价(元)", XlsxCell::num(q.target_tax_included));
        info("含税总报价差(元)", XlsxCell::num_bold(q.delta_tax_included));
        info("不含税总价差(元)", XlsxCell::num(q.delta_tax_excluded));
        let rate = q
            .change_rate_pct
            .map_or_else(|| "—".to_string(), |r| format!("{}%", fmt_num(r, 2)));
        info("含税总价变动率", XlsxCell::text(rate));
    } else {
        info("报价差异", XlsxCell::text("任一侧快照未含报价数据"));
    }

    push_section_banner(&mut sheet, "主参数变化", 2);
    if report.param_changes.is_empty() {
        sheet.push_row(vec![XlsxCell::text("（无）"), XlsxCell::blank()]);
    } else {
        for p in &report.param_changes {
            sheet.push_row(param_change_row(p));
        }
    }
    Ok(sheet)
}

/// 主参数变化行（参数 | 基准 → 目标）
fn param_change_row(p: &ParamChange) -> Vec<XlsxCell> {
    let base = p.base.as_deref().unwrap_or("—");
    let target = p.target.as_deref().unwrap_or("—");
    vec![
        XlsxCell::text(p.label.clone()),
        XlsxCell::text(format!("{base} → {target}")),
    ]
}

/// BOM 变更明细工作表（12 列，表尾含净重差/投料重差公式合计）
fn build_bom_sheet(report: &RevisionChangeReport) -> Result<XlsxSheet, ExportError> {
    const HEADERS: [&str; 12] = [
        "行 ID",
        "件号(基准)",
        "件号(目标)",
        "名称",
        "变更类别",
        "基准净重(kg)",
        "目标净重(kg)",
        "净重差(kg)",
        "投料重差(kg)",
        "基准投料(kg)",
        "目标投料(kg)",
        "字段变更明细",
    ];
    let widths = [
        10.0, 10.0, 10.0, 18.0, 10.0, 12.0, 12.0, 12.0, 12.0, 12.0, 12.0, 44.0,
    ];
    let mut sheet = XlsxSheet::new("BOM 变更明细", widths.to_vec())?;
    push_title_row(&mut sheet, "BOM 变更明细（按稳定行 ID 对齐）", 12);
    sheet.push_row(HEADERS.iter().map(|h| XlsxCell::section(*h)).collect());

    let first_data_row = sheet.row_count() + 1;
    for c in &report.bom_changes {
        sheet.push_row(bom_change_cells(c));
    }
    let last_data_row = sheet.row_count();
    if last_data_row >= first_data_row {
        let delta_col = xlsx_col_letter(7);
        let blank_delta_col = xlsx_col_letter(8);
        let mut cells = Vec::with_capacity(12);
        cells.push(XlsxCell::section("净重差 / 投料重差合计"));
        for _ in 1..7 {
            cells.push(XlsxCell::blank_styled(STYLE_SECTION));
        }
        cells.push(XlsxCell::formula_bold(format!(
            "SUM({delta_col}{first_data_row}:{delta_col}{last_data_row})"
        )));
        cells.push(XlsxCell::formula_bold(format!(
            "SUM({blank_delta_col}{first_data_row}:{blank_delta_col}{last_data_row})"
        )));
        for _ in 9..12 {
            cells.push(XlsxCell::blank_styled(STYLE_NUM_BOLD));
        }
        let sum_row = sheet.push_row(cells);
        sheet.merge_row(sum_row, 0, 6);
    }
    Ok(sheet)
}

/// 单条 BOM 变更明细行（12 列）
fn bom_change_cells(c: &BomLineChange) -> Vec<XlsxCell> {
    let item_base = c
        .item_no_base
        .map_or_else(|| XlsxCell::text("—"), |v| XlsxCell::num(f64::from(v)));
    let item_target = c
        .item_no_target
        .map_or_else(|| XlsxCell::text("—"), |v| XlsxCell::num(f64::from(v)));
    let base_w = c
        .base_total_weight_kg
        .map_or_else(|| XlsxCell::text("—"), XlsxCell::num);
    let target_w = c
        .target_total_weight_kg
        .map_or_else(|| XlsxCell::text("—"), XlsxCell::num);
    let base_blank = c
        .base_blank_weight_kg
        .map_or_else(|| XlsxCell::text("—"), XlsxCell::num);
    let target_blank = c
        .target_blank_weight_kg
        .map_or_else(|| XlsxCell::text("—"), XlsxCell::num);
    let kind_cell = match c.kind {
        ChangeKind::Added => XlsxCell::text("新增"),
        ChangeKind::Removed => XlsxCell::text("删除"),
        ChangeKind::Modified => XlsxCell::text("修改"),
        ChangeKind::Unchanged => XlsxCell::text("未变"),
    };
    vec![
        XlsxCell::text(format!("B-{:03}", c.line_id)),
        item_base,
        item_target,
        XlsxCell::text(c.name.clone()),
        kind_cell,
        base_w,
        target_w,
        XlsxCell::num(c.delta_net_weight_kg),
        XlsxCell::num(c.delta_blank_weight_kg),
        base_blank,
        target_blank,
        XlsxCell::text(field_changes_text(&c.field_changes)),
    ]
}

/// 焊缝与下料影响工作表（受影响构件 + 受影响焊缝 + 受影响下料单，6 列）
fn build_impact_sheet(report: &RevisionChangeReport) -> Result<XlsxSheet, ExportError> {
    let widths = [12.0, 18.0, 12.0, 24.0, 24.0, 14.0];
    let mut sheet = XlsxSheet::new("焊缝与下料影响", widths.to_vec())?;
    push_title_row(&mut sheet, "受影响构件、焊缝与下料单条目", 6);

    // 分区一：受影响构件
    push_section_banner(&mut sheet, "一、受影响构件", 6);
    sheet.push_row(component_header_row());
    if report.affected_components.is_empty() {
        let r = sheet.push_row(pad_cells(vec![XlsxCell::text("（无受影响构件）")], 6));
        sheet.merge_row(r, 0, 5);
    } else {
        for comp in &report.affected_components {
            sheet.push_row(component_cells(comp));
        }
    }

    // 分区二：受影响焊缝
    push_section_banner(&mut sheet, "二、受影响焊缝", 6);
    sheet.push_row(weld_header_row());
    if report.weld_changes.is_empty() {
        let r = sheet.push_row(pad_cells(vec![XlsxCell::text("（无受影响焊缝）")], 6));
        sheet.merge_row(r, 0, 5);
    } else {
        for w in &report.weld_changes {
            let r = sheet.push_row(weld_change_cells(w));
            sheet.merge_row(r, 2, 5);
        }
    }

    // 分区三：受影响下料单
    push_section_banner(&mut sheet, "三、受影响下料单条目", 6);
    sheet.push_row(cutting_header_row());
    if report.cutting_changes.is_empty() {
        let r = sheet.push_row(pad_cells(vec![XlsxCell::text("（无受影响下料单条目）")], 6));
        sheet.merge_row(r, 0, 5);
    } else {
        let first_cut = sheet.row_count() + 1;
        for c in &report.cutting_changes {
            sheet.push_row(cutting_change_cells(c));
        }
        let last_cut = sheet.row_count();
        let sum_row = sheet.push_row(vec![
            XlsxCell::section("受影响下料投料重差合计(kg)"),
            XlsxCell::blank_styled(STYLE_SECTION),
            XlsxCell::blank_styled(STYLE_SECTION),
            XlsxCell::blank_styled(STYLE_SECTION),
            XlsxCell::blank_styled(STYLE_SECTION),
            XlsxCell::formula_bold(format!("SUM(F{first_cut}:F{last_cut})")),
        ]);
        sheet.merge_row(sum_row, 0, 4);
    }
    Ok(sheet)
}

/// 受影响构件表头（6 列）
fn component_header_row() -> Vec<XlsxCell> {
    vec![
        XlsxCell::section("节点 ID"),
        XlsxCell::section("构件名称"),
        XlsxCell::section("变更类别"),
        XlsxCell::section("关联变更行 ID"),
        XlsxCell::section("净重差(kg)"),
        XlsxCell::section("备注"),
    ]
}

/// 单条受影响构件行（6 列）
fn component_cells(comp: &AffectedComponent) -> Vec<XlsxCell> {
    let ids = comp
        .changed_line_ids
        .iter()
        .map(|id| format!("B-{id:03}"))
        .collect::<Vec<_>>()
        .join(", ");
    vec![
        XlsxCell::text(format!("N-{}", comp.node_id)),
        XlsxCell::text(comp.name.clone()),
        XlsxCell::text(comp.kind.label()),
        XlsxCell::text(ids),
        XlsxCell::num(comp.delta_net_weight_kg),
        XlsxCell::text("—"),
    ]
}

/// 焊缝分区表头（6 列）
fn weld_header_row() -> Vec<XlsxCell> {
    pad_cells(
        vec![
            XlsxCell::section("焊缝编号"),
            XlsxCell::section("变更类别"),
            XlsxCell::section("字段变更明细"),
        ],
        6,
    )
}

/// 单条焊缝变更行（6 列）
fn weld_change_cells(w: &WeldChange) -> Vec<XlsxCell> {
    pad_cells(
        vec![
            XlsxCell::text(w.seam_code.clone()),
            XlsxCell::text(w.kind.label()),
            XlsxCell::text(field_changes_text(&w.field_changes)),
        ],
        6,
    )
}

/// 下料分区表头（6 列）
fn cutting_header_row() -> Vec<XlsxCell> {
    vec![
        XlsxCell::section("行 ID"),
        XlsxCell::section("名称"),
        XlsxCell::section("变更类别"),
        XlsxCell::section("基准下料尺寸"),
        XlsxCell::section("目标下料尺寸"),
        XlsxCell::section("投料重差(kg)"),
    ]
}

/// 单条下料影响行（6 列）
fn cutting_change_cells(c: &CuttingImpact) -> Vec<XlsxCell> {
    vec![
        XlsxCell::text(format!("B-{:03}", c.line_id)),
        XlsxCell::text(c.name.clone()),
        XlsxCell::text(c.kind.label()),
        XlsxCell::text(c.base_cutting_size.clone()),
        XlsxCell::text(c.target_cutting_size.clone()),
        XlsxCell::num(c.delta_blank_weight_kg),
    ]
}

/// 报价变化工作表（4 列，全部变化额与成本小计均使用真实 Excel 公式）
fn build_quote_sheet(report: &RevisionChangeReport) -> Result<XlsxSheet, ExportError> {
    let widths = [32.0, 16.0, 16.0, 16.0];
    let mut sheet = XlsxSheet::new("报价变化", widths.to_vec())?;
    push_title_row(&mut sheet, "报价变化（14 列口径）", 4);
    sheet.push_row(
        ["费用项", "基准(元)", "目标(元)", "变化(元)"]
            .iter()
            .map(|h| XlsxCell::section(*h))
            .collect(),
    );
    let Some(q) = &report.quote_changes else {
        let r = sheet.push_row(pad_cells(
            vec![XlsxCell::text("任一侧方案快照未包含报价数据，跳过报价差异")],
            4,
        ));
        sheet.merge_row(r, 0, 3);
        return Ok(sheet);
    };

    // 前 11 列：真实成本分项（每行变化列使用 C{r}-B{r} 公式）
    let cost_items = q.items.get(..11).unwrap_or(&q.items);
    let first_cost_row = sheet.row_count() + 1;
    for item in cost_items {
        let r = sheet.row_count() + 1;
        sheet.push_row(vec![
            XlsxCell::text(item.label.clone()),
            XlsxCell::num(item.base),
            XlsxCell::num(item.target),
            XlsxCell::formula(format!("ROUND(C{r}-B{r},2)")),
        ]);
    }
    let last_cost_row = sheet.row_count();

    // 第 12 列：制造成本小计（不含税，真实 SUM 公式）
    if last_cost_row >= first_cost_row {
        let r_cost = sheet.row_count() + 1;
        sheet.push_row(vec![
            XlsxCell::section("第 12 列 制造成本小计（不含税）"),
            XlsxCell::formula_bold(format!("SUM(B{first_cost_row}:B{last_cost_row})")),
            XlsxCell::formula_bold(format!("SUM(C{first_cost_row}:C{last_cost_row})")),
            XlsxCell::formula_bold(format!("ROUND(C{r_cost}-B{r_cost},2)")),
        ]);
    }

    // 后续汇总项（第 13 列利润、不含税总报价、增值税、第 14 列含税总报价）
    let summary_items = q.items.get(12..).unwrap_or(&[]);
    let mut tax_included_row = None;
    for item in summary_items {
        let r = sheet.row_count() + 1;
        let is_total = item.label.contains("含税总报价");
        if is_total {
            tax_included_row = Some(r);
            sheet.push_row(vec![
                XlsxCell::section(item.label.clone()),
                XlsxCell::num_bold(item.base),
                XlsxCell::num_bold(item.target),
                XlsxCell::formula_bold(format!("ROUND(C{r}-B{r},2)")),
            ]);
        } else {
            sheet.push_row(vec![
                XlsxCell::text(item.label.clone()),
                XlsxCell::num(item.base),
                XlsxCell::num(item.target),
                XlsxCell::formula(format!("ROUND(C{r}-B{r},2)")),
            ]);
        }
    }

    // 含税总价变动率（真实公式）
    let rate_cell = if let Some(r_tot) = tax_included_row {
        XlsxCell::formula_bold(format!(
            "IF(ABS(B{r_tot})>0.000001,ROUND((C{r_tot}-B{r_tot})/B{r_tot}*100,2),\"—\")"
        ))
    } else {
        XlsxCell::text("—")
    };
    sheet.push_row(vec![
        XlsxCell::section("含税总价变动率(%)"),
        XlsxCell::blank_styled(STYLE_SECTION),
        XlsxCell::blank_styled(STYLE_SECTION),
        rate_cell,
    ]);
    Ok(sheet)
}

/// 生成设计变更对比单 `.xlsx` 字节流（4 工作表）
///
/// # Errors
/// 工作表名非法、数值含非有限浮点或 OOXML 打包失败时返回 [`ExportError`]。
pub fn export_rev_diff_xlsx_to_bytes(
    report: &RevisionChangeReport,
) -> Result<(Vec<u8>, ExportStats), ExportError> {
    let sheets = vec![
        build_overview_sheet(report)?,
        build_bom_sheet(report)?,
        build_impact_sheet(report)?,
        build_quote_sheet(report)?,
    ];
    let title = format!(
        "设计变更对比单 {} {}→{}",
        report.equipment_tag, report.base_rev, report.target_rev
    );
    let bytes = build_workbook_xlsx(&sheets, &title)?;
    let entity_count =
        report.bom_changes.len() + report.weld_changes.len() + report.cutting_changes.len();
    let byte_len = bytes.len();
    Ok((
        bytes,
        ExportStats {
            byte_len,
            entity_count,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
    ))
}

/// 写出设计变更对比单 Excel 文件
///
/// # Errors
/// 生成或写入失败时返回 [`ExportError`]。
pub fn export_rev_diff_xlsx_to_file(
    path: impl AsRef<Path>,
    report: &RevisionChangeReport,
) -> Result<ExportReport, ExportError> {
    let path = path.as_ref();
    let (bytes, stats) = export_rev_diff_xlsx_to_bytes(report)?;
    std::fs::write(path, &bytes)
        .map_err(|e| ExportError::Io(format!("Rev 变更单 XLSX 写入失败: {e}")))?;
    Ok(ExportReport {
        format: "设计变更对比单（Rev 变更单）XLSX".to_string(),
        output_path: Some(path.to_string_lossy().to_string()),
        stats,
        warnings: Vec::new(),
    })
}
