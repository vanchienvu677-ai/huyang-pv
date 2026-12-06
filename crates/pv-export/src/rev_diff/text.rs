//! Rev 变更单结构化文本导出（Markdown / CSV）

use super::fields::fmt_num;
use super::{
    AffectedComponent, BomLineChange, ChangeKind, CuttingImpact, ParamChange, QuoteItemChange,
    RevisionChangeReport, WeldChange,
};

/// 数值正负号前缀（正数加 `+`）
fn signed(v: f64, decimals: usize) -> String {
    if v >= 0.0 {
        format!("+{}", fmt_num(v, decimals))
    } else {
        fmt_num(v, decimals)
    }
}

/// 变动率文本（`None` → `—`）
fn rate_text(rate: Option<f64>) -> String {
    rate.map_or_else(|| "—".to_string(), |r| format!("{}%", signed(r, 2)))
}

/// 字段变更明细文本（`字段: 基准 → 目标；…`）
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

/// 单条 BOM 变更行的 Markdown 表格行
fn bom_row_md(c: &BomLineChange) -> String {
    let item_base = c
        .item_no_base
        .map_or_else(|| "—".to_string(), |v| v.to_string());
    let item_target = c
        .item_no_target
        .map_or_else(|| "—".to_string(), |v| v.to_string());
    format!(
        "| B-{:03} | {} | {} | {} | {} | {} | {} |",
        c.line_id,
        item_base,
        item_target,
        c.name,
        c.kind.label(),
        signed(c.delta_net_weight_kg, 3),
        field_changes_text(&c.field_changes),
    )
}

/// 按类别分组的 BOM 变更 Markdown 小节
fn bom_section_md(report: &RevisionChangeReport) -> String {
    if report.bom_changes.is_empty() {
        return "（无 BOM 行）\n".to_string();
    }
    let header = "| 行 ID | 件号(基准) | 件号(目标) | 名称 | 变更 | 净重差(kg) | 字段变更 |\n| --- | --- | --- | --- | --- | --- | --- |\n";
    let mut out = String::new();
    for (kind, subtitle) in [
        (ChangeKind::Added, "### 3.1 新增行\n"),
        (ChangeKind::Removed, "### 3.2 删除行\n"),
        (ChangeKind::Modified, "### 3.3 修改行（字段级）\n"),
        (ChangeKind::Unchanged, "### 3.4 未变化行\n"),
    ] {
        let rows: Vec<&BomLineChange> = report
            .bom_changes
            .iter()
            .filter(|c| c.kind == kind)
            .collect();
        if rows.is_empty() {
            continue;
        }
        out.push_str(subtitle);
        out.push_str(header);
        for c in rows {
            out.push_str(&bom_row_md(c));
            out.push('\n');
        }
        out.push('\n');
    }
    out
}

/// 主参数变化 Markdown 表
fn params_md(changes: &[ParamChange]) -> String {
    if changes.is_empty() {
        return "（无主参数变化）\n".to_string();
    }
    let mut out = String::from("| 参数 | 基准 | 目标 |\n| --- | --- | --- |\n");
    for p in changes {
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            p.label,
            p.base.as_deref().unwrap_or("—"),
            p.target.as_deref().unwrap_or("—")
        ));
    }
    out
}

/// 受影响构件 Markdown 表
fn affected_components_md(components: &[AffectedComponent]) -> String {
    if components.is_empty() {
        return "（无受影响构件）\n".to_string();
    }
    let mut out = String::from(
        "| 节点 ID | 构件名称 | 变更类别 | 关联行 ID | 净重差(kg) |\n| --- | --- | --- | --- | --- |\n",
    );
    for comp in components {
        let ids = comp
            .changed_line_ids
            .iter()
            .map(|id| format!("B-{id:03}"))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!(
            "| N-{} | {} | {} | {} | {} |\n",
            comp.node_id,
            comp.name,
            comp.kind.label(),
            ids,
            signed(comp.delta_net_weight_kg, 3),
        ));
    }
    out
}

/// 焊缝影响 Markdown 表
fn welds_md(changes: &[WeldChange]) -> String {
    if changes.is_empty() {
        return "（无受影响焊缝）\n".to_string();
    }
    let mut out = String::from("| 焊缝编号 | 变更 | 字段明细 |\n| --- | --- | --- |\n");
    for w in changes {
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            w.seam_code,
            w.kind.label(),
            field_changes_text(&w.field_changes),
        ));
    }
    out
}

/// 下料单影响 Markdown 表
fn cutting_md(changes: &[CuttingImpact]) -> String {
    if changes.is_empty() {
        return "（无受影响下料单条目）\n".to_string();
    }
    let mut out = String::from(
        "| 行 ID | 名称 | 变更 | 基准下料尺寸 | 目标下料尺寸 | 投料重差(kg) |\n| --- | --- | --- | --- | --- | --- |\n",
    );
    for c in changes {
        out.push_str(&format!(
            "| B-{:03} | {} | {} | {} | {} | {} |\n",
            c.line_id,
            c.name,
            c.kind.label(),
            c.base_cutting_size,
            c.target_cutting_size,
            signed(c.delta_blank_weight_kg, 3),
        ));
    }
    out
}

/// 报价变化 Markdown 表
fn quote_md(report: &RevisionChangeReport) -> String {
    let Some(q) = &report.quote_changes else {
        return "（任一侧方案快照未包含报价数据，跳过报价差异）\n".to_string();
    };
    let mut out =
        String::from("| 费用项 | 基准(元) | 目标(元) | 变化(元) |\n| --- | --- | --- | --- |\n");
    for item in &q.items {
        out.push_str(&quote_item_row(item));
    }
    out.push_str(&format!(
        "\n- 含税总报价：{} → {}（{}，{}）\n",
        fmt_num(q.base_tax_included, 2),
        fmt_num(q.target_tax_included, 2),
        signed(q.delta_tax_included, 2),
        rate_text(q.change_rate_pct),
    ));
    out.push_str(&format!(
        "- 不含税总价差：{} 元\n",
        signed(q.delta_tax_excluded, 2)
    ));
    out
}

/// 单条报价变化表格行
fn quote_item_row(item: &QuoteItemChange) -> String {
    format!(
        "| {} | {} | {} | {} |\n",
        item.label,
        fmt_num(item.base, 2),
        fmt_num(item.target, 2),
        signed(item.delta, 2),
    )
}

/// 生成结构化 Markdown 设计变更对比单（Rev 变更单）
#[must_use]
pub fn rev_diff_report_markdown(report: &RevisionChangeReport) -> String {
    let s = &report.bom_summary;
    let mut out = String::new();
    out.push_str("# 设计变更对比单（Rev 变更单）\n\n");
    out.push_str(&format!(
        "- 设备：{} {}\n- 基准版次：{}（{}）\n- 目标版次：{}（{}）\n\n",
        report.equipment_tag,
        report.equipment_name,
        report.base_rev,
        report.base_timestamp,
        report.target_rev,
        report.target_timestamp,
    ));

    out.push_str("## 一、变更概览\n\n");
    out.push_str(&format!(
        "- BOM 变更：新增 {} 行 / 删除 {} 行 / 修改 {} 行 / 未变 {} 行\n",
        s.added_count, s.removed_count, s.modified_count, s.unchanged_count
    ));
    out.push_str(&format!(
        "- 总净重差：{} kg（基准 {} kg → 目标 {} kg）\n",
        signed(s.delta_net_weight_kg, 3),
        fmt_num(s.base_net_weight_kg, 3),
        fmt_num(s.target_net_weight_kg, 3),
    ));
    out.push_str(&format!(
        "- 总投料重差：{} kg\n",
        signed(s.delta_blank_weight_kg, 3)
    ));
    if let Some(q) = &report.quote_changes {
        out.push_str(&format!(
            "- 含税总报价差：{} 元（{}，基准 {} 元 → 目标 {} 元）\n",
            signed(q.delta_tax_included, 2),
            rate_text(q.change_rate_pct),
            fmt_num(q.base_tax_included, 2),
            fmt_num(q.target_tax_included, 2),
        ));
    }
    out.push('\n');

    out.push_str("## 二、主参数与受影响构件\n\n");
    out.push_str("### 2.1 主参数变化\n\n");
    out.push_str(&params_md(&report.param_changes));
    out.push('\n');
    out.push_str("### 2.2 受影响构件\n\n");
    out.push_str(&affected_components_md(&report.affected_components));
    out.push('\n');

    out.push_str("## 三、BOM 变更明细\n\n");
    out.push_str(&bom_section_md(report));

    out.push_str("## 四、受影响焊缝\n\n");
    out.push_str(&welds_md(&report.weld_changes));
    out.push('\n');

    out.push_str("## 五、受影响下料单\n\n");
    out.push_str(&cutting_md(&report.cutting_changes));
    out.push('\n');

    out.push_str("## 六、报价变化\n\n");
    out.push_str(&quote_md(report));
    out
}

/// CSV 字段转义（含逗号/引号/换行时加双引号包裹）
fn csv_field(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// 生成 BOM 变更明细 CSV（结构化变更单文本，可直接贴入表格工具）
#[must_use]
pub fn rev_diff_report_csv(report: &RevisionChangeReport) -> String {
    let mut out = String::from(
        "行ID,件号(基准),件号(目标),名称,变更类别,基准净重(kg),目标净重(kg),净重差(kg),投料重差(kg),字段变更明细\n",
    );
    for c in &report.bom_changes {
        let item_base = c
            .item_no_base
            .map_or_else(|| "—".to_string(), |v| v.to_string());
        let item_target = c
            .item_no_target
            .map_or_else(|| "—".to_string(), |v| v.to_string());
        let base_w = c
            .base_total_weight_kg
            .map_or_else(|| "—".to_string(), |v| fmt_num(v, 3));
        let target_w = c
            .target_total_weight_kg
            .map_or_else(|| "—".to_string(), |v| fmt_num(v, 3));
        let fields = field_changes_text(&c.field_changes);
        let row = format!(
            "{},{},{},{},{},{},{},{},{},{}\n",
            csv_field(&format!("B-{:03}", c.line_id)),
            csv_field(&item_base),
            csv_field(&item_target),
            csv_field(&c.name),
            csv_field(c.kind.label()),
            base_w,
            target_w,
            fmt_num(c.delta_net_weight_kg, 3),
            fmt_num(c.delta_blank_weight_kg, 3),
            csv_field(&fields),
        );
        out.push_str(&row);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{DesignRevisionSnapshot, diff_revisions};
    use super::{rev_diff_report_csv, rev_diff_report_markdown};
    use crate::bom_workbook::{ExcelBomLine, ExcelProcurementSource, ExcelStandardMark};

    fn line(line_id: u64, item_no: u32, weight: f64, material: &str) -> ExcelBomLine {
        ExcelBomLine {
            line_id,
            item_no,
            node_id: line_id,
            standard_or_drawing: String::new(),
            name: format!("零件{item_no}"),
            spec: format!("Φ1200×{weight}"),
            cutting_size: format!("3204×3000×{weight}"),
            material: material.to_string(),
            quantity: 1,
            spare_quantity: 0,
            unit_weight_kg: weight,
            total_weight_kg: weight,
            blank_weight_kg: Some(weight * 1.08),
            net_length_m: None,
            inner_area_m2: 0.0,
            outer_area_m2: 0.0,
            internal_volume_m3: 0.0,
            bolt_count: None,
            process_route: String::new(),
            remarks: String::new(),
            section: String::new(),
            category_label: String::new(),
            is_nozzle_part: false,
            nozzle_tag: None,
            procurement_source: ExcelProcurementSource::ShopMade,
            standard_mark: ExcelStandardMark::Exact,
            is_temporary_tooling: false,
        }
    }

    #[test]
    fn markdown_and_csv_contain_rev_headers_and_changes() {
        let base = DesignRevisionSnapshot {
            rev: "Rev 0".to_string(),
            equipment_tag: "V-1".to_string(),
            equipment_name: "卧式储罐".to_string(),
            bom_lines: vec![line(1, 1, 100.0, "Q345R")],
            ..DesignRevisionSnapshot::default()
        };
        let target = DesignRevisionSnapshot {
            rev: "Rev A".to_string(),
            equipment_tag: "V-1".to_string(),
            equipment_name: "卧式储罐".to_string(),
            bom_lines: vec![line(1, 1, 120.0, "Q345R"), line(2, 2, 30.0, "20#")],
            ..DesignRevisionSnapshot::default()
        };
        let report = diff_revisions(&base, &target);
        let md = rev_diff_report_markdown(&report);
        assert!(md.contains("# 设计变更对比单（Rev 变更单）"));
        assert!(md.contains("Rev 0"));
        assert!(md.contains("Rev A"));
        assert!(md.contains("新增 1 行"));
        assert!(md.contains("B-001"));
        assert!(md.contains("B-002"));
        let csv = rev_diff_report_csv(&report);
        assert!(csv.contains("行ID,件号(基准),件号(目标),名称,变更类别"));
        assert!(csv.contains("B-001"));
    }
}
