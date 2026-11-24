//! golden 算例｜GB/T 150.3 外压初算：多壳体必须取最不利（t/D、L/D），不得只挑最大外径壳体
//!
//! 构造：3E-128 换热器（最大外径壳体壁厚充足、外压稳定）+ 追加一根细长薄壁小筒体
//! （DN300、δ2、L4000，许用外压 < 0.1 MPa，必失稳）。
//! 期望：整机外压校核结论取最不利壳体 —— is_stable=false，且建议文案点名薄壁壳体。

use pv_calc::compliance::MediumHazardGroup;
use pv_calc::strength_report::StrengthReportEngine;
use pv_model::presets::preset_3e_128_kettle_exchanger;

#[test]
fn vacuum_check_takes_worst_shell_not_largest_od() -> Result<(), String> {
    let mut doc = preset_3e_128_kettle_exchanger();
    // 找一个既有圆筒作模板，克隆后改成细长薄壁小筒体（外径远小于最大壳体）
    let template = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find(|c| matches!(c.kind, pv_model::MainComponentKind::Cylinder { .. }))
        .ok_or("3E-128 预置应含圆筒")?
        .clone();
    let mut thin = template;
    thin.id = doc.alloc_id();
    thin.name = "golden薄壁小筒体".to_string();
    thin.kind = pv_model::MainComponentKind::Cylinder {
        inner_diameter_mm: 300.0,
        thickness_mm: 2.0,
        length_mm: 4000.0,
    };
    let assembly = doc
        .assemblies
        .first_mut()
        .ok_or("预置应含装配")?;
    assembly.main_chain.push(thin);

    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, true);
    let vac = rep
        .vacuum_check
        .ok_or("勾选全真空校核后必须产出外压稳定性结果")?;
    if vac.is_stable {
        return Err(format!(
            "最不利壳体（DN300×δ2×L4000）许用外压 {p:.3} MPa 应低于 0.1 MPa，整机判定必须失稳",
            p = vac.allowable_external_pressure_mpa
        ));
    }
    if !vac.recommendation.contains("golden薄壁小筒体") {
        return Err(format!(
            "建议文案应点名最不利壳体，实际：{}",
            vac.recommendation
        ));
    }
    Ok(())
}
