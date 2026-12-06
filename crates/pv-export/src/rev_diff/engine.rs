//! Rev 设计变更对比核心算法（三端差异计算引擎）

use super::fields::{diff_bom_fields, diff_weld_fields};
use super::types::{
    AffectedComponent, BomChangeSummary, BomLineChange, ChangeKind, CuttingImpact,
    DesignRevisionSnapshot, FieldChange, ParamChange, QuoteChangeReport, QuoteItemChange, RevParam,
    RevisionChangeReport, WeldChange,
};
use crate::bom_workbook::{ExcelBomLine, ExcelQuoteColumns};
use crate::dxf::ShellWeldSeamEntry;
use std::collections::BTreeMap;

/// BOM 行配对结果
struct BomPair {
    base_idx: usize,
    target_idx: usize,
}

/// 按 `BomLineId` 精确对齐 + `NodeId` 兜底对齐（行 ID 重建但节点不变的场景）
///
/// 第二轮兜底拆为两步：先匹配 `node_id` 与 `name` 同值（防止同一管口的接管/法兰/垫片错配），
/// 再匹配同 `node_id` 的剩余未配行。
fn align_bom_lines(
    base: &[ExcelBomLine],
    target: &[ExcelBomLine],
) -> (Vec<BomPair>, Vec<usize>, Vec<usize>) {
    let mut by_line_id: BTreeMap<u64, usize> = BTreeMap::new();
    for (ti, tl) in target.iter().enumerate() {
        by_line_id.entry(tl.line_id).or_insert(ti);
    }
    let mut base_matched = vec![false; base.len()];
    let mut target_matched = vec![false; target.len()];
    let mut pairs = Vec::new();

    // 第一轮：稳定行 ID 精确命中
    for (bi, bl) in base.iter().enumerate() {
        if let Some(&ti) = by_line_id.get(&bl.line_id)
            && !target_matched[ti]
        {
            pairs.push(BomPair {
                base_idx: bi,
                target_idx: ti,
            });
            base_matched[bi] = true;
            target_matched[ti] = true;
        }
    }
    // 第二轮 a：非零 NodeId + 名称一致优先配对
    for (bi, bl) in base.iter().enumerate() {
        if base_matched[bi] || bl.node_id == 0 {
            continue;
        }
        for (ti, tl) in target.iter().enumerate() {
            if !target_matched[ti] && tl.node_id == bl.node_id && tl.name.trim() == bl.name.trim() {
                pairs.push(BomPair {
                    base_idx: bi,
                    target_idx: ti,
                });
                base_matched[bi] = true;
                target_matched[ti] = true;
                break;
            }
        }
    }
    // 第二轮 b：非零 NodeId 兜底配对（覆盖同节点改名场景）
    for (bi, bl) in base.iter().enumerate() {
        if base_matched[bi] || bl.node_id == 0 {
            continue;
        }
        for (ti, tl) in target.iter().enumerate() {
            if !target_matched[ti] && tl.node_id == bl.node_id {
                pairs.push(BomPair {
                    base_idx: bi,
                    target_idx: ti,
                });
                base_matched[bi] = true;
                target_matched[ti] = true;
                break;
            }
        }
    }
    let removed: Vec<usize> = (0..base.len()).filter(|&i| !base_matched[i]).collect();
    let added: Vec<usize> = (0..target.len()).filter(|&i| !target_matched[i]).collect();
    (pairs, removed, added)
}

/// 单行变更构造（通过基准/目标可选引用封装，避免多参数膨胀）
fn build_line_change(
    kind: ChangeKind,
    base: Option<&ExcelBomLine>,
    target: Option<&ExcelBomLine>,
    field_changes: Vec<FieldChange>,
) -> BomLineChange {
    let line_id = base
        .map(|l| l.line_id)
        .or_else(|| target.map(|l| l.line_id))
        .unwrap_or(0);
    let node_id = base
        .map(|l| l.node_id)
        .or_else(|| target.map(|l| l.node_id))
        .unwrap_or(0);
    let name = target
        .map(|l| l.name.as_str())
        .or_else(|| base.map(|l| l.name.as_str()))
        .unwrap_or("")
        .to_string();
    let base_w = base.map(|l| l.total_weight_kg);
    let target_w = target.map(|l| l.total_weight_kg);
    let base_b = base.and_then(|l| l.blank_weight_kg);
    let target_b = target.and_then(|l| l.blank_weight_kg);
    BomLineChange {
        line_id,
        node_id,
        kind,
        item_no_base: base.map(|l| l.item_no),
        item_no_target: target.map(|l| l.item_no),
        name,
        field_changes,
        base_total_weight_kg: base_w,
        target_total_weight_kg: target_w,
        delta_net_weight_kg: target_w.unwrap_or(0.0) - base_w.unwrap_or(0.0),
        base_blank_weight_kg: base_b,
        target_blank_weight_kg: target_b,
        delta_blank_weight_kg: target_b.unwrap_or(0.0) - base_b.unwrap_or(0.0),
    }
}

/// 变更类别排序权重（新增 → 删除 → 修改 → 未变）
fn kind_rank(kind: ChangeKind) -> u8 {
    match kind {
        ChangeKind::Added => 0,
        ChangeKind::Removed => 1,
        ChangeKind::Modified => 2,
        ChangeKind::Unchanged => 3,
    }
}

/// 主参数差异（基准参数序 + 目标独有参数尾插）
fn diff_params(base: &[RevParam], target: &[RevParam]) -> Vec<ParamChange> {
    let mut target_map: BTreeMap<&str, &RevParam> = BTreeMap::new();
    for p in target {
        target_map.entry(p.label.as_str()).or_insert(p);
    }
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for p in base {
        let hit = target_map.get(p.label.as_str());
        if let Some(t) = hit {
            if p.value.trim() != t.value.trim() {
                out.push(ParamChange {
                    label: p.label.clone(),
                    base: Some(p.value.clone()),
                    target: Some(t.value.clone()),
                });
            }
        } else {
            out.push(ParamChange {
                label: p.label.clone(),
                base: Some(p.value.clone()),
                target: None,
            });
        }
        seen.push(p.label.as_str());
    }
    for p in target {
        if !seen.contains(&p.label.as_str()) {
            out.push(ParamChange {
                label: p.label.clone(),
                base: None,
                target: Some(p.value.clone()),
            });
        }
    }
    out
}

/// 报价差异（两侧均有报价时计算 14 列 + 总价口径）
fn diff_quote(base: &ExcelQuoteColumns, target: &ExcelQuoteColumns) -> QuoteChangeReport {
    let mut items = Vec::new();
    let mut push_item = |label: &str, b: f64, t: f64| {
        items.push(QuoteItemChange {
            label: label.to_string(),
            base: b,
            target: t,
            delta: t - b,
        });
    };
    push_item(
        "第 1 列 主材费",
        base.col01_main_material,
        target.col01_main_material,
    );
    push_item(
        "第 2 列 外购标准件及附件费",
        base.col02_standard_parts,
        target.col02_standard_parts,
    );
    push_item(
        "第 3 列 特种防腐内衬费",
        base.col03_lining_cost,
        target.col03_lining_cost,
    );
    push_item(
        "第 4 列 焊材与保护气费",
        base.col04_welding_consumables,
        target.col04_welding_consumables,
    );
    push_item(
        "第 5 列 冷作与机加工费",
        base.col05_cold_machining,
        target.col05_cold_machining,
    );
    push_item(
        "第 6 列 焊接人工费",
        base.col06_welding_labor,
        target.col06_welding_labor,
    );
    push_item(
        "第 7 列 无损检测与检验试验费",
        base.col07_ndt_inspection,
        target.col07_ndt_inspection,
    );
    push_item("第 8 列 焊后热处理费", base.col08_pwht, target.col08_pwht);
    push_item(
        "第 9 列 表面处理与涂装费",
        base.col09_surface_coating,
        target.col09_surface_coating,
    );
    push_item(
        "第 10 列 包装与运输吊装费",
        base.col10_packing_transport,
        target.col10_packing_transport,
    );
    push_item(
        "第 11 列 设计、监检与管理费",
        base.col11_design_mgmt,
        target.col11_design_mgmt,
    );
    push_item(
        "第 12 列 制造成本小计（不含税）",
        base.col12_total_cost,
        target.col12_total_cost,
    );
    push_item("第 13 列 预期利润", base.col13_profit, target.col13_profit);
    push_item(
        "不含税总报价",
        base.tax_excluded_total,
        target.tax_excluded_total,
    );
    push_item("增值税税额", base.vat_amount, target.vat_amount);
    push_item(
        "第 14 列 含税总报价",
        base.col14_tax_inclusive_total,
        target.col14_tax_inclusive_total,
    );
    let base_tax = base.col14_tax_inclusive_total;
    let target_tax = target.col14_tax_inclusive_total;
    let change_rate_pct = if base_tax.abs() < 1e-9 {
        None
    } else {
        Some((target_tax - base_tax) / base_tax * 100.0)
    };
    QuoteChangeReport {
        items,
        base_tax_included: base_tax,
        target_tax_included: target_tax,
        delta_tax_included: target_tax - base_tax,
        delta_tax_excluded: target.tax_excluded_total - base.tax_excluded_total,
        change_rate_pct,
    }
}

/// 下料单影响判定：下料尺寸 / 投料重 / 数量 / 净长 / 净重 / 材质任一变化即受影响
fn cutting_relevant(kind: ChangeKind, fields: &[FieldChange]) -> bool {
    let field_hit = fields.iter().any(|fc| {
        matches!(
            fc.field.as_str(),
            "下料尺寸" | "投料重(kg)" | "数量" | "净长(m)" | "净重(kg)" | "材质"
        )
    });
    match kind {
        ChangeKind::Unchanged => false,
        ChangeKind::Modified => field_hit,
        ChangeKind::Added | ChangeKind::Removed => true,
    }
}

/// 下料尺寸展示（空串 → `—`）
fn dash_if_empty(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        "—".to_string()
    } else {
        t.to_string()
    }
}

/// 按 `NodeId` 聚合发生变更的受影响构件列表
fn collect_affected_components(changes: &[BomLineChange]) -> Vec<AffectedComponent> {
    let mut grouped: BTreeMap<u64, Vec<&BomLineChange>> = BTreeMap::new();
    for c in changes {
        if c.kind != ChangeKind::Unchanged {
            let key = if c.node_id != 0 { c.node_id } else { c.line_id };
            grouped.entry(key).or_default().push(c);
        }
    }
    let mut out: Vec<AffectedComponent> = grouped
        .into_iter()
        .map(|(node_id, rows)| {
            let all_added = rows.iter().all(|r| r.kind == ChangeKind::Added);
            let all_removed = rows.iter().all(|r| r.kind == ChangeKind::Removed);
            let kind = if all_added {
                ChangeKind::Added
            } else if all_removed {
                ChangeKind::Removed
            } else {
                ChangeKind::Modified
            };
            let name = rows.first().map(|r| r.name.clone()).unwrap_or_default();
            let changed_line_ids = rows.iter().map(|r| r.line_id).collect();
            let delta_net_weight_kg = rows.iter().map(|r| r.delta_net_weight_kg).sum();
            AffectedComponent {
                node_id,
                name,
                kind,
                changed_line_ids,
                delta_net_weight_kg,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        kind_rank(a.kind)
            .cmp(&kind_rank(b.kind))
            .then(a.node_id.cmp(&b.node_id))
    });
    out
}

/// 焊缝差异对比（按 `seam_code` 对齐）
fn diff_welds(base: &[ShellWeldSeamEntry], target: &[ShellWeldSeamEntry]) -> Vec<WeldChange> {
    let mut weld_by_code: BTreeMap<&str, &ShellWeldSeamEntry> = BTreeMap::new();
    for w in target {
        weld_by_code.entry(w.seam_code.as_str()).or_insert(w);
    }
    let mut weld_changes = Vec::new();
    let mut weld_seen: Vec<&str> = Vec::new();
    for w in base {
        weld_seen.push(w.seam_code.as_str());
        if let Some(t) = weld_by_code.get(w.seam_code.as_str()) {
            let fields = diff_weld_fields(w, t);
            if !fields.is_empty() {
                weld_changes.push(WeldChange {
                    seam_code: w.seam_code.clone(),
                    kind: ChangeKind::Modified,
                    field_changes: fields,
                });
            }
        } else {
            weld_changes.push(WeldChange {
                seam_code: w.seam_code.clone(),
                kind: ChangeKind::Removed,
                field_changes: Vec::new(),
            });
        }
    }
    for w in target {
        if !weld_seen.contains(&w.seam_code.as_str()) {
            weld_changes.push(WeldChange {
                seam_code: w.seam_code.clone(),
                kind: ChangeKind::Added,
                field_changes: Vec::new(),
            });
        }
    }
    weld_changes
}

/// 对比两份方案快照，产出 Rev 设计变更对比报告
///
/// BOM 对齐规则：第一轮按稳定 `BomLineId` 精确对齐；第二轮对未命中行按非零
/// `NodeId` 兜底对齐（优先同名同节点再兜底同节点）；仍未命中即判增/删。
#[must_use]
pub fn diff_revisions(
    base: &DesignRevisionSnapshot,
    target: &DesignRevisionSnapshot,
) -> RevisionChangeReport {
    let (pairs, removed, added) = align_bom_lines(&base.bom_lines, &target.bom_lines);
    let mut changes: Vec<BomLineChange> = Vec::new();
    let mut cutting_changes: Vec<CuttingImpact> = Vec::new();

    for pair in &pairs {
        let b = &base.bom_lines[pair.base_idx];
        let t = &target.bom_lines[pair.target_idx];
        let fields = diff_bom_fields(b, t);
        let kind = if fields.is_empty() {
            ChangeKind::Unchanged
        } else {
            ChangeKind::Modified
        };
        if cutting_relevant(kind, &fields) {
            cutting_changes.push(CuttingImpact {
                line_id: b.line_id,
                name: t.name.clone(),
                kind,
                base_cutting_size: dash_if_empty(&b.cutting_size),
                target_cutting_size: dash_if_empty(&t.cutting_size),
                delta_blank_weight_kg: t.blank_weight_kg.unwrap_or(0.0)
                    - b.blank_weight_kg.unwrap_or(0.0),
            });
        }
        changes.push(build_line_change(kind, Some(b), Some(t), fields));
    }
    for &bi in &removed {
        let b = &base.bom_lines[bi];
        cutting_changes.push(CuttingImpact {
            line_id: b.line_id,
            name: b.name.clone(),
            kind: ChangeKind::Removed,
            base_cutting_size: dash_if_empty(&b.cutting_size),
            target_cutting_size: "—".to_string(),
            delta_blank_weight_kg: -b.blank_weight_kg.unwrap_or(0.0),
        });
        changes.push(build_line_change(
            ChangeKind::Removed,
            Some(b),
            None,
            Vec::new(),
        ));
    }
    for &ti in &added {
        let t = &target.bom_lines[ti];
        cutting_changes.push(CuttingImpact {
            line_id: t.line_id,
            name: t.name.clone(),
            kind: ChangeKind::Added,
            base_cutting_size: "—".to_string(),
            target_cutting_size: dash_if_empty(&t.cutting_size),
            delta_blank_weight_kg: t.blank_weight_kg.unwrap_or(0.0),
        });
        changes.push(build_line_change(
            ChangeKind::Added,
            None,
            Some(t),
            Vec::new(),
        ));
    }

    changes.sort_by(|a, b| {
        kind_rank(a.kind)
            .cmp(&kind_rank(b.kind))
            .then(a.line_id.cmp(&b.line_id))
    });
    cutting_changes.sort_by(|a, b| {
        kind_rank(a.kind)
            .cmp(&kind_rank(b.kind))
            .then(a.line_id.cmp(&b.line_id))
    });

    let affected_components = collect_affected_components(&changes);
    let bom_summary = BomChangeSummary {
        added_count: changes
            .iter()
            .filter(|c| c.kind == ChangeKind::Added)
            .count(),
        removed_count: changes
            .iter()
            .filter(|c| c.kind == ChangeKind::Removed)
            .count(),
        modified_count: changes
            .iter()
            .filter(|c| c.kind == ChangeKind::Modified)
            .count(),
        unchanged_count: changes
            .iter()
            .filter(|c| c.kind == ChangeKind::Unchanged)
            .count(),
        delta_net_weight_kg: changes.iter().map(|c| c.delta_net_weight_kg).sum(),
        delta_blank_weight_kg: changes.iter().map(|c| c.delta_blank_weight_kg).sum(),
        base_net_weight_kg: base.bom_lines.iter().map(|l| l.total_weight_kg).sum(),
        target_net_weight_kg: target.bom_lines.iter().map(|l| l.total_weight_kg).sum(),
    };

    RevisionChangeReport {
        base_rev: base.rev.clone(),
        target_rev: target.rev.clone(),
        base_timestamp: base.timestamp.clone(),
        target_timestamp: target.timestamp.clone(),
        equipment_tag: target.equipment_tag.clone(),
        equipment_name: target.equipment_name.clone(),
        param_changes: diff_params(&base.params, &target.params),
        affected_components,
        bom_changes: changes,
        bom_summary,
        weld_changes: diff_welds(&base.weld_seams, &target.weld_seams),
        cutting_changes,
        quote_changes: match (&base.quote, &target.quote) {
            (Some(b), Some(t)) => Some(diff_quote(b, t)),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bom_workbook::{ExcelProcurementSource, ExcelStandardMark};

    fn line(line_id: u64, node_id: u64, item_no: u32, weight: f64) -> ExcelBomLine {
        ExcelBomLine {
            line_id,
            item_no,
            node_id,
            standard_or_drawing: String::new(),
            name: format!("零件{item_no}"),
            spec: String::new(),
            cutting_size: String::new(),
            material: "Q345R".to_string(),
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

    fn weld(code: &str, length_mm: f64) -> ShellWeldSeamEntry {
        ShellWeldSeamEntry {
            seam_code: code.to_string(),
            seam_class: "A类纵缝".to_string(),
            course_name: "筒节 1".to_string(),
            material: "Q345R".to_string(),
            thickness_mm: 10.0,
            length_mm,
            position_label: String::new(),
            stagger_ok: true,
            near_opening_rt100: false,
        }
    }

    #[test]
    fn added_removed_modified_and_weight_deltas_are_precise() {
        let base = DesignRevisionSnapshot {
            rev: "Rev 0".to_string(),
            equipment_tag: "V-1".to_string(),
            bom_lines: vec![
                line(1, 11, 1, 100.0),
                line(2, 12, 2, 50.0),
                line(3, 13, 3, 10.0),
            ],
            weld_seams: vec![weld("A1", 3000.0), weld("B1", 1200.0)],
            ..DesignRevisionSnapshot::default()
        };
        let mut shell = line(1, 11, 1, 120.0);
        shell.material = "Q345R".to_string();
        shell.spec = "壁厚 10→12".to_string();
        let target = DesignRevisionSnapshot {
            rev: "Rev A".to_string(),
            equipment_tag: "V-1".to_string(),
            bom_lines: vec![shell, line(2, 12, 2, 50.0), line(4, 14, 3, 30.0)],
            weld_seams: vec![weld("A1", 3600.0)],
            ..DesignRevisionSnapshot::default()
        };
        let report = diff_revisions(&base, &target);
        assert_eq!(report.bom_summary.added_count, 1);
        assert_eq!(report.bom_summary.removed_count, 1);
        assert_eq!(report.bom_summary.modified_count, 1);
        assert_eq!(report.bom_summary.unchanged_count, 1);
        assert!((report.bom_summary.delta_net_weight_kg - 40.0).abs() < 1e-6);
        assert_eq!(report.weld_changes.len(), 2);
        assert_eq!(report.affected_components.len(), 3);
    }

    #[test]
    fn node_id_fallback_prefers_matching_name_for_split_parts() {
        let mut pipe_b = line(1, 77, 1, 10.0);
        pipe_b.name = "N1 接管".to_string();
        let mut flg_b = line(2, 77, 2, 6.0);
        flg_b.name = "N1 管法兰".to_string();

        let mut flg_t = line(20, 77, 2, 6.0);
        flg_t.name = "N1 管法兰".to_string();
        let mut pipe_t = line(10, 77, 1, 12.0);
        pipe_t.name = "N1 接管".to_string();

        let base = DesignRevisionSnapshot {
            rev: "Rev 0".to_string(),
            bom_lines: vec![pipe_b, flg_b],
            ..DesignRevisionSnapshot::default()
        };
        let target = DesignRevisionSnapshot {
            rev: "Rev A".to_string(),
            bom_lines: vec![flg_t, pipe_t],
            ..DesignRevisionSnapshot::default()
        };
        let report = diff_revisions(&base, &target);
        assert_eq!(report.bom_summary.added_count, 0);
        assert_eq!(report.bom_summary.removed_count, 0);
        assert_eq!(report.bom_summary.modified_count, 1);
        assert_eq!(report.bom_summary.unchanged_count, 1);
        assert!((report.bom_summary.delta_net_weight_kg - 2.0).abs() < 1e-6);
    }
}
