//! 标准化 BOM 附属件明细聚合器（管口/法兰/鞍座/管束/支座/梯台/安全附件等）

use super::builder::apply_conformance_mark;
use super::{BomCategory, BomItem, WeightSource};
use crate::material::{MaterialGroup, parse_material};
use pv_kernel::EvaluatedScene;
use pv_lining::compute_extended_bolt_length;
use pv_model::{
    Attachment, AttachmentKind, AxialDatum, LegType, LiftingLugKind, NodeId, PvDocument,
    SafetyReliefKind, SightGlassKind, TowerInternalKind,
};
use pv_standards::{
    EAR_LUG_SUPPORT_STANDARDS, EarLugActual, FlangeStandard, FlangeType, LegSupportActual,
    LiftingLugActual, ManholeHandholeActual, SaddleActual, SightGlassActual, StandardConformance,
    StandardsCatalog, check_ear_lug_conformance, check_elbow_conformance,
    check_leg_support_conformance, check_lifting_lug_conformance,
    check_manhole_handhole_conformance, check_pipe_flange_conformance,
    check_pipe_gasket_conformance, check_saddle_conformance, check_sight_glass_conformance,
    check_stiffening_ring_conformance, find_ear_lug_detail_by_code, find_elbow,
    find_gasket_standard, find_leg_support_detail, find_structural_section,
};
use std::collections::BTreeSet;

pub(super) struct AttachmentBomCtx<'a> {
    pub doc: &'a PvDocument,
    pub scene: &'a EvaluatedScene,
    pub parent_dn: u32,
    pub saddle_use_solid_weight_override: bool,
    pub extend_bolts: bool,
    pub items: &'a mut Vec<BomItem>,
    pub warnings: &'a mut Vec<String>,
    pub internal_node_ids: &'a mut BTreeSet<NodeId>,
    pub tower_internal_ids: &'a mut BTreeSet<NodeId>,
    pub total_bolts: &'a mut u32,
}

pub(super) fn append_attachment_bom_items(att: &Attachment, ctx: &mut AttachmentBomCtx<'_>) {
    let doc = ctx.doc;
    let scene = ctx.scene;
    let parent_dn = ctx.parent_dn;
    let saddle_use_solid_weight_override = ctx.saddle_use_solid_weight_override;
    let extend_bolts = ctx.extend_bolts;
    let att_std_ov = doc.get_standard_override(att.id);
    let att_props = scene.props_by_id.get(&att.id).copied().unwrap_or_default();
    let att_cls = match parse_material(&att.material, None) {
        Ok(c) => c,
        Err(e) => {
            ctx.warnings.push(format!(
                "附属件「{}」{e}，标记为未知材料 (TBD) 禁止回退碳钢",
                att.name
            ));
            crate::material::MaterialClassification {
                normalized_grade: att.material.clone(),
                group: MaterialGroup::UnknownMaterial(att.material.clone()),
                weld_metal_density_kg_m3: if att.density_kg_m3 > 100.0 {
                    att.density_kg_m3
                } else {
                    0.0
                },
            }
        }
    };

    match &att.kind {
        AttachmentKind::Nozzle {
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            pn_mpa,
            is_manhole,
            flange_spec,
            ..
        } => {
            let grp_tag = Some(att.name.clone());
            if *is_manhole && !flange_spec.has_elbow && !flange_spec.is_class_series() {
                // 成套标准人孔（HG/T 21515~21526 / 21596~21599-2014，含常压人孔 PN=0）：按标准原表成套计重与螺栓计数
                let dn_u = dn_mm.round().max(100.0) as u32;
                let std_f = (!flange_spec.manhole_standard.trim().is_empty())
                    .then_some(flange_spec.manhole_standard.as_str());
                let face_f = if !flange_spec.manhole_facing.trim().is_empty() {
                    Some(flange_spec.manhole_facing.as_str())
                } else if !flange_spec.facing.trim().is_empty() {
                    Some(flange_spec.facing.as_str())
                } else {
                    None
                };
                let p_disp = flange_spec.pressure_display(*pn_mpa);
                let open_note = if flange_spec.manhole_open_dir.trim().is_empty() {
                    String::new()
                } else {
                    format!(" ({})", flange_spec.manhole_open_dir.trim())
                };
                let mh_rec = StandardsCatalog::find_manhole_handhole_exact(
                    false, std_f, face_f, dn_u, *pn_mpa,
                );
                let mh_conf = check_manhole_handhole_conformance(
                    mh_rec,
                    ManholeHandholeActual {
                        total_height_mm: (flange_spec.manhole_h1_mm > 0.0)
                            .then_some(flange_spec.manhole_h1_mm),
                        ..Default::default()
                    },
                    att_std_ov.as_ref(),
                );
                let (wt, mut wt_src, n_bolts, ext_len, cut_desc, mut remark_desc) = if let Some(
                    rec,
                ) = mh_rec
                {
                    *ctx.total_bolts = ctx.total_bolts.saturating_add(rec.bolt_count);
                    let ext = extend_bolts.then(|| {
                        compute_extended_bolt_length(rec.bolt_length_mm, doc.lining.thickness_mm, 2)
                            .recommended_bolt_length_mm
                    });
                    (
                        rec.mass_kg,
                        WeightSource::StandardTable {
                            standard: format!(
                                "{} 《{}》 DN{} {}",
                                rec.standard, rec.kind_label, rec.dn_mm, rec.facing
                            ),
                        },
                        Some(rec.bolt_count),
                        ext,
                        format!(
                            "{} DN{dn_mm:.0} {p_disp} {} {} L={projection_mm:.0}{open_note} 外购成套",
                            rec.standard, rec.facing, rec.open_mechanism
                        ),
                        format!(
                            "{} 螺栓{} 垫片{}",
                            rec.open_mechanism, rec.bolt_spec, rec.gasket_std
                        ),
                    )
                } else {
                    (
                        att_props.weight_kg,
                        WeightSource::GeometricFallback,
                        None,
                        None,
                        format!("DN{dn_mm:.0} {p_disp} L={projection_mm:.0}{open_note} 人孔组件"),
                        String::new(),
                    )
                };
                apply_conformance_mark(&mh_conf, &mut wt_src, &mut remark_desc, true);
                ctx.items.push(BomItem {
                    node_id: att.id,
                    name: att.name.clone(),
                    category: BomCategory::StandardFlange,
                    material: att_cls.normalized_grade,
                    material_group: att_cls.group,
                    spec: att.kind.spec_description(),
                    cutting_size: cut_desc,
                    quantity: 1,
                    spare_quantity: 0,
                    unit_weight_kg: wt,
                    total_weight_kg: wt,
                    weight_source: wt_src,
                    outer_area_m2: att_props.outer_area_m2,
                    inner_area_m2: att_props.inner_area_m2,
                    internal_volume_m3: att_props.internal_volume_m3,
                    process_route: "外购成套→开孔组焊".to_string(),
                    nozzle_group: grp_tag,
                    is_standard_purchased: true,
                    bolt_count: n_bolts,
                    extended_bolt_length_mm: ext_len,
                    remarks: remark_desc,
                    standard_status: mh_conf,
                });
            } else if *pn_mpa <= 0.0 && !flange_spec.is_class_series() {
                // 无焊法兰套管/裙座检查孔/排气孔：不查管法兰标准件，不计螺栓
                ctx.items.push(BomItem {
                    node_id: att.id,
                    name: att.name.clone(),
                    category: BomCategory::NozzlePipe,
                    material: att_cls.normalized_grade,
                    material_group: att_cls.group,
                    spec: att.kind.spec_description(),
                    cutting_size: format!(
                        "DN{dn_mm:.0} 壁厚{wall_thickness_mm:.1} L={projection_mm:.0} (无焊法兰套管)"
                    ),
                    quantity: 1,
                    spare_quantity: 0,
                    unit_weight_kg: att_props.weight_kg,
                    total_weight_kg: att_props.weight_kg,
                    weight_source: WeightSource::GeometricFallback,
                    outer_area_m2: att_props.outer_area_m2,
                    inner_area_m2: att_props.inner_area_m2,
                    internal_volume_m3: att_props.internal_volume_m3,
                    process_route: "切管→坡口→组焊".to_string(),
                    nozzle_group: grp_tag,
                    is_standard_purchased: false,
                    bolt_count: None,
                    extended_bolt_length_mm: None,
                    remarks: String::new(),
                    standard_status: StandardConformance::default(),
                });
            } else {
                let flg_std = if flange_spec.standard.contains("20623A") {
                    FlangeStandard::Hgt20623A_2009
                } else if flange_spec.standard.contains("20623B") {
                    FlangeStandard::Hgt20623B_2009
                } else if flange_spec.standard.contains("20615")
                    || flange_spec.standard.contains("9124.2")
                    || (flange_spec.standard.contains("3406") && flange_spec.is_class_series())
                {
                    FlangeStandard::Hgt20615_2009
                } else {
                    FlangeStandard::Hgt20592_2009
                };
                let flg_type = match flange_spec.flange_type.trim().to_ascii_uppercase().as_str() {
                    "SO" => FlangeType::SlipOn,
                    "PL" => FlangeType::PlateWeld,
                    "BL" => FlangeType::Blind,
                    "IF" => FlangeType::Integral,
                    "SW" => FlangeType::SocketWeld,
                    "TH" => FlangeType::Threaded,
                    "LFSE" => FlangeType::LooseRingWelded,
                    "PJ/SE" => FlangeType::LooseRingFlat,
                    "LWN" => FlangeType::LongWeldNeck,
                    _ => FlangeType::WeldNeck,
                };
                let query_p = if flange_spec.is_class_series() {
                    f64::from(flange_spec.class_rating.unwrap_or(150))
                } else {
                    (pn_mpa * 10.0).round()
                };
                let p_disp = flange_spec.pressure_display(*pn_mpa);
                // 配对 90° 弯头重预先核算：pv-kernel 已将弯头弧段计入 att_props.weight_kg，
                // 拆分独立弯头 BOM 行前须从基重中扣减，避免管口净重双计。
                let elbow_meta = if flange_spec.has_elbow {
                    let is_sr = flange_spec.elbow_radius_kind.eq_ignore_ascii_case("SR");
                    let elbow_code = if is_sr { "90°E(S)" } else { "90°E(L)" };
                    let elbow_desc = if is_sr {
                        "90°短半径弯头"
                    } else {
                        "90°长半径弯头"
                    };
                    let orient_note = if flange_spec.elbow_orient_deg.abs() > 0.5 {
                        format!(" U={:.0}°", flange_spec.elbow_orient_deg)
                    } else {
                        String::new()
                    };
                    // 弯曲半径取 pv-standards 单一真源（GB/T 12459 标准表），与 3D 内核、
                    // 管口弹窗共用，保证扣减量与几何实际计入量一致，杜绝双计/漏计。
                    let elbow_r_mm =
                        pv_standards::elbow_bend_radius_mm(*dn_mm, &flange_spec.elbow_radius_kind);
                    let elbow_arc_m = std::f64::consts::FRAC_PI_2 * (elbow_r_mm / 1000.0);
                    let wt = (std::f64::consts::PI
                        * ((*dn_mm + *wall_thickness_mm) / 1000.0)
                        * (*wall_thickness_mm / 1000.0)
                        * elbow_arc_m
                        * att_cls.weld_metal_density_kg_m3)
                        .max(0.5);
                    Some((elbow_code, elbow_desc, orient_note, wt))
                } else {
                    None
                };
                let elbow_wt_deduct = elbow_meta.as_ref().map_or(0.0, |(_, _, _, w)| *w);
                let base_nozzle_wt = (att_props.weight_kg - elbow_wt_deduct).max(0.0);

                let flg_spec_line = format!(
                    "DN{dn_mm:.0} {p_disp} {} {}",
                    flange_spec.flange_type, flange_spec.facing
                );
                let flg_rec_opt = StandardsCatalog::find_flange(flg_std, flg_type, query_p, *dn_mm)
                    .or_else(|| {
                        StandardsCatalog::find_flange_20592_wn((pn_mpa * 10.0).round(), *dn_mm)
                    });
                let pipe_series_b = matches!(
                    flange_spec.effective_pipe_series(),
                    pv_standards::PipeSeries::SeriesB
                );
                let (flange_wt, src, n_bolts, ext_len, flg_std_label) =
                    if let Some(frec) = flg_rec_opt {
                        let n_b = frec.bolt_count;
                        *ctx.total_bolts = ctx.total_bolts.saturating_add(n_b);
                        let ext = extend_bolts.then(|| {
                            compute_extended_bolt_length(
                                frec.flange_thickness * 2.8,
                                doc.lining.thickness_mm,
                                2,
                            )
                            .recommended_bolt_length_mm
                        });
                        let label = format!(
                            "{} {} {} {} DN{:.0}",
                            flange_spec.full_standard_citation(),
                            flange_spec.flange_type,
                            frec.pressure_str,
                            flange_spec.facing,
                            frec.dn_mm
                        );
                        if let Some(m) = frec.mass_kg {
                            (
                                m,
                                WeightSource::StandardTable {
                                    standard: label.clone(),
                                },
                                Some(n_b),
                                ext,
                                label,
                            )
                        } else {
                            (
                                base_nozzle_wt,
                                WeightSource::GeometricFallback,
                                Some(n_b),
                                ext,
                                label,
                            )
                        }
                    } else {
                        (
                            base_nozzle_wt,
                            WeightSource::GeometricFallback,
                            None,
                            None,
                            String::new(),
                        )
                    };
                let flg_conformance = check_pipe_flange_conformance(
                    flg_rec_opt,
                    &flg_std_label,
                    att_std_ov.as_ref(),
                    pipe_series_b,
                );

                // 法兰独立锻件材料分类（参考底模 PV 风格：接管与法兰支持独立分材）
                let flg_mat_raw = flange_spec.effective_flange_material(&att.material);
                let flg_cls = if flg_mat_raw == att.material {
                    att_cls.clone()
                } else {
                    match parse_material(flg_mat_raw, None) {
                        Ok(c) => c,
                        Err(e) => {
                            ctx.warnings.push(format!(
                                "接管「{}」独立法兰材料「{flg_mat_raw}」{e}，标记为未知材料 (TBD) 禁止回退接管材质",
                                att.name
                            ));
                            crate::material::MaterialClassification {
                                normalized_grade: flg_mat_raw.to_string(),
                                group: MaterialGroup::UnknownMaterial(flg_mat_raw.to_string()),
                                weld_metal_density_kg_m3: 0.0,
                            }
                        }
                    }
                };
                let mut pipe_cut_extra = String::new();
                if flange_spec.internal_projection_mm > 1.0 {
                    pipe_cut_extra.push_str(&format!(
                        " +内伸L2={:.0}",
                        flange_spec.internal_projection_mm
                    ));
                }
                if flange_spec.eccentricity_mm.abs() > 1.0 {
                    pipe_cut_extra.push_str(&format!(" 偏心E={:.0}", flange_spec.eccentricity_mm));
                }
                if !flange_spec.reinforce_type.trim().is_empty() {
                    pipe_cut_extra
                        .push_str(&format!(" 补强:{}", flange_spec.reinforce_type.trim()));
                }
                if (flange_spec.tilt_angle_deg - 90.0).abs() > 0.5 {
                    pipe_cut_extra.push_str(&format!(" α={:.0}°", flange_spec.tilt_angle_deg));
                }
                if *is_manhole && !flange_spec.manhole_open_dir.trim().is_empty() {
                    pipe_cut_extra.push_str(&format!(" ({})", flange_spec.manhole_open_dir.trim()));
                }

                // 若官标查到法兰重且小于扣除弯头后的接管+法兰基重，则分别拆分接管与外购法兰
                if matches!(src, WeightSource::StandardTable { .. }) && base_nozzle_wt > flange_wt {
                    let pipe_wt = (base_nozzle_wt - flange_wt).max(0.0);
                    ctx.items.push(BomItem {
                        node_id: att.id,
                        name: format!("{} 接管", att.name),
                        category: BomCategory::NozzlePipe,
                        material: att_cls.normalized_grade.clone(),
                        material_group: att_cls.group.clone(),
                        spec: att.kind.spec_description(),
                        cutting_size: format!("Φ{dn_mm:.0}×{wall_thickness_mm:.1} L={projection_mm:.0}{pipe_cut_extra}"),
                        quantity: 1,
                        spare_quantity: 0,
                        unit_weight_kg: pipe_wt,
                        total_weight_kg: pipe_wt,
                        weight_source: WeightSource::GeometricFallback,
                        outer_area_m2: att_props.outer_area_m2,
                        inner_area_m2: att_props.inner_area_m2,
                        internal_volume_m3: att_props.internal_volume_m3,
                        process_route: "切管→坡口→组焊".to_string(),
                        nozzle_group: grp_tag.clone(),
                        is_standard_purchased: false,
                        bolt_count: None,
                        extended_bolt_length_mm: None,
                        remarks: String::new(),
                        standard_status: StandardConformance::default(),
                    });
                    let mut flg_wt_src = src;
                    let mut flg_remarks = String::new();
                    apply_conformance_mark(
                        &flg_conformance,
                        &mut flg_wt_src,
                        &mut flg_remarks,
                        true,
                    );
                    ctx.items.push(BomItem {
                        node_id: att.id,
                        name: format!("{} 管法兰", att.name),
                        category: BomCategory::StandardFlange,
                        material: flg_cls.normalized_grade.clone(),
                        material_group: flg_cls.group.clone(),
                        spec: flg_spec_line.clone(),
                        cutting_size: format!("{flg_spec_line} 外购标准件"),
                        quantity: 1,
                        spare_quantity: 0,
                        unit_weight_kg: flange_wt,
                        total_weight_kg: flange_wt,
                        weight_source: flg_wt_src,
                        outer_area_m2: 0.0,
                        inner_area_m2: 0.0,
                        internal_volume_m3: 0.0,
                        process_route: "外购入库→复验".to_string(),
                        nozzle_group: grp_tag.clone(),
                        is_standard_purchased: true,
                        bolt_count: n_bolts,
                        extended_bolt_length_mm: ext_len,
                        remarks: flg_remarks,
                        standard_status: flg_conformance.clone(),
                    });
                } else {
                    let mut flg_wt_src = src;
                    let mut flg_remarks = String::new();
                    apply_conformance_mark(
                        &flg_conformance,
                        &mut flg_wt_src,
                        &mut flg_remarks,
                        true,
                    );
                    ctx.items.push(BomItem {
                        node_id: att.id,
                        name: att.name.clone(),
                        category: BomCategory::StandardFlange,
                        material: flg_cls.normalized_grade.clone(),
                        material_group: flg_cls.group.clone(),
                        spec: att.kind.spec_description(),
                        cutting_size: format!(
                            "{flg_spec_line} L={projection_mm:.0}{pipe_cut_extra}"
                        ),
                        quantity: 1,
                        spare_quantity: 0,
                        unit_weight_kg: flange_wt,
                        total_weight_kg: flange_wt,
                        weight_source: flg_wt_src,
                        outer_area_m2: att_props.outer_area_m2,
                        inner_area_m2: att_props.inner_area_m2,
                        internal_volume_m3: att_props.internal_volume_m3,
                        process_route: "外购法兰+切管组焊".to_string(),
                        nozzle_group: grp_tag.clone(),
                        is_standard_purchased: true,
                        bolt_count: n_bolts,
                        extended_bolt_length_mm: ext_len,
                        remarks: flg_remarks,
                        standard_status: flg_conformance.clone(),
                    });
                }
                // 管口配对密封垫片与双头螺柱/螺母成套明细行（仅带盲板/人孔/显式单配紧固件且无90°弯头时生成）
                let has_blind = flange_spec.has_effective_blind_flange(*is_manhole);
                let has_mating = flange_spec.has_effective_gasket_and_bolts(*is_manhole);
                if has_mating {
                    let is_class_series = flange_spec.is_class_series();
                    let gasket_std_str = if is_class_series {
                        "HG/T 20633-2009 《钢制管法兰用缠绕式垫片》"
                    } else {
                        "HG/T 20610-2009 《钢制管法兰用缠绕式垫片(PN系列)》"
                    };
                    let fastener_std_code = if is_class_series {
                        "HG/T 20634-2009"
                    } else {
                        "HG/T 20613-2009"
                    };
                    let fastener_std_str = if is_class_series {
                        "HG/T 20634-2009 《钢制管法兰用紧固件》"
                    } else {
                        "HG/T 20613-2009 《钢制管法兰用紧固件(PN系列)》"
                    };
                    let gasket_wt = ((*dn_mm / 100.0) * 0.18).clamp(0.05, 4.5);
                    let gasket_mat = if doc.meta.material_preset.gasket.trim().is_empty() {
                        "304缠绕垫".to_string()
                    } else {
                        doc.meta.material_preset.gasket.trim().to_string()
                    };
                    let dn_u32 = dn_mm.round().max(0.0) as u32;
                    let gasket_rec =
                        find_gasket_standard(dn_u32, true).filter(|r| r.dn_mm == dn_u32);
                    let gasket_std_ov = doc.get_sub_standard_override(att.id, "gasket");
                    let gasket_conf = check_pipe_gasket_conformance(
                        gasket_rec,
                        gasket_std_str,
                        gasket_std_ov.as_ref(),
                    );
                    let mut gasket_wt_src = WeightSource::Estimated {
                        basis: format!(
                            "{gasket_std_str}（标准规定结构型式，未给单重，按 DN 经验公式估算）"
                        ),
                    };
                    let mut gasket_remarks = String::new();
                    apply_conformance_mark(
                        &gasket_conf,
                        &mut gasket_wt_src,
                        &mut gasket_remarks,
                        gasket_std_ov
                            .as_ref()
                            .is_some_and(|o| o.force_custom_nonstandard),
                    );
                    ctx.items.push(BomItem {
                        node_id: att.id,
                        name: format!("{} 垫片", att.name),
                        category: BomCategory::Gasket,
                        material: gasket_mat,
                        material_group: MaterialGroup::NonWeldable,
                        spec: format!("DN{dn_mm:.0} {p_disp} {}", flange_spec.facing),
                        cutting_size: format!("DN{dn_mm:.0}-{p_disp} 外购标准件"),
                        quantity: 1,
                        spare_quantity: 0,
                        unit_weight_kg: gasket_wt,
                        total_weight_kg: gasket_wt,
                        weight_source: gasket_wt_src,
                        outer_area_m2: 0.0,
                        inner_area_m2: 0.0,
                        internal_volume_m3: 0.0,
                        process_route: "外购入库→复验".to_string(),
                        nozzle_group: grp_tag.clone(),
                        is_standard_purchased: true,
                        bolt_count: None,
                        extended_bolt_length_mm: None,
                        remarks: gasket_remarks,
                        standard_status: gasket_conf,
                    });
                    if let Some(nb) = n_bolts
                        && nb > 0
                    {
                        let stud_mat = if doc.meta.material_preset.fastener_bolt.trim().is_empty() {
                            "35CrMoA".to_string()
                        } else {
                            doc.meta.material_preset.fastener_bolt.trim().to_string()
                        };
                        let stud_unit_wt = ((*dn_mm / 150.0) * 0.45).clamp(0.15, 3.2);
                        ctx.items.push(BomItem {
                            node_id: att.id,
                            name: format!("{} 螺柱/螺母", att.name),
                            category: BomCategory::StandardFlange,
                            material: stud_mat,
                            material_group: MaterialGroup::CarbonSteel,
                            spec: format!("DN{dn_mm:.0} {p_disp} 全螺纹螺柱配双螺母 ×{nb}"),
                            cutting_size: ext_len.map_or_else(
                                || format!("{fastener_std_code} 成套紧固件 ×{nb}"),
                                |l| format!("内衬加长 L={l:.0}mm ×{nb}"),
                            ),
                            quantity: nb,
                            spare_quantity: 0,
                            unit_weight_kg: stud_unit_wt,
                            total_weight_kg: stud_unit_wt * f64::from(nb),
                            weight_source: WeightSource::Estimated {
                                basis: format!(
                                    "{fastener_std_str}（成套标准，未给单重，按 DN 经验公式估算）"
                                ),
                            },
                            outer_area_m2: 0.0,
                            inner_area_m2: 0.0,
                            internal_volume_m3: 0.0,
                            process_route: "外购入库→复验".to_string(),
                            nozzle_group: grp_tag.clone(),
                            is_standard_purchased: true,
                            bolt_count: None,
                            extended_bolt_length_mm: ext_len,
                            remarks: String::new(),
                            standard_status: StandardConformance::StandardExact {
                                standard: fastener_std_code.to_string(),
                            },
                        });
                    }
                }
                // 配对盲板法兰盖 (BL) 独立 BOM 行
                if has_blind {
                    let bl_rec =
                        StandardsCatalog::find_flange(flg_std, FlangeType::Blind, query_p, *dn_mm);
                    let bl_wt = bl_rec
                        .and_then(|r| r.mass_kg)
                        .unwrap_or((flange_wt * 0.95).max(1.0));
                    let bl_std_label =
                        format!("{} BL DN{dn_mm:.0}", flange_spec.full_standard_citation());
                    let blind_std_ov = doc.get_sub_standard_override(att.id, "blind");
                    let bl_conf = check_pipe_flange_conformance(
                        bl_rec,
                        &bl_std_label,
                        blind_std_ov.as_ref(),
                        pipe_series_b,
                    );
                    let mut bl_wt_src = if bl_rec.is_some() {
                        WeightSource::StandardTable {
                            standard: bl_std_label,
                        }
                    } else {
                        WeightSource::GeometricFallback
                    };
                    let mut bl_remarks = String::new();
                    apply_conformance_mark(&bl_conf, &mut bl_wt_src, &mut bl_remarks, true);
                    ctx.items.push(BomItem {
                        node_id: att.id,
                        name: format!("{} 法兰盖(BL)", att.name),
                        category: BomCategory::StandardFlange,
                        material: flg_cls.normalized_grade.clone(),
                        material_group: flg_cls.group.clone(),
                        spec: format!("DN{dn_mm:.0} {p_disp} BL {}", flange_spec.facing),
                        cutting_size: format!(
                            "{} BL 外购标准件",
                            flange_spec.short_standard_label()
                        ),
                        quantity: 1,
                        spare_quantity: 0,
                        unit_weight_kg: bl_wt,
                        total_weight_kg: bl_wt,
                        weight_source: bl_wt_src,
                        outer_area_m2: 0.0,
                        inner_area_m2: 0.0,
                        internal_volume_m3: 0.0,
                        process_route: "外购入库→复验".to_string(),
                        nozzle_group: grp_tag.clone(),
                        is_standard_purchased: true,
                        bolt_count: None,
                        extended_bolt_length_mm: None,
                        remarks: bl_remarks,
                        standard_status: bl_conf,
                    });
                }
                // 配对 90° 弯头 (GB/T 12459-2017，区分 LR=1.5D 长半径 / SR=1.0D 短半径) 独立 BOM 行
                if let Some((elbow_code, elbow_desc, orient_note, elbow_wt)) = elbow_meta {
                    let is_sr = flange_spec.elbow_radius_kind.eq_ignore_ascii_case("SR");
                    let elbow_rec = find_elbow(dn_mm.round().max(0.0) as u32);
                    let elbow_std_str = if flange_spec.elbow_standard.trim().is_empty() {
                        format!("GB/T 12459-2017 {elbow_desc} DN{dn_mm:.0}")
                    } else {
                        format!(
                            "{} {elbow_desc} DN{dn_mm:.0}",
                            flange_spec.elbow_standard.trim()
                        )
                    };
                    let elbow_std_ov = doc.get_sub_standard_override(att.id, "elbow");
                    let elbow_conf = check_elbow_conformance(
                        elbow_rec,
                        &elbow_std_str,
                        is_sr,
                        pipe_series_b,
                        None,
                        None,
                        elbow_std_ov.as_ref(),
                    );
                    let mut elbow_wt_src = WeightSource::GeometricFallback;
                    let mut elbow_remarks = String::new();
                    apply_conformance_mark(
                        &elbow_conf,
                        &mut elbow_wt_src,
                        &mut elbow_remarks,
                        elbow_std_ov.is_some() || elbow_rec.is_none(),
                    );
                    ctx.items.push(BomItem {
                        node_id: att.id,
                        name: format!("{} 90°弯头", att.name),
                        category: BomCategory::NozzlePipe,
                        material: att_cls.normalized_grade.clone(),
                        material_group: att_cls.group.clone(),
                        spec: format!("{elbow_code} DN{dn_mm:.0}×{wall_thickness_mm:.1} GB/T 12459-2017{orient_note}"),
                        cutting_size: format!("GB/T 12459-2017 {elbow_desc} DN{dn_mm:.0}{orient_note}"),
                        quantity: 1,
                        spare_quantity: 0,
                        unit_weight_kg: elbow_wt,
                        total_weight_kg: elbow_wt,
                        weight_source: elbow_wt_src,
                        outer_area_m2: 0.0,
                        inner_area_m2: 0.0,
                        internal_volume_m3: 0.0,
                        process_route: "外购入库→坡口→组焊".to_string(),
                        nozzle_group: grp_tag,
                        is_standard_purchased: true,
                        bolt_count: None,
                        extended_bolt_length_mm: None,
                        remarks: elbow_remarks,
                        standard_status: elbow_conf,
                    });
                }
            }
        }
        AttachmentKind::Saddle {
            wrap_angle_deg,
            center_height_mm,
            width_mm,
            spec,
            ..
        } => {
            let angle = wrap_angle_deg.round().max(0.0) as u32;
            let req_type = if spec.saddle_type.trim().is_empty() {
                "BI"
            } else {
                spec.saddle_type.trim()
            };
            let srec_opt = if !saddle_use_solid_weight_override {
                StandardsCatalog::find_saddle(req_type, angle, parent_dn)
                    .or_else(|| StandardsCatalog::find_saddle("BI", angle, parent_dn))
                    .or_else(|| StandardsCatalog::find_saddle("A", angle, parent_dn))
                    .or_else(|| StandardsCatalog::find_saddle("BII", angle, parent_dn))
            } else {
                None
            };
            let saddle_ref = srec_opt.or_else(|| {
                StandardsCatalog::find_saddle(req_type, angle, parent_dn)
                    .or_else(|| StandardsCatalog::find_saddle("BI", angle, parent_dn))
                    .or_else(|| StandardsCatalog::find_saddle("A", angle, parent_dn))
                    .or_else(|| StandardsCatalog::find_saddle("BII", angle, parent_dn))
            });
            let axis_h = (*center_height_mm - f64::from(parent_dn) * 0.5).max(0.0);
            let saddle_conf = check_saddle_conformance(
                saddle_ref,
                SaddleActual {
                    axis_height_h_mm: (axis_h > 0.0).then_some(axis_h),
                    wrap_angle_deg: (*wrap_angle_deg > 0.0).then_some(*wrap_angle_deg),
                    base_plate_len_b1_mm: (*width_mm > 0.0).then_some(*width_mm),
                    base_plate_width_b2_mm: None,
                },
                att_std_ov.as_ref(),
            );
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
            apply_conformance_mark(
                &saddle_conf,
                &mut src,
                &mut saddle_remarks,
                saddle_use_solid_weight_override || saddle_ref.is_none(),
            );
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::Saddle,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "{req_type}型({end_lbl}) 宽{width_mm:.0} H={center_height_mm:.0} {wrap_angle_deg:.0}°{pad_note}"
                ),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: wt,
                total_weight_kg: wt,
                weight_source: src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "下料→组焊→消应力".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: saddle_remarks,
                standard_status: saddle_conf,
            });
        }
        AttachmentKind::TubeBundle {
            tube_od_mm,
            tube_wall_thickness_mm,
            length_mm,
            baffle_count,
            ..
        } => {
            ctx.internal_node_ids.insert(att.id);
            let wt =
                pv_model::effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::TubeBundle,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "Φ{tube_od_mm:.0}×{wt:.1} L={length_mm:.0} ({baffle_count}折流板)"
                ),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::GeometricFallback,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: att_props.inner_area_m2,
                internal_volume_m3: att_props.internal_volume_m3,
                process_route: "切管→穿管→胀焊→试压 (GB/T 151-2014)".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::SupportLug { count, .. } => {
            let ear_rec = EAR_LUG_SUPPORT_STANDARDS
                .iter()
                .find(|r| att.name.contains(r.model_code));
            let ear_detail = ear_rec.and_then(|r| find_ear_lug_detail_by_code(r.model_code));
            let ear_conf = check_ear_lug_conformance(
                ear_rec,
                ear_detail,
                EarLugActual::default(),
                att_std_ov.as_ref(),
            );
            let (wt, mut src) = if let Some(rec) = ear_rec {
                (
                    rec.unit_weight_kg * f64::from(*count),
                    WeightSource::StandardTable {
                        standard: format!("{} {} ×{count}", rec.full_standard(), rec.model_code),
                    },
                )
            } else {
                ctx.warnings.push(format!(
                    "耳座「{}」名称未匹配 NB/T 47065.3 标准代号，BOM 暂按 3D 几何估算重，请人工核定单重",
                    att.name
                ));
                (att_props.weight_kg, WeightSource::GeometricFallback)
            };
            let mut ear_remarks = String::new();
            apply_conformance_mark(&ear_conf, &mut src, &mut ear_remarks, true);
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("耳座组件 ×{count}"),
                quantity: *count,
                spare_quantity: 0,
                unit_weight_kg: wt / f64::from((*count).max(1)),
                total_weight_kg: wt,
                weight_source: src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "下料→组焊→涂装".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: ear_remarks,
                standard_status: ear_conf,
            });
        }
        AttachmentKind::SupportLeg {
            leg_type,
            count,
            section_size_mm,
            leg_height_mm,
            ..
        } => {
            let grp = match leg_type {
                LegType::TypeA => "A",
                LegType::TypeC => "C",
            };
            let leg_rec = StandardsCatalog::find_leg_support(grp, *section_size_mm);
            let leg_detail = leg_rec.and_then(|r| {
                let official_type = if r.section_spec.contains('Φ') {
                    "B"
                } else if r.section_spec.contains('H') || r.series_group == "C" {
                    "C"
                } else {
                    "A"
                };
                find_leg_support_detail(official_type, parent_dn)
            });
            let leg_conf = check_leg_support_conformance(
                leg_rec,
                leg_detail,
                LegSupportActual {
                    section_size_mm: Some(*section_size_mm),
                    height_mm: Some(*leg_height_mm),
                    base_width_mm: None,
                },
                att_std_ov.as_ref(),
            );
            let (wt, mut src) = if let Some(rec) = leg_rec {
                (
                    rec.unit_weight_kg * f64::from(*count),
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
            let mut leg_remarks = String::new();
            apply_conformance_mark(&leg_conf, &mut src, &mut leg_remarks, true);
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("型材{section_size_mm:.0} L={leg_height_mm:.0}"),
                quantity: *count,
                spare_quantity: 0,
                unit_weight_kg: wt / f64::from((*count).max(1)),
                total_weight_kg: wt,
                weight_source: src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "型材下料→组焊→涂装".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: leg_remarks,
                standard_status: leg_conf,
            });
        }
        AttachmentKind::LiftingLug {
            lug_kind,
            count,
            rated_load_ton,
            projection_mm,
            sling_angle_deg,
            device_dn_mm,
            pin_shaft_dia_mm,
            ..
        } => {
            let code = match lug_kind {
                LiftingLugKind::PlateSide => "SP",
                LiftingLugKind::TrunnionShaft => "AX",
                LiftingLugKind::TopPlate => "TP",
                LiftingLugKind::TailLug => "TL",
            };
            // 吊装细部随 BOM 明细透出：吊索角（影响单耳载荷）、设备 DN（L₂/C 计算输入）与销轴径（挤压校核输入）
            let mut lifting_detail = String::new();
            if *sling_angle_deg > 0.0 {
                lifting_detail.push_str(&format!(" θ{sling_angle_deg:.0}°"));
            }
            if *device_dn_mm > 0.0 {
                lifting_detail.push_str(&format!(" DN{device_dn_mm:.0}"));
            }
            if *pin_shaft_dia_mm > 0.0 {
                lifting_detail.push_str(&format!(" 销轴Φ{pin_shaft_dia_mm:.0}"));
            }
            let lug_rec = StandardsCatalog::find_lifting_lug(code, *rated_load_ton);
            let lug_conf = check_lifting_lug_conformance(
                lug_rec,
                LiftingLugActual {
                    projection_mm: (*projection_mm > 0.0).then_some(*projection_mm),
                    thickness_or_dia_mm: None,
                    pin_hole_dia_mm: None,
                },
                att_std_ov.as_ref(),
            );
            let (wt, mut src) = if let Some(rec) = lug_rec {
                (
                    rec.unit_weight_kg * f64::from(*count),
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
            apply_conformance_mark(&lug_conf, &mut src, &mut lug_remarks, true);
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "{code}-{rated_load_ton:.0}t 外伸{projection_mm:.0}{lifting_detail}"
                ),
                quantity: *count,
                spare_quantity: 0,
                unit_weight_kg: wt / f64::from((*count).max(1)),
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
                standard_status: lug_conf,
            });
        }
        AttachmentKind::SightGlass {
            glass_kind,
            dn_mm,
            slot_length_mm,
            pn_mpa,
            glass_material,
            flange_material,
            ..
        } => {
            // 视镜属独立标准件分类，不与管法兰混列
            let is_oblong = *glass_kind == SightGlassKind::Oblong;
            let dn = dn_mm.round().max(50.0) as u32;
            let pn_bar = (pn_mpa * 10.0).round().max(6.0) as u32;
            let sg_rec = StandardsCatalog::find_sight_glass(is_oblong, dn, pn_bar);
            let sg_conf = check_sight_glass_conformance(
                sg_rec,
                SightGlassActual {
                    outer_dia_or_width_mm: None,
                    slot_length_mm: (is_oblong && *slot_length_mm > 0.0).then_some(*slot_length_mm),
                    bolt_count: None,
                },
                att_std_ov.as_ref(),
            );
            let (wt, mut src, n_bolts) = if let Some(rec) = sg_rec {
                *ctx.total_bolts = ctx.total_bolts.saturating_add(rec.bolt_count);
                (
                    rec.unit_weight_kg,
                    WeightSource::StandardTable {
                        standard: format!(
                            "{} DN{} PN{}",
                            rec.full_standard(),
                            rec.dn_mm,
                            rec.pn_bar
                        ),
                    },
                    Some(rec.bolt_count),
                )
            } else {
                (att_props.weight_kg, WeightSource::GeometricFallback, None)
            };
            let mut sg_notes = Vec::new();
            if !glass_material.trim().is_empty() {
                sg_notes.push(format!("玻璃:{}", glass_material.trim()));
            }
            if !flange_material.trim().is_empty() {
                sg_notes.push(format!("法兰:{}", flange_material.trim()));
            }
            let mut sg_remarks = sg_notes.join(" ");
            apply_conformance_mark(&sg_conf, &mut src, &mut sg_remarks, true);
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SightGlassStandard,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("DN{dn_mm:.0} PN{pn_mpa:.1} 外购成套"),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: wt,
                total_weight_kg: wt,
                weight_source: src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "外购入库→复验".to_string(),
                nozzle_group: Some(att.name.clone()),
                is_standard_purchased: true,
                bolt_count: n_bolts,
                extended_bolt_length_mm: None,
                remarks: sg_remarks,
                standard_status: sg_conf,
            });
        }
        AttachmentKind::TowerInternal {
            internal_kind,
            diameter_mm,
            layer_count,
            support_ring_width_mm,
            support_ring_thickness_mm,
            downcomer_thickness_mm,
            packing_material,
            packing_bulk_density_kg_m3,
            ..
        } => {
            ctx.internal_node_ids.insert(att.id);
            ctx.tower_internal_ids.insert(att.id);
            let src = if *internal_kind == TowerInternalKind::MeshDemister {
                if let Some(rec) = StandardsCatalog::find_demister("SP") {
                    WeightSource::StandardTable {
                        standard: format!("{} {}型", rec.full_standard(), rec.mesh_type),
                    }
                } else {
                    WeightSource::GeometricFallback
                }
            } else {
                WeightSource::GeometricFallback
            };
            let mut ti_notes = Vec::new();
            if *support_ring_width_mm > 0.0 && *support_ring_thickness_mm > 0.0 {
                ti_notes.push(format!(
                    "支撑圈W{support_ring_width_mm:.0}×T{support_ring_thickness_mm:.0}"
                ));
            }
            if *internal_kind == TowerInternalKind::SieveTray && *downcomer_thickness_mm > 0.0 {
                ti_notes.push(format!("降液板厚{downcomer_thickness_mm:.1}mm"));
            }
            if *internal_kind == TowerInternalKind::StructuredPacking {
                if !packing_material.trim().is_empty() {
                    ti_notes.push(format!("填料:{}", packing_material.trim()));
                }
                if *packing_bulk_density_kg_m3 > 0.0 {
                    ti_notes.push(format!("堆密度{packing_bulk_density_kg_m3:.0}kg/m³"));
                }
            }
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("Φ{diameter_mm:.0} ×{layer_count}层"),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "预制/外购→塔内安装".to_string(),
                nozzle_group: None,
                is_standard_purchased: *internal_kind == TowerInternalKind::MeshDemister,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: ti_notes.join(" "),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::Platform {
            width_mm,
            sweep_angle_deg,
            ..
        } => {
            let plat_spec = doc.get_platform_spec(att.id);
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("格栅宽{width_mm:.0} 包角{sweep_angle_deg:.0}°"),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                // 标准只规定构造，未给单重表；实际值来自三维几何，按守则 11 不得冒充官标原表
                weight_source: WeightSource::Estimated {
                    basis: "HG/T 21543-2009 仅规定构造，未给单重；按三维几何估算".to_string(),
                },
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "型材下料→组焊→镀锌/涂装".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: format!(
                    "{} 活载荷{:.1}kN/m² 梁{} 垫板{}",
                    plat_spec.deck_type.trim(),
                    plat_spec.load_kn_m2,
                    plat_spec.beam_material.trim(),
                    plat_spec.pad_material.trim()
                ),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            width_mm,
            is_spiral,
            ..
        } => {
            let span = (end_elevation_mm - start_elevation_mm).abs();
            let std_text = if *is_spiral {
                "GB 4053.2-2009 《固定式钢梯及平台安全要求 第2部分：钢斜梯》"
            } else {
                "GB 4053.1-2009 《固定式钢梯及平台安全要求 第1部分：钢直梯》"
            };
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("梯宽{width_mm:.0} 梯高{span:.0}"),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::Estimated {
                    basis: format!("{std_text} 仅规定构造，未给单重；按三维几何估算"),
                },
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "型材下料→组焊→镀锌/涂装".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::StiffeningRing {
            height_mm,
            thickness_mm,
            section,
            ..
        } => {
            let sec_rec = (!section.section_model.trim().is_empty())
                .then(|| find_structural_section(section.section_model.trim()))
                .flatten();
            let ring_conf = check_stiffening_ring_conformance(
                sec_rec,
                (*height_mm > 0.0).then_some(*height_mm),
                (*thickness_mm > 0.0).then_some(*thickness_mm),
                (section.flange_width_mm > 0.0).then_some(section.flange_width_mm),
                (section.flange_thickness_mm > 0.0).then_some(section.flange_thickness_mm),
                att_std_ov.as_ref(),
            );
            let mut ring_wt_src = WeightSource::GeometricFallback;
            let mut ring_remarks = String::new();
            apply_conformance_mark(
                &ring_conf,
                &mut ring_wt_src,
                &mut ring_remarks,
                sec_rec.is_some() || att_std_ov.is_some(),
            );
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: att.kind.spec_description(),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: ring_wt_src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "下料→组焊→涂装".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: ring_remarks,
                standard_status: ring_conf,
            });
        }
        AttachmentKind::SphereColumns { .. } | AttachmentKind::PreWeldClip { .. } => {
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: att.kind.spec_description(),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::GeometricFallback,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "下料→组焊→涂装".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::NameplateAndGround {
            insulation_thickness_mm,
            has_ground_lug,
            ..
        } => {
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "210×140 支架高{:.0}{}",
                    insulation_thickness_mm + 45.0,
                    if *has_ground_lug { "+M10接地极" } else { "" }
                ),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::StandardTable {
                    standard: "TSG 21-2016 《固定式压力容器安全技术监察规程》 铭牌与静电接地"
                        .to_string(),
                },
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "标牌刻制→支架组焊".to_string(),
                nozzle_group: None,
                is_standard_purchased: true,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::LevelGauge {
            dn_mm,
            center_distance_mm,
            pn_mpa,
            is_magnetic,
            has_drain_valve,
            has_heat_tracing,
            has_remote_transmitter,
            ..
        } => {
            let n_bolts = 8_u32;
            *ctx.total_bolts = ctx.total_bolts.saturating_add(n_bolts);
            let pn_bar = (pn_mpa * 10.0).round().max(10.0) as u32;
            let (wt, wt_src) = if let Some(rec) =
                StandardsCatalog::find_level_gauge(*is_magnetic, pn_bar, *center_distance_mm)
            {
                let title = if *is_magnetic {
                    "磁性浮子液位计"
                } else {
                    "玻璃板液位计"
                };
                (
                    rec.assembly_weight_kg,
                    WeightSource::StandardTable {
                        standard: format!(
                            "{} 《{title}》 C={:.0}mm",
                            rec.standard, rec.center_distance_mm
                        ),
                    },
                )
            } else {
                ctx.warnings.push(format!(
                    "液位计「{}」（PN{pn_mpa:.1} MPa）超出内置标准表压力上限（PN40），BOM 暂按 3D 几何估算重，请人工核定外购单重",
                    att.name
                ));
                let fallback_std = if *is_magnetic {
                    "HG/T 21584-2016 《磁性浮子液位计》"
                } else {
                    "HG/T 21588-2016 《玻璃板液位计》"
                };
                (
                    att_props.weight_kg,
                    WeightSource::Estimated {
                        basis: format!("{fallback_std}（超标准表范围，按3D几何估算重）"),
                    },
                )
            };
            let mut lg_opts = Vec::new();
            if *has_drain_valve {
                lg_opts.push("排污阀");
            }
            if *has_heat_tracing {
                lg_opts.push("蒸汽伴热");
            }
            if *has_remote_transmitter {
                lg_opts.push("远传变送器");
            }
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::StandardFlange,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "DN{dn_mm:.0} L={center_distance_mm:.0} PN{pn_mpa:.1} 外购成套"
                ),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: wt,
                total_weight_kg: wt,
                weight_source: wt_src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "外购成套→配对短管组焊".to_string(),
                nozzle_group: Some(att.name.clone()),
                is_standard_purchased: true,
                bolt_count: Some(n_bolts),
                extended_bolt_length_mm: None,
                remarks: if lg_opts.is_empty() {
                    String::new()
                } else {
                    format!("配套:{}", lg_opts.join("/"))
                },
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::Handhole {
            dn_mm,
            pn_mpa,
            is_quick_open,
            ..
        } => {
            let n_bolts = if *dn_mm >= 250.0 { 12 } else { 8 };
            *ctx.total_bolts = ctx.total_bolts.saturating_add(n_bolts);
            let dn_u = dn_mm.round().max(100.0) as u32;
            let hh_rec = StandardsCatalog::find_handhole(dn_u, *pn_mpa, *is_quick_open);
            let hh_conf = check_manhole_handhole_conformance(
                hh_rec,
                ManholeHandholeActual::default(),
                att_std_ov.as_ref(),
            );
            let (wt, mut wt_src) = if let Some(rec) = hh_rec {
                (
                    rec.mass_kg,
                    WeightSource::StandardTable {
                        standard: format!(
                            "{} 《{}》 DN{}",
                            rec.standard, rec.kind_label, rec.dn_mm
                        ),
                    },
                )
            } else {
                let fallback_std = pv_standards::select_handhole_series(*pn_mpa, *is_quick_open)
                    .map_or(pv_standards::MANHOLE_HANDHOLE_GENERIC_CITATION, |s| {
                        s.citation
                    })
                    .to_string();
                (
                    att_props.weight_kg,
                    WeightSource::Estimated {
                        basis: format!("{fallback_std}（超标准表范围，按3D几何估算重）"),
                    },
                )
            };
            let mut hh_remarks = String::new();
            apply_conformance_mark(&hh_conf, &mut wt_src, &mut hh_remarks, true);
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::StandardFlange,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("DN{dn_mm:.0} PN{pn_mpa:.1} 外购成套"),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: wt,
                total_weight_kg: wt,
                weight_source: wt_src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: att_props.inner_area_m2,
                internal_volume_m3: att_props.internal_volume_m3,
                process_route: "外购成套→开孔组焊".to_string(),
                nozzle_group: Some(att.name.clone()),
                is_standard_purchased: true,
                bolt_count: Some(n_bolts),
                extended_bolt_length_mm: None,
                remarks: hh_remarks,
                standard_status: hh_conf,
            });
        }
        AttachmentKind::InsulationSupportRing {
            ring_count,
            ring_width_mm,
            ring_thickness_mm,
            ..
        } => {
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "扁钢 {ring_width_mm:.0}×{ring_thickness_mm:.0} ×{ring_count}圈"
                ),
                quantity: *ring_count,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg / f64::from((*ring_count).max(1)),
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::StandardTable {
                    standard: "HG/T 20583-2020 《钢制化工容器结构设计规范》 保温支承圈".to_string(),
                },
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "下料→煨圆→间断角焊".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::HelicalStrake {
            starts,
            width_mm,
            thickness_mm,
            ..
        } => {
            let n = (*starts).max(1);
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "螺旋破风板 {width_mm:.0}×{thickness_mm:.0} L={:.0} ×{n}条",
                    att_props.unfold_length_mm
                ),
                quantity: n,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg / f64::from(n),
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::StandardTable {
                    standard: "NB/T 47041-2014 《塔式容器》 螺旋破风板".to_string(),
                },
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "数控下料→螺旋煨弯→双面角焊".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::InternalBaffleOrPipe {
            baffle_kind,
            size_mm,
            thickness_mm,
            ..
        } => {
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("{} {size_mm:.0}×{thickness_mm:.0}", baffle_kind.label()),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::StandardTable {
                    standard: "HG/T 20583-2020 《钢制化工容器结构设计规范》 内部防冲/导流件"
                        .to_string(),
                },
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "下料→成形→壳内组焊".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::BracketSupport {
            count,
            support_height_mm,
            base_width_mm,
            ..
        } => {
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "支承式支座 H={support_height_mm:.0} 宽{base_width_mm:.0} ×{count}"
                ),
                quantity: *count,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg / f64::from((*count).max(1)),
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::StandardTable {
                    standard: "NB/T 47065.4-2018 《容器支座 第4部分：支承式支座》".to_string(),
                },
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "下料→组焊→涂装".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::SafetyReliefDevice {
            device_kind,
            dn_mm,
            outlet_dn_mm,
            set_pressure_mpa,
            axial_datum,
            ..
        } => {
            let n_bolts = if *dn_mm >= 100.0 { 8_u32 } else { 4_u32 };
            *ctx.total_bolts = ctx.total_bolts.saturating_add(n_bolts);
            let dn_u = dn_mm.round().max(25.0) as u32;
            let pn_bar = (set_pressure_mpa * 10.0).ceil().max(16.0) as u32;
            let (wt, wt_src) = match device_kind {
                SafetyReliefKind::SafetyValve => {
                    if let Some(sv) = StandardsCatalog::find_safety_valve(dn_u, pn_bar) {
                        (
                            sv.unit_weight_kg,
                            WeightSource::StandardTable {
                                standard: format!(
                                    "{} 《弹簧直接载荷式安全阀》 DN{}×{}",
                                    sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm
                                ),
                            },
                        )
                    } else {
                        ctx.warnings.push(format!(
                            "安全阀「{}」（Pset={set_pressure_mpa:.2} MPa）超出内置标准表上限（PN40），BOM 暂按 3D 几何估算重，请人工核定",
                            att.name
                        ));
                        (
                            att_props.weight_kg,
                            WeightSource::Estimated {
                                basis: "GB/T 12243-2021 《弹簧直接载荷式安全阀》（超标准表范围，按3D几何估算重）".to_string(),
                            },
                        )
                    }
                }
                SafetyReliefKind::RuptureDisc => {
                    if let Some(rd) = StandardsCatalog::find_rupture_disc(dn_u, pn_bar) {
                        (
                            rd.assembly_weight_kg,
                            WeightSource::StandardTable {
                                standard: format!(
                                    "{} 《爆破片安全装置 第1部分：基本要求》 DN{}",
                                    rd.standard, rd.dn_mm
                                ),
                            },
                        )
                    } else {
                        ctx.warnings.push(format!(
                            "爆破片「{}」（Pset={set_pressure_mpa:.2} MPa）超出内置标准表上限（PN40），BOM 暂按 3D 几何估算重，请人工核定",
                            att.name
                        ));
                        (
                            att_props.weight_kg,
                            WeightSource::Estimated {
                                basis: "GB/T 567.1-2012 《爆破片安全装置 第1部分：基本要求》（超标准表范围，按3D几何估算重）".to_string(),
                            },
                        )
                    }
                }
                SafetyReliefKind::ValveAndDisc => {
                    let sv_wt =
                        StandardsCatalog::find_safety_valve(dn_u, pn_bar).map(|r| r.unit_weight_kg);
                    let rd_wt = StandardsCatalog::find_rupture_disc(dn_u, pn_bar)
                        .map(|r| r.assembly_weight_kg);
                    match (sv_wt, rd_wt) {
                        (Some(a), Some(b)) => (
                            a + b,
                            WeightSource::StandardTable {
                                standard: "GB/T 12243-2021 《弹簧直接载荷式安全阀》 + GB/T 567.1-2012 《爆破片安全装置》".to_string(),
                            },
                        ),
                        _ => {
                            ctx.warnings.push(format!(
                                "泄放串联总成「{}」（Pset={set_pressure_mpa:.2} MPa）超出内置标准表上限（PN40），BOM 暂按 3D 几何估算重，请人工核定",
                                att.name
                            ));
                            (
                                att_props.weight_kg,
                                WeightSource::Estimated {
                                    basis: "GB/T 12243-2021 + GB/T 567.1-2012（超标准表范围，按3D几何估算重）".to_string(),
                                },
                            )
                        }
                    }
                }
            };
            let outlet_tag = if *outlet_dn_mm > 0.0 {
                format!("/DN{outlet_dn_mm:.0}")
            } else {
                String::new()
            };
            let datum_note = if *axial_datum == AxialDatum::HeadTangent {
                "定位基准:封头切线".to_string()
            } else {
                String::new()
            };
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::StandardFlange,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "{} DN{dn_mm:.0}{outlet_tag} Pset={set_pressure_mpa:.2}MPa 外购成套",
                    device_kind.label()
                ),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: wt,
                total_weight_kg: wt,
                weight_source: wt_src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "外购校验→定压铅封→安装".to_string(),
                nozzle_group: Some(att.name.clone()),
                is_standard_purchased: true,
                bolt_count: Some(n_bolts),
                extended_bolt_length_mm: None,
                remarks: datum_note,
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::ExternalJacketOrCoil {
            jacket_kind,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            wall_thickness_mm,
            ..
        } => {
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::MainPlate,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "{} L={jacket_length_mm:.0} 规格{gap_or_pipe_dn_mm:.0}×{wall_thickness_mm:.0}",
                    jacket_kind.label()
                ),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::StandardTable {
                    standard: "NB/T 47003.1-2022 《常压容器》 / HG/T 20583-2020 夹套与半管"
                        .to_string(),
                },
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "下料→卷圆/煨弯→全焊→夹套试压".to_string(),
                nozzle_group: None,
                is_standard_purchased: false,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            motor_power_kw,
            ..
        } => {
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("{motor_power_kw:.1}kW 轴Φ{shaft_diameter_mm:.0}×L{shaft_length_mm:.0} 桨Φ{impeller_diameter_mm:.0}"),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::StandardTable {
                    standard: "HG/T 20569-2013 《机械搅拌设备》".to_string(),
                },
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "外购成套→静平衡→安装试车".to_string(),
                nozzle_group: None,
                is_standard_purchased: true,
                bolt_count: Some(12),
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
            *ctx.total_bolts = ctx.total_bolts.saturating_add(12);
        }
        AttachmentKind::BreatherAndArrestor {
            dn_mm,
            outlet_dn_mm,
            has_flame_arrestor,
            axial_datum,
            ..
        } => {
            let n_bolts = 8_u32;
            *ctx.total_bolts = ctx.total_bolts.saturating_add(n_bolts);
            let dn_u = dn_mm.round().max(50.0) as u32;
            let kind_key = if *has_flame_arrestor {
                "COMBINED"
            } else {
                "BREATHER"
            };
            let (wt, wt_src) = if let Some(rec) =
                StandardsCatalog::find_breather_arrestor(kind_key, dn_u)
            {
                (
                    rec.unit_weight_kg,
                    WeightSource::StandardTable {
                        standard: format!("{} DN{}", rec.standard, rec.dn_mm),
                    },
                )
            } else {
                (
                    att_props.weight_kg,
                    WeightSource::Estimated {
                        basis: "GB/T 13347-2010 / SY/T 0511.1-2010（超标准表范围，按3D几何估算重）"
                            .to_string(),
                    },
                )
            };
            let outlet_tag = if *outlet_dn_mm > 0.0 {
                format!("/DN{outlet_dn_mm:.0}")
            } else {
                String::new()
            };
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::StandardFlange,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "DN{dn_mm:.0}{outlet_tag} {} 外购成套",
                    if *has_flame_arrestor {
                        "呼吸阀+阻火器"
                    } else {
                        "呼吸阀"
                    }
                ),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: wt,
                total_weight_kg: wt,
                weight_source: wt_src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "外购入库→复验→顶口安装".to_string(),
                nozzle_group: Some(att.name.clone()),
                is_standard_purchased: true,
                bolt_count: Some(n_bolts),
                extended_bolt_length_mm: None,
                remarks: if *axial_datum == AxialDatum::HeadTangent {
                    "定位基准:封头切线".to_string()
                } else {
                    String::new()
                },
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::CathodicAnode {
            count,
            anode_length_mm,
            unit_weight_kg,
            ..
        } => {
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!("阳极块 L={anode_length_mm:.0} ({unit_weight_kg:.1}kg/块)"),
                quantity: *count,
                spare_quantity: 0,
                unit_weight_kg: *unit_weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::StandardTable {
                    standard: "GB/T 4948-2002 《铝-锌-铟系合金牺牲阳极》".to_string(),
                },
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: "外购阳极→壳内支架焊接".to_string(),
                nozzle_group: None,
                is_standard_purchased: true,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: String::new(),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::DrainAndVentSet {
            dn_mm,
            outlet_dn_mm,
            pn_mpa,
            has_siphon_or_elbow,
            elbow_drop_height_mm,
            has_skirt_sleeve,
            axial_datum,
            ..
        } => {
            let n_bolts = 4_u32;
            *ctx.total_bolts = ctx.total_bolts.saturating_add(n_bolts);
            let outlet_tag = if *outlet_dn_mm > 0.0 {
                format!("/DN{outlet_dn_mm:.0}")
            } else {
                String::new()
            };
            let mut dv_notes = Vec::new();
            if *has_siphon_or_elbow && *elbow_drop_height_mm > 0.0 {
                dv_notes.push(format!("弯管下垂H_drop={elbow_drop_height_mm:.0}mm"));
            }
            if *has_skirt_sleeve {
                dv_notes.push("配穿裙座加强套管".to_string());
            }
            if *axial_datum == AxialDatum::HeadTangent {
                dv_notes.push("定位基准:封头切线".to_string());
            }
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::NozzlePipe,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "DN{dn_mm:.0}{outlet_tag} PN{pn_mpa:.1}{}",
                    if *has_siphon_or_elbow {
                        " 含90°弯管"
                    } else {
                        ""
                    }
                ),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: WeightSource::StandardTable {
                    standard: "HG/T 20583-2020 《钢制化工容器结构设计规范》 排净/放空组件"
                        .to_string(),
                },
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: att_props.inner_area_m2,
                internal_volume_m3: att_props.internal_volume_m3,
                process_route: "切管/弯头组对→坡口→D类焊".to_string(),
                nozzle_group: Some(att.name.clone()),
                is_standard_purchased: false,
                bolt_count: Some(n_bolts),
                extended_bolt_length_mm: None,
                remarks: dv_notes.join(" "),
                standard_status: StandardConformance::default(),
            });
        }
        AttachmentKind::CustomPart {
            part_no,
            shape,
            override_weight_kg,
            is_purchased,
            remark,
            ..
        } => {
            let mut wt_src = if override_weight_kg.is_some() {
                WeightSource::Estimated {
                    basis: "自定义件手填净重".to_string(),
                }
            } else {
                WeightSource::GeometricFallback
            };
            let custom_conf = StandardConformance::CustomNonStandard {
                reason: att_std_ov
                    .as_ref()
                    .and_then(|o| o.custom_reason.clone())
                    .unwrap_or_else(|| "自定义非标件".to_string()),
                custom_drawing_no: att_std_ov
                    .as_ref()
                    .and_then(|o| o.custom_drawing_no.clone())
                    .or_else(|| (!part_no.trim().is_empty()).then(|| part_no.trim().to_string())),
            };
            let mut custom_remarks = remark.clone();
            if override_weight_kg.is_some() && !custom_remarks.contains("手填净重") {
                if custom_remarks.trim().is_empty() {
                    custom_remarks = "手填净重".to_string();
                } else {
                    custom_remarks.push_str(" 手填净重");
                }
            }
            apply_conformance_mark(&custom_conf, &mut wt_src, &mut custom_remarks, true);
            ctx.items.push(BomItem {
                node_id: att.id,
                name: att.name.clone(),
                category: BomCategory::SupportAndRing,
                material: att_cls.normalized_grade,
                material_group: att_cls.group,
                spec: att.kind.spec_description(),
                cutting_size: format!(
                    "{} {}",
                    if part_no.trim().is_empty() {
                        "非标件"
                    } else {
                        part_no.trim()
                    },
                    shape.spec_summary()
                ),
                quantity: 1,
                spare_quantity: 0,
                unit_weight_kg: att_props.weight_kg,
                total_weight_kg: att_props.weight_kg,
                weight_source: wt_src,
                outer_area_m2: att_props.outer_area_m2,
                inner_area_m2: 0.0,
                internal_volume_m3: 0.0,
                process_route: if *is_purchased {
                    "外购验收→定位装配".to_string()
                } else {
                    "非标下料成型→组对焊接".to_string()
                },
                nozzle_group: None,
                is_standard_purchased: *is_purchased,
                bolt_count: None,
                extended_bolt_length_mm: None,
                remarks: custom_remarks,
                standard_status: custom_conf,
            });
        }
    }
}
