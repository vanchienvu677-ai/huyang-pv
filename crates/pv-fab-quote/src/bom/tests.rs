use super::*;
use crate::FabQuoteError;
use pv_kernel::evaluate_document;
use pv_model::presets::preset_3e_128_kettle_exchanger;
use pv_model::{
    AttachmentKind, MainComponentKind, TowerInternalKind, TubeBundleKind, TubeLayoutPattern,
};

/// 项目开关「塔内件不计入重量与报价」：关闭后明细剔除、净重减少，并给出提示；默认计入
#[test]
fn tower_internals_can_be_excluded_from_bom_weight() -> Result<(), FabQuoteError> {
    let mut doc = preset_3e_128_kettle_exchanger();
    assert!(doc.meta.bom_include_tower_internals, "默认应计入");
    let id = doc.alloc_id();
    let host = doc
        .assemblies
        .iter_mut()
        .flat_map(|a| a.main_chain.iter_mut())
        .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
        .ok_or_else(|| FabQuoteError::InvalidParameter("夹具前提：需要筒体".to_string()))?;
    host.attachments.push(pv_model::Attachment {
        id,
        name: "塔盘组T".to_string(),
        material: "S30408".to_string(),
        density_kg_m3: 7930.0,
        kind: AttachmentKind::TowerInternal {
            internal_kind: TowerInternalKind::SieveTray,
            axial_start_mm: 200.0,
            layer_count: 3,
            tray_spacing_mm: 450.0,
            layer_thickness_mm: 20.0,
            diameter_mm: 900.0,
            tray_start_no: 1,
            tray_no_step: 1,
            support_ring_width_mm: 50.0,
            support_ring_thickness_mm: 10.0,
            downcomer_thickness_mm: 6.0,
            packing_material: String::new(),
            packing_bulk_density_kg_m3: 0.0,
        },
        visual: pv_model::PartVisual::default(),
        mfg: Default::default(),
    });
    let scene = evaluate_document(&doc);
    let with = BomBuilder::build(&doc, &scene, false)?;
    assert!(with.items.iter().any(|it| it.node_id == id));

    doc.meta.bom_include_tower_internals = false;
    let without = BomBuilder::build(&doc, &scene, false)?;
    assert!(without.items.iter().all(|it| it.node_id != id));
    assert!(without.total_net_weight_kg < with.total_net_weight_kg);
    assert!(
        without
            .warnings
            .iter()
            .any(|w| w.contains("塔盘组T") && w.contains("不计入"))
    );
    Ok(())
}

#[test]
fn bom_includes_cutting_size_nozzle_group_and_lining_paint_volume_totals() {
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok());
    if let Ok(bom) = res {
        assert!(!bom.items.is_empty());
        assert!(bom.total_lining_inner_area_m2 > 0.0);
        assert!(bom.total_paint_outer_area_m2 > 0.0);
        assert!(bom.total_heat_transfer_area_m2 > 50.0);
        // 壳体油漆面积不应被换热管束的数百平米换热面积淹没
        assert!(bom.total_paint_outer_area_m2 < bom.total_heat_transfer_area_m2);
        assert!(bom.total_internal_volume_m3 > 0.0);
        assert!(
            bom.items
                .iter()
                .all(|it| !it.cutting_size.is_empty() && !it.process_route.is_empty())
        );
        assert!(bom.items.iter().any(|it| it.nozzle_group.is_some()));
        assert!(!bom.material_procurement_summary().is_empty());
        assert!(!bom.nozzle_group_summary().is_empty());
        let detail_csv =
            bom.to_gaohui_detail_csv(&doc.meta.equipment_tag, &doc.meta.equipment_name);
        assert!(detail_csv.contains("一、主体承压构件"));
        assert!(detail_csv.contains("二、工艺管口及人孔组件"));
        let mat_csv = bom.to_gaohui_material_summary_csv(&doc.meta.equipment_tag);
        assert!(mat_csv.contains("材料采购汇总表"));
    }
}

#[test]
fn bom_includes_skirt_anchor_bolts_and_base_ring_cutting_size() {
    let doc = pv_model::presets::preset_y101_spray_tower();
    let scene = evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok());
    if let Ok(bom) = res {
        let anchor_item = bom.items.iter().find(|it| it.name.contains("地脚螺栓"));
        assert!(
            anchor_item.is_some(),
            "Y-101 BOM 应包含裙座地脚螺栓标准件行"
        );
        if let Some(item) = anchor_item {
            assert_eq!(item.quantity, 24);
            assert!(item.is_standard_purchased);
            assert!(item.total_weight_kg > 200.0);
        }
        let skirt_item = bom.items.iter().find(|it| {
            it.name.contains("裙座") && !it.name.contains("地脚螺栓") && !it.name.contains("螺栓座")
        });
        assert!(
            skirt_item.is_some_and(|it| it.cutting_size.contains("基础环")),
            "裙座下料尺寸应标注基础环规格"
        );
        // 校验裙座行 / 螺栓座行与 3D 内核的拆分关系：裙座行恰好扣除内核计入的筋板盖板重，
        // 螺栓座行 = 筋板盖板重 + 垫板估算重（垫板 3D 未建模，是 BOM 独有的增量）
        if let Some(skirt_mc) = doc
            .assemblies
            .iter()
            .flat_map(|a| &a.main_chain)
            .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
            && let MainComponentKind::Skirt {
                bottom_diameter_mm,
                thickness_mm,
                base_ring_od_mm,
                base_ring_thickness_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                anchor_bolt_circle_mm,
                chair_spec,
                ..
            } = &skirt_mc.kind
            && let Some(props) = scene.props_by_id.get(&skirt_mc.id)
        {
            let steel_volume_m3 = pv_model::skirt_chair_steel_for_bolt(
                *bottom_diameter_mm,
                *bottom_diameter_mm + 2.0 * *thickness_mm,
                *base_ring_od_mm,
                *base_ring_thickness_mm,
                *anchor_bolt_count,
                *anchor_bolt_circle_mm,
                Some(anchor_bolt_size.as_str()),
                chair_spec,
            )
            .map_or(0.0, |c| c.total_volume_m3());
            let mut own_rows = bom
                .items
                .iter()
                .filter(|it| it.node_id == skirt_mc.id && !it.name.contains("地脚螺栓"));
            let skirt_row = own_rows.find(|it| !it.name.contains("螺栓座"));
            let chair_row = own_rows.find(|it| it.name.contains("螺栓座"));
            assert_skirt_chair_split(
                "Y-101 预设",
                props.weight_kg,
                props.solid_volume_m3,
                steel_volume_m3,
                skirt_row,
                chair_row,
            );
        }
        assert!(bom.total_bolts >= 24);
    }
}

/// 校验裙座行 / 螺栓座行与 3D 内核的拆分关系：
/// 裙座行 = 3D 裙座实体重 − 内核计入的筋板盖板重；螺栓座行 = 筋板盖板重 + 垫板估算重。
fn assert_skirt_chair_split(
    case: &str,
    geom_wt: f64,
    geom_vol: f64,
    steel_vol: f64,
    skirt_row: Option<&BomItem>,
    chair_row: Option<&BomItem>,
) {
    let mut problems = Vec::new();
    let steel_wt = steel_vol * geom_wt / geom_vol;
    match skirt_row {
        None => problems.push("缺少裙座主行".to_string()),
        Some(row) if steel_vol > 0.0 => {
            if (row.total_weight_kg - (geom_wt - steel_wt)).abs() >= 1.0e-6 {
                problems.push(format!(
                    "裙座行 {} 应恰好扣除内核计入的筋板盖板重，期望 {}",
                    row.total_weight_kg,
                    geom_wt - steel_wt
                ));
            }
        }
        Some(row) => {
            if (row.total_weight_kg - geom_wt).abs() >= 1.0e-6 {
                problems.push(format!(
                    "裙座行 {} 应等于 3D 实体重 {geom_wt}",
                    row.total_weight_kg
                ));
            }
        }
    }
    match chair_row {
        None if steel_vol > 0.0 => problems.push("内核计入筋板盖板却没有螺栓座行".to_string()),
        Some(row) if steel_vol <= 0.0 => problems.push(format!(
            "内核未计入筋板盖板却拆出了螺栓座行（{} kg）",
            row.total_weight_kg
        )),
        Some(row) => {
            if row.total_weight_kg <= steel_wt {
                problems.push(format!(
                    "螺栓座行 {} 应大于筋板盖板重 {steel_wt}（含垫板）",
                    row.total_weight_kg
                ));
            }
            if !row.remarks.contains("垫板") {
                problems.push(format!("螺栓座行备注应注明垫板为估算：{}", row.remarks));
            }
        }
        None => {}
    }
    assert!(problems.is_empty(), "{case}: {problems:?}");
}

#[test]
fn bom_skirt_chair_split_follows_the_kernel_for_every_chair_type() {
    let mut checked = 0;
    for chair_type in ["圈座", "加筋座", "单环板"] {
        let mut doc = pv_model::presets::preset_y101_spray_tower();
        if let Some(skirt_mc) = doc
            .assemblies
            .iter_mut()
            .flat_map(|a| &mut a.main_chain)
            .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
            && let MainComponentKind::Skirt { chair_spec, .. } = &mut skirt_mc.kind
        {
            chair_spec.chair_type = chair_type.to_string();
        }
        let scene = evaluate_document(&doc);
        if let Some(skirt_mc) = doc
            .assemblies
            .iter()
            .flat_map(|a| &a.main_chain)
            .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
            && let MainComponentKind::Skirt {
                bottom_diameter_mm,
                thickness_mm,
                base_ring_od_mm,
                base_ring_thickness_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                anchor_bolt_circle_mm,
                chair_spec,
                ..
            } = &skirt_mc.kind
            && let Some(props) = scene.props_by_id.get(&skirt_mc.id)
            && let Ok(bom) = BomBuilder::build(&doc, &scene, false)
        {
            checked += 1;
            let steel_volume_m3 = pv_model::skirt_chair_steel_for_bolt(
                *bottom_diameter_mm,
                *bottom_diameter_mm + 2.0 * *thickness_mm,
                *base_ring_od_mm,
                *base_ring_thickness_mm,
                *anchor_bolt_count,
                *anchor_bolt_circle_mm,
                Some(anchor_bolt_size.as_str()),
                chair_spec,
            )
            .map_or(0.0, |c| c.total_volume_m3());
            let mut own_rows = bom
                .items
                .iter()
                .filter(|it| it.node_id == skirt_mc.id && !it.name.contains("地脚螺栓"));
            let skirt_row = own_rows.find(|it| !it.name.contains("螺栓座"));
            let chair_row = own_rows.find(|it| it.name.contains("螺栓座"));
            assert_skirt_chair_split(
                chair_type,
                props.weight_kg,
                props.solid_volume_m3,
                steel_volume_m3,
                skirt_row,
                chair_row,
            );
            match chair_type {
                "单环板" => assert!(chair_row.is_none(), "单环板座不拆螺栓座行"),
                "圈座" => assert!(chair_row.is_some_and(|r| r.quantity == 1), "圈座按 1 圈计"),
                _ => assert!(chair_row.is_some_and(|r| r.quantity > 1), "加筋座按座数计"),
            }
        }
    }
    assert_eq!(checked, 3, "三种螺栓座型式都必须走到拆分校验");
}

#[test]
fn estimated_weight_source_is_labelled_honestly_in_exports() {
    // 四类“标准只规定结构、未给单重”的构件必须标 Estimated，且估算依据要写清楚；
    // 不得再冒充 StandardTable（标准无表可查）
    let doc = pv_model::presets::preset_y101_spray_tower();
    let scene = evaluate_document(&doc);
    if let Ok(bom) = BomBuilder::build(&doc, &scene, false) {
        for it in &bom.items {
            if it.name.contains("地脚螺栓")
                || it.name.contains("螺栓座")
                || it.name.contains("垫片")
                || it.name.contains("螺柱")
            {
                assert!(
                    matches!(&it.weight_source, WeightSource::Estimated { basis } if !basis.trim().is_empty()),
                    "{} 必须标注 Estimated 且估算依据非空，不得冒充标准表来源",
                    it.name
                );
                if let WeightSource::Estimated { basis } = &it.weight_source {
                    assert!(
                        basis.contains("估算")
                            || basis.contains("未规定")
                            || basis.contains("未给"),
                        "{} 的依据应说明是估算/标准未规定：{basis}",
                        it.name
                    );
                }
            }
        }
        // CSV 与 HTML 导出要能看到依据原文
        let csv = bom.to_gaohui_detail_csv(&doc.meta.equipment_tag, &doc.meta.equipment_name);
        assert!(csv.contains("NB/T 47041-2014 未规定螺栓座尺寸表"));
        assert!(csv.contains("按估算重量：L=max(20d,800)"));
    }
}

#[test]
fn bom_nozzle_with_elbow_does_not_double_count_weight() {
    let mut doc = pv_model::presets::preset_y101_spray_tower();
    let mut target_id = None;
    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            for att in &mut mc.attachments {
                if let AttachmentKind::Nozzle {
                    pn_mpa,
                    flange_spec,
                    ..
                } = &mut att.kind
                    && *pn_mpa > 0.0
                {
                    flange_spec.has_elbow = true;
                    flange_spec.elbow_radius_kind = "LR".to_string();
                    target_id = Some(att.id);
                    break;
                }
            }
            if target_id.is_some() {
                break;
            }
        }
        if target_id.is_some() {
            break;
        }
    }
    let scene = evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok());
    if let (Ok(bom), Some(nid)) = (res, target_id) {
        let att_geom_wt = scene.props_by_id.get(&nid).map_or(0.0, |p| p.weight_kg);
        let bom_nozzle_sum: f64 = bom
            .items
            .iter()
            .filter(|it| {
                it.node_id == nid && !it.name.contains("垫片") && !it.name.contains("螺柱")
            })
            .map(|it| it.total_weight_kg)
            .sum();
        assert!(
            bom.items
                .iter()
                .any(|it| it.node_id == nid && it.name.contains("90°弯头")),
            "启用弯头的管口应生成独立 90°弯头 BOM 行"
        );
        assert!(
            !bom.items
                .iter()
                .any(|it| it.node_id == nid
                    && (it.name.contains("垫片") || it.name.contains("螺柱"))),
            "启用 90°弯头的管口应互斥跳过垫片与螺柱 BOM 行"
        );
        assert!(
            bom_nozzle_sum <= att_geom_wt + 1e-6,
            "管口+法兰+弯头 BOM 重量不得双计（不得超过几何重上界）：bom={bom_nozzle_sum}, geom={att_geom_wt}"
        );
        // 第 2A 批：接管行下料文本携带统一净长 L=（切管长度不再虚标外伸 P）
        assert!(
            bom.items.iter().any(|it| it.node_id == nid
                && it.name.contains("接管")
                && it.cutting_size.contains("L=")),
            "弯头管口的接管行下料文本应携带净长 L= 口径"
        );
    }
}

#[test]
fn bom_nozzle_fasteners_follow_blind_manhole_mating_and_asme_class() {
    let mut doc = pv_model::presets::preset_y101_spray_tower();
    let mut open_id = None;
    let mut mating_id = None;
    let mut blind_asme_id = None;
    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            for att in &mut mc.attachments {
                if let AttachmentKind::Nozzle {
                    pn_mpa,
                    is_manhole,
                    flange_spec,
                    ..
                } = &mut att.kind
                    && *pn_mpa > 0.0
                    && !*is_manhole
                {
                    if open_id.is_none() {
                        flange_spec.has_blind_flange = false;
                        flange_spec.has_mating_fasteners = false;
                        flange_spec.has_elbow = false;
                        open_id = Some(att.id);
                    } else if mating_id.is_none() {
                        flange_spec.has_blind_flange = false;
                        flange_spec.has_mating_fasteners = true;
                        flange_spec.has_elbow = false;
                        mating_id = Some(att.id);
                    } else if blind_asme_id.is_none() {
                        flange_spec.standard = "ASME B16.5".to_string();
                        flange_spec.class_rating = Some(300);
                        flange_spec.has_blind_flange = true;
                        flange_spec.has_elbow = false;
                        blind_asme_id = Some(att.id);
                        break;
                    }
                }
            }
        }
    }
    let scene = evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok(), "BOM 构建应成功");
    if let Ok(bom) = res {
        if let Some(oid) = open_id {
            assert!(
                !bom.items.iter().any(|it| it.node_id == oid
                    && (it.name.contains("垫片") || it.name.contains("螺柱"))),
                "普通敞口接管不应生成垫片或螺柱 BOM 行"
            );
        }
        if let Some(mid) = mating_id {
            assert!(
                bom.items
                    .iter()
                    .any(|it| it.node_id == mid && it.name.contains("垫片"))
                    && bom
                        .items
                        .iter()
                        .any(|it| it.node_id == mid && it.name.contains("螺柱"))
                    && !bom
                        .items
                        .iter()
                        .any(|it| it.node_id == mid && it.name.contains("法兰盖(BL)")),
                "单配紧固件接管应生成垫片和螺柱行但不含盲板"
            );
        }
        if let Some(bid) = blind_asme_id {
            let has_class_gasket = bom.items.iter().any(|it| {
                it.node_id == bid
                    && it.name.contains("垫片")
                    && matches!(&it.weight_source, WeightSource::Estimated { basis } if basis.contains("HG/T 20633-2009"))
            });
            assert!(
                has_class_gasket,
                "ASME B16.5 Class 300 法兰应识别为 Class 垫片标准"
            );
            assert!(
                bom.items
                    .iter()
                    .any(|it| it.node_id == bid && it.name.contains("法兰盖(BL)")),
                "带盲板接管应生成法兰盖(BL) BOM 行"
            );
        }
    }
}

#[test]
fn bom_manhole_uses_standard_table_including_atmospheric() -> Result<(), FabQuoteError> {
    let mut doc = preset_3e_128_kettle_exchanger();
    let atm_id = doc.alloc_id();
    let tg_id = doc.alloc_id();
    let host = doc
        .assemblies
        .iter_mut()
        .flat_map(|a| a.main_chain.iter_mut())
        .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
        .ok_or_else(|| FabQuoteError::InvalidParameter("夹具前提：需要筒体".to_string()))?;
    host.attachments.push(pv_model::Attachment {
        id: atm_id,
        name: "M_ATM".to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::Nozzle {
            dn_mm: 450.0,
            projection_mm: 950.0,
            wall_thickness_mm: 8.0,
            axial_offset_mm: 400.0,
            angle_deg: 0.0,
            has_repad: false,
            pn_mpa: 0.0,
            is_manhole: true,
            flange_spec: pv_model::NozzleFlangeSpec {
                manhole_standard: "HG/T 21515-2014".to_string(),
                manhole_facing: "FF".to_string(),
                ..Default::default()
            },
        },
        visual: pv_model::PartVisual::default(),
        mfg: Default::default(),
    });
    host.attachments.push(pv_model::Attachment {
        id: tg_id,
        name: "M_TG".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::Nozzle {
            dn_mm: 450.0,
            projection_mm: 950.0,
            wall_thickness_mm: 12.0,
            axial_offset_mm: 900.0,
            angle_deg: 90.0,
            has_repad: false,
            pn_mpa: 1.6,
            is_manhole: true,
            flange_spec: pv_model::NozzleFlangeSpec {
                manhole_standard: "HG/T 21517-2014".to_string(),
                manhole_facing: "TG".to_string(),
                manhole_open_dir: "垂直右开".to_string(),
                ..Default::default()
            },
        },
        visual: pv_model::PartVisual::default(),
        mfg: Default::default(),
    });

    let scene = evaluate_document(&doc);
    let bom = BomBuilder::build(&doc, &scene, false)?;

    let atm_item = bom
        .items
        .iter()
        .find(|it| it.node_id == atm_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少常压人孔 BOM 行".to_string()))?;
    assert!(
        !atm_item.cutting_size.contains("无焊法兰套管"),
        "常压人孔不得误判为无焊法兰套管：{}",
        atm_item.cutting_size
    );
    assert!((atm_item.total_weight_kg - 58.0).abs() < 1e-6);
    assert_eq!(atm_item.bolt_count, Some(16));
    assert!(matches!(
        &atm_item.weight_source,
        WeightSource::StandardTable { standard } if standard.contains("HG/T 21515-2014")
    ));

    let tg_item = bom
        .items
        .iter()
        .find(|it| it.node_id == tg_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少榫槽面人孔 BOM 行".to_string()))?;
    assert!((tg_item.total_weight_kg - 170.0).abs() < 1e-6);
    assert_eq!(tg_item.bolt_count, Some(20));
    assert!(tg_item.cutting_size.contains("垂直右开"));
    assert!(matches!(
        &tg_item.weight_source,
        WeightSource::StandardTable { standard } if standard.contains("HG/T 21517-2014") && standard.contains("TG")
    ));
    Ok(())
}

/// P1①：筒体不等厚对焊削边侧表参数消费——BOM 备注含削边明细、
/// 工艺路线追加削边工序；未配置削边的其他构件不受影响。
#[test]
fn cylinder_trim_spec_flows_into_bom_remarks_and_route() -> Result<(), FabQuoteError> {
    let mut doc = preset_3e_128_kettle_exchanger();
    let cyl_id = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
        .map(|m| m.id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("夹具前提：需要筒体".to_string()))?;
    doc.set_main_extra_meta(
        cyl_id,
        &pv_model::MainPartExtraMeta {
            shell_kind: "卷制筒体".to_string(),
            cyl_trim_start_len_mm: Some(45.0),
            cyl_trim_start_thk_mm: Some(12.0),
            cyl_trim_end_len_mm: Some(60.0),
            cyl_trim_end_thk_mm: Some(10.0),
            ..Default::default()
        },
    );
    let scene = evaluate_document(&doc);
    let bom = BomBuilder::build(&doc, &scene, false)?;
    let row = bom
        .items
        .iter()
        .find(|it| it.node_id == cyl_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少筒体 BOM 行".to_string()))?;
    assert!(
        row.remarks.contains("始端削边L45/δ12") && row.remarks.contains("末端削边L60/δ10"),
        "BOM 备注应包含削边明细，实际：{}",
        row.remarks
    );
    assert!(
        row.process_route.ends_with("→削边"),
        "工艺路线应追加削边工序，实际：{}",
        row.process_route
    );
    // 未配置削边的构件路线不含削边工序
    assert!(
        bom.items
            .iter()
            .filter(|it| it.node_id != cyl_id)
            .all(|it| !it.process_route.ends_with("→削边")),
        "未配置削边不得追加削边工序"
    );
    Ok(())
}

/// P1②：锥壳偏心方位与上下翻转流向 BOM 备注与压制折边工序
#[test]
fn cone_eccentric_azimuth_and_flip_flow_into_bom() -> Result<(), FabQuoteError> {
    let mut doc = preset_3e_128_kettle_exchanger();
    let cone_id = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find(|m| matches!(m.kind, MainComponentKind::Cone { .. }))
        .map(|m| m.id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("夹具前提：需要锥壳".to_string()))?;
    doc.set_main_extra_meta(
        cone_id,
        &pv_model::MainPartExtraMeta {
            cone_kind: "偏心带折边".to_string(),
            cone_r1_mm: 60.0,
            cone_r2_mm: 100.0,
            cone_eccentric_azimuth_deg: Some(90.0),
            cone_flipped: Some(true),
            ..Default::default()
        },
    );
    let scene = evaluate_document(&doc);
    let bom = BomBuilder::build(&doc, &scene, false)?;
    let row = bom
        .items
        .iter()
        .find(|it| it.node_id == cone_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少锥壳 BOM 行".to_string()))?;
    assert!(
        row.remarks.contains("偏心方位90°") && row.remarks.contains("上下翻转"),
        "锥壳 BOM 备注应含偏心方位与翻转标记，实际：{}",
        row.remarks
    );
    assert!(
        row.process_route.ends_with("→压制折边"),
        "折边锥壳应追加压制折边工序，实际：{}",
        row.process_route
    );
    Ok(())
}

/// P1③：设备法兰细部 δ/h1/h2/R/密封面/螺柱标准长度流入 BOM 备注
#[test]
fn equipment_flange_details_flow_into_bom_remarks() -> Result<(), FabQuoteError> {
    let mut doc = preset_3e_128_kettle_exchanger();
    let fl_id = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find(|m| matches!(m.kind, MainComponentKind::EquipmentFlange { .. }))
        .map(|m| m.id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("夹具前提：需要设备法兰".to_string()))?;
    doc.set_main_extra_meta(
        fl_id,
        &pv_model::MainPartExtraMeta {
            flange_type_label: "NB/T 47022 乙型平焊 (B)".to_string(),
            flange_standard: "NB/T 47022-2012".to_string(),
            flange_bolt_spec: "M27".to_string(),
            flange_ring_thickness_mm: Some(46.0),
            flange_straight_height_h1_mm: Some(10.0),
            flange_neck_height_h2_mm: Some(44.0),
            flange_fillet_r_mm: Some(6.0),
            flange_facing_d_mm: Some(1080.0),
            flange_facing_f1_mm: Some(2.0),
            flange_stud_length_mm: Some(190.0),
            ..Default::default()
        },
    );
    let scene = evaluate_document(&doc);
    let bom = BomBuilder::build(&doc, &scene, false)?;
    let row = bom
        .items
        .iter()
        .find(|it| it.node_id == fl_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少设备法兰 BOM 行".to_string()))?;
    for token in ["δ=46", "h1=10", "h2=44", "R=6", "d=1080", "螺柱M27×190"] {
        assert!(
            row.remarks.contains(token),
            "设备法兰 BOM 备注应包含 {token}，实际：{}",
            row.remarks
        );
    }
    Ok(())
}

/// E2 + P2 BOM 消费闭环测试：垫片径扩、塔内件/视镜/液位计/安全阀/呼吸阀/排净口新字段反映进下料尺寸或备注
#[test]
fn bom_reflects_e2_gasket_expand_and_p2_attachment_details() -> Result<(), FabQuoteError> {
    let mut doc = preset_3e_128_kettle_exchanger();
    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            if let MainComponentKind::Gasket {
                radial_expand_mm, ..
            } = &mut mc.kind
            {
                *radial_expand_mm = 20.0;
            }
        }
    }
    let sg_id = doc.alloc_id();
    let lg_id = doc.alloc_id();
    let sv_id = doc.alloc_id();
    let dv_id = doc.alloc_id();
    let ti_id = doc.alloc_id();
    let host = doc
        .assemblies
        .iter_mut()
        .flat_map(|a| a.main_chain.iter_mut())
        .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少筒体".to_string()))?;
    host.attachments.extend([
        pv_model::Attachment {
            id: sg_id,
            name: "SG_TEST".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::SightGlass {
                glass_kind: pv_model::SightGlassKind::Circular,
                dn_mm: 100.0,
                slot_length_mm: 0.0,
                projection_mm: 900.0,
                axial_offset_mm: 300.0,
                angle_deg: 0.0,
                pn_mpa: 1.6,
                glass_material: "石英玻璃".to_string(),
                flange_material: "S31603".to_string(),
            },
            visual: Default::default(),
            mfg: Default::default(),
        },
        pv_model::Attachment {
            id: lg_id,
            name: "LG_TEST".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::LevelGauge {
                dn_mm: 25.0,
                center_distance_mm: 800.0,
                projection_mm: 920.0,
                axial_offset_mm: 400.0,
                angle_deg: 90.0,
                pn_mpa: 1.6,
                is_magnetic: true,
                has_drain_valve: true,
                has_heat_tracing: true,
                has_remote_transmitter: true,
            },
            visual: Default::default(),
            mfg: Default::default(),
        },
        pv_model::Attachment {
            id: sv_id,
            name: "SV_TEST".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::SafetyReliefDevice {
                device_kind: pv_model::SafetyReliefKind::SafetyValve,
                dn_mm: 50.0,
                outlet_dn_mm: 80.0,
                set_pressure_mpa: 1.6,
                projection_mm: 950.0,
                axial_offset_mm: 600.0,
                angle_deg: 0.0,
                axial_datum: pv_model::AxialDatum::HeadTangent,
                burst_pressure_mpa: None,
                relief_supply_mode: pv_model::ReliefSupplyMode::Unspecified,
            },
            visual: Default::default(),
            mfg: Default::default(),
        },
        pv_model::Attachment {
            id: dv_id,
            name: "DV_TEST".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::DrainAndVentSet {
                dn_mm: 40.0,
                outlet_dn_mm: 50.0,
                projection_mm: 920.0,
                axial_offset_mm: 250.0,
                angle_deg: 180.0,
                pn_mpa: 1.6,
                has_siphon_or_elbow: true,
                elbow_drop_height_mm: 350.0,
                has_skirt_sleeve: true,
                axial_datum: pv_model::AxialDatum::ComponentStart,
            },
            visual: Default::default(),
            mfg: Default::default(),
        },
        pv_model::Attachment {
            id: ti_id,
            name: "PACK_TEST".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::TowerInternal {
                internal_kind: TowerInternalKind::StructuredPacking,
                axial_start_mm: 800.0,
                layer_count: 1,
                tray_spacing_mm: 1000.0,
                layer_thickness_mm: 800.0,
                diameter_mm: 1200.0,
                tray_start_no: 1,
                tray_no_step: 1,
                support_ring_width_mm: 45.0,
                support_ring_thickness_mm: 8.0,
                downcomer_thickness_mm: 0.0,
                packing_material: "250Y 金属波纹规整".to_string(),
                packing_bulk_density_kg_m3: 320.0,
            },
            visual: Default::default(),
            mfg: Default::default(),
        },
    ]);

    let scene = evaluate_document(&doc);
    let bom = BomBuilder::build(&doc, &scene, false)?;

    let gasket_row = bom
        .items
        .iter()
        .find(|it| it.category == BomCategory::Gasket)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少垫片行".to_string()))?;
    assert!(
        gasket_row.cutting_size.contains("1410/Φ1330"),
        "垫片径向扩大 +20mm 后 BOM 下料尺寸应体现有效直径: {}",
        gasket_row.cutting_size
    );

    let sg_row = bom
        .items
        .iter()
        .find(|it| it.node_id == sg_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少视镜行".to_string()))?;
    assert!(sg_row.remarks.contains("石英玻璃") && sg_row.remarks.contains("S31603"));

    let lg_row = bom
        .items
        .iter()
        .find(|it| it.node_id == lg_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少液位计行".to_string()))?;
    assert!(
        lg_row.remarks.contains("排污阀")
            && lg_row.remarks.contains("蒸汽伴热")
            && lg_row.remarks.contains("远传变送器")
    );

    let sv_row = bom
        .items
        .iter()
        .find(|it| it.node_id == sv_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少安全阀行".to_string()))?;
    assert!(sv_row.cutting_size.contains("DN50/DN80"));
    assert!(sv_row.remarks.contains("封头切线"));

    let dv_row = bom
        .items
        .iter()
        .find(|it| it.node_id == dv_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少排净口行".to_string()))?;
    assert!(dv_row.cutting_size.contains("DN40/DN50"));
    assert!(dv_row.remarks.contains("350mm") && dv_row.remarks.contains("套管"));

    let ti_row = bom
        .items
        .iter()
        .find(|it| it.node_id == ti_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少填料行".to_string()))?;
    assert!(
        ti_row.remarks.contains("支撑圈W45×T8")
            && ti_row.remarks.contains("250Y")
            && ti_row.remarks.contains("320kg/m³")
    );
    Ok(())
}

#[test]
fn test_standard_exact_flange_keeps_standard_code() -> Result<(), FabQuoteError> {
    let doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let nozzle_id = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .flat_map(|m| m.attachments.iter())
        .find(|a| {
            matches!(
                a.kind,
                AttachmentKind::Nozzle {
                    is_manhole: false,
                    ..
                }
            )
        })
        .map(|a| a.id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少接管".to_string()))?;
    let scene = evaluate_document(&doc);
    let bom = BomBuilder::build(&doc, &scene, false)?;
    let flange_row = bom
        .items
        .iter()
        .find(|it| it.node_id == nozzle_id && it.name.contains("管法兰"))
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少管法兰 BOM 行".to_string()))?;
    assert!(
        flange_row.standard_status.is_exact(),
        "未改尺寸的标准管法兰应判 StandardExact，实际：{:?}",
        flange_row.standard_status
    );
    assert!(matches!(
        flange_row.weight_source,
        WeightSource::StandardTable { ref standard } if !standard.contains("非标")
    ));
    let csv = bom.to_gaohui_detail_csv(&doc.meta.equipment_tag, &doc.meta.equipment_name);
    assert!(csv.contains("HG/T 20592-2009"));
    Ok(())
}

#[test]
fn test_flange_modified_od_marked_nonstandard_with_deviations_in_bom() -> Result<(), FabQuoteError>
{
    let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let mut nozzle_id_opt = None;
    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            for att in &mut mc.attachments {
                if let AttachmentKind::Nozzle {
                    is_manhole: false,
                    flange_spec,
                    ..
                } = &mut att.kind
                    && nozzle_id_opt.is_none()
                {
                    flange_spec.has_blind_flange = true;
                    flange_spec.has_mating_fasteners = true;
                    nozzle_id_opt = Some(att.id);
                }
            }
        }
    }
    let nozzle_id =
        nozzle_id_opt.ok_or_else(|| FabQuoteError::InvalidParameter("缺少接管".to_string()))?;

    doc.set_standard_override(
        nozzle_id,
        Some(&pv_model::StandardDimOverride {
            outer_diameter_mm: Some(230.0),
            height_mm: Some(75.0),
            custom_drawing_no: Some("HY-FL-2026".to_string()),
            ..Default::default()
        }),
    );

    let scene = evaluate_document(&doc);
    let bom = BomBuilder::build(&doc, &scene, false)?;
    let flange_row = bom
        .items
        .iter()
        .find(|it| it.node_id == nozzle_id && it.name.contains("管法兰"))
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少管法兰 BOM 行".to_string()))?;
    let gasket_row = bom
        .items
        .iter()
        .find(|it| it.node_id == nozzle_id && it.name.contains("垫片"))
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少配对垫片 BOM 行".to_string()))?;
    let blind_row = bom
        .items
        .iter()
        .find(|it| it.node_id == nozzle_id && it.name.contains("法兰盖(BL)"))
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少配对盲板 BOM 行".to_string()))?;

    assert!(flange_row.standard_status.is_modified());
    assert!(
        gasket_row.standard_status.is_exact(),
        "仅修改主法兰时，配对垫片不得受主法兰覆写误污染：{:?}",
        gasket_row.standard_status
    );
    assert!(
        blind_row.standard_status.is_exact(),
        "仅修改主法兰时，配对盲板 BL 不得受主法兰覆写误污染：{:?}",
        blind_row.standard_status
    );
    assert!(
        flange_row
            .standard_status
            .format_standard_column()
            .starts_with("非标(改自 "),
        "标准号列应为 非标(改自 <标准号>)，实际：{}",
        flange_row.standard_status.format_standard_column()
    );
    assert!(flange_row.remarks.contains("与标准不一致:"));
    assert!(flange_row.remarks.contains("外径D=230≠标准"));
    assert!(flange_row.remarks.contains("高度H=75≠标准"));
    assert!(flange_row.remarks.contains("HY-FL-2026"));

    let csv = bom.to_gaohui_detail_csv(&doc.meta.equipment_tag, &doc.meta.equipment_name);
    assert!(csv.contains("非标(改自 "));
    Ok(())
}

/// 布管阻断门禁：孔桥为负的管束行量记 0 并降级为「布管校核阻断」，不得直通正式 BOM 与下料
#[test]
fn tube_bundle_negative_bridge_is_blocked_in_bom() -> Result<(), FabQuoteError> {
    let mut doc = preset_3e_128_kettle_exchanger();
    let id = doc.alloc_id();
    let host = doc
        .assemblies
        .iter_mut()
        .flat_map(|a| a.main_chain.iter_mut())
        .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
        .ok_or_else(|| FabQuoteError::InvalidParameter("夹具前提：需要筒体".to_string()))?;
    host.attachments.push(pv_model::Attachment {
        id,
        name: "问题管束".to_string(),
        material: "20#".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::TubeBundle {
            bundle_kind: TubeBundleKind::FixedTubesheet,
            layout_pattern: TubeLayoutPattern::Triangular30,
            tube_od_mm: 25.0,
            tube_wall_thickness_mm: 2.5,
            pitch_mm: 18.0,
            length_mm: 4000.0,
            outer_limit_dia_mm: 600.0,
            baffle_count: 8,
            baffle_cut_ratio: 0.25,
            tie_rod_count: 6,
            tie_rod_dia_mm: 12.0,
            pass_partition_lanes: 0,
            u_bend_min_radius_mm: 0.0,
            axial_start_mm: 0.0,
            center_exclude_dia_mm: 0.0,
            disabled_tube_indices: Vec::new(),
            tie_rod_tube_indices: Vec::new(),
            hx_assembly_group_id: None,
        },
        visual: pv_model::PartVisual::default(),
        mfg: Default::default(),
    });
    let scene = evaluate_document(&doc);
    let table = BomBuilder::build(&doc, &scene, false)?;
    let row = table
        .items
        .iter()
        .find(|it| it.node_id == id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("阻断行仍应保留以便人工处置".to_string()))?;
    assert_eq!(row.quantity, 0, "孔桥为负不得产出采购/下料数量");
    assert!(
        matches!(
            &row.standard_status,
            StandardConformance::CustomNonStandard { reason, .. }
                if reason.contains("布管校核阻断")
        ),
        "应降级为布管校核阻断待核状态，实际 {:?}",
        row.standard_status
    );
    assert!(
        row.remarks.contains("布管校核阻断"),
        "备注应写明阻断原因，实际 {:?}",
        row.remarks
    );
    Ok(())
}
