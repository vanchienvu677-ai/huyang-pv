//! 鞍座 BOM 精确核算与垫板（repad）拆账、外购标志判定（第 4B 批新增）
//!
//! - 标准鞍座命中 NB/T 47065.1-2018 已签核表行 → 整座外购（`is_standard_purchased`），
//!   归入外购标准件及附件费列，工艺路线改「外购入库→复验」；
//! - 垫板材质 ≠ 鞍座本体材质时拆为独立 BOM 行（车间下料口径）。NB/T 47065.1 表行
//!   重量为「含垫板整座」口径，拆行时主行先扣同一份垫板估算重（`pad_wt`），保证
//!   「主行 + 垫板行」合计仍等于整座重量，整机总重与报价绝不重复累加；垫板重量按
//!   弧长 L=(α+12°)/360·π·D·宽 b4·厚 t4·密度几何估算——弧长沿壳体中径（壳外径 +
//!   垫板厚）展开，标准表未录垫板弧长，备注如实标注估算口径；未命中标准表行时
//!   垫板尺寸无签核依据，不拆行（无依据不编造数值）；
//! - 轴线高校验口径与桌面端一致：`h = H − Do/2`（壳体外径含壁厚），漏扣壁厚会把
//!   中心净高报大一个壁厚，导致标准鞍座合规校验误报高度超差。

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

/// 垫板是否需要拆独立行的轻量判定（空材质/同材质/牌号不可解析均不拆）
#[must_use]
fn repad_splits(pad_material: &str, saddle_grade: &str) -> bool {
    let pad = pad_material.trim();
    !pad.is_empty()
        && parse_material(pad, None)
            .map(|c| c.normalized_grade != saddle_grade)
            .unwrap_or(false)
}

/// 垫板拆行计划：拆行条件（命中表行 + 异材 + 牌号可解析）全部满足时由
/// [`plan_repad_split`] 产出，主行扣重与独立行落账共用同一份 `pad_wt`（重量守恒）
struct RepadSplitPlan {
    /// 垫板材质解析结果（独立行材质列与密度来源）
    pad_cls: MaterialClassification,
    /// 垫板展开中径（mm，壳体外径 + 垫板厚，弧长展开基准）
    unfold_dia_mm: f64,
    /// 垫板展开弧长（mm）
    arc_len_mm: f64,
    /// 垫板估算重量（kg）：主行扣减与独立行落账共用，守恒不重复
    pad_wt: f64,
    /// 垫板宽度 b4（mm，签核表行值）
    repad_width_mm: f64,
    /// 垫板厚度 t4（mm，签核表行值）
    repad_thickness_mm: f64,
}

/// 计算垫板拆行几何与估算重量（无表行/同材质/牌号不可解析时返回 `None` 不拆行）
///
/// 弧长沿垫板中径（壳体外径 + 垫板厚）展开：垫板外贴母壳，中性面半径为壳外半径 +
/// 垫板厚之半；包角取鞍座包角 α + 12° 搭接（NB/T 47065.1 常规口径，收窄到 120°~180°）。
#[must_use]
fn plan_repad_split(
    pad_material: &str,
    saddle_grade: &str,
    srec: Option<&'static SaddleStandardRecord>,
    shell_od_mm: f64,
    wrap_angle_deg: f64,
) -> Option<RepadSplitPlan> {
    let rec = srec?;
    if !repad_splits(pad_material, saddle_grade) {
        return None;
    }
    let pad_cls = parse_material(pad_material.trim(), None).ok()?;
    let pad_alpha_deg = (wrap_angle_deg + 12.0).clamp(120.0, 180.0);
    let unfold_dia_mm = shell_od_mm + rec.repad_thickness;
    let arc_len_mm = pad_alpha_deg / 360.0 * std::f64::consts::PI * unfold_dia_mm;
    let volume_m3 = arc_len_mm * rec.repad_width * rec.repad_thickness / 1.0e9;
    let pad_wt = volume_m3 * pad_cls.weld_metal_density_kg_m3;
    Some(RepadSplitPlan {
        pad_cls,
        unfold_dia_mm,
        arc_len_mm,
        pad_wt,
        repad_width_mm: rec.repad_width,
        repad_thickness_mm: rec.repad_thickness,
    })
}

/// 鞍座主行注记：整座外购判定 + 垫板拆行提示写入主行备注
///
/// 返回值供主行 `is_standard_purchased` 列与 `process_route`（外购入库 vs 下料组焊）使用；
/// `split_applied` 为真（已按 [`plan_repad_split`] 拆出独立行并扣重）时在 `remarks`
/// 尾部追加拆行与扣重提示。
#[must_use]
fn annotate_main_row(
    remarks: &mut String,
    srec: Option<&'static SaddleStandardRecord>,
    is_transport_saddle: bool,
    split_applied: bool,
) -> bool {
    if split_applied {
        if !remarks.is_empty() {
            remarks.push(' ');
        }
        remarks.push_str("垫板异材拆独立行（主行已扣垫板重）");
    }
    is_standard_purchased(srec, is_transport_saddle)
}

/// 鞍座主 BOM 行 + 垫板拆行（NB/T 47065.1-2018；自 [`super::builder_attachments`] 迁入）
///
/// 命中标准表行时整座外购；临时工装鞍座仍按车间工装口径并保留「(临时)」行名；
/// 垫板异材时另落一条独立 BOM 行并从主行扣除同一份垫板重（重量守恒）。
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
    // 壳体真实外径（mm）= 2×(Ri + δn)：轴线高与垫板展开共用含壁厚口径；无壁厚语义
    // 的父构件回退公称直径。桌面端 H=Do/2+h 即此口径，漏扣壁厚会把中心净高报大
    // 一个壁厚，导致标准鞍座合规校验误报高度超差。
    let shell_od_mm = ctx
        .parent_kind
        .nominal_thickness_mm()
        .filter(|t| *t > 0.0)
        .map(|t| 2.0 * (ctx.parent_inner_radius_mm + t))
        .unwrap_or_else(|| f64::from(parent_dn));
    let axis_h = (*center_height_mm - shell_od_mm * 0.5).max(0.0);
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
    let saddle_grade = att_cls.normalized_grade.clone();
    // 重量守恒：NB/T 47065.1 表行重量为「含垫板整座」口径；拆出独立垫板行时主行先扣
    // 同一份 pad_wt，确保「主行 + 垫板行」合计仍等于整座重量，总重与报价不重复累加
    let repad_plan = plan_repad_split(
        &spec.repad_material,
        &saddle_grade,
        saddle_ref,
        shell_od_mm,
        *wrap_angle_deg,
    );
    let main_wt = match &repad_plan {
        Some(plan) => (wt - plan.pad_wt).max(0.0),
        None => wt,
    };
    // 4B 批：命中 NB/T 47065.1 签核表行整座外购（临时工装除外）；垫板异材拆独立行
    let std_purchased = annotate_main_row(
        &mut saddle_remarks,
        saddle_ref,
        spec.is_transport_saddle,
        repad_plan.is_some(),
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
        unit_weight_kg: main_wt,
        total_weight_kg: main_wt,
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
    if let Some(plan) = repad_plan {
        push_repad_item(ctx.items, att, &plan, &saddle_grade);
    }
}

/// 垫板独立 BOM 行落账（`plan` 存在即拆行条件全部满足；主行已扣除同一份重量）
///
/// 重量 = 垫板展开弧长 × 宽 b4 × 厚 t4 × 板材密度（几何估算口径，标准表无弧长字段），
/// 弧长沿壳体中径展开（见 [`plan_repad_split`]）。
fn push_repad_item(
    items: &mut Vec<BomItem>,
    att: &Attachment,
    plan: &RepadSplitPlan,
    saddle_grade: &str,
) {
    items.push(BomItem {
        node_id: att.id,
        name: format!("{} 垫板", att.name),
        category: BomCategory::Saddle,
        material: plan.pad_cls.normalized_grade.clone(),
        material_group: plan.pad_cls.group.clone(),
        spec: format!(
            "NB/T 47065.1 垫板 b4={:.0} t4={:.1}",
            plan.repad_width_mm, plan.repad_thickness_mm
        ),
        cutting_size: format!(
            "弧长{:.0}×宽{:.0}×δ{:.1}（按壳中径 Φ{:.0} 展开）",
            plan.arc_len_mm,
            plan.repad_width_mm,
            plan.repad_thickness_mm,
            plan.unfold_dia_mm
        ),
        quantity: 1,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: plan.pad_wt,
        total_weight_kg: plan.pad_wt,
        weight_source: WeightSource::Estimated {
            basis: "NB/T 47065.1 标准表未录垫板弧长，按 α+12° 沿壳中径展开弧长×宽×厚估算（鞍座主行已扣除该重）"
                .to_string(),
        },
        outer_area_m2: 2.0 * plan.arc_len_mm * plan.repad_width_mm / 1.0e6,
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
    use super::super::BomBuilder;
    use super::*;
    use crate::FabQuoteError;
    use pv_kernel::evaluate_document;
    use pv_model::presets::preset_3e_128_kettle_exchanger;
    use pv_model::{MainComponentKind, NodeId, PvDocument, SaddleDetailSpec};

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

    /// 主行注记：外购判定透传 + 拆行扣重提示写入备注（保留既有备注前缀）
    #[test]
    fn annotate_main_row_marks_split_and_returns_purchase_flag() {
        let rec = StandardsCatalog::find_saddle("A", 120, 1000);
        let mut remarks = String::from("运输鞍座(临时)");
        let purchased = annotate_main_row(&mut remarks, rec, true, true);
        assert!(!purchased, "临时工装不外购");
        assert!(remarks.contains("垫板异材拆独立行"), "实际 {remarks}");
        assert!(remarks.contains("已扣垫板重"), "实际 {remarks}");
        assert!(remarks.starts_with("运输鞍座(临时)"), "既有备注保留");
        let mut clean = String::new();
        let purchased2 = annotate_main_row(&mut clean, rec, false, false);
        assert!(purchased2);
        assert!(clean.is_empty(), "未拆行无扣重提示");
    }

    /// 垫板拆行计划：弧长沿壳中径（壳外径 + 垫板厚）展开、几何估算口径、
    /// 同材质/无表行/未知牌号不产出计划（无依据不编造）
    #[test]
    fn repad_plan_unfolds_at_shell_mid_diameter() {
        let Some(rec) = StandardsCatalog::find_saddle("A", 120, 1000) else {
            return;
        };
        // DN1000 筒体 δ10 → 壳外径 1020，垫板中径 = 1020 + t4
        let shell_od = 1020.0;
        let plan = plan_repad_split("Q345R", "Q235B", Some(rec), shell_od, 120.0);
        let Some(plan) = plan else {
            return;
        };
        let expect_unfold = shell_od + rec.repad_thickness;
        let expect_arc = 132.0 / 360.0 * std::f64::consts::PI * expect_unfold;
        assert!(
            (plan.arc_len_mm - expect_arc).abs() < 1e-6,
            "弧长应按壳中径 Φ{expect_unfold} 展开：{}",
            plan.arc_len_mm
        );
        assert!(plan.pad_wt > 0.0, "垫板估算重应为正");
        assert!(
            plan.pad_wt < expect_arc * rec.repad_width * rec.repad_thickness / 1.0e9 * 8000.0,
            "估算重应与弧长×宽×厚×密度同量级"
        );
        let mut items = Vec::new();
        let att = fixture_attachment(612.0);
        push_repad_item(&mut items, &att, &plan, "Q235B");
        assert_eq!(items.len(), 1, "计划落 1 条垫板行");
        let row = &items[0];
        assert!(
            (row.unit_weight_kg - plan.pad_wt).abs() < 1e-12,
            "行重即计划重"
        );
        assert!(
            row.cutting_size.contains("壳中径"),
            "实际 {}",
            row.cutting_size
        );
        assert!(!row.is_standard_purchased, "垫板为车间下料件");
        assert!(row.name.ends_with("垫板"));
        assert!(row.remarks.contains("Q235B"), "备注应含鞍座本体材质");
        // 同材质 / 无表行 / 未知牌号均不拆
        assert!(
            plan_repad_split("Q345R", "Q345R", Some(rec), shell_od, 120.0).is_none(),
            "同材质垫板并入鞍座行"
        );
        assert!(
            plan_repad_split("Q345R", "Q235B", None, shell_od, 120.0).is_none(),
            "无表行时垫板尺寸无签核依据不拆"
        );
        assert!(
            plan_repad_split("不存在的牌号X", "Q235B", Some(rec), shell_od, 120.0).is_none(),
            "牌号不可解析不拆"
        );
    }

    /// 异材垫板拆行后「鞍座主行 + 垫板行」与标准整座重量守恒（误差 < 1e-6，绝不重复累加）
    #[test]
    fn repad_split_conserves_total_weight_with_standard_record() -> Result<(), FabQuoteError> {
        let Some(rec) = StandardsCatalog::find_saddle("A", 120, 1000) else {
            return Ok(());
        };
        // 壳体 Di1000×δ10 → Do=1020；H = Do/2 + h（本批统一含壁厚口径）
        let center_height = 1020.0 * 0.5 + rec.axis_height_h;
        let Some((doc, saddle_id)) = dn1000_saddle_fixture("Q345R", center_height) else {
            return Ok(());
        };
        let scene = evaluate_document(&doc);
        let bom = BomBuilder::build(&doc, &scene, false)?;
        let main = find_saddle_main_row(&bom.items, saddle_id)?;
        let pad = bom
            .items
            .iter()
            .find(|it| it.node_id == saddle_id && it.name.ends_with("垫板"))
            .ok_or_else(|| {
                FabQuoteError::InvalidParameter("夹具前提：缺少垫板独立行".to_string())
            })?;
        assert!(
            (main.unit_weight_kg + pad.unit_weight_kg - rec.weight_kg).abs() < 1e-6,
            "主行 {} + 垫板 {} 应守恒整座重量 {}",
            main.unit_weight_kg,
            pad.unit_weight_kg,
            rec.weight_kg
        );
        assert!(
            main.remarks.contains("已扣垫板重"),
            "主行备注应注明已扣独立垫板行重：{}",
            main.remarks
        );
        assert!(
            pad.unit_weight_kg > 0.0 && pad.unit_weight_kg < rec.weight_kg,
            "垫板行重应落在 (0, 整座重) 内"
        );
        Ok(())
    }

    /// 按 H = Do/2 + h（含壳壁厚）创建的标准鞍座走完整 BOM 链路不误报中心净高超差
    #[test]
    fn standard_saddle_with_thickness_aware_height_passes_conformance() -> Result<(), FabQuoteError>
    {
        let Some(rec) = StandardsCatalog::find_saddle("A", 120, 1000) else {
            return Ok(());
        };
        let center_height = 1020.0 * 0.5 + rec.axis_height_h;
        // 垫板同材质（Q235B）不拆行，聚焦轴线高校验断言
        let Some((doc, saddle_id)) = dn1000_saddle_fixture("Q235B", center_height) else {
            return Ok(());
        };
        let scene = evaluate_document(&doc);
        let bom = BomBuilder::build(&doc, &scene, false)?;
        let main = find_saddle_main_row(&bom.items, saddle_id)?;
        match &main.standard_status {
            StandardConformance::ModifiedFromStandard { deviations, .. } => assert!(
                !deviations.iter().any(|d| d.field.contains("中心净高")),
                "H=Do/2+h 含壁厚口径不得误报中心净高超差：{deviations:?}"
            ),
            StandardConformance::StandardExact { .. }
            | StandardConformance::CustomNonStandard { .. } => {}
        }
        Ok(())
    }

    /// DN1000×δ10 卧式筒体 + A 型 120° 标准鞍座夹具（垫板材质、轴线高可配）
    ///
    /// 标准表无 DN1000 A120 表行时返回 `None`（调用方跳过断言，不编造数据）。
    fn dn1000_saddle_fixture(
        repad_material: &str,
        center_height_mm: f64,
    ) -> Option<(PvDocument, NodeId)> {
        let rec = StandardsCatalog::find_saddle("A", 120, 1000)?;
        let mut doc = preset_3e_128_kettle_exchanger();
        let saddle_id = doc.alloc_id();
        let host = doc
            .assemblies
            .iter_mut()
            .flat_map(|assembly| assembly.main_chain.iter_mut())
            .find(|mc| matches!(mc.kind, MainComponentKind::Cylinder { .. }))?;
        if let MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            ..
        } = &mut host.kind
        {
            *inner_diameter_mm = 1000.0;
            *thickness_mm = 10.0;
        }
        host.attachments.push(Attachment {
            id: saddle_id,
            name: "鞍座 A1000-F".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Saddle {
                axial_offset_mm: 400.0,
                center_height_mm,
                wrap_angle_deg: rec.wrap_angle_deg,
                width_mm: rec.base_plate_len_b1,
                spec: SaddleDetailSpec {
                    saddle_type: "A".to_string(),
                    repad_material: repad_material.to_string(),
                    ..SaddleDetailSpec::default()
                },
            },
            visual: pv_model::PartVisual::default(),
            mfg: pv_model::MfgStatus::default(),
        });
        Some((doc, saddle_id))
    }

    fn find_saddle_main_row(
        items: &[BomItem],
        saddle_id: NodeId,
    ) -> Result<&BomItem, FabQuoteError> {
        items
            .iter()
            .find(|it| it.node_id == saddle_id && !it.name.ends_with("垫板"))
            .ok_or_else(|| FabQuoteError::InvalidParameter("夹具前提：缺少鞍座主行".to_string()))
    }

    fn fixture_attachment(center_height_mm: f64) -> Attachment {
        Attachment {
            id: 7_u64,
            name: "鞍座 A 1000-F".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Saddle {
                axial_offset_mm: 800.0,
                center_height_mm,
                wrap_angle_deg: 120.0,
                width_mm: 250.0,
                spec: SaddleDetailSpec::default(),
            },
            visual: pv_model::PartVisual::default(),
            mfg: pv_model::MfgStatus::default(),
        }
    }
}
