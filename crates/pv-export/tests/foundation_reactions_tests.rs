//! 土建基础提资集成测试（第 4B 批）：鞍座反力矩平衡、统一地脚孔位表、
//! 裙座/鞍座 DXF 与 CSV 全链路回归（自 `dxf/foundation.rs` 单元测试迁入的对冲口径）。

use pv_export::{
    FoundationSupportKind, SaddleFoundationPoint, export_foundation_dxf_to_string,
    export_foundation_load_csv, extract_foundation_load_summary, saddle_anchor_bolt_holes,
    saddle_moment_reactions_kn,
};
use pv_kernel::{evaluate_document, evaluate_document as eval};
use pv_model::presets::preset_3e_128_kettle_exchanger;
use pv_model::presets::preset_y101_spray_tower;

/// 审计反例复算：两座 x=800/4200、W=200kN、xg=1800 → F1=141.18 / F2=58.82 kN
/// （旧 W/n 均摊各报 100，偏心质心必须按力矩平衡分配）
#[test]
fn moment_balance_resolves_eccentric_cg_reactions() {
    let r = saddle_moment_reactions_kn(200.0, &[800.0, 4200.0], 1800.0);
    assert!((r[0] - 141.176_470_588).abs() < 1e-6, "F1 实际 {}", r[0]);
    assert!((r[1] - 58.823_529_412).abs() < 1e-6, "F2 实际 {}", r[1]);
    // 守恒：两座反力之和恒等于总载荷
    assert!((r[0] + r[1] - 200.0).abs() < 1e-9);
    // 质心居中 → 对半分
    let even = saddle_moment_reactions_kn(200.0, &[800.0, 4200.0], 2500.0);
    assert!((even[0] - 100.0).abs() < 1e-9 && (even[1] - 100.0).abs() < 1e-9);
    // 质心恰在支座 1 上方 → 全部由 F1 承载
    let at1 = saddle_moment_reactions_kn(120.0, &[800.0, 4200.0], 800.0);
    assert!((at1[0] - 120.0).abs() < 1e-9 && at1[1].abs() < 1e-9);
}

/// 反力退化与超静定口径：1 座全额承载；跨度退化对半分；≥3 座均摊
#[test]
fn reactions_degenerate_and_statically_indeterminate_cases() {
    assert_eq!(
        saddle_moment_reactions_kn(80.0, &[500.0], 400.0),
        vec![80.0]
    );
    let merged = saddle_moment_reactions_kn(100.0, &[900.0, 900.4], 1000.0);
    assert!((merged[0] - 50.0).abs() < 1e-9 && (merged[1] - 50.0).abs() < 1e-9);
    let three = saddle_moment_reactions_kn(90.0, &[0.0, 3000.0, 6000.0], 2000.0);
    assert!(three.iter().all(|f| (f - 30.0).abs() < 1e-9));
    assert!(saddle_moment_reactions_kn(50.0, &[], 0.0).is_empty());
}

fn saddle_point(name: &str, is_sliding: bool, bolts: u32) -> SaddleFoundationPoint {
    SaddleFoundationPoint {
        name: name.to_string(),
        axial_x_mm: 800.0,
        width_mm: 250.0,
        base_length_mm: 200.0,
        bolt_spacing_l_mm: 160.0,
        is_sliding,
        standard_dimensions_verified: true,
        bolts_per_saddle: bolts,
        bolt_hole_dia_mm: 24.0,
        slot_length_mm: if is_sliding { 45.0 } else { 0.0 },
        bolt_size: "M20".to_string(),
    }
}

/// 统一孔位表：2 孔固定端圆孔 (0,±L2/2)；4 孔滑动端长圆孔轴向 ±0.45·(b1/2)、长轴沿设备轴向
#[test]
fn anchor_bolt_holes_unify_two_and_four_bolt_layouts() {
    let two_f = saddle_point("鞍座1", false, 2);
    let holes = saddle_anchor_bolt_holes(&two_f);
    assert_eq!(holes.len(), 2);
    assert!(holes.iter().all(|h| h.kind == 'F' && h.slot_len_mm == 0.0));
    assert_eq!(holes[0].y_mm, -80.0);
    assert_eq!(holes[1].y_mm, 80.0);
    assert_eq!(holes[0].x_mm, 0.0);

    let mut four_s = saddle_point("鞍座2", true, 4);
    four_s.bolt_hole_dia_mm = 30.0;
    four_s.width_mm = 300.0;
    four_s.bolt_spacing_l_mm = 200.0;
    let holes = saddle_anchor_bolt_holes(&four_s);
    assert_eq!(holes.len(), 4);
    // 轴向定位 ±0.45·(b1/2) = ±0.225·b1（合成值口径统一收口）
    assert!(
        holes
            .iter()
            .all(|h| (h.x_mm.abs() - 300.0 * 0.225).abs() < 1e-9)
    );
    assert!(holes.iter().all(|h| h.kind == 'S' && h.slot_len_mm == 45.0));
    assert_eq!(holes[0].y_mm, -100.0);
    assert_eq!(holes[3].y_mm, 100.0);
    // 未签核/表外：孔位表为空（条件图不输出未签核地脚孔）
    let mut unverified = saddle_point("鞍座3", false, 2);
    unverified.standard_dimensions_verified = false;
    assert!(saddle_anchor_bolt_holes(&unverified).is_empty());
}

/// 塔器裙座与卧式换热器鞍座全链路（自原 foundation.rs 单元测试迁入）：
/// 标准鞍座命中签核行、反力条目齐全、DXF/CSV 关键内容齐全
#[test]
fn foundation_export_handles_tower_skirt_and_exchanger_saddle() -> Result<(), String> {
    // 1. 塔器裙座（Y101）
    let tower = preset_y101_spray_tower();
    let tower_scene = eval(&tower);
    let t_sum = extract_foundation_load_summary(&tower, &tower_scene);
    assert_eq!(t_sum.support_kind, FoundationSupportKind::Skirt);
    assert!(t_sum.bcd_mm > 500.0);
    assert!(t_sum.hydro_test_load_kn >= t_sum.dry_load_kn);
    let (t_dxf, t_rep) =
        export_foundation_dxf_to_string(&tower, &tower_scene, pv_export::DxfTextEncoding::Utf8)
            .map_err(|e| format!("塔器基础 DXF 导出失败: {e}"))?;
    assert!(t_rep.stats.entity_count > 10);
    assert!(t_dxf.contains("AC1009"));
    assert!(t_dxf.contains("土建基础地脚螺栓定位条件图"));

    // 2. 卧式换热器鞍座（3E-128）
    let hx = preset_3e_128_kettle_exchanger();
    let hx_scene = evaluate_document(&hx);
    let h_sum = extract_foundation_load_summary(&hx, &hx_scene);
    assert_eq!(h_sum.support_kind, FoundationSupportKind::Saddle);
    assert!(h_sum.saddles.len() >= 2);
    assert!(
        h_sum
            .saddles
            .iter()
            .all(|saddle| saddle.standard_dimensions_verified)
    );
    // 反力：力矩平衡口径且总和守恒
    assert_eq!(h_sum.saddle_reactions.len(), h_sum.saddles.len());
    let oper_sum: f64 = h_sum.saddle_reactions.iter().map(|r| r.operating_kn).sum();
    assert!(
        (oper_sum - h_sum.operating_load_kn).abs() < 1e-6,
        "反力之和 {oper_sum} 应等于操作总载 {}",
        h_sum.operating_load_kn
    );
    let (h_dxf, _) =
        export_foundation_dxf_to_string(&hx, &hx_scene, pv_export::DxfTextEncoding::Utf8)
            .map_err(|e| format!("换热器基础 DXF 导出失败: {e}"))?;
    assert!(h_dxf.contains("卧式鞍座地脚螺栓定位条件图"));
    let csv = export_foundation_load_csv(&hx, &hx_scene);
    assert!(csv.starts_with('\u{FEFF}'));
    assert!(csv.contains("鞍座中心距"));
    assert!(csv.contains("充水试验总重"));
    assert!(csv.contains("反力求解口径"));
    Ok(())
}
