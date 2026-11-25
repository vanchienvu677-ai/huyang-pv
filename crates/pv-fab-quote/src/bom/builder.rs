//! 标准化 BOM 聚合构建器实现与工艺下料/工艺路线辅助函数

use super::helpers::{main_component_cutting_size, main_component_process_route};
use super::{BomBuilder, BomCategory, BomItem, BomSummary, WeightSource};
use crate::error::FabQuoteError;
use crate::material::{MaterialGroup, parse_material};
use pv_kernel::EvaluatedScene;
use pv_lining::compute_extended_bolt_length;
use pv_model::{
    AttachmentKind, LegType, LiftingLugKind, MainComponentKind, PvDocument,
    SafetyReliefKind, SightGlassKind, SphericalHeadKind, TowerInternalKind,
};
use pv_standards::{
    EAR_LUG_SUPPORT_STANDARDS, FlangeStandard, FlangeType, StandardsCatalog, VesselFlangeType,
};

impl BomBuilder {
    /// 聚合 `PvDocument` + `EvaluatedScene` + `StandardsCatalog` 构建带溯源标记的 BOM
    ///
    /// - `saddle_use_solid_weight_override`：若为 `true`，鞍座优先取三维几何实体重（应对高惠文献 42 官标鞍座偏轻 6~12% 红线）。
    pub fn build(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        saddle_use_solid_weight_override: bool,
    ) -> Result<BomSummary, FabQuoteError> {
        let mut items = Vec::new();
        let mut warnings = Vec::new();
        let mut internal_node_ids = std::collections::BTreeSet::new();
        let mut tower_internal_ids = std::collections::BTreeSet::new();
        let mut total_tubesheet_holes = 0_u32;
        let mut total_bolts = 0_u32;

        let extend_bolts = doc.lining.extend_bolts && doc.lining.thickness_mm > 0.0;

        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let geom_props = scene.props_by_id.get(&mc.id).copied().unwrap_or_default();
                let mat_cls = match parse_material(&mc.material, None) {
                    Ok(c) => c,
                    Err(e) => {
                        warnings.push(format!("构件「{}」{e}，暂按碳钢归类提示人工复核", mc.name));
                        crate::material::MaterialClassification {
                            normalized_grade: mc.material.clone(),
                            group: MaterialGroup::CarbonSteel,
                            weld_metal_density_kg_m3: mc.density_kg_m3.max(7850.0),
                        }
                    }
                };

                let (category, is_std, unit_wt, wt_src, bolts, ext_bolt_len) = match &mc.kind {
                    MainComponentKind::Cylinder { .. }
                    | MainComponentKind::Cone { .. }
                    | MainComponentKind::SphereShell { .. }
                    | MainComponentKind::FlatCover { .. }
                    | MainComponentKind::Skirt { .. }
                    | MainComponentKind::TankBottom { .. }
                    | MainComponentKind::TankRoof { .. } => (
                        BomCategory::MainPlate,
                        false,
                        geom_props.weight_kg,
                        WeightSource::GeometricFallback,
                        None,
                        None,
                    ),
                    MainComponentKind::SphericalDishedHead {
                        head_kind,
                        inner_diameter_mm,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let std_rec = match head_kind {
                            SphericalHeadKind::Hemispherical => StandardsCatalog::find_head_hha(dn),
                            SphericalHeadKind::Torispherical => StandardsCatalog::find_head_tha(dn),
                            SphericalHeadKind::SphericalCap => StandardsCatalog::find_head_sdh(dn),
                        };
                        let src = if let Some(rec) = std_rec {
                            WeightSource::StandardTable {
                                standard: format!("{} {}{dn}", rec.full_standard(), head_kind.code()),
                            }
                        } else {
                            WeightSource::GeometricFallback
                        };
                        (BomCategory::Head, false, geom_props.weight_kg, src, None, None)
                    }
                    MainComponentKind::ExpansionJoint {
                        inner_diameter_mm,
                        wave_count,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let src = if let Some(rec) = StandardsCatalog::find_expansion_joint(dn) {
                            WeightSource::StandardTable {
                                standard: format!("{} DN{} ({}波)", rec.full_standard(), rec.dn_mm, wave_count),
                            }
                        } else {
                            WeightSource::GeometricFallback
                        };
                        (BomCategory::SupportAndRing, true, geom_props.weight_kg, src, None, None)
                    }
                    MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        blank_thickness_mm,
                        thickness_mm,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let wt_ratio = if *thickness_mm > 0.0 && *blank_thickness_mm > *thickness_mm {
                            blank_thickness_mm / thickness_mm
                        } else {
                            1.0
                        };
                        let wt = geom_props.weight_kg * wt_ratio;
                        let src = if let Some(rec) = StandardsCatalog::find_head_eha(dn) {
                            WeightSource::StandardTable {
                                standard: format!("{} EHA{dn} (曲面内高 {:.0}mm)", rec.full_standard(), rec.inner_depth_hi),
                            }
                        } else {
                            WeightSource::GeometricFallback
                        };
                        (BomCategory::Head, false, wt, src, None, None)
                    }
                    MainComponentKind::EquipmentFlange {
                        inner_diameter_mm,
                        pn_mpa,
                        bolt_count,
                        height_mm,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let pn_bar = (pn_mpa * 10.0).round().max(0.0) as u32;
                        let (src, n_bolts, base_bolt_len) = if let Some(vf) =
                            StandardsCatalog::find_vessel_flange(
                                VesselFlangeType::LongWeldNeck,
                                pn_bar,
                                dn,
                            )
                            .or_else(|| {
                                StandardsCatalog::find_vessel_flange(
                                    VesselFlangeType::TypeBFlatWeld,
                                    pn_bar,
                                    dn,
                                )
                            })
                            .or_else(|| {
                                StandardsCatalog::find_vessel_flange(
                                    VesselFlangeType::TypeAFlatWeld,
                                    pn_bar,
                                    dn,
                                )
                            }) {
                            (
                                WeightSource::StandardTable {
                                    standard: format!("{} {}", vf.full_standard(), vf.spec_key),
                                },
                                vf.bolt_count,
                                vf.thickness_c * 2.4,
                            )
                        } else {
                            (
                                WeightSource::GeometricFallback,
                                *bolt_count,
                                height_mm * 1.6,
                            )
                        };
                        total_bolts = total_bolts.saturating_add(n_bolts);
                        let ext = extend_bolts.then(|| {
                            compute_extended_bolt_length(base_bolt_len, doc.lining.thickness_mm, 2)
                                .recommended_bolt_length_mm
                        });
                        (
                            BomCategory::VesselFlange,
                            true,
                            geom_props.weight_kg,
                            src,
                            Some(n_bolts),
                            ext,
                        )
                    }
                    MainComponentKind::Gasket { .. } => {
                        internal_node_ids.insert(mc.id);
                        (
                            BomCategory::Gasket,
                            true,
                            geom_props.weight_kg,
                            WeightSource::GeometricFallback,
                            None,
                            None,
                        )
                    }
                    MainComponentKind::Tubesheet { hole_count, .. } => {
                        total_tubesheet_holes = total_tubesheet_holes.saturating_add(*hole_count);
                        (
                            BomCategory::Tubesheet,
                            false,
                            geom_props.weight_kg,
                            WeightSource::GeometricFallback,
                            None,
                            None,
                        )
                    }
                };

                let clad = doc.get_clad(mc.id);
                let (mc_material, mc_group, mc_spec, mc_remarks) = if clad.is_active() {
                    let clad_wt = clad.clad_weight_kg(geom_props.inner_area_m2);
                    let spec_str = if let MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        thickness_mm,
                        min_formed_thickness_mm,
                        straight_flange_mm,
                        ..
                    } = &mc.kind
                    {
                        clad.head_spec_description(
                            *inner_diameter_mm,
                            *thickness_mm,
                            *min_formed_thickness_mm,
                            *straight_flange_mm,
                        )
                    } else {
                        format!(
                            "{} [{}+{} δc={:.0}]",
                            mc.kind.spec_description(),
                            clad.clad_material,
                            mc.material,
                            clad.clad_thickness_mm
                        )
                    };
                    (
                        clad.combined_material(&mat_cls.normalized_grade),
                        MaterialGroup::CladPlate {
                            base_grade: mat_cls.normalized_grade.clone(),
                            clad_grade: clad.clad_material.clone(),
                            clad_thickness_mm: clad.clad_thickness_mm,
                        },
                        spec_str,
                        format!("S.S={clad_wt:.3}"),
                    )
                } else {
                    (
                        mat_cls.normalized_grade.clone(),
                        mat_cls.group.clone(),
                        mc.kind.spec_description(),
                        String::new(),
                    )
                };
                let main_item_idx = items.len();
                items.push(BomItem {
                    node_id: mc.id,
                    name: mc.name.clone(),
                    category,
                    material: mc_material,
                    material_group: mc_group,
                    spec: mc_spec,
                    cutting_size: main_component_cutting_size(&mc.kind, geom_props.unfold_length_mm),
                    quantity: 1,
                    spare_quantity: 0,
                    unit_weight_kg: unit_wt,
                    total_weight_kg: unit_wt,
                    weight_source: wt_src,
                    outer_area_m2: geom_props.outer_area_m2,
                    inner_area_m2: geom_props.inner_area_m2,
                    internal_volume_m3: geom_props.internal_volume_m3,
                    process_route: main_component_process_route(&mc.kind).to_string(),
                    nozzle_group: None,
                    is_standard_purchased: is_std,
                    bolt_count: bolts,
                    extended_bolt_length_mm: ext_bolt_len,
                    remarks: mc_remarks,
                });

                // 塔器裙座配地脚螺栓时，独立列出地脚螺栓标准件与螺栓座结构件 BOM 行
                if let MainComponentKind::Skirt {
                    bottom_diameter_mm,
                    thickness_mm,
                    base_ring_od_mm,
                    base_ring_thickness_mm,
                    anchor_bolt_count,
                    anchor_bolt_size,
                    anchor_bolt_circle_mm,
                    chair_spec,
                    ..
                } = &mc.kind
                    && *anchor_bolt_count > 0
                {
                    let size_lbl = if anchor_bolt_size.trim().is_empty() {
                        "M36"
                    } else {
                        anchor_bolt_size.trim()
                    };
                    let bolt_d_mm: f64 = size_lbl
                        .chars()
                        .skip_while(|c| !c.is_ascii_digit())
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect::<String>()
                        .parse::<f64>()
                        .unwrap_or(36.0)
                        .clamp(16.0, 72.0);
                    let bolt_len_m = (bolt_d_mm * 20.0).max(800.0) / 1000.0;
                    let unit_bolt_wt =
                        std::f64::consts::PI * (bolt_d_mm / 2000.0).powi(2) * bolt_len_m * 7850.0 * 1.15;
                    let tot_bolt_wt = unit_bolt_wt * f64::from(*anchor_bolt_count);
                    total_bolts = total_bolts.saturating_add(*anchor_bolt_count);
                    items.push(BomItem {
                        node_id: mc.id,
                        name: format!("{} 地脚螺栓", mc.name),
                        category: BomCategory::SupportAndRing,
                        material: "Q235B".to_string(),
                        material_group: MaterialGroup::CarbonSteel,
                        spec: format!(
                            "{anchor_bolt_count}-{size_lbl} BCD={anchor_bolt_circle_mm:.0}"
                        ),
                        cutting_size: format!("{size_lbl}×{:.0} (配双螺母垫圈)", bolt_len_m * 1000.0),
                        quantity: *anchor_bolt_count,
                        spare_quantity: 0,
                        unit_weight_kg: unit_bolt_wt,
                        total_weight_kg: tot_bolt_wt,
                        weight_source: WeightSource::Estimated {
                            basis: "按估算重量：L=max(20d,800)，根径与拉应力按 NB/T 47041-2014 式(91)(92)，标准未给单重表".to_string(),
                        },
                        outer_area_m2: 0.0,
                        inner_area_m2: 0.0,
                        internal_volume_m3: 0.0,
                        process_route: "外购标准件→现场预埋".to_string(),
                        nozzle_group: None,
                        is_standard_purchased: true,
                        bolt_count: Some(*anchor_bolt_count),
                        extended_bolt_length_mm: None,
                                remarks: String::new(),
                    });

                    // 螺栓座（圈座 / 加筋座）独立 BOM 明细行。
                    // 筋板与盖板的派生尺寸、钢材量取自 pv-kernel 的 skirt_chair_steel——3D 内核就是按它
                    // 把钢材计入裙座实体总重的；这里按内核的实际计入量从母裙座行扣减再单列，杜绝双计或漏计。
                    // 垫板 3D 未建模（SkirtChairSpec 只有厚度），其重量是 BOM 独有的增量，在备注中注明。
                    let chair_kind = chair_spec.chair_type.trim();
                    let skirt_od = bottom_diameter_mm + 2.0 * thickness_mm;
                    if !chair_kind.is_empty()
                        && let Some(chair) = pv_model::skirt_chair_steel(
                            *bottom_diameter_mm,
                            skirt_od,
                            *base_ring_od_mm,
                            *base_ring_thickness_mm,
                            *anchor_bolt_count,
                            *anchor_bolt_circle_mm,
                            chair_spec,
                        )
                        && chair.total_volume_m3() > 0.0
                    {
                        // 与 3D 内核同一密度（裙座实体重 ÷ 实体体积）；内核未给出体积时退回材料分类密度
                        let kernel_rho = if geom_props.solid_volume_m3 > 1.0e-9 {
                            geom_props.weight_kg / geom_props.solid_volume_m3
                        } else {
                            mat_cls.weld_metal_density_kg_m3
                        };
                        let rib_h = chair.rib_height_mm;
                        let rib_t = chair.rib_thickness_mm;
                        let cap_t = chair.cap_thickness_mm;
                        let pad_t = chair_spec.pad_thickness_mm.clamp(8.0, 50.0);
                        // 垫板边长按地脚螺栓直径估算，不是 NB/T 47041 的查表尺寸
                        // TODO(溯源): 待录入标准螺栓座尺寸表后以查表值替换
                        let pad_w = (bolt_d_mm * 2.4).max(75.0);
                        let pad_volume_m3 = f64::from(chair.bolt_count) * pad_w * pad_w * pad_t / 1.0e9;
                        let chair_steel_wt = chair.total_volume_m3() * kernel_rho;
                        let pad_wt = pad_volume_m3 * kernel_rho;
                        let chair_total_wt = chair_steel_wt + pad_wt;
                        if let Some(skirt_row) = items.get_mut(main_item_idx) {
                            let deduct = chair_steel_wt.min(skirt_row.total_weight_kg);
                            skirt_row.total_weight_kg = (skirt_row.total_weight_kg - deduct).max(0.0);
                            skirt_row.unit_weight_kg = skirt_row.total_weight_kg;
                        }
                        let chair_qty = if chair_kind == "圈座" { 1 } else { *anchor_bolt_count };
                        let unit_chair_wt = chair_total_wt / f64::from(chair_qty.max(1));
                        let remarks = format!(
                            "筋板盖板 {chair_steel_wt:.1}kg 与 3D 内核同源；含垫板估算 {pad_wt:.1}kg（{pad_w:.0}×{pad_w:.0}×δ{pad_t:.0}，3D 未建垫板，非查表尺寸）"
                        );
                        items.push(BomItem {
                            node_id: mc.id,
                            name: format!("{} 螺栓座({chair_kind})", mc.name),
                            category: BomCategory::SupportAndRing,
                            material: mat_cls.normalized_grade.clone(),
                            material_group: mat_cls.group.clone(),
                            spec: format!(
                                "NB/T 47041 {chair_kind} {anchor_bolt_count}孔 A={rib_h:.0}"
                            ),
                            cutting_size: format!(
                                "筋板δ{rib_t:.0}×H{rib_h:.0} 盖板δ{cap_t:.0} 垫板δ{pad_t:.0}{}",
                                if chair_spec.has_thermal_slot { " 顶带隔热槽" } else { "" }
                            ),
                            quantity: chair_qty,
                            spare_quantity: 0,
                            unit_weight_kg: unit_chair_wt,
                            total_weight_kg: chair_total_wt,
                            weight_source: WeightSource::Estimated {
                                basis: "按图几何计算：筋板盖板与 3D 内核同源、垫板按 2.4d 估算，NB/T 47041-2014 未规定螺栓座尺寸表".to_string(),
                            },
                            outer_area_m2: 0.0,
                            inner_area_m2: 0.0,
                            internal_volume_m3: 0.0,
                            process_route: "下料→组焊→基础环校平".to_string(),
                            nozzle_group: None,
                            is_standard_purchased: false,
                            bolt_count: None,
                            extended_bolt_length_mm: None,
                                remarks,
                        });
                    }
                }

                let parent_dn = mc.kind.end_diameter_mm().round().max(0.0) as u32;
                for att in &mc.attachments {
                    let att_props = scene.props_by_id.get(&att.id).copied().unwrap_or_default();
                    let att_cls = match parse_material(&att.material, None) {
                        Ok(c) => c,
                        Err(e) => {
                            warnings.push(format!(
                                "附属件「{}」{e}，暂按碳钢归类提示人工复核",
                                att.name
                            ));
                            crate::material::MaterialClassification {
                                normalized_grade: att.material.clone(),
                                group: MaterialGroup::CarbonSteel,
                                weld_metal_density_kg_m3: att.density_kg_m3.max(7850.0),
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
                            if *pn_mpa <= 0.0 && !flange_spec.is_class_series() {
                                // 无焊法兰套管/裙座检查孔/排气孔：不查管法兰标准件，不计螺栓
                                items.push(BomItem {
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
                                    let elbow_desc = if is_sr { "90°短半径弯头" } else { "90°长半径弯头" };
                                    let orient_note = if flange_spec.elbow_orient_deg.abs() > 0.5 {
                                        format!(" U={:.0}°", flange_spec.elbow_orient_deg)
                                    } else {
                                        String::new()
                                    };
                                    // 弯曲半径取 pv-standards 单一真源（GB/T 12459 标准表），与 3D 内核、
                                    // 管口弹窗共用，保证扣减量与几何实际计入量一致，杜绝双计/漏计。
                                    let elbow_r_mm = pv_standards::elbow_bend_radius_mm(
                                        *dn_mm,
                                        &flange_spec.elbow_radius_kind,
                                    );
                                    let elbow_arc_m =
                                        std::f64::consts::FRAC_PI_2 * (elbow_r_mm / 1000.0);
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
                                let (flange_wt, src, n_bolts, ext_len) = if let Some(frec) =
                                    StandardsCatalog::find_flange(flg_std, flg_type, query_p, *dn_mm)
                                        .or_else(|| StandardsCatalog::find_flange_20592_wn((pn_mpa * 10.0).round(), *dn_mm))
                                {
                                    let n_b = frec.bolt_count;
                                    total_bolts = total_bolts.saturating_add(n_b);
                                    let ext = extend_bolts.then(|| {
                                        compute_extended_bolt_length(
                                            frec.flange_thickness * 2.8,
                                            doc.lining.thickness_mm,
                                            2,
                                        )
                                        .recommended_bolt_length_mm
                                    });
                                    if let Some(m) = frec.mass_kg {
                                        (
                                            m,
                                            WeightSource::StandardTable {
                                                standard: format!(
                                                    "{} {} {} {} DN{:.0}",
                                                    flange_spec.full_standard_citation(),
                                                    flange_spec.flange_type,
                                                    frec.pressure_str,
                                                    flange_spec.facing,
                                                    frec.dn_mm
                                                ),
                                            },
                                            Some(n_b),
                                            ext,
                                        )
                                    } else {
                                        (
                                            base_nozzle_wt,
                                            WeightSource::GeometricFallback,
                                            Some(n_b),
                                            ext,
                                        )
                                    }
                                } else {
                                    (
                                        base_nozzle_wt,
                                        WeightSource::GeometricFallback,
                                        None,
                                        None,
                                    )
                                };

                                // 法兰独立锻件材料分类（高惠 PV 风格：接管与法兰支持独立分材）
                                let flg_mat_raw = flange_spec.effective_flange_material(&att.material);
                                let flg_cls = if flg_mat_raw == att.material {
                                    att_cls.clone()
                                } else {
                                    parse_material(flg_mat_raw, None).unwrap_or_else(|_| {
                                        crate::material::MaterialClassification {
                                            normalized_grade: flg_mat_raw.to_string(),
                                            group: att_cls.group.clone(),
                                            weld_metal_density_kg_m3: att_cls.weld_metal_density_kg_m3,
                                        }
                                    })
                                };
                                let mut pipe_cut_extra = String::new();
                                if flange_spec.internal_projection_mm > 1.0 {
                                    pipe_cut_extra.push_str(&format!(" +内伸L2={:.0}", flange_spec.internal_projection_mm));
                                }
                                if flange_spec.eccentricity_mm.abs() > 1.0 {
                                    pipe_cut_extra.push_str(&format!(" 偏心E={:.0}", flange_spec.eccentricity_mm));
                                }
                                if !flange_spec.reinforce_type.trim().is_empty() {
                                    pipe_cut_extra.push_str(&format!(" 补强:{}", flange_spec.reinforce_type.trim()));
                                }
                                if (flange_spec.tilt_angle_deg - 90.0).abs() > 0.5 {
                                    pipe_cut_extra.push_str(&format!(" α={:.0}°", flange_spec.tilt_angle_deg));
                                }
                                if *is_manhole && !flange_spec.manhole_open_dir.trim().is_empty() {
                                    pipe_cut_extra.push_str(&format!(" ({})", flange_spec.manhole_open_dir.trim()));
                                }

                                // 若官标查到法兰重且小于扣除弯头后的接管+法兰基重，则分别拆分接管与外购法兰
                                if matches!(src, WeightSource::StandardTable { .. })
                                    && base_nozzle_wt > flange_wt
                                {
                                    let pipe_wt = (base_nozzle_wt - flange_wt).max(0.0);
                                    items.push(BomItem {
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
                                    });
                                    items.push(BomItem {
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
                                        weight_source: src,
                                        outer_area_m2: 0.0,
                                        inner_area_m2: 0.0,
                                        internal_volume_m3: 0.0,
                                        process_route: "外购入库→复验".to_string(),
                                        nozzle_group: grp_tag.clone(),
                                        is_standard_purchased: true,
                                        bolt_count: n_bolts,
                                        extended_bolt_length_mm: ext_len,
                                        remarks: String::new(),
                                    });
                                } else {
                                    items.push(BomItem {
                                        node_id: att.id,
                                        name: att.name.clone(),
                                        category: BomCategory::StandardFlange,
                                        material: flg_cls.normalized_grade.clone(),
                                        material_group: flg_cls.group.clone(),
                                        spec: att.kind.spec_description(),
                                        cutting_size: format!("{flg_spec_line} L={projection_mm:.0}{pipe_cut_extra}"),
                                        quantity: 1,
                                        spare_quantity: 0,
                                        unit_weight_kg: flange_wt,
                                        total_weight_kg: flange_wt,
                                        weight_source: src,
                                        outer_area_m2: att_props.outer_area_m2,
                                        inner_area_m2: att_props.inner_area_m2,
                                        internal_volume_m3: att_props.internal_volume_m3,
                                        process_route: "外购法兰+切管组焊".to_string(),
                                        nozzle_group: grp_tag.clone(),
                                        is_standard_purchased: true,
                                        bolt_count: n_bolts,
                                        extended_bolt_length_mm: ext_len,
                                        remarks: String::new(),
                                    });
                                }
                                // 管口配对密封垫片与双头螺柱/螺母成套明细行（严格区分 PN 欧标体系与 Class 美标体系）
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
                                items.push(BomItem {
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
                                    weight_source: WeightSource::Estimated {
                                        basis: format!("{gasket_std_str}（标准规定结构型式，未给单重，按 DN 经验公式估算）"),
                                    },
                                    outer_area_m2: 0.0,
                                    inner_area_m2: 0.0,
                                    internal_volume_m3: 0.0,
                                    process_route: "外购入库→复验".to_string(),
                                    nozzle_group: grp_tag.clone(),
                                    is_standard_purchased: true,
                                    bolt_count: None,
                                    extended_bolt_length_mm: None,
                                    remarks: String::new(),
                                });
                                if let Some(nb) = n_bolts && nb > 0 {
                                    let stud_mat = if doc.meta.material_preset.fastener_bolt.trim().is_empty() {
                                        "35CrMoA".to_string()
                                    } else {
                                        doc.meta.material_preset.fastener_bolt.trim().to_string()
                                    };
                                    let stud_unit_wt = ((*dn_mm / 150.0) * 0.45).clamp(0.15, 3.2);
                                    items.push(BomItem {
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
                                            basis: format!("{fastener_std_str}（成套标准，未给单重，按 DN 经验公式估算）"),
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
                                    });
                                }
                                // 配对盲板法兰盖 (BL) 独立 BOM 行
                                if flange_spec.has_blind_flange {
                                    let bl_rec = StandardsCatalog::find_flange(
                                        flg_std,
                                        FlangeType::Blind,
                                        query_p,
                                        *dn_mm,
                                    );
                                    let bl_wt = bl_rec.and_then(|r| r.mass_kg).unwrap_or((flange_wt * 0.95).max(1.0));
                                    items.push(BomItem {
                                        node_id: att.id,
                                        name: format!("{} 法兰盖(BL)", att.name),
                                        category: BomCategory::StandardFlange,
                                        material: flg_cls.normalized_grade.clone(),
                                        material_group: flg_cls.group.clone(),
                                        spec: format!("DN{dn_mm:.0} {p_disp} BL {}", flange_spec.facing),
                                        cutting_size: format!("{} BL 外购标准件", flange_spec.short_standard_label()),
                                        quantity: 1,
                                        spare_quantity: 0,
                                        unit_weight_kg: bl_wt,
                                        total_weight_kg: bl_wt,
                                        weight_source: if bl_rec.is_some() {
                                            WeightSource::StandardTable {
                                                standard: format!("{} BL DN{dn_mm:.0}", flange_spec.full_standard_citation()),
                                            }
                                        } else {
                                            WeightSource::GeometricFallback
                                        },
                                        outer_area_m2: 0.0,
                                        inner_area_m2: 0.0,
                                        internal_volume_m3: 0.0,
                                        process_route: "外购入库→复验".to_string(),
                                        nozzle_group: grp_tag.clone(),
                                        is_standard_purchased: true,
                                        bolt_count: None,
                                        extended_bolt_length_mm: None,
                                remarks: String::new(),
                                    });
                                }
                                // 配对 90° 弯头 (GB/T 12459-2017，区分 LR=1.5D 长半径 / SR=1.0D 短半径) 独立 BOM 行
                                if let Some((elbow_code, elbow_desc, orient_note, elbow_wt)) = elbow_meta {
                                    items.push(BomItem {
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
                                        weight_source: WeightSource::GeometricFallback,
                                        outer_area_m2: 0.0,
                                        inner_area_m2: 0.0,
                                        internal_volume_m3: 0.0,
                                        process_route: "外购入库→坡口→组焊".to_string(),
                                        nozzle_group: grp_tag,
                                        is_standard_purchased: true,
                                        bolt_count: None,
                                        extended_bolt_length_mm: None,
                                remarks: String::new(),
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
                            let (wt, src) = if !saddle_use_solid_weight_override
                                && let Some(srec) = StandardsCatalog::find_saddle(req_type, angle, parent_dn)
                                    .or_else(|| StandardsCatalog::find_saddle("BI", angle, parent_dn))
                                    .or_else(|| StandardsCatalog::find_saddle("A", angle, parent_dn))
                                    .or_else(|| StandardsCatalog::find_saddle("BII", angle, parent_dn))
                            {
                                (
                                    srec.weight_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} {}", srec.full_standard(), srec.model_key),
                                    },
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback)
                            };
                            let end_lbl = if spec.is_sliding { "S滑动端" } else { "F固定端" };
                            let pad_note = if spec.repad_material.trim().is_empty() {
                                String::new()
                            } else {
                                format!(" 垫板:{}", spec.repad_material.trim())
                            };
                            items.push(BomItem {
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
                                remarks: if spec.is_transport_saddle {
                                    "运输鞍座(临时)".to_string()
                                } else {
                                    String::new()
                                },
                            });
                        }
                        AttachmentKind::TubeBundle {
                            tube_od_mm,
                            tube_wall_thickness_mm,
                            length_mm,
                            baffle_count,
                            ..
                        } => {
                            internal_node_ids.insert(att.id);
                            let wt = pv_model::effective_tube_wall_thickness_mm(
                                *tube_od_mm,
                                *tube_wall_thickness_mm,
                            );
                            items.push(BomItem {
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
                            });
                        }
                        AttachmentKind::SupportLug { count, .. } => {
                            let (wt, src) = if let Some(rec) = EAR_LUG_SUPPORT_STANDARDS
                                .iter()
                                .find(|r| att.name.contains(r.model_code))
                                .or_else(|| StandardsCatalog::find_ear_lug_support(40.0))
                            {
                                (
                                    rec.unit_weight_kg * f64::from(*count),
                                    WeightSource::StandardTable {
                                        standard: format!("{} {} ×{count}", rec.full_standard(), rec.model_code),
                                    },
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback)
                            };
                            items.push(BomItem {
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
                                remarks: String::new(),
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
                            let (wt, src) = if let Some(rec) = StandardsCatalog::find_leg_support(grp, *section_size_mm) {
                                (
                                    rec.unit_weight_kg * f64::from(*count),
                                    WeightSource::StandardTable {
                                        standard: format!("{} {} ({})", rec.full_standard(), rec.model_code, rec.section_spec),
                                    },
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback)
                            };
                            items.push(BomItem {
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
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::LiftingLug {
                            lug_kind,
                            count,
                            rated_load_ton,
                            projection_mm,
                            ..
                        } => {
                            let code = match lug_kind {
                                LiftingLugKind::PlateSide => "SP",
                                LiftingLugKind::TrunnionShaft => "AX",
                                LiftingLugKind::TopPlate => "TP",
                                LiftingLugKind::TailLug => "TL",
                            };
                            let (wt, src) = if let Some(rec) = StandardsCatalog::find_lifting_lug(code, *rated_load_ton) {
                                (
                                    rec.unit_weight_kg * f64::from(*count),
                                    WeightSource::StandardTable {
                                        standard: format!("{} {}-{:.0}t", rec.full_standard(), rec.lug_code, rec.rated_load_ton),
                                    },
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback)
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("{code}-{rated_load_ton:.0}t 外伸{projection_mm:.0}"),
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
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::SightGlass { glass_kind, dn_mm, pn_mpa, .. } => {
                            let is_oblong = *glass_kind == SightGlassKind::Oblong;
                            let dn = dn_mm.round().max(50.0) as u32;
                            let pn_bar = (pn_mpa * 10.0).round().max(6.0) as u32;
                            let (wt, src, n_bolts) = if let Some(rec) = StandardsCatalog::find_sight_glass(is_oblong, dn, pn_bar) {
                                total_bolts = total_bolts.saturating_add(rec.bolt_count);
                                (
                                    rec.unit_weight_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} DN{} PN{}", rec.full_standard(), rec.dn_mm, rec.pn_bar),
                                    },
                                    Some(rec.bolt_count),
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback, None)
                            };
                            items.push(BomItem {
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
                                weight_source: src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "外购入库→复验".to_string(),
                                nozzle_group: Some(att.name.clone()),
                                is_standard_purchased: true,
                                bolt_count: n_bolts,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::TowerInternal {
                            internal_kind,
                            diameter_mm,
                            layer_count,
                            ..
                        } => {
                            internal_node_ids.insert(att.id);
                            tower_internal_ids.insert(att.id);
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
                            items.push(BomItem {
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
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::Platform {
                            width_mm,
                            sweep_angle_deg,
                            ..
                        } => {
                            items.push(BomItem {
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
                                weight_source: WeightSource::StandardTable {
                                    standard: "HG/T 21543-2018 《化工设备梯子、平台设计规范》".to_string(),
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
                                "GB 4053.2-2009 《固定式钢梯及平台安全要求 第2部分：钢斜梯》 / HG/T 21543-2018 盘梯"
                            } else {
                                "GB 4053.1-2009 《固定式钢梯及平台安全要求 第1部分：钢直梯》"
                            };
                            items.push(BomItem {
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
                                weight_source: WeightSource::StandardTable {
                                    standard: std_text.to_string(),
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
                            });
                        }
                        AttachmentKind::SphereColumns { .. }
                        | AttachmentKind::StiffeningRing { .. }
                        | AttachmentKind::PreWeldClip { .. } => {
                            items.push(BomItem {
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
                            });
                        }
                        AttachmentKind::NameplateAndGround {
                            insulation_thickness_mm,
                            has_ground_lug,
                            ..
                        } => {
                            items.push(BomItem {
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
                                    standard: "TSG 21-2016 《固定式压力容器安全技术监察规程》 铭牌与静电接地".to_string(),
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
                            });
                        }
                        AttachmentKind::LevelGauge {
                            dn_mm,
                            center_distance_mm,
                            pn_mpa,
                            is_magnetic,
                            ..
                        } => {
                            let n_bolts = 8_u32;
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            let pn_bar = (pn_mpa * 10.0).round().max(10.0) as u32;
                            let (wt, wt_src) = if let Some(rec) = StandardsCatalog::find_level_gauge(
                                *is_magnetic,
                                pn_bar,
                                *center_distance_mm,
                            ) {
                                let title = if *is_magnetic { "磁性浮子液位计" } else { "玻璃板液位计" };
                                (
                                    rec.assembly_weight_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} 《{title}》 C={:.0}mm", rec.standard, rec.center_distance_mm),
                                    },
                                )
                            } else {
                                warnings.push(format!(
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
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::StandardFlange,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("DN{dn_mm:.0} L={center_distance_mm:.0} PN{pn_mpa:.1} 外购成套"),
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
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::Handhole {
                            dn_mm,
                            pn_mpa,
                            is_quick_open,
                            ..
                        } => {
                            let n_bolts = if *dn_mm >= 250.0 { 12 } else { 8 };
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            let dn_u = dn_mm.round().max(100.0) as u32;
                            let (wt, wt_src) = if let Some(rec) = StandardsCatalog::find_manhole_handhole(true, dn_u, *pn_mpa) {
                                (
                                    rec.mass_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} 《{}》 DN{}", rec.standard, rec.kind_label, rec.dn_mm),
                                    },
                                )
                            } else {
                                let fallback_std = if *is_quick_open {
                                    "HG/T 21531-2014 《垂直吊盖带颈平焊法兰手孔》"
                                } else {
                                    "HG/T 21528-2014 《板式平焊法兰手孔》"
                                };
                                (
                                    att_props.weight_kg,
                                    WeightSource::Estimated {
                                        basis: format!("{fallback_std}（超标准表范围，按3D几何估算重）"),
                                    },
                                )
                            };
                            items.push(BomItem {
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
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::InsulationSupportRing {
                            ring_count,
                            ring_width_mm,
                            ring_thickness_mm,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("扁钢 {ring_width_mm:.0}×{ring_thickness_mm:.0} ×{ring_count}圈"),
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
                            });
                        }
                        AttachmentKind::HelicalStrake {
                            starts,
                            width_mm,
                            thickness_mm,
                            ..
                        } => {
                            let n = (*starts).max(1);
                            items.push(BomItem {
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
                            });
                        }
                        AttachmentKind::InternalBaffleOrPipe {
                            baffle_kind,
                            size_mm,
                            thickness_mm,
                            ..
                        } => {
                            items.push(BomItem {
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
                                    standard: "HG/T 20583-2020 《钢制化工容器结构设计规范》 内部防冲/导流件".to_string(),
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
                            });
                        }
                        AttachmentKind::BracketSupport {
                            count,
                            support_height_mm,
                            base_width_mm,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("支承式支座 H={support_height_mm:.0} 宽{base_width_mm:.0} ×{count}"),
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
                            });
                        }
                        AttachmentKind::SafetyReliefDevice {
                            device_kind,
                            dn_mm,
                            set_pressure_mpa,
                            ..
                        } => {
                            let n_bolts = if *dn_mm >= 100.0 { 8_u32 } else { 4_u32 };
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            let dn_u = dn_mm.round().max(25.0) as u32;
                            let pn_bar = (set_pressure_mpa * 10.0).ceil().max(16.0) as u32;
                            let (wt, wt_src) = match device_kind {
                                SafetyReliefKind::SafetyValve => {
                                    if let Some(sv) = StandardsCatalog::find_safety_valve(dn_u, pn_bar) {
                                        (
                                            sv.unit_weight_kg,
                                            WeightSource::StandardTable {
                                                standard: format!("{} 《弹簧直接载荷式安全阀》 DN{}×{}", sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm),
                                            },
                                        )
                                    } else {
                                        warnings.push(format!(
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
                                                standard: format!("{} 《爆破片安全装置 第1部分：基本要求》 DN{}", rd.standard, rd.dn_mm),
                                            },
                                        )
                                    } else {
                                        warnings.push(format!(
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
                                    let sv_wt = StandardsCatalog::find_safety_valve(dn_u, pn_bar).map(|r| r.unit_weight_kg);
                                    let rd_wt = StandardsCatalog::find_rupture_disc(dn_u, pn_bar).map(|r| r.assembly_weight_kg);
                                    match (sv_wt, rd_wt) {
                                        (Some(a), Some(b)) => (
                                            a + b,
                                            WeightSource::StandardTable {
                                                standard: "GB/T 12243-2021 《弹簧直接载荷式安全阀》 + GB/T 567.1-2012 《爆破片安全装置》".to_string(),
                                            },
                                        ),
                                        _ => {
                                            warnings.push(format!(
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
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::StandardFlange,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("{} DN{dn_mm:.0} Pset={set_pressure_mpa:.2}MPa 外购成套", device_kind.label()),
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
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::ExternalJacketOrCoil {
                            jacket_kind,
                            jacket_length_mm,
                            gap_or_pipe_dn_mm,
                            wall_thickness_mm,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::MainPlate,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("{} L={jacket_length_mm:.0} 规格{gap_or_pipe_dn_mm:.0}×{wall_thickness_mm:.0}", jacket_kind.label()),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "NB/T 47003.1-2022 《常压容器》 / HG/T 20583-2020 夹套与半管".to_string(),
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
                            });
                        }
                        AttachmentKind::AgitatorAssembly {
                            shaft_diameter_mm,
                            shaft_length_mm,
                            impeller_diameter_mm,
                            motor_power_kw,
                            ..
                        } => {
                            items.push(BomItem {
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
                            });
                            total_bolts = total_bolts.saturating_add(12);
                        }
                        AttachmentKind::BreatherAndArrestor {
                            dn_mm,
                            has_flame_arrestor,
                            ..
                        } => {
                            let n_bolts = 8_u32;
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            let dn_u = dn_mm.round().max(50.0) as u32;
                            let kind_key = if *has_flame_arrestor { "COMBINED" } else { "BREATHER" };
                            let (wt, wt_src) = if let Some(rec) = StandardsCatalog::find_breather_arrestor(kind_key, dn_u) {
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
                                        basis: "GB/T 13347-2010 / SY/T 0511.1-2010（超标准表范围，按3D几何估算重）".to_string(),
                                    },
                                )
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::StandardFlange,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!(
                                    "DN{dn_mm:.0} {} 外购成套",
                                    if *has_flame_arrestor { "呼吸阀+阻火器" } else { "呼吸阀" }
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
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::CathodicAnode {
                            count,
                            anode_length_mm,
                            unit_weight_kg,
                            ..
                        } => {
                            items.push(BomItem {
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
                            });
                        }
                        AttachmentKind::DrainAndVentSet {
                            dn_mm,
                            pn_mpa,
                            has_siphon_or_elbow,
                            ..
                        } => {
                            let n_bolts = 4_u32;
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::NozzlePipe,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!(
                                    "DN{dn_mm:.0} PN{pn_mpa:.1}{}",
                                    if *has_siphon_or_elbow { " 含90°弯管" } else { "" }
                                ),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "HG/T 20583-2020 《钢制化工容器结构设计规范》 排净/放空组件".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: att_props.inner_area_m2,
                                internal_volume_m3: att_props.internal_volume_m3,
                                process_route: "切管/弯头组对→坡口→D类焊".to_string(),
                                nozzle_group: Some(att.name.clone()),
                                is_standard_purchased: false,
                                bolt_count: Some(n_bolts),
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                    }
                }
            }
        }

        // 为全部主构件与附属件 BOM 行贯通「执行标准」：优先体现用户自定义标准，未命中标准原表时补齐构件默认执行标准
        for item in &mut items {
            let custom_std = doc
                .meta
                .extra_params
                .get(&format!("__std.{}", item.node_id))
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            if let Some(custom) = custom_std {
                match &mut item.weight_source {
                    WeightSource::StandardTable { standard } => {
                        if !standard.contains(custom) {
                            *standard = format!("{custom} | {standard}");
                        }
                    }
                    WeightSource::GeometricFallback => {
                        item.weight_source = WeightSource::Estimated {
                            basis: format!("{custom} (3D解析重)"),
                        };
                    }
                    WeightSource::Estimated { basis } => {
                        if !basis.contains(custom) {
                            *basis = format!("{custom} | {basis}");
                        }
                    }
                }
            } else if matches!(item.weight_source, WeightSource::GeometricFallback) {
                let eff = doc.effective_standard(item.node_id);
                if !eff.is_empty() {
                    item.weight_source = WeightSource::Estimated {
                        basis: format!("{eff} (3D解析重)"),
                    };
                }
            }
        }

        // 项目设置：塔内件不计入 BOM 重量与报价（甲供/另行采购），从明细中剔除并如实提示
        if !doc.meta.bom_include_tower_internals && !tower_internal_ids.is_empty() {
            let (excluded, kept): (Vec<BomItem>, Vec<BomItem>) = items
                .into_iter()
                .partition(|it| tower_internal_ids.contains(&it.node_id));
            items = kept;
            if !excluded.is_empty() {
                let excluded_kg: f64 = excluded.iter().map(|it| it.total_weight_kg).sum();
                let names: Vec<&str> = excluded.iter().map(|it| it.name.as_str()).collect();
                warnings.push(format!(
                    "按项目设置，塔内件 {} 项（{}，合计 {excluded_kg:.1} kg）不计入 BOM 重量与报价；其支承圈焊缝仍计入焊材，3D 三态重量不受影响",
                    excluded.len(),
                    names.join("、")
                ));
            }
        }

        let mut total_net_weight_kg = 0.0;
        let mut carbon_steel_weight_kg = 0.0;
        let mut stainless_steel_weight_kg = 0.0;
        let mut clad_plate_weight_kg = 0.0;
        let mut standard_parts_weight_kg = 0.0;
        let mut carbon_outer_area_m2 = 0.0;
        let mut stainless_surface_area_m2 = 0.0;
        let mut total_lining_inner_area_m2 = 0.0;
        let mut total_paint_outer_area_m2 = 0.0;
        let mut total_heat_transfer_area_m2 = 0.0;
        let mut total_internal_volume_m3 = 0.0;

        for item in &items {
            let is_temp_transport = item.remarks.contains("运输鞍座(临时)");
            if !is_temp_transport {
                total_net_weight_kg += item.total_weight_kg;
            }
            if item.category == BomCategory::TubeBundle {
                total_heat_transfer_area_m2 += item.outer_area_m2;
            } else if !internal_node_ids.contains(&item.node_id) {
                total_lining_inner_area_m2 += item.inner_area_m2;
                total_paint_outer_area_m2 += item.outer_area_m2;
            }
            total_internal_volume_m3 += item.internal_volume_m3;
            if !is_temp_transport {
                if item.is_standard_purchased {
                    standard_parts_weight_kg += item.total_weight_kg;
                } else {
                    match item.material_group {
                        MaterialGroup::CarbonSteel => carbon_steel_weight_kg += item.total_weight_kg,
                        MaterialGroup::StainlessSteel => {
                            stainless_steel_weight_kg += item.total_weight_kg;
                        }
                        MaterialGroup::CladPlate { .. } => {
                            clad_plate_weight_kg += item.total_weight_kg;
                        }
                        MaterialGroup::NonWeldable => {}
                    }
                }
            }

            if item.category != BomCategory::TubeBundle
                && !internal_node_ids.contains(&item.node_id)
            {
                match item.material_group {
                    MaterialGroup::CarbonSteel | MaterialGroup::CladPlate { .. } => {
                        carbon_outer_area_m2 += item.outer_area_m2;
                    }
                    MaterialGroup::StainlessSteel => {
                        stainless_surface_area_m2 += item.outer_area_m2 + item.inner_area_m2;
                    }
                    MaterialGroup::NonWeldable => {}
                }
            }
        }

        Ok(BomSummary {
            items,
            total_net_weight_kg,
            carbon_steel_weight_kg,
            stainless_steel_weight_kg,
            clad_plate_weight_kg,
            standard_parts_weight_kg,
            carbon_outer_area_m2,
            stainless_surface_area_m2,
            total_lining_inner_area_m2,
            total_paint_outer_area_m2,
            total_heat_transfer_area_m2,
            total_internal_volume_m3,
            total_tubesheet_holes,
            total_bolts,
            warnings,
            enterprise_header: Some(doc.enterprise_profile()),
        })
    }
}

