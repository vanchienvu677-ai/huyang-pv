//! 版面确定性几何审计器（零越界 / 零重叠机检门禁）。
//!
//! 对 [`PlannedDocument`] 逐页做纯几何机检：
//! 1. 越界门禁——所有区块矩形与文本框矩形必须严格落在页内可用矩形
//!    （`usable_rect`）中，越界记入 [`LayoutAuditReport::out_of_bounds`]，
//!    携带越界面积（mm²）与四边最大溢出深度（mm）；
//! 2. 重叠门禁——同页不同区块两两不得相交，记入
//!    [`LayoutAuditReport::overlaps`]；外框分开但文本框与对方外框 /
//!    对方文本框相交同样记入（防叠字细粒度检查）。同一区块自身与其
//!    内部文本框不参与重叠判定。
//!
//! 全部判定复用 [`Rect2D`] 既有 `contains_rect` / `intersects_strict` /
//! `intersection`，几何容差由契约层 `LAYOUT_EPS_MM` 统一控制；判定顺序
//! 固定为「页序 → 页内区块序 → 区块自身矩形 → 自身文本框 → 与之后的
//! 区块两两」，保证报告逐条可复现、不随迭代顺序漂移。

use crate::layout_ir::paper::{
    AuditViolation, LayoutAuditReport, PlacedBlock, PlannedDocument, Rect2D,
};

/// 逐页审计入口：零越界 / 零重叠机检门禁
///
/// 返回的报告可直接断言 [`LayoutAuditReport::is_clean`]，供 CI 回归门禁使用。
#[must_use]
pub fn audit_planned_document(doc: &PlannedDocument) -> LayoutAuditReport {
    let mut report = LayoutAuditReport::default();
    for page in &doc.pages {
        let usable = page.usable_rect;
        // 第一遍：区块自身矩形与文本框矩形的越界检查
        for block in &page.blocks {
            audit_bounds(
                &mut report,
                page.index,
                &block.name,
                &block.rect,
                &usable,
                None,
            );
            for text_box in &block.text_boxes {
                audit_bounds(
                    &mut report,
                    page.index,
                    &block.name,
                    &text_box.rect,
                    &usable,
                    Some(&text_box.text),
                );
            }
        }
        // 第二遍：与「之后」的区块两两检查（i 只看 j > i，天然去重）
        for (index, lhs) in page.blocks.iter().enumerate() {
            for rhs in page.blocks.iter().skip(index + 1) {
                audit_pair(&mut report, page.index, lhs, rhs);
            }
        }
    }
    report
}

/// 记录一条越界违规
///
/// `area_mm2` = 矩形面积 − 与可用区交集面积（完全在外不相交时即自身面积）；
/// `overflow_mm` = 四边越界深度的最大值；`textbox_label` 为 `Some` 时表示
/// 违规主体是文本框而非区块外框。
fn audit_bounds(
    report: &mut LayoutAuditReport,
    page_index: usize,
    block_name: &str,
    rect: &Rect2D,
    usable: &Rect2D,
    textbox_label: Option<&str>,
) {
    if usable.contains_rect(rect) {
        return;
    }
    let area_mm2 = match rect.intersection(usable) {
        Some(shared) => rect.area() - shared.area(),
        None => rect.area(),
    };
    let overflow_mm = out_of_bounds_depth(rect, usable);
    let detail = match textbox_label {
        Some(text) => {
            format!("区块 {block_name} 文本框「{text}」越界 {overflow_mm:.3} mm")
        }
        None => format!("区块 {block_name} 越界 {overflow_mm:.3} mm"),
    };
    report.out_of_bounds.push(AuditViolation {
        page_index,
        block_name: block_name.to_string(),
        counterpart: None,
        area_mm2,
        overflow_mm,
        detail,
    });
}

/// 四边越界深度最大值（mm）；矩形完全在可用区内时为 0
fn out_of_bounds_depth(rect: &Rect2D, usable: &Rect2D) -> f64 {
    let (l, r, b, t) = rect.edges();
    let (ul, ur, ub, ut) = usable.edges();
    let left = (ul - l).max(0.0);
    let right = (r - ur).max(0.0);
    let bottom = (ub - b).max(0.0);
    let top = (t - ut).max(0.0);
    left.max(right).max(bottom).max(top)
}

/// 两两检查一对不同区块
///
/// 外框严格相交时记一条重叠即吸收整对——此时内部文本框交叠已被外框违规
/// 覆盖，不再重复计数；外框分开时再依次做三项防叠字细粒度检查：
/// 本方文本框 × 对方外框、对方文本框 × 本方外框、双方文本框两两。
/// `block_name` 恒取先到区块（`first`），`counterpart` 取后到区块。
fn audit_pair(
    report: &mut LayoutAuditReport,
    page_index: usize,
    first: &PlacedBlock,
    second: &PlacedBlock,
) {
    if first.rect.intersects_strict(&second.rect) {
        push_overlap(
            report,
            page_index,
            &first.name,
            &second.name,
            first.rect.intersection(&second.rect),
        );
        return;
    }
    for text_box in &first.text_boxes {
        if text_box.rect.intersects_strict(&second.rect) {
            push_overlap(
                report,
                page_index,
                &first.name,
                &second.name,
                text_box.rect.intersection(&second.rect),
            );
        }
    }
    for text_box in &second.text_boxes {
        if text_box.rect.intersects_strict(&first.rect) {
            push_overlap(
                report,
                page_index,
                &first.name,
                &second.name,
                text_box.rect.intersection(&first.rect),
            );
        }
    }
    for first_box in &first.text_boxes {
        for second_box in &second.text_boxes {
            if first_box.rect.intersects_strict(&second_box.rect) {
                push_overlap(
                    report,
                    page_index,
                    &first.name,
                    &second.name,
                    first_box.rect.intersection(&second_box.rect),
                );
            }
        }
    }
}

/// 追加一条重叠违规（`overflow_mm` 恒为 0，交叠面积取交集矩形面积）
fn push_overlap(
    report: &mut LayoutAuditReport,
    page_index: usize,
    first: &str,
    second: &str,
    inter: Option<Rect2D>,
) {
    let area_mm2 = inter.map_or(0.0, |rect| rect.area());
    report.overlaps.push(AuditViolation {
        page_index,
        block_name: first.to_string(),
        counterpart: Some(second.to_string()),
        area_mm2,
        overflow_mm: 0.0,
        detail: format!("区块 {first} 与区块 {second} 交叠 {area_mm2:.3} mm²"),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_ir::paper::{
        DrawingTrack, PaperOrientation, PlannedPage, StandardPaper, TextBoxBounds, ZoneKind,
    };

    /// A2 横向内图框：x ∈ [25, 584]，y ∈ [10, 410]
    fn usable_a2_landscape() -> Rect2D {
        StandardPaper::A2.usable_rect(PaperOrientation::Landscape)
    }

    fn textbox(text: &str, x: f64, y: f64, w: f64, h: f64) -> TextBoxBounds {
        TextBoxBounds {
            text: text.to_string(),
            rect: Rect2D::new(x, y, w, h),
        }
    }

    fn block(name: &str, x: f64, y: f64, w: f64, h: f64, boxes: Vec<TextBoxBounds>) -> PlacedBlock {
        PlacedBlock {
            zone: ZoneKind::TechNotes,
            name: name.to_string(),
            rect: Rect2D::new(x, y, w, h),
            text_boxes: boxes,
        }
    }

    fn doc_with(blocks: Vec<PlacedBlock>) -> PlannedDocument {
        PlannedDocument {
            track: DrawingTrack::Engineering,
            pages: vec![PlannedPage {
                index: 0,
                paper: StandardPaper::A2,
                orientation: PaperOrientation::Landscape,
                usable_rect: usable_a2_landscape(),
                blocks,
                is_continuation: false,
            }],
            upgrade_notes: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// 干净版面：两个不相交区块全部落在内图框内 → 门禁通过
    #[test]
    fn clean_document_passes_audit() {
        let doc = doc_with(vec![
            block(
                "设计数据表",
                40.0,
                300.0,
                200.0,
                60.0,
                vec![textbox("设计压力 1.6 MPa", 42.0, 310.0, 60.0, 5.0)],
            ),
            block("技术要求", 40.0, 200.0, 200.0, 60.0, vec![]),
        ]);
        let report = audit_planned_document(&doc);
        assert!(report.is_clean());
        assert_eq!(report.violation_count(), 0);
    }

    /// 区块左缘越过装订边 5 mm → 恰 1 条越界，深度 ≈ 5 mm，面积 > 0
    #[test]
    fn block_out_of_left_frame_is_recorded() {
        let doc = doc_with(vec![block("管口表", 20.0, 100.0, 100.0, 40.0, vec![])]);
        let report = audit_planned_document(&doc);
        assert!(report.overlaps.is_empty());
        assert_eq!(report.out_of_bounds.len(), 1);
        let violation = &report.out_of_bounds[0];
        assert_eq!(violation.block_name, "管口表");
        assert!(violation.counterpart.is_none());
        assert!(
            (violation.overflow_mm - 5.0).abs() < 1e-6,
            "左缘 20 对 25 应溢出 5 mm"
        );
        assert!(violation.area_mm2 > 0.0);
        assert!(violation.detail.contains("管口表"));
    }

    /// 一对重叠区块 → overlaps 恰 1 条（外框命中吸收整对），对手区块名正确
    #[test]
    fn overlapping_blocks_are_reported_once() {
        let doc = doc_with(vec![
            block(
                "BOM表",
                100.0,
                100.0,
                200.0,
                100.0,
                vec![textbox("第 1 行", 110.0, 110.0, 50.0, 5.0)],
            ),
            block("管口表", 250.0, 150.0, 100.0, 100.0, vec![]),
        ]);
        let report = audit_planned_document(&doc);
        assert!(report.out_of_bounds.is_empty());
        assert_eq!(report.overlaps.len(), 1);
        let violation = &report.overlaps[0];
        assert_eq!(violation.block_name, "BOM表");
        assert_eq!(violation.counterpart.as_deref(), Some("管口表"));
        assert!(violation.area_mm2 > 0.0, "交叠 50×50 mm² 应为正");
        assert!((violation.overflow_mm).abs() < 1e-9);
    }

    /// 区块外框分开但跨区块文本框相交 → 防叠字细粒度检查仍须报警
    #[test]
    fn cross_block_text_overlap_is_flagged() {
        let doc = doc_with(vec![
            block(
                "BOM表",
                100.0,
                100.0,
                100.0,
                60.0,
                vec![textbox("溢出备注文字", 190.0, 120.0, 80.0, 20.0)],
            ),
            block("明细视图", 250.0, 100.0, 100.0, 60.0, vec![]),
        ]);
        let report = audit_planned_document(&doc);
        assert!(report.out_of_bounds.is_empty());
        assert!(!report.overlaps.is_empty());
        let violation = &report.overlaps[0];
        assert_eq!(violation.block_name, "BOM表");
        assert_eq!(violation.counterpart.as_deref(), Some("明细视图"));
        assert!(violation.area_mm2 > 0.0);
    }
}
