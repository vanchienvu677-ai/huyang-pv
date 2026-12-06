//! 标准化支座/吊耳/盘管支撑 BOM 精确核算与主体/垫板分材拆解
//!
//! 统一优先按 `AttachmentExtraSpec::std_model_code` 查询 `EAR_LUG_DETAIL_STANDARDS` /
//! `SP_LUG_COMBO_STANDARDS` / `find_leg_support_detail`，彻底摆脱“仅靠名称包含关键字”的脆性查表；
//! 若配置了独立的 `pad_material`，自动拆分垫板材料子项以确保主材/垫板采购与牌号组统计无误。

use super::builder::apply_conformance_mark;
use super::builder_attachments::AttachmentBomCtx;
use super::{BomCategory, BomItem, WeightSource};
use crate::material::{MaterialClassification, MaterialGroup, parse_material};
use pv_geom::PhysicalProps;
use pv_model::{Attachment, AttachmentKind, LegType, LiftingLugKind, StandardConformance};
use pv_standards::{
    CARBON_STEEL_DENSITY_KG_M3, EAR_LUG_SUPPORT_STANDARDS, EarLugActual, LegSupportActual,
    LiftingLugActual, StandardDimOverride, StandardsCatalog, check_ear_lug_conformance,
    check_leg_support_conformance, check_lifting_lug_conformance, find_ear_lug_detail_by_code,
    find_leg_support_detail, find_sp_lug_combo,
};

/// 耳式支座 BOM 聚合（支持全 24 档 `NB/T 47065.3` 细部表、标准代号持久化绑定及主体/垫板分材拆单）
pub(super) fn push_support_lug_bom(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    att_props: &PhysicalProps,
    att_cls: MaterialClassification,
    att_std_ov: Option<&StandardDimOverride>,
    count: u32,
) {
    let extra = ctx.doc.get_attachment_extra(att.id);
    let ear_detail = (!extra.std_model_code.trim().is_empty())
        .then(|| find_ear_lug_detail_by_code(&extra.std_model_code))
        .flatten()
        .or_else(|| {
            pv_standards::EAR_LUG_DETAIL_STANDARDS
                .iter()
                .find(|r| att.name.contains(r.model_code))
        });
    let ear_rec = ear_detail
        .and_then(|d| {
            EAR_LUG_SUPPORT_STANDARDS
                .iter()
                .find(|r| r.model_code == d.model_code)
        })
        .or_else(|| {
            EAR_LUG_SUPPORT_STANDARDS
                .iter()
                .find(|r| att.name.contains(r.model_code))
        });
    let ear_conf =
        check_ear_lug_conformance(ear_rec, ear_detail, EarLugActual::default(), att_std_ov);

    let (total_wt, mut src, code_str) = if let Some(det) = ear_detail {
        (
            det.mass_kg * f64::from(count),
            WeightSource::StandardTable {
                standard: format!("{} {} ×{count}", det.standard, det.model_code),
            },
            det.model_code.to_string(),
        )
    } else if let Some(rec) = ear_rec {
        (
            rec.unit_weight_kg * f64::from(count),
            WeightSource::StandardTable {
                standard: format!("{} {} ×{count}", rec.full_standard(), rec.model_code),
            },
            rec.model_code.to_string(),
        )
    } else {
        ctx.warnings.push(format!(
            "耳座「{}」未匹配 NB/T 47065.3 标准代号，BOM 暂按 3D 几何估算重，请人工核定单重",
            att.name
        ));
        (
            att_props.weight_kg,
            WeightSource::GeometricFallback,
            String::new(),
        )
    };

    let pad_wt_total = ear_detail
        .map(|d| {
            (d.pad_l3_mm * d.pad_b3_mm * d.pad_thk_d3_mm / 1e9)
                * CARBON_STEEL_DENSITY_KG_M3
                * f64::from(count)
        })
        .unwrap_or(0.0);
    let pad_mat_raw = extra.pad_material.trim();
    let split_pad = !pad_mat_raw.is_empty()
        && pad_wt_total > 0.2
        && !pad_mat_raw.eq_ignore_ascii_case(&att_cls.normalized_grade);

    let main_wt = if split_pad {
        (total_wt - pad_wt_total).max(1.0)
    } else {
        total_wt
    };
    let mut ear_remarks = String::new();
    apply_conformance_mark(&ear_conf, &mut src, &mut ear_remarks, true);
    if split_pad {
        if !ear_remarks.is_empty() {
            ear_remarks.push('；');
        }
        ear_remarks.push_str(&format!(
            "垫板材质 {pad_mat_raw}（×{count} 共 {pad_wt_total:.1}kg，单列下料）"
        ));
    }

    ctx.items.push(BomItem {
        node_id: att.id,
        name: if code_str.is_empty() || att.name.contains(&code_str) {
            att.name.clone()
        } else {
            format!("{} ({code_str})", att.name)
        },
        category: BomCategory::SupportAndRing,
        material: att_cls.normalized_grade,
        material_group: att_cls.group,
        spec: att.kind.spec_description(),
        cutting_size: format!("耳座本体 ×{count}"),
        quantity: count,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: main_wt / f64::from(count.max(1)),
        total_weight_kg: main_wt,
        weight_source: src.clone(),
        outer_area_m2: att_props.outer_area_m2,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "下料→组焊→涂装".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: ear_remarks,
        standard_status: ear_conf.clone(),
    });

    if split_pad && let Some(det) = ear_detail {
        let pad_cls =
            parse_material(pad_mat_raw, None).unwrap_or_else(|_| MaterialClassification {
                normalized_grade: pad_mat_raw.to_string(),
                group: MaterialGroup::UnknownMaterial(pad_mat_raw.to_string()),
                weld_metal_density_kg_m3: 0.0,
            });
        ctx.items.push(BomItem {
            node_id: att.id,
            name: format!("{}·补强垫板", att.name),
            category: BomCategory::SupportAndRing,
            material: pad_cls.normalized_grade,
            material_group: pad_cls.group,
            spec: format!(
                "{}×{}×{:.0} mm",
                det.pad_l3_mm as u32, det.pad_b3_mm as u32, det.pad_thk_d3_mm
            ),
            cutting_size: format!(
                "{:.0}×{:.0} δ{:.0}",
                det.pad_l3_mm, det.pad_b3_mm, det.pad_thk_d3_mm
            ),
            quantity: count,
            pipe_section_mm: None,
            net_length_mm: None,
            spare_quantity: 0,
            unit_weight_kg: pad_wt_total / f64::from(count.max(1)),
            total_weight_kg: pad_wt_total,
            weight_source: src,
            outer_area_m2: 0.0,
            inner_area_m2: 0.0,
            internal_volume_m3: 0.0,
            process_route: "卷弧→贴壳满焊".to_string(),
            nozzle_group: None,
            is_standard_purchased: false,
            bolt_count: None,
            extended_bolt_length_mm: None,
            remarks: format!("与壳体同材质组焊垫板（总重 {pad_wt_total:.1}kg）"),
            standard_status: ear_conf,
        });
    }
}

/// 腿式支座 BOM 聚合（修正 A/B/C 三型查找与持久化代号绑定）
pub(super) fn push_support_leg_bom(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    att_props: &PhysicalProps,
    att_cls: MaterialClassification,
    att_std_ov: Option<&StandardDimOverride>,
) {
    let AttachmentKind::SupportLeg {
        leg_type,
        count,
        section_size_mm,
        leg_height_mm,
        has_repad,
        ..
    } = att.kind
    else {
        return;
    };
    let extra = ctx.doc.get_attachment_extra(att.id);
    let is_pipe_leg = leg_type == LegType::TypeB
        || extra.std_model_code.starts_with('B')
        || att.name.contains("B型")
        || att.name.contains('Φ');
    let grp = if is_pipe_leg {
        "B"
    } else {
        match leg_type {
            LegType::TypeA => "A",
            LegType::TypeB => "B",
            LegType::TypeC => "C",
        }
    };
    let leg_rec = StandardsCatalog::find_leg_support(grp, section_size_mm);
    let leg_detail = if is_pipe_leg {
        find_leg_support_detail("B", ctx.parent_dn)
    } else if extra.std_model_code.starts_with('A') {
        find_leg_support_detail("A", ctx.parent_dn)
    } else {
        leg_rec.and_then(|r| {
            let official_type = if r.section_spec.contains('Φ') {
                "B"
            } else if r.section_spec.contains('H') || r.series_group == "C" {
                "C"
            } else {
                "A"
            };
            find_leg_support_detail(official_type, ctx.parent_dn)
        })
    };
    let leg_conf = check_leg_support_conformance(
        leg_rec,
        leg_detail,
        LegSupportActual {
            section_size_mm: Some(section_size_mm),
            height_mm: Some(leg_height_mm),
            base_width_mm: None,
        },
        att_std_ov,
    );
    let (wt, mut src) = if let Some(rec) = leg_rec {
        (
            rec.unit_weight_kg * f64::from(count),
            WeightSource::StandardTable {
                standard: format!(
                    "{} {} ({})",
                    rec.full_standard(),
                    rec.model_code,
                    rec.section_spec
                ),
            },
        )
    } else {
        (att_props.weight_kg, WeightSource::GeometricFallback)
    };
    let pad_mat_raw = extra.pad_material.trim();
    let pad_dims = if has_repad {
        leg_detail.map(|d| {
            let width = d.pad_width_mm.max(section_size_mm * 1.25);
            let length = d
                .pad_length_mm
                .max(140.0)
                .min((leg_height_mm * 0.45).max(140.0));
            (width, length)
        })
    } else {
        None
    };
    let pad_wt_total = pad_dims.map_or(0.0, |(width, length)| {
        width * length * 12.0 / 1e9 * CARBON_STEEL_DENSITY_KG_M3 * f64::from(count)
    });
    let split_pad = !pad_mat_raw.is_empty()
        && pad_wt_total > 0.0
        && !pad_mat_raw.eq_ignore_ascii_case(&att_cls.normalized_grade);
    // NB/T 47065.2-2018 detail records define the standard support mass without
    // the shell pad. Keep that sourced mass intact; pad mass is an additional,
    // separately estimated BOM line rather than a deduction from the support.
    let main_wt = if split_pad && matches!(&src, WeightSource::GeometricFallback) {
        // Geometry-derived support mass already contains its modeled shell pad;
        // remove that estimate before emitting the independent pad row.
        (wt - pad_wt_total).max(0.0)
    } else {
        wt
    };
    let mut leg_remarks = String::new();
    apply_conformance_mark(&leg_conf, &mut src, &mut leg_remarks, true);
    if split_pad {
        if !leg_remarks.is_empty() {
            leg_remarks.push('；');
        }
        leg_remarks.push_str(&format!(
            "垫板材质 {pad_mat_raw}（×{count} 共 {pad_wt_total:.1}kg，单列下料）"
        ));
    }
    ctx.items.push(BomItem {
        node_id: att.id,
        name: att.name.clone(),
        category: BomCategory::SupportAndRing,
        material: att_cls.normalized_grade,
        material_group: att_cls.group,
        spec: att.kind.spec_description(),
        cutting_size: format!("型材{section_size_mm:.0} L={leg_height_mm:.0}"),
        quantity: count,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: main_wt / f64::from(count.max(1)),
        total_weight_kg: main_wt,
        weight_source: src.clone(),
        outer_area_m2: att_props.outer_area_m2,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "型材下料→组焊→涂装".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: leg_remarks,
        standard_status: leg_conf.clone(),
    });

    if split_pad && let Some((pad_w, pad_l)) = pad_dims {
        let pad_cls =
            parse_material(pad_mat_raw, None).unwrap_or_else(|_| MaterialClassification {
                normalized_grade: pad_mat_raw.to_string(),
                group: MaterialGroup::UnknownMaterial(pad_mat_raw.to_string()),
                weld_metal_density_kg_m3: 0.0,
            });
        ctx.items.push(BomItem {
            node_id: att.id,
            name: format!("{}·支腿垫板", att.name),
            category: BomCategory::SupportAndRing,
            material: pad_cls.normalized_grade,
            material_group: pad_cls.group,
            spec: format!("{pad_w:.0}×{pad_l:.0}×12 mm"),
            cutting_size: format!("{pad_w:.0}×{pad_l:.0} δ12"),
            quantity: count,
            pipe_section_mm: None,
            net_length_mm: None,
            spare_quantity: 0,
            unit_weight_kg: pad_wt_total / f64::from(count.max(1)),
            total_weight_kg: pad_wt_total,
            weight_source: WeightSource::Estimated {
                basis: "按 NB/T 47065.2-2018 腿式支座垫板细部尺寸 × 12 mm 厚度 × 碳钢密度估算；垫板材质来自扩展参数".to_string(),
            },
            outer_area_m2: 0.0,
            inner_area_m2: 0.0,
            internal_volume_m3: 0.0,
            process_route: "卷弧→贴壳满焊".to_string(),
            nozzle_group: None,
            is_standard_purchased: false,
            bolt_count: None,
            extended_bolt_length_mm: None,
            remarks: "独立材质支腿垫板".to_string(),
            standard_status: leg_conf,
        });
    }
}

/// 吊耳 BOM 聚合（优先命中 HG/T 21574-2018 SP-1-3 等组合详表，精准匹配 5.4 kg 单重）
pub(super) fn push_lifting_lug_bom(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    att_props: &PhysicalProps,
    att_cls: MaterialClassification,
    att_std_ov: Option<&StandardDimOverride>,
) {
    let AttachmentKind::LiftingLug {
        lug_kind,
        count,
        rated_load_ton,
        projection_mm,
        sling_angle_deg,
        device_dn_mm,
        pin_shaft_dia_mm,
        ..
    } = att.kind
    else {
        return;
    };
    let extra = ctx.doc.get_attachment_extra(att.id);
    let code = match lug_kind {
        LiftingLugKind::PlateSide => "SP",
        LiftingLugKind::TrunnionShaft => "AX",
        LiftingLugKind::TopPlate => "TP",
        LiftingLugKind::TailLug => "TL",
    };
    let mut lifting_detail = String::new();
    if sling_angle_deg > 0.0 {
        lifting_detail.push_str(&format!(" θ{sling_angle_deg:.0}°"));
    }
    if device_dn_mm > 0.0 {
        lifting_detail.push_str(&format!(" DN{device_dn_mm:.0}"));
    }
    if pin_shaft_dia_mm > 0.0 {
        lifting_detail.push_str(&format!(" 销轴Φ{pin_shaft_dia_mm:.0}"));
    }
    let combo_hint = if !extra.std_model_code.trim().is_empty() {
        extra.std_model_code.as_str()
    } else {
        att.name.as_str()
    };
    let sp_combo = if matches!(lug_kind, LiftingLugKind::PlateSide) {
        find_sp_lug_combo(combo_hint, rated_load_ton)
    } else {
        None
    };
    let lug_rec = StandardsCatalog::find_lifting_lug(code, rated_load_ton);
    let lug_conf = check_lifting_lug_conformance(
        lug_rec,
        LiftingLugActual {
            projection_mm: (projection_mm > 0.0).then_some(projection_mm),
            thickness_or_dia_mm: None,
            pin_hole_dia_mm: None,
        },
        att_std_ov,
    );
    let (wt, mut src) = if let Some(combo) = sp_combo {
        (
            combo.unit_weight_kg * f64::from(count),
            WeightSource::StandardTable {
                standard: format!("{} {}", combo.standard, combo.designation),
            },
        )
    } else if let Some(rec) = lug_rec {
        (
            rec.unit_weight_kg * f64::from(count),
            WeightSource::StandardTable {
                standard: format!(
                    "{} {}-{:.0}t",
                    rec.full_standard(),
                    rec.lug_code,
                    rec.rated_load_ton
                ),
            },
        )
    } else {
        (att_props.weight_kg, WeightSource::GeometricFallback)
    };
    let mut lug_remarks = String::new();
    if sp_combo.is_none() {
        apply_conformance_mark(&lug_conf, &mut src, &mut lug_remarks, true);
    }
    let eff_status = if let Some(combo) = sp_combo {
        StandardConformance::StandardExact {
            standard: format!("{} {}", combo.standard, combo.designation),
        }
    } else {
        lug_conf
    };
    ctx.items.push(BomItem {
        node_id: att.id,
        name: att.name.clone(),
        category: BomCategory::SupportAndRing,
        material: att_cls.normalized_grade,
        material_group: att_cls.group,
        spec: att.kind.spec_description(),
        cutting_size: format!(
            "{} 外伸{projection_mm:.0}{lifting_detail}",
            sp_combo.map_or_else(
                || format!("{code}-{rated_load_ton:.0}t"),
                |c| c.designation.to_string()
            )
        ),
        quantity: count,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: wt / f64::from(count.max(1)),
        total_weight_kg: wt,
        weight_source: src,
        outer_area_m2: att_props.outer_area_m2,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "下料→机加孔→组焊".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: lug_remarks,
        standard_status: eff_status,
    });
}

/// 外盘管 U 型支撑卡子拆项计重（匹配工程详图 `δ=6` U 型卡子，默认按 Q235B 计）
pub(super) fn push_coil_supports_bom(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    pipe_dn_mm: f64,
) {
    let extra = ctx.doc.get_attachment_extra(att.id);
    if extra.coil_support_count == 0 {
        return;
    }
    let q = extra.coil_support_count;
    // 按工程详图 δ=6 凹弧卡板估算：DN<=40 默认 360×70×δ6 跨匝双持板（净面积扣 R18 半圆弧 ≈ 24,691 mm²，单重 ~1.16~1.19 kg）
    let (clip_w, clip_h, unit_wt) = if pipe_dn_mm <= 45.0 {
        let arc_cut = 0.5 * std::f64::consts::PI * (pipe_dn_mm * 0.5 + 1.0).powi(2);
        let net_area = (360.0 * 70.0 - arc_cut).max(18_000.0);
        let wt = (net_area * 6.0 / 1e9 * CARBON_STEEL_DENSITY_KG_M3).max(1.15);
        (70.0_f64, 360.0_f64, wt)
    } else {
        let h = (pipe_dn_mm + 18.0).clamp(54.0, 90.0);
        let w = (pipe_dn_mm * 0.5 + 18.0).clamp(28.0, 60.0);
        let wt = ((h * w * 0.85) * 6.0 / 1e9 * CARBON_STEEL_DENSITY_KG_M3).max(0.25);
        (w, h, wt)
    };
    let mat_raw = if extra.pad_material.trim().is_empty() {
        "Q235B"
    } else {
        extra.pad_material.trim()
    };
    let cls = parse_material(mat_raw, None).unwrap_or_else(|_| MaterialClassification {
        normalized_grade: mat_raw.to_string(),
        group: MaterialGroup::UnknownMaterial(mat_raw.to_string()),
        weld_metal_density_kg_m3: 0.0,
    });
    ctx.items.push(BomItem {
        node_id: att.id,
        name: format!("{}·盘管支撑卡", att.name),
        category: BomCategory::SupportAndRing,
        material: cls.normalized_grade,
        material_group: cls.group,
        spec: format!("δ=6 U型槽 R{:.0}", pipe_dn_mm * 0.5 + 1.0),
        cutting_size: format!("{clip_w:.0}×{clip_h:.0} δ6 ×{q}"),
        quantity: q,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: unit_wt,
        total_weight_kg: unit_wt * f64::from(q),
        weight_source: WeightSource::Estimated {
            basis: "按工程详图 U 型卡槽板几何展开重".to_string(),
        },
        outer_area_m2: 0.0,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "下料→槽口加工→贴壳点焊".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: format!("螺旋盘管周向均布支撑 {q} 件"),
        standard_status: StandardConformance::default(),
    });
}

/// 卸料/人孔内部防料滑脱挡板与定位挡块 BOM 子项
pub(super) fn push_manhole_baffle_bom(
    ctx: &mut AttachmentBomCtx<'_>,
    att: &Attachment,
    dn_mm: f64,
    att_cls: MaterialClassification,
) {
    let extra = ctx.doc.get_attachment_extra(att.id);
    if !extra.manhole_has_baffle_plate {
        return;
    }
    let dia = (dn_mm - 4.0).max(80.0);
    let blocks_wt = 6.0 * (20.0 * 20.0 * 20.0 / 1e9) * CARBON_STEEL_DENSITY_KG_M3;
    let unit_wt =
        std::f64::consts::PI * (dia / 2000.0).powi(2) * 0.012 * CARBON_STEEL_DENSITY_KG_M3
            + blocks_wt;
    ctx.items.push(BomItem {
        node_id: att.id,
        name: format!("{}·内部挡料板与挡块", att.name),
        category: BomCategory::SupportAndRing,
        material: att_cls.normalized_grade,
        material_group: att_cls.group,
        spec: format!("Φ{dia:.0} δ=12 + 内外各3-20×20×20"),
        cutting_size: format!("Φ{dia:.0}×12 挡板1 + 挡块6"),
        quantity: 1,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: unit_wt,
        total_weight_kg: unit_wt,
        weight_source: WeightSource::Estimated {
            basis: "按人孔内口直径截面积算得".to_string(),
        },
        outer_area_m2: 0.0,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "下料→点焊定位挡块".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: "随人孔内口装设防填料/床层倾泻".to_string(),
        standard_status: StandardConformance::default(),
    });
}

#[cfg(test)]
mod tests {
    use crate::FabQuoteError;
    use crate::bom::{BomBuilder, WeightSource};
    use pv_kernel::evaluate_document;
    use pv_model::presets::preset_3e_128_kettle_exchanger;
    use pv_model::{
        Attachment, AttachmentExtraSpec, AttachmentKind, LegType, LiftingLugKind, MainComponentKind,
    };

    #[test]
    fn bom_splits_b6_ear_lug_pad_material_and_hits_sp_1_3_weight() -> Result<(), FabQuoteError> {
        let mut doc = preset_3e_128_kettle_exchanger();
        let ear_id = doc.alloc_id();
        let sp_id = doc.alloc_id();
        let host = doc
            .assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
            .ok_or_else(|| FabQuoteError::InvalidParameter("缺少筒体".to_string()))?;

        host.attachments.push(Attachment {
            id: ear_id,
            name: "耳座 B6-I".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::SupportLug {
                axial_offset_mm: 500.0,
                count: 4,
                start_angle_deg: 45.0,
                slotted_hole: false,
            },
            visual: pv_model::PartVisual::default(),
            mfg: Default::default(),
        });
        host.attachments.push(Attachment {
            id: sp_id,
            name: "侧壁板式吊耳".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::LiftingLug {
                lug_kind: LiftingLugKind::PlateSide,
                count: 2,
                rated_load_ton: 3.0,
                axial_offset_mm: 1200.0,
                start_angle_deg: 90.0,
                projection_mm: 120.0,
                sling_angle_deg: 0.0,
                device_dn_mm: 1000.0,
                head_thk_mm: 12.0,
                pin_shaft_dia_mm: 30.0,
                head_kind_idx: 0,
            },
            visual: pv_model::PartVisual::default(),
            mfg: Default::default(),
        });

        doc.set_attachment_extra(
            ear_id,
            &AttachmentExtraSpec {
                std_model_code: "B6".to_string(),
                pad_material: "Q345R".to_string(),
                insulation_gap_mm: 158.0,
                ..Default::default()
            },
        );
        doc.set_attachment_extra(
            sp_id,
            &AttachmentExtraSpec {
                std_model_code: "SP-1-3".to_string(),
                mount_at_head_tangent: true,
                ..Default::default()
            },
        );

        let scene = evaluate_document(&doc);
        let bom = BomBuilder::build(&doc, &scene, false)?;
        let ear_main = bom
            .items
            .iter()
            .find(|it| it.node_id == ear_id && !it.name.contains("垫板"));
        let ear_pad = bom
            .items
            .iter()
            .find(|it| it.node_id == ear_id && it.name.contains("垫板"));
        assert!(ear_main.is_some(), "应生成 B6 耳座本体行");
        assert!(ear_pad.is_some(), "应生成 B6 独立 Q345R 垫板行");
        if let (Some(m), Some(p)) = (ear_main, ear_pad) {
            assert_eq!(m.material, "Q235B");
            assert_eq!(p.material, "Q345R");
            assert!((m.total_weight_kg + p.total_weight_kg - 53.9 * 4.0).abs() < 1.5);
        }

        let sp_item = bom.items.iter().find(|it| it.node_id == sp_id);
        assert!(sp_item.is_some(), "应生成 SP-1-3 吊耳行");
        if let Some(s) = sp_item {
            assert!(
                (s.unit_weight_kg - 5.4).abs() < 0.05,
                "SP-1-3 单重应命中 5.4kg, 实际 {}",
                s.unit_weight_kg
            );
            assert!(
                s.standard_status.is_exact(),
                "SP-1-3 应标定为 StandardExact"
            );
        }
        Ok(())
    }

    #[test]
    fn coil_support_clip_bom_matches_360x70_plate_unit_weight() -> Result<(), FabQuoteError> {
        use pv_model::{JacketKind, PartVisual};
        let mut doc = preset_3e_128_kettle_exchanger();
        let coil_id = doc.alloc_id();
        let host = doc
            .assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
            .ok_or_else(|| FabQuoteError::InvalidParameter("缺少筒体".to_string()))?;
        host.attachments.push(Attachment {
            id: coil_id,
            name: "底部加热盘管".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::ExternalJacketOrCoil {
                jacket_kind: JacketKind::HalfPipeCoil,
                axial_start_mm: 332.0,
                jacket_length_mm: 1212.0,
                gap_or_pipe_dn_mm: 34.0,
                wall_thickness_mm: 3.5,
                coil_pitch_mm: 173.2,
                jacket_radial_gap_mm: None,
                half_pipe_dn_mm: None,
            },
            visual: PartVisual::default(),
            mfg: Default::default(),
        });
        doc.set_attachment_extra(
            coil_id,
            &AttachmentExtraSpec {
                sub_mode: "full_pipe".to_string(),
                coil_support_count: 19,
                ..Default::default()
            },
        );
        let scene = evaluate_document(&doc);
        let bom = BomBuilder::build(&doc, &scene, false)?;
        let clip_item = bom
            .items
            .iter()
            .find(|it| it.node_id == coil_id && it.name.contains("盘管支撑卡"))
            .ok_or_else(|| {
                FabQuoteError::InvalidParameter("应生成盘管支撑卡 BOM 项".to_string())
            })?;
        assert_eq!(clip_item.quantity, 19);
        assert!(
            (1.15..=1.22).contains(&clip_item.unit_weight_kg),
            "DN34 盘管支撑卡单重应接近 1.16~1.19kg, 实际 {}",
            clip_item.unit_weight_kg
        );
        Ok(())
    }

    #[test]
    fn support_leg_pad_material_is_split_into_independent_bom_row() -> Result<(), FabQuoteError> {
        let mut doc = preset_3e_128_kettle_exchanger();
        let leg_id = doc.alloc_id();
        let host = doc
            .assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
            .ok_or_else(|| FabQuoteError::InvalidParameter("缺少筒体".to_string()))?;
        host.attachments.push(Attachment {
            id: leg_id,
            name: "腿式支座 A5×4".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::SupportLeg {
                leg_type: LegType::TypeA,
                count: 4,
                leg_height_mm: 1000.0,
                section_size_mm: 100.0,
                axial_offset_mm: 1200.0,
                start_angle_deg: 45.0,
                has_repad: true,
            },
            visual: pv_model::PartVisual::default(),
            mfg: Default::default(),
        });
        doc.set_attachment_extra(
            leg_id,
            &AttachmentExtraSpec {
                std_model_code: "A5".to_string(),
                pad_material: "Q345R".to_string(),
                ..Default::default()
            },
        );

        let scene = evaluate_document(&doc);
        let bom = BomBuilder::build(&doc, &scene, false)?;
        let pad = bom
            .items
            .iter()
            .find(|item| item.node_id == leg_id && item.name.contains("支腿垫板"))
            .ok_or_else(|| FabQuoteError::InvalidParameter("不同材质支腿垫板应单列".to_string()))?;
        let leg = bom
            .items
            .iter()
            .find(|item| item.node_id == leg_id && !item.name.contains("支腿垫板"))
            .ok_or_else(|| FabQuoteError::InvalidParameter("缺少支腿主体 BOM 行".to_string()))?;
        assert_eq!(pad.material, "Q345R");
        assert_eq!(pad.quantity, 4);
        assert!(pad.total_weight_kg > 0.0);
        assert!(matches!(&pad.weight_source, WeightSource::Estimated { .. }));
        // 支腿主体行重量口径：标准表质量不得被垫板估算扣减。
        // 注：型号/截面与标准表不完全一致时，一致性标记会把重量来源标为 Estimated，
        // 但重量数值仍取标准表单重，故此处校验数值口径而非来源枚举。
        assert!(
            leg.total_weight_kg >= 4.0 * 16.5,
            "垫板质量不能从标准表支腿质量中扣除，实际 {}",
            leg.total_weight_kg
        );
        assert!(pad.name.contains("支腿垫板"), "垫板应单列成行");
        Ok(())
    }
}
