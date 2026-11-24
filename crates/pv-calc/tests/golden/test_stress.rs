//! golden 算例｜GB/T 150.1 耐压试验：应力比取全元件最小与 σT≤0.9Relφ 薄膜应力校核
//!
//! 依据：仓库 handbook Q&A（pv-standards/src/handbook_tables.rs:654）声明
//! "pT = 1.25·p·([σ]/[σ]^t)，且须校核试验工况下壳体薄膜应力 ≤ 0.9·Rel·φ"。
//! GB/T 150.1 注 2：[σ]/[σ]^t 取各元件最小值（保守取最高试验压力）。
//! Rel 屈服强度表未收录（不编造标准数值），σT 校核以显式 TBD 呈现，公式函数以合成数值验证。

use pv_calc::compliance::{MediumHazardGroup, PressureTestEngine};
use pv_calc::handbook::lookup_gb150_material;
use pv_calc::strength_report::StrengthReportEngine;
use pv_model::presets::preset_3e_128_kettle_exchanger;

/// 3E-128（Q345R 主壳 + 追加 S30403 壳，设计温度 300℃）：
/// Q345R ≤16mm 段 [σ]/[σ]^t = 189/172 ≈ 1.0988，S30403 = 118/88 ≈ 1.3409，
/// 逐元件最小值应为 Q345R 的 1.0988（旧实现取"最后遍历元件"，得 1.3409，偏不保守）。
#[test]
fn pressure_test_ratio_takes_min_over_all_components() -> Result<(), String> {
    let mut doc = preset_3e_128_kettle_exchanger();
    doc.meta.design_temp_a_c = 300.0;
    let template = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find(|c| matches!(c.kind, pv_model::MainComponentKind::Cylinder { .. }))
        .ok_or("预置应含圆筒")?
        .clone();
    let mut ss = template;
    ss.id = doc.alloc_id();
    ss.name = "golden不锈钢筒体".to_string();
    ss.material = "S30403".to_string();
    let assembly = doc.assemblies.first_mut().ok_or("预置应含装配")?;
    assembly.main_chain.push(ss);

    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let q = lookup_gb150_material("Q345R", 14.0, 300.0);
    let s = lookup_gb150_material("S30403", 14.0, 300.0);
    let ratio_q = q.sigma_20_mpa / q.sigma_t_mpa;
    let ratio_s = s.sigma_20_mpa / s.sigma_t_mpa;
    let expected = ratio_q.min(ratio_s).max(1.0);
    if (rep.pressure_test.stress_ratio - expected).abs() > 5e-3 {
        return Err(format!(
            "试验压力应力比应取各元件 [σ]/[σ]^t 最小值 {expected:.4}（Q345R {ratio_q:.4} / S30403 {ratio_s:.4}），实际 {}",
            rep.pressure_test.stress_ratio
        ));
    }
    Ok(())
}

/// σT 薄膜应力纯函数：σT = pT·(Di+δe)/(2·δe·φ)，限值 0.9·Rel·φ（GB/T 150.1 液压试验）。
/// 数值为合成算术对照（非标准查表值）：pT=1.3, Di=1000, δe=10, φ=0.85, Rel=345
/// → σT = 1.3×1010/(2×10×0.85) = 1313/17 = 77.235 MPa；限值 = 0.9×345×0.85 = 263.925 MPa → 通过。
#[test]
fn hydraulic_membrane_stress_formula_and_limit() {
    let r = PressureTestEngine::check_hydraulic_membrane_stress(1.3, 1000.0, 10.0, 0.85, 345.0);
    assert!((r.sigma_t_mpa - 77.2353).abs() < 1e-3, "σT={}", r.sigma_t_mpa);
    assert!((r.limit_mpa - 263.925).abs() < 1e-9);
    assert!(r.passed);
    // 反例：薄壁大径必超限
    let bad = PressureTestEngine::check_hydraulic_membrane_stress(1.3, 4000.0, 6.0, 0.85, 345.0);
    assert!(!bad.passed);
}

/// Rel 屈服表未收录期间，计算书必须显式 TBD 呈现 σT 校核缺口，不得静默声称已完成。
#[test]
fn test_stress_check_is_explicit_tbd_until_rel_table_available() -> Result<(), String> {
    let doc = preset_3e_128_kettle_exchanger();
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let md = StrengthReportEngine::to_markdown(&rep);
    if !md.contains("0.9·Rel·φ") || !md.contains("TBD") {
        return Err("计算书未显式标注 σT≤0.9Relφ 校核缺口（应含 0.9·Rel·φ 与 TBD 字样）".to_string());
    }
    Ok(())
}
