//! 稳定 BomLineId 与单一 BomExportSnapshot 回归测试（四路件号打架根治）

use super::snapshot::{BomExportSnapshot, BomLineId};
use super::{BomBuilder, BomCategory, BomItem, BomSummary, WeightSource};
use pv_standards::StandardConformance;

/// 构造空汇总骨架（全字段显式，杜绝字段漂移）
fn empty_summary() -> BomSummary {
    BomSummary {
        items: Vec::new(),
        total_net_weight_kg: 0.0,
        carbon_steel_weight_kg: 0.0,
        stainless_steel_weight_kg: 0.0,
        clad_plate_weight_kg: 0.0,
        standard_parts_weight_kg: 0.0,
        carbon_outer_area_m2: 0.0,
        stainless_surface_area_m2: 0.0,
        total_lining_inner_area_m2: 0.0,
        total_paint_outer_area_m2: 0.0,
        total_heat_transfer_area_m2: 0.0,
        total_internal_volume_m3: 0.0,
        total_tubesheet_holes: 0,
        total_bolts: 0,
        warnings: Vec::new(),
        enterprise_header: None,
        bom_line_ids: Vec::new(),
    }
}

fn mk_item(node_id: u64, name: &str, category: BomCategory, weight: f64) -> BomItem {
    BomItem {
        node_id,
        name: name.to_string(),
        category,
        material: "Q345R".to_string(),
        material_group: crate::material::MaterialGroup::CarbonSteel,
        spec: "规格".to_string(),
        cutting_size: "下料".to_string(),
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
        process_route: "工序".to_string(),
        nozzle_group: None,
        is_standard_purchased: false,
        bolt_count: None,
        extended_bolt_length_mm: None,
        remarks: String::new(),
        standard_status: StandardConformance::CustomNonStandard {
            reason: String::new(),
            custom_drawing_no: None,
        },
    }
}

/// 重名构件：按 NodeId 精确映射不串泡（名称反查旧缺陷回归）
#[test]
fn duplicate_names_map_by_node_id_not_first_name_match() {
    let mut bom = empty_summary();
    // 两台同名接管（Node 11 与 Node 22），重量不同
    bom.items
        .push(mk_item(11, "N1", BomCategory::NozzlePipe, 2.2));
    bom.items
        .push(mk_item(22, "N1", BomCategory::NozzlePipe, 4.4));
    bom.bom_line_ids = vec![1, 2];
    let snap = BomExportSnapshot::from_summary(&bom);
    // 按 NodeId 命中各自件号集合（拆件行共享 NodeId，此处每 Node 一行）
    let nos11 = snap.item_nos_by_node_id(11);
    let nos22 = snap.item_nos_by_node_id(22);
    assert_eq!(nos11.len(), 1);
    assert_eq!(nos22.len(), 1);
    assert_ne!(
        nos11[0], nos22[0],
        "重名构件必须按 NodeId 区分件号，不得静默取首条"
    );
    // 名称反查返回两条（上游可用 NodeId 消歧，不再丢失映射）
    let both = snap.item_nos_by_name("N1");
    assert_eq!(both.len(), 2);
    // 行 ID 反查唯一命中
    assert_eq!(
        snap.item_no_by_line_id(BomLineId(1)),
        Some(nos11[0]),
        "行 ID 与件号映射唯一"
    );
}

/// 件号唯一且连续：三大结构分组重排后仍从 1 连续编号，分组次序单调
#[test]
fn item_numbers_unique_and_section_ordered() {
    let doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let scene = pv_kernel::evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok(), "BOM 构建应成功");
    let Some(bom) = res.ok() else {
        return;
    };
    let snap = BomExportSnapshot::from_summary(&bom);
    assert_eq!(snap.lines.len(), bom.items.len(), "快照行数与明细一致");
    let mut sorted: Vec<u32> = snap.lines.iter().map(|l| l.item_no).collect();
    sorted.sort_unstable();
    let expect: Vec<u32> = (1..=snap.lines.len() as u32).collect();
    assert_eq!(sorted, expect, "件号必须从 1 起连续且唯一");
    // 分组次序：一区全部件号 < 二区 < 三区
    let sec_bounds = |name: &str| -> (Option<u32>, Option<u32>) {
        let nos: Vec<u32> = snap
            .lines
            .iter()
            .filter(|l| l.section == name)
            .map(|l| l.item_no)
            .collect();
        (nos.iter().copied().min(), nos.iter().copied().max())
    };
    let (s1_min, s1_max) = sec_bounds("一、主体承压构件");
    let (s2_min, s2_max) = sec_bounds("二、工艺管口及人孔组件");
    let (s3_min, _) = sec_bounds("三、支座、吊耳及结构附件");
    if let (Some(a), Some(b)) = (s1_max, s2_min) {
        assert!(a < b, "分组一件号必须全部分组二之前");
    }
    if let (Some(b), Some(c)) = (s2_max, s3_min) {
        assert!(b < c, "分组二件号必须全部分组三之前");
    }
    assert!(
        s1_min.is_some() && s2_min.is_some() && s3_min.is_some(),
        "三大分组均应有行"
    );
}

/// 快照行携带稳定行 ID 与 NodeId 映射（交付包/Excel/2D 预览共用同一来源）
#[test]
fn snapshot_lines_carry_line_id_and_node_mapping() {
    let doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let scene = pv_kernel::evaluate_document(&doc);
    let res = BomBuilder::build(&doc, &scene, false);
    assert!(res.is_ok(), "BOM 构建应成功");
    let Some(bom) = res.ok() else {
        return;
    };
    let snap = BomExportSnapshot::from_summary(&bom);
    // 快照行按结构分组重排，枚举下标是快照位置而非构建原序；行 ID 断言改为
    // 「唯一且恰好取自构建期 1..=N 的稳定分配集合」（来自 bom.bom_line_ids）。
    let mut ids: Vec<u64> = snap.lines.iter().map(|l| l.line_id.0).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(
        ids,
        (1..=snap.lines.len() as u64).collect::<Vec<u64>>(),
        "行 ID 必须唯一且来自构建期稳定分配（1..=N 全集）"
    );
    for line in snap.lines.iter() {
        assert!(line.node_id > 0, "行必须挂接来源 NodeId");
        assert!(!line.name.is_empty());
    }
    // 索引反查 O(1)
    let index = snap.build_index();
    assert_eq!(index.len(), snap.lines.len());
    // 临时工装净重快照字段与汇总一致
    assert!((snap.temp_tooling_weight_kg - bom.temp_tooling_weight_kg()).abs() < 1e-9);
}

/// 拆件行（同 NodeId 接管+法兰）行 ID 唯一、件号独立
#[test]
fn split_lines_have_unique_ids_and_item_nos() {
    let mut bom = empty_summary();
    bom.items = vec![
        mk_item(5, "N1 接管", BomCategory::NozzlePipe, 2.2),
        mk_item(5, "N1 管法兰", BomCategory::StandardFlange, 4.5),
    ];
    bom.bom_line_ids = vec![7, 8];
    let snap = BomExportSnapshot::from_summary(&bom);
    assert_eq!(snap.lines.len(), 2);
    assert_ne!(
        snap.lines[0].line_id, snap.lines[1].line_id,
        "拆件行 ID 必须唯一"
    );
    assert_ne!(
        snap.lines[0].item_no, snap.lines[1].item_no,
        "拆件行件号必须独立"
    );
    assert_eq!(snap.lines[0].node_id, 5);
    assert_eq!(snap.lines[1].node_id, 5);
    // 同 NodeId 拆件行按 NodeId 反查应返回两件号（供上游按行 ID 消歧）
    let nos = snap.item_nos_by_node_id(5);
    assert_eq!(nos.len(), 2);
}
