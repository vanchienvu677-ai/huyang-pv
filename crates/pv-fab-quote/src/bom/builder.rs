//! 标准化 BOM 聚合构建器实现与工艺下料/工艺路线辅助函数

use super::builder_attachments::{AttachmentBomCtx, append_attachment_bom_items};
use super::helpers::{
    main_component_cutting_size, main_component_extra_note_and_route, main_component_process_route,
};
use super::{BomBuilder, BomCategory, BomItem, BomSummary, WeightSource};
use crate::error::FabQuoteError;
use crate::material::{MaterialGroup, parse_material};
use pv_kernel::EvaluatedScene;
use pv_lining::compute_extended_bolt_length;
use pv_model::{MainComponentKind, PvDocument, SphericalHeadKind};
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;
use pv_standards::{StandardsCatalog, VesselFlangeType};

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
                        warnings.push(format!(
                            "构件「{}」{e}，标记为未知材料 (TBD) 禁止回退碳钢",
                            mc.name
                        ));
                        crate::material::MaterialClassification {
                            normalized_grade: mc.material.clone(),
                            group: MaterialGroup::UnknownMaterial(mc.material.clone()),
                            weld_metal_density_kg_m3: if mc.density_kg_m3 > 100.0 {
                                mc.density_kg_m3
                            } else {
                                0.0
                            },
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
                                standard: format!(
                                    "{} {}{dn}",
                                    rec.full_standard(),
                                    head_kind.code()
                                ),
                            }
                        } else {
                            WeightSource::GeometricFallback
                        };
                        (
                            BomCategory::Head,
                            false,
                            geom_props.weight_kg,
                            src,
                            None,
                            None,
                        )
                    }
                    MainComponentKind::ExpansionJoint {
                        inner_diameter_mm,
                        wave_count,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let src = if let Some(rec) = StandardsCatalog::find_expansion_joint(dn) {
                            WeightSource::StandardTable {
                                standard: format!(
                                    "{} DN{} ({}波)",
                                    rec.full_standard(),
                                    rec.dn_mm,
                                    wave_count
                                ),
                            }
                        } else {
                            WeightSource::GeometricFallback
                        };
                        (
                            BomCategory::SupportAndRing,
                            true,
                            geom_props.weight_kg,
                            src,
                            None,
                            None,
                        )
                    }
                    MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        blank_thickness_mm,
                        thickness_mm,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let wt_ratio = if *thickness_mm > 0.0 && *blank_thickness_mm > *thickness_mm
                        {
                            blank_thickness_mm / thickness_mm
                        } else {
                            1.0
                        };
                        let wt = geom_props.weight_kg * wt_ratio;
                        let src = if let Some(rec) = StandardsCatalog::find_head_eha(dn) {
                            WeightSource::StandardTable {
                                standard: format!(
                                    "{} EHA{dn} (曲面内高 {:.0}mm)",
                                    rec.full_standard(),
                                    rec.inner_depth_hi
                                ),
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
                        let fl_meta = doc.get_main_extra_meta(mc.id);
                        let preferred_ft = if fl_meta.flange_type_label.contains("甲型")
                            || fl_meta.flange_standard.contains("47021")
                        {
                            Some(VesselFlangeType::TypeAFlatWeld)
                        } else if fl_meta.flange_type_label.contains("乙型")
                            || fl_meta.flange_standard.contains("47022")
                        {
                            Some(VesselFlangeType::TypeBFlatWeld)
                        } else if fl_meta.flange_type_label.contains("长颈")
                            || fl_meta.flange_type_label.contains("WN")
                            || fl_meta.flange_standard.contains("47023")
                        {
                            Some(VesselFlangeType::LongWeldNeck)
                        } else {
                            None
                        };
                        let vf_hit = preferred_ft
                            .and_then(|ft| StandardsCatalog::find_vessel_flange(ft, pn_bar, dn))
                            .or_else(|| {
                                StandardsCatalog::find_vessel_flange(
                                    VesselFlangeType::LongWeldNeck,
                                    pn_bar,
                                    dn,
                                )
                            })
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
                            });
                        let (src, n_bolts, std_bolt_len) = if let Some(vf) = vf_hit {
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
                        let base_bolt_len = fl_meta
                            .flange_stud_length_mm
                            .filter(|v| *v > 0.0)
                            .unwrap_or(std_bolt_len);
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
                // 消费主构件侧表扩展参数（筒体削边、锥壳偏心/翻转、法兰细部等）写入 BOM 备注与工序路线
                let extra_meta = doc.get_main_extra_meta(mc.id);
                let (extra_note, extra_steps) =
                    main_component_extra_note_and_route(&mc.kind, &extra_meta);
                let mut process_route = main_component_process_route(&mc.kind).to_string();
                for step in extra_steps {
                    process_route.push('→');
                    process_route.push_str(step);
                }
                let remarks = if extra_note.is_empty() {
                    mc_remarks
                } else if mc_remarks.is_empty() {
                    extra_note
                } else {
                    format!("{mc_remarks} {extra_note}")
                };
                items.push(BomItem {
                    node_id: mc.id,
                    name: mc.name.clone(),
                    category,
                    material: mc_material,
                    material_group: mc_group,
                    spec: mc_spec,
                    cutting_size: main_component_cutting_size(
                        &mc.kind,
                        geom_props.unfold_length_mm,
                    ),
                    quantity: 1,
                    spare_quantity: 0,
                    unit_weight_kg: unit_wt,
                    total_weight_kg: unit_wt,
                    weight_source: wt_src,
                    outer_area_m2: geom_props.outer_area_m2,
                    inner_area_m2: geom_props.inner_area_m2,
                    internal_volume_m3: geom_props.internal_volume_m3,
                    process_route,
                    nozzle_group: None,
                    is_standard_purchased: is_std,
                    bolt_count: bolts,
                    extended_bolt_length_mm: ext_bolt_len,
                    remarks,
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
                    let unit_bolt_wt = std::f64::consts::PI
                        * (bolt_d_mm / 2000.0).powi(2)
                        * bolt_len_m
                        * CARBON_STEEL_DENSITY_KG_M3
                        * 1.15;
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
                        && let Some(chair) = pv_model::skirt_chair_steel_for_bolt(
                            *bottom_diameter_mm,
                            skirt_od,
                            *base_ring_od_mm,
                            *base_ring_thickness_mm,
                            *anchor_bolt_count,
                            *anchor_bolt_circle_mm,
                            Some(anchor_bolt_size.as_str()),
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
                        let pad_t = chair.pad_thickness_mm;
                        // 命中 qzlsz.dat 标准表时取标准垫板宽 L1，表外才回退 2.4d 估算
                        let pad_w = if chair.pad_width_mm > 0.0 {
                            chair.pad_width_mm
                        } else {
                            (bolt_d_mm * 2.4).max(75.0)
                        };
                        let pad_volume_m3 =
                            f64::from(chair.bolt_count) * pad_w * pad_w * pad_t / 1.0e9;
                        let chair_steel_wt = chair.total_volume_m3() * kernel_rho;
                        let pad_wt = pad_volume_m3 * kernel_rho;
                        let chair_total_wt = chair_steel_wt + pad_wt;
                        if let Some(skirt_row) = items.get_mut(main_item_idx) {
                            let deduct = chair_steel_wt.min(skirt_row.total_weight_kg);
                            skirt_row.total_weight_kg =
                                (skirt_row.total_weight_kg - deduct).max(0.0);
                            skirt_row.unit_weight_kg = skirt_row.total_weight_kg;
                        }
                        let chair_qty = if chair_kind == "圈座" {
                            1
                        } else {
                            *anchor_bolt_count
                        };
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
                    let mut ctx = AttachmentBomCtx {
                        doc,
                        scene,
                        parent_dn,
                        saddle_use_solid_weight_override,
                        extend_bolts,
                        items: &mut items,
                        warnings: &mut warnings,
                        internal_node_ids: &mut internal_node_ids,
                        tower_internal_ids: &mut tower_internal_ids,
                        total_bolts: &mut total_bolts,
                    };
                    append_attachment_bom_items(att, &mut ctx);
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
                        MaterialGroup::CarbonSteel => {
                            carbon_steel_weight_kg += item.total_weight_kg
                        }
                        MaterialGroup::StainlessSteel | MaterialGroup::DuplexStainless => {
                            stainless_steel_weight_kg += item.total_weight_kg;
                        }
                        MaterialGroup::CladPlate { .. } => {
                            clad_plate_weight_kg += item.total_weight_kg;
                        }
                        MaterialGroup::CrMoSteel
                        | MaterialGroup::NickelAlloy
                        | MaterialGroup::TitaniumAlloy
                        | MaterialGroup::NonWeldable
                        | MaterialGroup::UnknownMaterial(_) => {}
                    }
                }
            }

            if item.category != BomCategory::TubeBundle
                && !internal_node_ids.contains(&item.node_id)
            {
                match item.material_group {
                    MaterialGroup::CarbonSteel
                    | MaterialGroup::CrMoSteel
                    | MaterialGroup::CladPlate { .. } => {
                        carbon_outer_area_m2 += item.outer_area_m2;
                    }
                    MaterialGroup::StainlessSteel | MaterialGroup::DuplexStainless => {
                        stainless_surface_area_m2 += item.outer_area_m2 + item.inner_area_m2;
                    }
                    MaterialGroup::NickelAlloy
                    | MaterialGroup::TitaniumAlloy
                    | MaterialGroup::NonWeldable
                    | MaterialGroup::UnknownMaterial(_) => {}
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
