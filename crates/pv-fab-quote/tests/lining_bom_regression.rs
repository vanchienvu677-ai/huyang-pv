//! 第 3D-1 批回归单测：BOM 内衬加长螺栓实算与管板覆层/内衬净面积守恒
//!
//! 覆盖验收项：
//! 1. 典型钢衬四氟（PTFE 4mm）与耐酸橡胶（6mm）管口（DN50 PN16 / DN100 PN16 / DN200 PN25）：
//!    BOM 管法兰与配对紧固件的加长螺栓规格、长度严格等于 `pv-lining` 实算值（消费
//!    `pv-standards` HG/T 20592/20613 与 GB/T 6170），绝不回退 `2.8×C` 或 `80.0`；
//! 2. 设备法兰按侧表覆写 / NB/T 47023 / 侧表几何走 `pv-lining::compute_lining_bolt_length_from_geometry`，
//!    参数缺失时显式告警待溯源，禁止 `1.6×H` 静默估算；
//! 3. 带内衬及带复合钢板覆层的换热器管板在 BOM 中直接消费 `pv-calc::lining_tubesheet` 净面积
//!    （>0 且严格扣除穿管孔），覆层/衬层重 >0，且不破坏 `BomLineId` 唯一性与采购汇总重量守恒。

use pv_calc::{
    TubesheetLiningAreaInput, compute_tubesheet_lining_area_m2, tubesheet_effective_diameter_mm,
};
use pv_fab_quote::bom::{BomBuilder, BomCategory};
use pv_fab_quote::error::FabQuoteError;
use pv_kernel::evaluate_document;
use pv_lining::{
    FlangeBoltLengthInput, compute_extended_bolt_length, compute_lining_bolt_length_from_geometry,
};
use pv_model::presets::{preset_3e_128_kettle_exchanger, preset_v1101_vertical_ptfe_tank};
use pv_model::{
    Attachment, AttachmentKind, CladSpec, LiningKind, LiningSpec, MainComponent, MainComponentKind,
    MainPartExtraMeta, MfgStatus, NozzleFlangeSpec, PartVisual, PvDocument,
};
use pv_standards::{FlangeStandard, FlangeType, StandardsCatalog, find_hex_nut_washer};
use std::collections::BTreeSet;

/// 构造挂载典型 DN50 PN16 / DN100 PN16 / DN200 PN25 管口的内衬容器测试文档
fn build_lined_nozzle_doc(
    lining_kind: LiningKind,
    thickness_mm: f64,
) -> Result<PvDocument, FabQuoteError> {
    let mut doc = preset_v1101_vertical_ptfe_tank();
    doc.lining = LiningSpec {
        kind: lining_kind,
        thickness_mm,
        spark_test_kv: 15.0,
        vent_hole: true,
        extend_bolts: true,
    };
    let specs = [
        ("N_DN50_PN16", 50.0_f64, 1.6_f64, 4.0_f64),
        ("N_DN100_PN16", 100.0_f64, 1.6_f64, 5.0_f64),
        ("N_DN200_PN25", 200.0_f64, 2.5_f64, 8.0_f64),
    ];
    let ids = [doc.alloc_id(), doc.alloc_id(), doc.alloc_id()];
    let shell = doc
        .assemblies
        .iter_mut()
        .flat_map(|a| a.main_chain.iter_mut())
        .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
        .ok_or_else(|| FabQuoteError::InvalidParameter("预设缺少主筒体".to_string()))?;
    shell.attachments.clear();

    for ((name, dn, pn_mpa, wt), id) in specs.into_iter().zip(ids) {
        let flg = NozzleFlangeSpec {
            standard: "HG/T 20592-2009".to_string(),
            flange_type: "WN".to_string(),
            facing: "RF".to_string(),
            has_mating_fasteners: true,
            ..NozzleFlangeSpec::default()
        };
        shell.attachments.push(Attachment {
            id,
            name: name.to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: dn,
                projection_mm: 200.0,
                wall_thickness_mm: wt,
                angle_deg: 0.0,
                axial_offset_mm: 300.0,
                pn_mpa,
                has_repad: false,
                is_manhole: false,
                flange_spec: flg,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        });
    }
    Ok(doc)
}

#[test]
fn ptfe_and_rubber_nozzles_dn50_dn100_dn200_pn16_pn25_use_pv_lining_bolt_lengths()
-> Result<(), FabQuoteError> {
    let cases = [(LiningKind::Ptfe, 4.0_f64), (LiningKind::Rubber, 6.0_f64)];
    let nozzles = [
        ("N_DN50_PN16", 50.0_f64, 16.0_f64),
        ("N_DN100_PN16", 100.0_f64, 16.0_f64),
        ("N_DN200_PN25", 200.0_f64, 25.0_f64),
    ];

    for (kind, lining_t) in cases {
        let doc = build_lined_nozzle_doc(kind, lining_t)?;
        let scene = evaluate_document(&doc);
        let bom = BomBuilder::build(&doc, &scene, false)?;
        let hardcoded_80 =
            compute_extended_bolt_length(80.0, lining_t, 2).recommended_bolt_length_mm;

        for (tag, dn, pn_bar) in nozzles {
            let frec = StandardsCatalog::find_flange(
                FlangeStandard::Hgt20592_2009,
                FlangeType::WeldNeck,
                pn_bar,
                dn,
            )
            .ok_or_else(|| {
                FabQuoteError::InvalidParameter(format!("标准法兰缺失 DN{dn} PN{pn_bar}"))
            })?;
            let base_stud = frec
                .stud_length_for_facing("RF")
                .ok_or_else(|| FabQuoteError::InvalidParameter(format!("原表螺柱长缺失 DN{dn}")))?;
            let expected_len =
                compute_extended_bolt_length(base_stud, lining_t, 2).recommended_bolt_length_mm;
            let legacy_2p8c =
                compute_extended_bolt_length(frec.flange_thickness * 2.8, lining_t, 2)
                    .recommended_bolt_length_mm;

            let flg_item = bom
                .items
                .iter()
                .find(|it| it.name == format!("{tag} 管法兰") || it.name == tag)
                .ok_or_else(|| {
                    FabQuoteError::InvalidParameter(format!("BOM 缺少管法兰行 {tag}"))
                })?;
            let stud_item = bom
                .items
                .iter()
                .find(|it| it.name == format!("{tag} 螺柱/螺母"))
                .ok_or_else(|| {
                    FabQuoteError::InvalidParameter(format!("BOM 缺少紧固件行 {tag}"))
                })?;

            assert_eq!(
                flg_item.extended_bolt_length_mm,
                Some(expected_len),
                "{tag} 管法兰加长螺栓必须等于 pv-lining 实算值"
            );
            assert_eq!(
                stud_item.extended_bolt_length_mm,
                Some(expected_len),
                "{tag} 螺柱/螺母行加长螺栓必须与管法兰行一致"
            );
            assert!(
                stud_item.spec.contains(&frec.bolt_spec)
                    && stud_item.spec.contains(&format!("{expected_len:.0}")),
                "{tag} 紧固件规格应含真实螺栓规格 {}×{expected_len:.0}，实际：{}",
                frec.bolt_spec,
                stud_item.spec
            );
            assert_ne!(
                expected_len, legacy_2p8c,
                "{tag} 夹具断言前提：实算值应区别于 2.8×C 历史估算"
            );
            if dn >= 200.0 {
                assert_ne!(
                    expected_len, hardcoded_80,
                    "{tag} 实算值不得落入 80.0 硬编码值"
                );
            }
            // 校验 GB/T 6170 双螺母 + 螺柱柱体实算单重守恒
            let dia: u32 = frec.bolt_spec.trim_start_matches('M').parse().unwrap_or(16);
            assert!(find_hex_nut_washer(dia).is_some());
            assert!(
                (stud_item.total_weight_kg
                    - stud_item.unit_weight_kg * f64::from(stud_item.quantity))
                .abs()
                    < 1e-6
            );
        }
    }
    Ok(())
}

#[test]
fn vessel_flange_lining_bolt_uses_geometry_and_rejects_unsourceable() -> Result<(), FabQuoteError> {
    let mut doc = preset_v1101_vertical_ptfe_tank();
    doc.lining = LiningSpec {
        kind: LiningKind::Ptfe,
        thickness_mm: 4.0,
        spark_test_kv: 15.0,
        vent_hole: true,
        extend_bolts: true,
    };

    // 追加两台设备法兰：1 台具备侧表几何（盘厚 28mm + M24），1 台缺失全部基准参数
    let ok_id = doc.alloc_id();
    let bad_id = doc.alloc_id();
    if let Some(ap) = doc.assemblies.first_mut() {
        ap.main_chain.push(MainComponent {
            id: ok_id,
            name: "设备法兰-有几何".to_string(),
            material: "16Mn".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EquipmentFlange {
                inner_diameter_mm: 800.0,
                outer_diameter_mm: 940.0,
                height_mm: 90.0,
                pn_mpa: 1.6,
                bolt_count: 24,
                facing: "RF".to_string(),
                flipped: false,
            },
            attachments: Vec::new(),
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        });
        ap.main_chain.push(MainComponent {
            id: bad_id,
            name: "设备法兰-失源".to_string(),
            material: "16Mn".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EquipmentFlange {
                inner_diameter_mm: 800.0,
                outer_diameter_mm: 940.0,
                height_mm: 90.0,
                pn_mpa: 1.6,
                bolt_count: 24,
                facing: "RF".to_string(),
                flipped: false,
            },
            attachments: Vec::new(),
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        });
    }
    doc.set_main_extra_meta(
        ok_id,
        &MainPartExtraMeta {
            flange_bolt_spec: "M24".to_string(),
            flange_ring_thickness_mm: Some(28.0),
            flange_gasket_thickness_mm: Some(4.5),
            ..MainPartExtraMeta::default()
        },
    );

    let scene = evaluate_document(&doc);
    let bom = BomBuilder::build(&doc, &scene, false)?;

    let expected_geom = compute_lining_bolt_length_from_geometry(&FlangeBoltLengthInput {
        c1_mm: 28.0,
        c2_mm: 28.0,
        gasket_thickness_mm: 4.5,
        flanged_sides: 2,
        lining_thickness_mm: 4.0,
        thread_dia_mm: 24,
        thread_pitch_mm: 3.0,
        nut_thickness_mm: None,
        thread_allowance_mm: None,
    })
    .recommended_bolt_length_mm;

    let ok_item = bom
        .items
        .iter()
        .find(|it| it.node_id == ok_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少设备法兰-有几何行".to_string()))?;
    assert_eq!(ok_item.extended_bolt_length_mm, Some(expected_geom));
    assert_ne!(
        ok_item.extended_bolt_length_mm,
        Some(compute_extended_bolt_length(90.0 * 1.6, 4.0, 2).recommended_bolt_length_mm),
        "禁止退回 1.6×H 估算"
    );

    let bad_item = bom
        .items
        .iter()
        .find(|it| it.node_id == bad_id)
        .ok_or_else(|| FabQuoteError::InvalidParameter("缺少设备法兰-失源行".to_string()))?;
    assert!(
        bad_item.extended_bolt_length_mm.is_none(),
        "失源设备法兰不得估算长度"
    );
    assert!(
        bom.warnings
            .iter()
            .any(|w| w.contains("设备法兰-失源") && w.contains("待溯源")),
        "失源设备法兰必须输出显式待溯源诊断"
    );
    Ok(())
}

#[test]
fn lined_and_clad_tubesheet_bom_area_and_weight_deduct_holes_and_preserve_invariants()
-> Result<(), FabQuoteError> {
    // 1. 带防腐内衬的管板换热器
    let mut lined_doc = preset_3e_128_kettle_exchanger();
    lined_doc.lining = LiningSpec {
        kind: LiningKind::Ptfe,
        thickness_mm: 4.0,
        spark_test_kv: 15.0,
        vent_hole: true,
        extend_bolts: true,
    };
    let (ts_id, ts_od, tube_od, hole_count) = lined_doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find_map(|m| match m.kind {
            MainComponentKind::Tubesheet {
                outer_diameter_mm,
                tube_od_mm,
                hole_count,
                ..
            } => Some((m.id, outer_diameter_mm, tube_od_mm, hole_count)),
            _ => None,
        })
        .ok_or_else(|| FabQuoteError::InvalidParameter("3E-128 预设缺少管板".to_string()))?;
    assert!(hole_count > 0, "夹具管板应含有效穿管孔");

    let expected_net_area = compute_tubesheet_lining_area_m2(&TubesheetLiningAreaInput {
        effective_diameter_mm: tubesheet_effective_diameter_mm(ts_od, 8.0),
        lining_sides: 1,
        tube_od_mm: tube_od,
        tube_pitch_mm: 0.0,
        hole_count,
    });
    let gross_no_hole = compute_tubesheet_lining_area_m2(&TubesheetLiningAreaInput {
        effective_diameter_mm: tubesheet_effective_diameter_mm(ts_od, 8.0),
        lining_sides: 1,
        tube_od_mm: tube_od,
        tube_pitch_mm: 0.0,
        hole_count: 0,
    });
    assert!(expected_net_area > 0.0 && expected_net_area < gross_no_hole);

    let lined_scene = evaluate_document(&lined_doc);
    let lined_bom = BomBuilder::build(&lined_doc, &lined_scene, false)?;
    let ts_row = lined_bom
        .items
        .iter()
        .find(|it| it.node_id == ts_id && it.category == BomCategory::Tubesheet)
        .ok_or_else(|| FabQuoteError::InvalidParameter("BOM 缺少管板行".to_string()))?;
    assert!(
        (ts_row.inner_area_m2 - expected_net_area).abs() < 1e-9,
        "带内衬管板 BOM 净面积必须等于 pv-calc::lining_tubesheet 实算值"
    );
    assert!(
        ts_row.remarks.contains("管板内衬净面积") && ts_row.remarks.contains("衬层重"),
        "带内衬管板备注应披露净面积与衬层重，实际：{}",
        ts_row.remarks
    );
    assert!(lined_bom.total_lining_inner_area_m2 >= expected_net_area);

    // 2. 带复合钢板覆层的管板
    let mut clad_doc = preset_3e_128_kettle_exchanger();
    let clad_spec = CladSpec {
        enabled: true,
        clad_material: "S31603".to_string(),
        clad_thickness_mm: 3.0,
        ..CladSpec::default()
    };
    clad_doc.set_clad(ts_id, &clad_spec);
    let clad_scene = evaluate_document(&clad_doc);
    let clad_bom = BomBuilder::build(&clad_doc, &clad_scene, false)?;
    let clad_ts_row = clad_bom
        .items
        .iter()
        .find(|it| it.node_id == ts_id && it.category == BomCategory::Tubesheet)
        .ok_or_else(|| FabQuoteError::InvalidParameter("复合板 BOM 缺少管板行".to_string()))?;
    let expected_clad_wt = clad_spec.clad_weight_kg(expected_net_area);
    assert!(expected_clad_wt > 0.0);
    assert!((clad_ts_row.inner_area_m2 - expected_net_area).abs() < 1e-9);
    assert!(
        clad_ts_row
            .remarks
            .contains(&format!("S.S={expected_clad_wt:.3}")),
        "复合板管板覆层重必须基于扣孔净面积实算，实际备注：{}",
        clad_ts_row.remarks
    );

    // 3. BomLineId 唯一性与采购汇总重量守恒不变量
    for bom in [&lined_bom, &clad_bom] {
        assert_eq!(bom.bom_line_ids.len(), bom.items.len());
        let unique_ids: BTreeSet<u64> = bom.bom_line_ids.iter().copied().collect();
        assert_eq!(unique_ids.len(), bom.items.len(), "BomLineId 必须全局唯一");
        let proc_weight: f64 = bom
            .material_procurement_summary()
            .iter()
            .map(|r| r.total_weight_kg)
            .sum();
        assert!(
            (proc_weight - bom.total_net_weight_kg).abs() < 1e-4,
            "采购汇总总重 {proc_weight} 应与 BOM 净重 {} 守恒",
            bom.total_net_weight_kg
        );
    }
    Ok(())
}
