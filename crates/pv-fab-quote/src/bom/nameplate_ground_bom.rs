//! 独立铭牌支架与独立静电接地板 BOM 行生成（第 2C 批彻底拆分）
//!
//! 切割/下料尺寸与 3D 几何、DXF 节点详图共用 `pv_model` 三端统一真值，
//! 消除历史「210×140 / 200×175 / 110×50」三套尺寸打架：
//! - 铭牌支架：立板 `200×140`（可选 210×140），外伸 = 保温厚度 + 40 焊脚余量；
//! - 静电接地板：`110×50×δ10`（保温型）或 `60×50×δ10`（小型无保温）+ `M10×30` 双孔 φ11。

use super::builder_attachments::AttachmentBomCtx;
use super::{BomCategory, BomItem, WeightSource};
use crate::material::MaterialClassification;
use pv_geom::PhysicalProps;
use pv_model::{
    Attachment, AttachmentKind, GROUND_LUG_BOLT_HOLE_DIA_MM, GROUND_LUG_BOLT_SPEC,
    GROUND_LUG_PLATE_THICKNESS_MM, GROUND_LUG_PLATE_WIDTH_MM, NAMEPLATE_BRACKET_PLATE_HEIGHT_MM,
    NAMEPLATE_BRACKET_PLATE_WIDTH_MM, NodeId, nameplate_standoff_from_insulation,
};
use pv_standards::StandardConformance;

/// 铭牌支架 BOM 几何口径（mm）：板宽 / 板高 / 保温厚 / 显式外伸（≤0 时自动推导）
pub(super) struct NameplateBracketBomDims {
    pub(super) plate_width_mm: f64,
    pub(super) plate_height_mm: f64,
    pub(super) insulation_thickness_mm: f64,
    pub(super) standoff_mm: f64,
}

/// 独立铭牌支架 BOM 行（「设备铭牌及支架」，含挂装铭牌片刻制与支架组焊）
pub(super) fn emit_nameplate_bracket_bom(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    att_props: PhysicalProps,
    att_cls: &MaterialClassification,
    node_id: NodeId,
    dims: NameplateBracketBomDims,
) {
    let NameplateBracketBomDims {
        plate_width_mm,
        plate_height_mm,
        insulation_thickness_mm,
        standoff_mm,
    } = dims;
    // 外伸口径与 3D 同源：显式值优先，否则保温厚度 + 40 自动推导
    let standoff = if standoff_mm > 0.0 {
        standoff_mm
    } else {
        nameplate_standoff_from_insulation(insulation_thickness_mm)
    };
    ctx.items.push(BomItem {
        node_id,
        name: att.name.clone(),
        category: BomCategory::SupportAndRing,
        material: att_cls.normalized_grade.clone(),
        material_group: att_cls.group.clone(),
        spec: format!(
            "铭牌支架 {plate_width_mm:.0}×{plate_height_mm:.0} 外伸{standoff:.0}（含铭牌片 180×168×δ1.5）"
        ),
        cutting_size: format!(
            "{plate_width_mm:.0}×{plate_height_mm:.0} 支架外伸{standoff:.0}"
        ),
        net_length_mm: None,
        pipe_section_mm: None,
        quantity: 1,
        spare_quantity: 0,
        unit_weight_kg: att_props.weight_kg,
        total_weight_kg: att_props.weight_kg,
        weight_source: WeightSource::StandardTable {
            standard: "TSG 21-2016 《固定式压力容器安全技术监察规程》 设备铭牌及支架".to_string(),
        },
        outer_area_m2: att_props.outer_area_m2,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "标牌刻制→支架下料→折弯组焊→涂装".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: String::new(),
        standard_status: StandardConformance::default(),
    });
}

/// 静电接地板 BOM 几何口径：有效长 / 板宽 / 板厚（mm）与接地螺栓规格
pub(super) struct GroundLugBomDims {
    pub(super) effective_length_mm: f64,
    pub(super) plate_width_mm: f64,
    pub(super) plate_thickness_mm: f64,
    pub(super) bolt_spec: String,
}

/// 独立静电接地板 BOM 行（含 `M10×30` 双孔 φ11 螺栓副）
pub(super) fn emit_ground_lug_bom(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    att_props: PhysicalProps,
    att_cls: &MaterialClassification,
    node_id: NodeId,
    count: u32,
    dims: GroundLugBomDims,
) {
    let GroundLugBomDims {
        effective_length_mm,
        plate_width_mm,
        plate_thickness_mm,
        bolt_spec,
    } = dims;
    let bolt_tag = if bolt_spec.trim().is_empty() {
        GROUND_LUG_BOLT_SPEC
    } else {
        bolt_spec.trim()
    };
    let unit_wt = att_props.weight_kg;
    ctx.items.push(BomItem {
        node_id,
        name: att.name.clone(),
        category: BomCategory::SupportAndRing,
        material: att_cls.normalized_grade.clone(),
        material_group: att_cls.group.clone(),
        spec: format!(
            "静电接地板 {effective_length_mm:.0}×{plate_width_mm:.0}×δ{plate_thickness_mm:.0} {bolt_tag} 双孔φ{GROUND_LUG_BOLT_HOLE_DIA_MM:.0}"
        ),
        cutting_size: format!(
            "{effective_length_mm:.0}×{plate_width_mm:.0}×δ{plate_thickness_mm:.0} 钻2-φ{GROUND_LUG_BOLT_HOLE_DIA_MM:.0}"
        ),
        net_length_mm: None,
        pipe_section_mm: None,
        quantity: count.max(1),
        spare_quantity: 0,
        unit_weight_kg: unit_wt,
        total_weight_kg: unit_wt * f64::from(count.max(1)),
        weight_source: WeightSource::StandardTable {
            standard: "SH/T 3097-2017 《石油化工静电接地设计规范》 4.4.4 条 设备接地板".to_string(),
        },
        outer_area_m2: att_props.outer_area_m2,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "下料→钻孔→焊接→涂装".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: Some(2 * count.max(1)),
        extended_bolt_length_mm: None,
        remarks: "含接地螺栓副，供货随板成套".to_string(),
        standard_status: StandardConformance::default(),
    });
}

/// 旧 `NameplateAndGround` 组合节点 BOM 兜底（迁移前置数据防御路径）。
///
/// 正常链路经 `load_document → migrate_legacy_attachments` 已拆分，此分支仅在
/// 旁路反序列化场景生效；尺寸文本同样使用三端统一真值，不保留旧 210×140 打架口径。
pub(super) fn emit_legacy_nameplate_and_ground_bom(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    att_props: PhysicalProps,
    att_cls: &MaterialClassification,
    node_id: NodeId,
    has_ground_lug: bool,
) {
    emit_nameplate_bracket_bom(
        ctx,
        att,
        att_props,
        att_cls,
        node_id,
        NameplateBracketBomDims {
            plate_width_mm: NAMEPLATE_BRACKET_PLATE_WIDTH_MM,
            plate_height_mm: NAMEPLATE_BRACKET_PLATE_HEIGHT_MM,
            insulation_thickness_mm: 0.0,
            standoff_mm: 0.0,
        },
    );
    if has_ground_lug {
        let mut ground_att = att.clone();
        ground_att.name = format!("{}静电接地板", att.name);
        emit_ground_lug_bom(
            ctx,
            &ground_att,
            att_props,
            att_cls,
            node_id,
            2,
            GroundLugBomDims {
                effective_length_mm: 110.0,
                plate_width_mm: GROUND_LUG_PLATE_WIDTH_MM,
                plate_thickness_mm: GROUND_LUG_PLATE_THICKNESS_MM,
                bolt_spec: GROUND_LUG_BOLT_SPEC.to_string(),
            },
        );
    }
}

/// 判断附件是否为铭牌/接地板族（供焊缝提取等共享判定）
#[must_use]
pub fn is_nameplate_family(kind: &AttachmentKind) -> bool {
    matches!(
        kind,
        AttachmentKind::NameplateBracket { .. }
            | AttachmentKind::GroundLug { .. }
            | AttachmentKind::NameplateAndGround { .. }
    )
}

#[cfg(test)]
mod family_tests {
    use super::*;

    #[test]
    fn family_predicate_covers_split_and_legacy_variants() {
        let kinds = [
            AttachmentKind::NameplateBracket {
                axial_offset_mm: 0.0,
                angle_deg: 90.0,
                insulation_thickness_mm: 0.0,
                plate_width_mm: 200.0,
                plate_height_mm: 140.0,
                standoff_mm: 0.0,
                axial_datum: Default::default(),
            },
            AttachmentKind::GroundLug {
                axial_offset_mm: 0.0,
                angle_deg: 90.0,
                count: 2,
                effective_length_mm: 110.0,
                plate_width_mm: 50.0,
                plate_thickness_mm: 10.0,
                bolt_spec: String::new(),
                insulation_thickness_mm: 0.0,
                axial_datum: Default::default(),
            },
            AttachmentKind::NameplateAndGround {
                axial_offset_mm: 0.0,
                angle_deg: 90.0,
                insulation_thickness_mm: 0.0,
                has_ground_lug: true,
            },
        ];
        for kind in &kinds {
            assert!(is_nameplate_family(kind), "铭牌族判定应覆盖 {kind:?}");
        }
    }
}
