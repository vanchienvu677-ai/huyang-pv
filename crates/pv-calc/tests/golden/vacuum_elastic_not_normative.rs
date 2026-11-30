//! golden 算例｜审核 P0-3：外压弹性简易初算不得签发「合规通过」
//!
//! 构造：3E-128 换热器（主壳体壁厚充足、外压物理上稳定）+ 勾选全真空校核。
//! 期望：弹性初算 `is_stable=true`，但 `normative_check=None`（未按 GB/T 150.3-2024
//! 图算法校核），整机 `all_passed` 必须 `false` —— 未接入 A→B 图算法前严禁签发
//! 「合规通过」结论（修复前该情形 all_passed=true，属偏危险放行）。

use pv_calc::compliance::MediumHazardGroup;
use pv_calc::strength_report::StrengthReportEngine;
use pv_model::presets::preset_3e_128_kettle_exchanger;

#[test]
fn elastic_vacuum_pass_never_signs_off_normative_compliance() -> Result<(), String> {
    let doc = preset_3e_128_kettle_exchanger();
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, true);
    let vac = rep
        .vacuum_check
        .ok_or("勾选全真空校核后必须产出外压稳定性结果")?;
    if !vac.is_stable {
        return Err(format!(
            "3E-128 预置主壳体壁厚充足，弹性初算应物理通过，实际许用外压 {:.3} MPa",
            vac.allowable_external_pressure_mpa
        ));
    }
    if vac.normative_check.is_some() {
        return Err("未接入 GB/T 150.3 图算法前 normative_check 必须为 None（未校核）".into());
    }
    if rep.all_passed {
        return Err(
            "存在未按图算法校核的外压项时 all_passed 不得为 true（严禁签发合规通过）".into(),
        );
    }
    Ok(())
}
