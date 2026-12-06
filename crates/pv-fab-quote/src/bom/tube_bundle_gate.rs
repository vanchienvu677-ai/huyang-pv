//! 换热管束 BOM 行装配与布管阻断门禁（自 builder_attachments.rs 管束分支抽出）
//!
//! 门禁口径：`pv_model::tube_bundle_gate_issues` 非空（孔桥为负 / 布管参数非法 /
//! 有效换热管数为 0）时，行量记 0 并降级为「布管校核阻断」待核一致性状态，
//! 不得直通正式 BOM 与下料（与鞍座未签核官标的降级机制同构）。

use super::builder_attachments::AttachmentBomCtx;
use super::{BomCategory, BomItem, WeightSource};
use crate::material::MaterialClassification;
use pv_geom::PhysicalProps;
use pv_model::{Attachment, AttachmentKind, StandardConformance};

/// 换热管束 BOM 行装配（先过布管阻断门禁，再按 GB/T 151 工艺路线生成行项）
pub(super) fn append_tube_bundle_bom_item(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    att_props: &PhysicalProps,
    att_cls: MaterialClassification,
) {
    // 布管阻断门禁：孔桥为负 / 零有效管孔不得直通正式 BOM 与下料
    let gate = pv_model::tube_bundle_gate_issues(&att.kind);
    let AttachmentKind::TubeBundle {
        tube_od_mm,
        tube_wall_thickness_mm,
        length_mm,
        baffle_count,
        ..
    } = &att.kind
    else {
        return;
    };
    ctx.internal_node_ids.insert(att.id);
    let wt = pv_model::effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
    let block_reason = if gate.is_empty() {
        None
    } else {
        Some(format!("布管校核阻断：{}", gate.join("；")))
    };
    ctx.items.push(BomItem {
        node_id: att.id,
        name: att.name.clone(),
        category: BomCategory::TubeBundle,
        material: att_cls.normalized_grade,
        material_group: att_cls.group,
        spec: att.kind.spec_description(),
        cutting_size: format!("Φ{tube_od_mm:.0}×{wt:.1} L={length_mm:.0} ({baffle_count}折流板)"),
        net_length_mm: Some(*length_mm),
        pipe_section_mm: Some((*tube_od_mm, wt)),
        quantity: u32::from(block_reason.is_none()),
        spare_quantity: 0,
        unit_weight_kg: att_props.weight_kg,
        total_weight_kg: att_props.weight_kg,
        weight_source: WeightSource::GeometricFallback,
        outer_area_m2: att_props.outer_area_m2,
        inner_area_m2: att_props.inner_area_m2,
        internal_volume_m3: att_props.internal_volume_m3,
        process_route: "切管→穿管→胀焊→试压 (GB/T 151-2026)".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: block_reason.clone().unwrap_or_default(),
        standard_status: block_reason
            .map(|reason| StandardConformance::CustomNonStandard {
                reason,
                custom_drawing_no: None,
            })
            .unwrap_or_default(),
    });
}
