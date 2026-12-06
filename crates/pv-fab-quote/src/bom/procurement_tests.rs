//! 采购汇总口径与合并键重构回归测试（来源拆分 / 混装拆分 / 重量守恒）

use super::procurement::{
    ProcurementMergeKey, ProcurementSource, ProcurementUnit, procurement_material_class,
    procurement_unit_for,
};
use super::{BomBuilder, BomCategory, BomItem, WeightSource};
use pv_standards::StandardConformance;

/// 构造最小 BOM 行（Q345R 碳钢基线）
fn mk_item(
    name: &str,
    category: BomCategory,
    purchased: bool,
    status: StandardConformance,
    weight: f64,
) -> BomItem {
    BomItem {
        node_id: 1,
        name: name.to_string(),
        category,
        material: "Q345R".to_string(),
        material_group: crate::material::MaterialGroup::CarbonSteel,
        spec: "DN100 PN16 WN RF".to_string(),
        cutting_size: "Φ108×6 L=148".to_string(),
        quantity: 1,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: weight,
        total_weight_kg: weight,
        weight_source: WeightSource::GeometricFallback,
        outer_area_m2: 0.0,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "外购入库".to_string(),
        nozzle_group: None,
        is_standard_purchased: purchased,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: String::new(),
        standard_status: status,
    }
}

/// 自定义非标外购件不得显示为“外购标准件”（串台修复）
#[test]
fn custom_nonstandard_purchased_item_maps_to_purchased_custom() {
    let it = mk_item(
        "N1 管法兰",
        BomCategory::StandardFlange,
        true,
        StandardConformance::CustomNonStandard {
            reason: "客户指定加厚".to_string(),
            custom_drawing_no: None,
        },
        4.5,
    );
    assert_eq!(
        ProcurementSource::from_item(&it),
        ProcurementSource::PurchasedCustomNonStandard
    );
}

/// 完全按标外购件 → 外购标准件；自制件 → 厂内自制
#[test]
fn standard_purchased_and_shopmade_split() {
    let std_it = mk_item(
        "N2 管法兰",
        BomCategory::StandardFlange,
        true,
        StandardConformance::StandardExact {
            standard: "HG/T 20592-2009".to_string(),
        },
        4.5,
    );
    assert_eq!(
        ProcurementSource::from_item(&std_it),
        ProcurementSource::PurchasedStandard
    );
    let shop_it = mk_item(
        "筒体1",
        BomCategory::MainPlate,
        false,
        StandardConformance::StandardExact {
            standard: "GB/T 713.2-2023".to_string(),
        },
        320.0,
    );
    assert_eq!(
        ProcurementSource::from_item(&shop_it),
        ProcurementSource::ShopMade
    );
}

/// 临时工装标记行 → TemporaryTooling，不混入采购主单与整机净重分母
#[test]
fn temp_transport_saddle_maps_to_tooling() {
    let mut it = mk_item(
        "运输鞍座",
        BomCategory::Saddle,
        false,
        StandardConformance::CustomNonStandard {
            reason: String::new(),
            custom_drawing_no: None,
        },
        180.0,
    );
    it.remarks = "运输鞍座(临时)".to_string();
    assert_eq!(
        ProcurementSource::from_item(&it),
        ProcurementSource::TemporaryTooling
    );
    assert!(it.is_temporary_tooling());
}

/// 混装大类拆分：法兰与接管合并键必不同；鞍座与支座附件类别独立
#[test]
fn mixed_category_split_by_merge_key() {
    let flange = mk_item(
        "N1 管法兰",
        BomCategory::StandardFlange,
        true,
        StandardConformance::StandardExact {
            standard: "HG/T 20592-2009".to_string(),
        },
        4.5,
    );
    let k1 = ProcurementMergeKey::from_item(&flange);
    assert_eq!(k1.material_class, "管法兰(外购标准件)");
    let pipe = mk_item(
        "N1 接管",
        BomCategory::NozzlePipe,
        false,
        StandardConformance::CustomNonStandard {
            reason: String::new(),
            custom_drawing_no: None,
        },
        2.2,
    );
    let k2 = ProcurementMergeKey::from_item(&pipe);
    assert_eq!(k2.material_class, "接管(钢管)");
    assert_eq!(
        procurement_material_class(BomCategory::Saddle),
        "鞍座(外购/组焊)"
    );
    assert_eq!(
        procurement_material_class(BomCategory::SupportAndRing),
        "支座与结构附件"
    );
    assert_ne!(k1, k2, "法兰与接管合并键必须不同（物料大类拆分）");
}

/// 显式计量单位：钢板=张 / 钢管=支 / 法兰=件 / 鞍座=套
#[test]
fn explicit_procurement_units() {
    assert_eq!(procurement_unit_for(BomCategory::MainPlate).symbol(), "张");
    assert_eq!(procurement_unit_for(BomCategory::NozzlePipe).symbol(), "支");
    assert_eq!(
        procurement_unit_for(BomCategory::StandardFlange).symbol(),
        "件"
    );
    assert_eq!(procurement_unit_for(BomCategory::Saddle).symbol(), "套");
    assert_eq!(ProcurementUnit::Kilogram.symbol(), "kg");
}

/// 钢管行携带累计净长与支数（V-1101 下料文本 L=… → m，按 6 m 定尺折算支数）
#[test]
fn pipe_rows_carry_net_length_and_piece_count() {
    let doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let scene = pv_kernel::evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok(), "BOM 构建应成功");
    let Some(bom) = res.ok() else {
        return;
    };
    let rows = bom.procurement_summary_v2();
    assert!(!rows.is_empty());
    if let Some(r) = rows.iter().find(|r| r.key.material_class == "接管(钢管)") {
        assert!(r.total_net_length_m > 0.0, "接管采购行应携带累计净长");
        assert!(r.pipe_piece_count >= 1);
        // 6 m 定尺折算：支数 = ceil(累计净长 / 6)
        let expect_pieces = (r.total_net_length_m / 6.0).ceil().max(1.0) as u32;
        assert_eq!(r.pipe_piece_count, expect_pieces);
    }
}

/// 非标外购行置逐项询价门禁（不并入标准件行、不按标准单价直采）
#[test]
fn nonstandard_purchase_row_requires_inquiry() {
    let doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let scene = pv_kernel::evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok(), "BOM 构建应成功");
    let Some(mut bom) = res.ok() else {
        return;
    };
    bom.items.push(mk_item(
        "N9 管法兰",
        BomCategory::StandardFlange,
        true,
        StandardConformance::CustomNonStandard {
            reason: "按图".to_string(),
            custom_drawing_no: None,
        },
        4.5,
    ));
    let rows = bom.procurement_summary_v2();
    assert!(
        rows.iter().any(|r| r.requires_inquiry),
        "非标外购行必须保留逐项询价门禁"
    );
    // 非标外购行不得并入完全按标行
    for r in rows.iter().filter(|r| r.requires_inquiry) {
        assert!(!r.key.standard_exact, "询价门禁行不得携带完全按标口径");
    }
}

/// 临时鞍座重量守恒：分项合计 + 剔除项 == 全量明细；整机净重不含量
#[test]
fn temp_saddle_weight_conservation() {
    let doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let scene = pv_kernel::evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok(), "BOM 构建应成功");
    let Some(mut bom) = res.ok() else {
        return;
    };
    let base_total = bom.total_net_weight_kg;
    let mut temp = mk_item(
        "运输鞍座(临时)",
        BomCategory::Saddle,
        false,
        StandardConformance::CustomNonStandard {
            reason: String::new(),
            custom_drawing_no: None,
        },
        150.0,
    );
    temp.remarks = "运输鞍座(临时)".to_string();
    bom.items.push(temp);
    // 守恒成立：150 临时重不进整机净重（构建期已剔除，追加临时行不改变汇总字段）
    assert!(
        (bom.total_net_weight_kg - base_total).abs() < 1e-6,
        "临时鞍座不得计入整机净重"
    );
    assert!((bom.temp_tooling_weight_kg() - 150.0).abs() < 1e-6);
    assert!(bom.assert_weight_conservation().is_ok());
    // 采购汇总显式单列临时工装来源
    let rows = bom.procurement_summary_v2();
    assert!(
        rows.iter()
            .any(|r| r.source == ProcurementSource::TemporaryTooling),
        "临时鞍座在采购汇总中显式标记临时工装来源"
    );
    // 非临时行占比分母 = 剔除临时工装净重（150 kg 不摊入占比）
    let denom = bom.net_weight_excluding_temp_tooling_kg();
    assert!((denom - base_total).abs() < 1e-6);
}

/// 合并键规格剥离单件长度（第 2A 批预审纠偏③）：钢管规格只留截面 ΦOD×t，
/// 同截面不同净长的管子并成同一采购行；单件净长走强类型字段累计
#[test]
fn pipe_merge_key_spec_carries_section_only_and_rows_merge_by_section() {
    let mut a = mk_item(
        "N1 接管",
        BomCategory::NozzlePipe,
        false,
        StandardConformance::CustomNonStandard {
            reason: String::new(),
            custom_drawing_no: None,
        },
        2.2,
    );
    a.net_length_mm = Some(148.0);
    a.pipe_section_mm = Some((219.0, 8.0));
    let mut b = mk_item(
        "N2 接管",
        BomCategory::NozzlePipe,
        false,
        StandardConformance::CustomNonStandard {
            reason: String::new(),
            custom_drawing_no: None,
        },
        5.0,
    );
    b.net_length_mm = Some(300.0);
    b.pipe_section_mm = Some((219.0, 8.0));
    let ka = ProcurementMergeKey::from_item(&a);
    let kb = ProcurementMergeKey::from_item(&b);
    // 规格串只携带截面：Φ219×8.0，不含 L=
    assert_eq!(ka.spec, "Φ219×8.0", "钢管合并键规格只留截面口径");
    assert!(!ka.spec.contains("L="), "合并键规格不得携带单件长度");
    assert_eq!(ka, kb, "同截面不同净长必须并成同一采购行");
    // 下料文本可继续携带 L=（展示口径），但不再参与合并
    assert!(a.cutting_size.contains("L="));
    // 聚合：两行合并后累计净长 = (148+300)/1000 m，定尺支数按 6 m 折算
    let doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let scene = pv_kernel::evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok(), "BOM 构建应成功");
    let Some(mut bom) = res.ok() else {
        return;
    };
    bom.items.push(a);
    bom.items.push(b);
    let rows = bom.procurement_summary_v2();
    let merged = rows.iter().find(|r| r.key.spec == "Φ219×8.0");
    let Some(r) = merged else {
        assert!(merged.is_some(), "应存在 Φ219×8.0 截面采购行");
        return;
    };
    let expect_len = (148.0 + 300.0) / 1000.0;
    assert!(
        (r.total_net_length_m - expect_len).abs() < 1e-9,
        "累计净长应为 {} m，实得 {}",
        expect_len,
        r.total_net_length_m
    );
    let expect_pieces = (expect_len / 6.0).ceil().max(1.0) as u32;
    assert_eq!(r.pipe_piece_count, expect_pieces);
}
