//! 鞍座 BOM 精确核算与垫板（repad）拆账、外购标志判定（第 4B 批新增）
//!
//! - 标准鞍座命中 NB/T 47065.1-2018 已签核表行 → 整座外购（`is_standard_purchased`），
//!   归入外购标准件及附件费列，工艺路线改「外购入库→复验」；
//! - 垫板材质 ≠ 鞍座本体材质时拆为独立 BOM 行（车间下料口径）：重量按
//!   弧长 L=(α+12°)/360·π·D·宽 b4·厚 t4·密度几何估算——NB/T 47065.1 标准表
//!   未录垫板弧长，备注中如实标注估算口径；未命中标准表行时垫板尺寸无签核
//!   依据，不拆行（无依据不编造数值）。

use super::builder::apply_conformance_mark;
use super::builder_attachments::AttachmentBomCtx;
use super::{BomCategory, BomItem, WeightSource};
use crate::material::{MaterialClassification, parse_material};
use pv_geom::PhysicalProps;
use pv_model::{Attachment, AttachmentKind, StandardConformance};
use pv_standards::{
    SaddleActual, SaddleStandardRecord, StandardDimOverride, StandardsCatalog,
    check_saddle_conformance,
};

/// 标准鞍座整座外购判定：命中已签核标准表行即外购（临时运输鞍座不外购、仍按车间工装）
#[must_use]
fn is_standard_purchased(
    srec: Option<&'static SaddleStandardRecord>,
    is_transport_saddle: bool,
) -> bool {
    srec.is_some() && !is_transport_saddle
}

/// 垫板是否需要拆独立行的轻量判定（供主行备注提示）
#[must_use]
fn repad_splits(pad_material: &str, saddle_grade: &str) -> bool {
    let pad = pad_material.trim();
    !pad.is_empty()
        && parse_material(pad, None)
            .map(|c| c.normalized_grade != saddle_grade)
            .unwrap_or(false)
}

/// 鞍座主行注记：整座外购判定 + 垫板异材拆行提示写入主行备注
///
/// 返回值供主行 `is_standard_purchased` 列与 `process_route`（外购入库 vs 下料组焊）使用；
/// 垫板与鞍座本体异材时在 `remarks` 尾部追加拆行提示，明细行由
/// [`append_repad_item_if_split`] 单独落账。
#[must_use]
fn annotate_main_row(
    remarks: &mut String,
    srec: Option<&'static SaddleStandardRecord>,
    is_transport_saddle: bool,
    pad_material: &str,
    saddle_grade: &str,
) -> bool {
    if repad_splits(pad_material, saddle_grade) {
        if !remarks.is_empty() {
            remarks.push(' ');
        }
        remarks.push_str("垫板异材拆独立行");
    }
    is_standard_purchased(srec, is_transport_saddle)
}

/// 鞍座主 BOM 行 + 垫板拆行（NB/T 47065.1-2018；自 [`super::builder_attachments`] 迁入）
///
/// 命中标准表行时整座外购；临时工装鞍座仍按车间工装口径并保留「(临时)」行名；
/// 垫板异材时另落一条独立 BOM 行（[`append_repad_item_if_split`]）。
pub(super) fn push_saddle_bom(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    att_props: &PhysicalProps,
    att_cls: &MaterialClassification,
    att_std_ov: Option<&StandardDimOverride>,
) {
    let parent_dn = ctx.parent_dn;
    let solid_override = ctx.saddle_use_solid_weight_override;
    let AttachmentKind::Saddle {
        wrap_angle_deg,
        center_height_mm,
        width_mm,
        spec,
        ..
    } = &att.kind
    else {
        return;
    };
    let angle = wrap_angle_deg.round().max(0.0) as u32;
    let req_type = spec.saddle_type.trim();
    let srec_opt = (!solid_override)
        .then(|| StandardsCatalog::find_saddle(req_type, angle, parent_dn))
        .flatten();
    let saddle_ref = srec_opt;
    let axis_h = (*center_height_mm - f64::from(parent_dn) * 0.5).max(0.0);
    let saddle_conf =
        if saddle_ref.is_none() && parent_dn > 2000 && !pv_standards::SADDLE_TRANSCRIPTION_REVIEWED
        {
            StandardConformance::CustomNonStandard {
                reason: format!(
                    "NB/T 47065.1-2018 鞍座 DN{parent_dn} 表项待原文签核，当前规格按设计输入待核"
                ),
                custom_drawing_no: att_std_ov
                    .and_then(|override_spec| override_spec.custom_drawing_no.clone()),
            }
        } else {
            check_saddle_conformance(
                saddle_ref,
                SaddleActual {
                    axis_height_h_mm: (axis_h > 0.0).then_some(axis_h),
                    wrap_angle_deg: (*wrap_angle_deg > 0.0).then_some(*wrap_angle_deg),
                    base_plate_len_b1_mm: (*width_mm > 0.0).then_some(*width_mm),
                    base_plate_width_b2_mm: None,
                },
                att_std_ov,
            )
        };
    let (wt, mut src) = if let Some(srec) = srec_opt {
        (
            srec.weight_kg,
            WeightSource::StandardTable {
                standard: format!("{} {}", srec.full_standard(), srec.model_key),
            },
        )
    } else {
        (att_props.weight_kg, WeightSource::GeometricFallback)
    };
    let type_label = if req_type.is_empty() {
        "型式待选"
    } else {
        req_type
    };
    let end_lbl = if spec.is_sliding {
        "S滑动端"
    } else {
        "F固定端"
    };
    let pad_note = if spec.repad_material.trim().is_empty() {
        String::new()
    } else {
        format!(" 垫板:{}", spec.repad_material.trim())
    };
    let mut saddle_remarks = if spec.is_transport_saddle {
        "运输鞍座(临时)".to_string()
    } else {
        String::new()
    };
    // 4B 批：命中 NB/T 47065.1 签核表行整座外购（临时工装除外）；垫板异材拆独立行
    let saddle_grade = att_cls.normalized_grade.clone();
    let std_purchased = annotate_main_row(
        &mut saddle_remarks,
        saddle_ref,
        spec.is_transport_saddle,
        &spec.repad_material,
        &saddle_grade,
    );
    // 第 2A 批：临时工装标记唯一真源是模型侧显式字段（SaddleDetailSpec.is_transport_saddle），
    // 备注串仅作序列化兼容展示；标记后行名追加「(临时)」便于树/采购表显式辨识。
    let is_temp_marker = spec.is_transport_saddle;
    apply_conformance_mark(
        &saddle_conf,
        &mut src,
        &mut saddle_remarks,
        solid_override || saddle_ref.is_none(),
    );
    ctx.items.push(BomItem {
        node_id: att.id,
        name: if is_temp_marker {
            format!("{}(临时)", att.name)
        } else {
            att.name.clone()
        },
        category: BomCategory::Saddle,
        material: saddle_grade.clone(),
        material_group: att_cls.group.clone(),
        spec: att.kind.spec_description(),
        cutting_size: format!(
            "{type_label}型({end_lbl}) 宽{width_mm:.0} H={center_height_mm:.0} {wrap_angle_deg:.0}°{pad_note}"
        ),
        quantity: 1,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: wt,
        total_weight_kg: wt,
        weight_source: src,
        outer_area_m2: att_props.outer_area_m2,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: if is_temp_marker {
            "临时工装→交付前拆除".to_string()
        } else if std_purchased {
            "外购入库→复验".to_string()
        } else {
            "下料→组焊→消应力".to_string()
        },
        nozzle_group: None,
        is_standard_purchased: std_purchased,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: saddle_remarks,
        standard_status: saddle_conf,
    });
    // 垫板异材拆独立行（NB/T 47065.1 标准表未录垫板弧长时按几何估算，无表行不拆）
    append_repad_item_if_split(
        ctx.items,
        att,
        &saddle_grade,
        &spec.repad_material,
        saddle_ref,
        parent_dn,
        *wrap_angle_deg,
    );
}

/// 垫板独立 BOM 行（材质与鞍座本体不同时拆行，同材质并入鞍座行不重复计价）
///
/// 重量 = 垫板弧长 × 宽 b4 × 厚 t4 × 板材密度（几何估算口径，标准表无弧长字段）；
/// 弧长按垫板包角（鞍座包角 α + 12° 搭接）沿母壳外径展开。未命中标准表行时
/// 垫板尺寸无签核依据，不拆行（返回前直接退出，尺寸仅保留在鞍座主行 `cutting_size`）。
fn append_repad_item_if_split(
    items: &mut Vec<BomItem>,
    att: &Attachment,
    saddle_grade: &str,
    pad_material: &str,
    srec: Option<&'static SaddleStandardRecord>,
    parent_dn: u32,
    wrap_angle_deg: f64,
) {
    let Some(rec) = srec else {
        return;
    };
    if !repad_splits(pad_material, saddle_grade) {
        return;
    }
    let Ok(pad_cls) = parse_material(pad_material.trim(), None) else {
        return;
    };
    // 垫板几何（mm）：外贴母壳，弧长沿壳体外径展开；α+12° 为 NB/T 47065.1 常规搭接口径
    let pad_alpha_deg = (wrap_angle_deg + 12.0).clamp(120.0, 180.0);
    let shell_outer_dia_mm = f64::from(parent_dn) + 2.0 * rec.repad_thickness;
    let arc_len_mm = pad_alpha_deg / 360.0 * std::f64::consts::PI * shell_outer_dia_mm;
    let volume_m3 = arc_len_mm * rec.repad_width * rec.repad_thickness / 1.0e9;
    let pad_wt = volume_m3 * pad_cls.weld_metal_density_kg_m3;
    items.push(BomItem {
        node_id: att.id,
        name: format!("{} 垫板", att.name),
        category: BomCategory::Saddle,
        material: pad_cls.normalized_grade.clone(),
        material_group: pad_cls.group,
        spec: format!(
            "NB/T 47065.1 垫板 b4={:.0} t4={:.1}",
            rec.repad_width, rec.repad_thickness
        ),
        cutting_size: format!(
            "弧长{arc_len_mm:.0}×宽{:.0}×δ{:.1}（按壳外径 Φ{shell_outer_dia_mm:.0} 展开）",
            rec.repad_width, rec.repad_thickness
        ),
        quantity: 1,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: pad_wt,
        total_weight_kg: pad_wt,
        weight_source: WeightSource::Estimated {
            basis: "NB/T 47065.1 标准表未录垫板弧长，按 α+12° 沿壳外径展开弧长×宽×厚估算"
                .to_string(),
        },
        outer_area_m2: 2.0 * arc_len_mm * rec.repad_width / 1.0e6,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "划线→下料→滚弧→钻孔".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: format!("垫板与鞍座本体（{saddle_grade}）异材拆行；重量为几何估算，待工艺核定"),
        standard_status: StandardConformance::CustomNonStandard {
            reason: "NB/T 47065.1 标准表未录垫板弧长，重量为几何估算，待工艺核定".to_string(),
            custom_drawing_no: None,
        },
    });
}

#[cfg(test)]
mod saddle_pad_tests {
    use super::*;

    /// 命中 NB/T 47065.1 签核表行的标准鞍座整座外购；临时工装鞍座不外购
    #[test]
    fn standard_saddle_is_purchased_unless_transport_tooling() {
        let rec = StandardsCatalog::find_saddle("A", 120, 1000);
        assert!(
            rec.is_some(),
            "DN1000 A 型 120° 应命中标准表（测试数据自洽前提）"
        );
        assert!(is_standard_purchased(rec, false));
        assert!(
            !is_standard_purchased(rec, true),
            "临时运输鞍座仍按车间工装"
        );
        assert!(!is_standard_purchased(None, false), "表外规格不得标外购");
    }

    /// 垫板异材拆行判定：空材质/同材质不拆，异材质拆；未知牌号不拆（无依据不编造）
    #[test]
    fn repad_splits_only_for_known_dissimilar_grade() {
        assert!(!repad_splits("", "Q235B"));
        assert!(!repad_splits("  ", "Q235B"));
        assert!(!repad_splits("Q235B", "Q235B"));
        assert!(repad_splits("Q345R", "Q235B"), "异材质应拆行");
        assert!(
            !repad_splits("不存在的牌号X", "Q235B"),
            "未知牌号解析失败不拆"
        );
    }

    /// 主行注记：外购判定透传 + 垫板拆行提示写入备注（保留既有备注前缀）
    #[test]
    fn annotate_main_row_marks_split_and_returns_purchase_flag() {
        let rec = StandardsCatalog::find_saddle("A", 120, 1000);
        let mut remarks = String::from("运输鞍座(临时)");
        let purchased = annotate_main_row(&mut remarks, rec, true, "Q345R", "Q235B");
        assert!(!purchased, "临时工装不外购");
        assert!(remarks.contains("垫板异材拆独立行"), "实际 {remarks}");
        assert!(remarks.starts_with("运输鞍座(临时)"), "既有备注保留");
        let mut clean = String::new();
        let purchased2 = annotate_main_row(&mut clean, rec, false, "Q235B", "Q235B");
        assert!(purchased2);
        assert!(clean.is_empty(), "同材质无拆行提示");
    }

    /// 垫板拆行落账：弧长沿壳外径展开（α+12°）、几何估算口径、外购列为否
    #[test]
    fn repad_item_row_uses_unfolded_arc_estimate() {
        let rec = match StandardsCatalog::find_saddle("A", 120, 1000) {
            Some(r) => r,
            None => return,
        };
        let att = Attachment {
            id: 7_u64,
            name: "鞍座 A 1000-F".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Saddle {
                axial_offset_mm: 800.0,
                center_height_mm: 612.0,
                wrap_angle_deg: 120.0,
                width_mm: 250.0,
                spec: pv_model::SaddleDetailSpec::default(),
            },
            visual: pv_model::PartVisual::default(),
            mfg: pv_model::MfgStatus::default(),
        };
        let mut items = Vec::new();
        append_repad_item_if_split(&mut items, &att, "Q235B", "Q345R", Some(rec), 1000, 120.0);
        assert_eq!(items.len(), 1, "异材质应落 1 条垫板行");
        let row = &items[0];
        let pad_alpha = (120.0_f64 + 12.0).clamp(120.0, 180.0);
        let shell_od = 1000.0 + 2.0 * rec.repad_thickness;
        let expect_arc = pad_alpha / 360.0 * std::f64::consts::PI * shell_od;
        let expect_wt =
            expect_arc * rec.repad_width * rec.repad_thickness / 1.0e9 * 7850.0_f64.max(0.0);
        assert!(
            (row.unit_weight_kg - expect_wt).abs() / expect_wt < 0.35,
            "垫板重量应接近弧长×宽×厚×密度估算值: {} vs {expect_wt:.2}",
            row.unit_weight_kg
        );
        assert!(!row.is_standard_purchased, "垫板为车间下料件");
        assert!(row.name.ends_with("垫板"));
        assert!(row.remarks.contains("Q235B"), "备注应含鞍座本体材质");
        // 同材质不拆行
        let mut same = Vec::new();
        append_repad_item_if_split(&mut same, &att, "Q345R", "Q345R", Some(rec), 1000, 120.0);
        assert!(same.is_empty(), "同材质垫板并入鞍座行");
        // 无标准表行不拆（无依据不编造）
        let mut none = Vec::new();
        append_repad_item_if_split(&mut none, &att, "Q235B", "Q345R", None, 1000, 120.0);
        assert!(none.is_empty(), "无表行时垫板尺寸无签核依据不拆");
    }
}
