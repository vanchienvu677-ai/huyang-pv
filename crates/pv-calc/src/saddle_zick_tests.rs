//! `SaddleZickEngine` 官标口径回归测试（NB/T 47042-2014 7.7/7.8）。
//!
//! 数值锚点来自审计 S02 独立复算（对照印本 83~95 页）与
//! `pv-standards::saddle::zick_nbt47042` 单元测试手算基准：
//! - 角点应力审计反例：Di=2400/δn=δe=14/L=5000/hi=600/A=1250/θ=120°/F=300 kN
//!   → b2=452.79、K6=0.053、式(18) 得 |σ6|=246.83 MPa（旧实现错算 153.80 放行）；
//! - 近封头切向剪应力：A=500 时式(10) 无衰减因子 τ=11.46 MPa（旧实现误乘因子得 9.11）。

use super::*;

/// 从分项清单中按名称片段取实际应力值（替代已并入 checks 的低频标量字段）
fn check_actual(res: &SaddleZickResult, frag: &str) -> f64 {
    res.checks
        .iter()
        .find(|c| c.name.contains(frag))
        .map_or(f64::NAN, |c| c.actual_mpa)
}

fn audit_case_input() -> SaddleZickInput {
    SaddleZickInput {
        inner_diameter_mm: 2400.0,
        nominal_thickness_mm: 14.0,
        effective_thickness_mm: 14.0,
        shell_length_mm: 5000.0,
        head_depth_mm: 600.0,
        saddle_offset_a_mm: 1250.0,
        wrap_angle_deg: 120.0,
        saddle_width_b_mm: 250.0,
        saddle_load_n: 300_000.0,
        design_pressure_mpa: 1.0,
        allowable_stress_mpa: 170.0,
        yield_strength_mpa: 295.0,
        elastic_modulus_mpa: 190_000.0,
        weld_phi: 0.85,
        has_wear_plate: true,
        wear_plate_thickness_mm: 14.0,
        wear_plate_width_mm: 250.0,
        wear_plate_wrap_angle_deg: 132.0,
        ..SaddleZickInput::default()
    }
}

/// 审计 S02 复算反例：角点应力必须算出 246.83 MPa 并判不合格。
/// 旧实现把 b2 夹窄至 390 且弯曲项用错公式，得 153.80 MPa 危险放行。
#[test]
fn audit_case_corner_sigma6_is_246_83_and_fails() {
    let res = SaddleZickEngine::evaluate(&audit_case_input());
    // Ra = (Di+δn)/2 = 1207；b2 = 250 + 1.56√(1207×14) = 452.78（不得夹窄）
    assert!((res.mean_radius_ra_mm - 1207.0).abs() < 1e-9);
    assert!(
        (res.effective_width_b2_mm - 452.78).abs() < 0.02,
        "b2={}",
        res.effective_width_b2_mm
    );
    // 垫板宽 250 < b2 452.78 → 不计入复合厚度（官标三条件之一不满足）
    assert!(!res.wear_plate_effective);
    assert!(res.wear_plate_gates.iter().any(|g| g.contains("b4=250mm")));
    // 式(18)：|σ6| = 11.83 + 235.0 = 246.83 MPa（L/Ra=4.14<8、A/Ra=1.036、K6=0.053）
    assert!(
        (res.sigma_6_mpa - 246.83).abs() < 0.05,
        "角点应力应为 246.83，实际 {}",
        res.sigma_6_mpa
    );
    let sigma6_check = res
        .checks
        .iter()
        .find(|c| c.name.contains("σ6 鞍座边角"))
        .unwrap_or(&res.checks[0]);
    assert_eq!(sigma6_check.passed, Some(false));
    assert!(
        (sigma6_check.limit_mpa - 212.5).abs() < 1e-9,
        "σ6 限值 1.25[σ]ᵗ=212.5"
    );
    assert!(sigma6_check.formula_ref.contains("式(18)"));
    // 整机结论：存在未通过分项 → Some(false)（绝不静默合格）
    assert_eq!(res.passed, Some(false));
    assert!(res.note.contains("超限分项"));
}

/// M2 符号锁定：式(4) 原文负号（官标 zick_nbt47042 手算基准 −12,109,375 N·mm）。
#[test]
fn m2_sign_follows_formula_4() {
    let input = SaddleZickInput {
        inner_diameter_mm: 1990.0,
        nominal_thickness_mm: 10.0,
        effective_thickness_mm: 10.0,
        shell_length_mm: 10_000.0,
        head_depth_mm: 500.0,
        saddle_offset_a_mm: 1000.0,
        saddle_load_n: 100_000.0,
        design_pressure_mpa: 1.0,
        ..SaddleZickInput::default()
    };
    let res = SaddleZickEngine::evaluate(&input);
    assert!(
        res.saddle_moment_nmm < 0.0,
        "式(4) M2 必须为负值（支座处弯矩）"
    );
    assert!(
        (res.saddle_moment_nmm + 12_109_375.0).abs() < 1.0,
        "M2={}",
        res.saddle_moment_nmm
    );
    // M1 同步锁定（式(3) 正弯矩基准 137,890,625 N·mm）
    assert!((res.midspan_moment_nmm - 137_890_625.0).abs() < 1.0);
}

/// 近封头（A ≤ Ra/2）剪应力按式(10) 无衰减因子：11.46 MPa；
/// 远封头（A > Ra/2）按式(9) 带因子后反而更小（旧实现近端误乘因子算成 9.11）。
#[test]
fn near_head_shear_uses_formula_10_without_decay_factor() {
    let mut near = audit_case_input();
    near.shell_length_mm = 8000.0;
    near.saddle_offset_a_mm = 500.0;
    near.saddle_load_n = 220_000.0;
    near.has_wear_plate = false;
    let res_near = SaddleZickEngine::evaluate(&near);
    assert!(res_near.head_stiffened, "A=500 ≤ Ra/2=603.5 应判近封头");
    // τ = 0.880×220000/(1207×14) = 11.458 MPa
    assert!(
        (res_near.tau_max_mpa - 11.46).abs() < 0.02,
        "近封头 τ 应为 11.46，实际 {}",
        res_near.tau_max_mpa
    );
    let tau_check = res_near
        .checks
        .iter()
        .find(|c| c.name.contains("τ 筒体切向剪应力"))
        .unwrap_or(&res_near.checks[0]);
    assert!(tau_check.note.contains("式(10)"));

    // 同参数远封头：τ = 1.171×F/(Raδe)×(L−2A)/(L+4hi/3) = 15.244×0.625 ≈ 9.53
    let mut far = near.clone();
    far.saddle_offset_a_mm = 1250.0;
    let res_far = SaddleZickEngine::evaluate(&far);
    assert!(!res_far.head_stiffened);
    assert!(
        (res_far.tau_max_mpa - 9.53).abs() < 0.05,
        "远封头 τ 应约 9.53，实际 {}",
        res_far.tau_max_mpa
    );
    assert!(res_far.tau_max_mpa < res_near.tau_max_mpa);
    // 近封头时封头剪应力 τh 必须出现（式(11)：0.401×220000/(1207×14)≈5.22）
    assert!((res_near.head_shear_tauh_mpa - 5.22).abs() < 0.02);
    assert!(res_far.head_shear_tauh_mpa == 0.0, "远封头工况 τh 不适用");
    let tauh_check = res_near
        .checks
        .iter()
        .find(|c| c.name.contains("τh"))
        .unwrap_or(&res_near.checks[0]);
    assert!(tauh_check.passed.is_some(), "τh 须参与判定（式(12)）");
}

/// Ra 必须取名义厚度口径（旧实现误用 δe）。
#[test]
fn mean_radius_uses_nominal_thickness() {
    let input = SaddleZickInput {
        inner_diameter_mm: 2400.0,
        nominal_thickness_mm: 16.0,
        effective_thickness_mm: 14.0,
        ..SaddleZickInput::default()
    };
    let res = SaddleZickEngine::evaluate(&input);
    assert!(
        (res.mean_radius_ra_mm - 1208.0).abs() < 1e-9,
        "Ra=(Di+δn)/2"
    );
    // b2 = 250 + 1.56√(1208×16) = 250 + 1.56×139.0 = 466.9
    assert!((res.effective_width_b2_mm - 466.88).abs() < 0.05);
}

/// 有效垫板（三条件全满足）使 σ5/σ6 显著下降，且独立校核垫板边缘 σ6′。
#[test]
fn effective_wear_plate_reduces_sigma6_and_checks_edge() {
    let base = SaddleZickInput {
        inner_diameter_mm: 2400.0,
        nominal_thickness_mm: 14.0,
        effective_thickness_mm: 14.0,
        shell_length_mm: 8000.0,
        head_depth_mm: 600.0,
        saddle_offset_a_mm: 1000.0,
        wrap_angle_deg: 120.0,
        saddle_width_b_mm: 250.0,
        saddle_load_n: 220_000.0,
        design_pressure_mpa: 1.0,
        has_wear_plate: false,
        ..SaddleZickInput::default()
    };
    let res_plain = SaddleZickEngine::evaluate(&base);
    // 无垫板：A/Ra=0.829 → K6 内插 0.0393；式(18) |σ6|≈88.5
    assert!(
        (res_plain.sigma_6_mpa - 88.52).abs() < 0.1,
        "无垫板 |σ6| 应约 88.5，实际 {}",
        res_plain.sigma_6_mpa
    );

    let mut with_pad = base.clone();
    with_pad.has_wear_plate = true;
    with_pad.wear_plate_thickness_mm = 14.0;
    with_pad.wear_plate_width_mm = 500.0; // ≥ b2=452.78
    with_pad.wear_plate_wrap_angle_deg = 132.0; // ≥ 120+12
    let res_pad = SaddleZickEngine::evaluate(&with_pad);
    assert!(res_pad.wear_plate_effective, "三条件全满足应判有效");
    assert_eq!(res_pad.wear_plate_gates.len(), 3);
    // 式(21)：复合厚度后 |σ6|≈44.3
    assert!(
        (res_pad.sigma_6_mpa - 44.27).abs() < 0.1,
        "有效垫板 |σ6| 应约 44.3，实际 {}",
        res_pad.sigma_6_mpa
    );
    assert!(res_pad.sigma_6_mpa < res_plain.sigma_6_mpa);
    // 式(19)：最低点 σ5 = 0.76×220000/((14+14)×452.78) ≈ 13.2
    assert!(
        (res_pad.sigma_5_mpa - 13.19).abs() < 0.05,
        "垫板 σ5 应约 13.2，实际 {}",
        res_pad.sigma_5_mpa
    );
    assert!(res_pad.sigma_5_mpa < res_plain.sigma_5_mpa);
    // 垫板边缘 σ6′（式(23)，K6′ 按 132° 查表5 内插 0.0320）：|σ6′|≈73.8
    assert!(
        (res_pad.sigma_6_prime_mpa - 73.77).abs() < 0.15,
        "σ6′ 应约 73.8，实际 {}",
        res_pad.sigma_6_prime_mpa
    );
    let edge = res_pad
        .checks
        .iter()
        .find(|c| c.name.contains("σ6′"))
        .unwrap_or(&res_pad.checks[0]);
    assert_eq!(edge.passed, Some(true));
    assert!(edge.formula_ref.contains("式(23)"));
    // 全部适用分项通过 → 整机 Some(true)（官标已签核，可下真实结论）
    assert_eq!(res_pad.passed, Some(true));
}

/// 垫板单项条件逐一拦截：厚度不足 / 宽度不足 / 包角不足各算一例。
#[test]
fn wear_plate_gates_block_each_condition() {
    let mut t = SaddleZickInput {
        has_wear_plate: true,
        wear_plate_width_mm: 500.0,
        wear_plate_wrap_angle_deg: 132.0,
        ..audit_case_input()
    };
    t.shell_length_mm = 8000.0;
    t.saddle_offset_a_mm = 1000.0;
    t.saddle_load_n = 220_000.0;
    let mut thin = t.clone();
    thin.wear_plate_thickness_mm = 8.0; // < 0.6×14 = 8.4
    let res = SaddleZickEngine::evaluate(&thin);
    assert!(!res.wear_plate_effective);
    assert!(
        res.wear_plate_gates
            .iter()
            .any(|g| g.contains("δre=8.0mm <"))
    );

    let mut narrow = t.clone();
    narrow.wear_plate_width_mm = 400.0; // < b2
    let res = SaddleZickEngine::evaluate(&narrow);
    assert!(!res.wear_plate_effective);
    assert!(
        res.wear_plate_gates
            .iter()
            .any(|g| g.contains("b4=400mm <"))
    );

    let mut angle = t.clone();
    angle.wear_plate_wrap_angle_deg = 125.0; // < 120+12
    let res = SaddleZickEngine::evaluate(&angle);
    assert!(!res.wear_plate_effective);
    assert!(res.wear_plate_gates.iter().any(|g| g.contains("θp=125° <")));
}

/// 超载（重载薄壁大跨）必须判不合格，不得静默放行。
#[test]
fn overload_case_fails_overall() {
    let heavy = SaddleZickInput {
        inner_diameter_mm: 3200.0,
        nominal_thickness_mm: 10.0,
        effective_thickness_mm: 10.0,
        shell_length_mm: 12_000.0,
        head_depth_mm: 800.0,
        saddle_offset_a_mm: 950.0,
        wrap_angle_deg: 120.0,
        saddle_width_b_mm: 240.0,
        saddle_load_n: 900_000.0,
        design_pressure_mpa: 1.0,
        has_wear_plate: false,
        ..SaddleZickInput::default()
    };
    let res = SaddleZickEngine::evaluate(&heavy);
    assert_eq!(res.passed, Some(false), "重载薄壁必须判不合格");
    // A/Ra=0.592 → K6 内插；L/Ra=7.48<8 式(18)：膜+弯曲 |σ6| ≈ 258
    assert!(
        res.sigma_6_mpa > 212.5,
        "角点应力须超 1.25[σ]ᵗ 限值，实际 {}",
        res.sigma_6_mpa
    );
}

/// 表外包角（130°）：涉表分项一律未校核（None），整机 None，禁止臆造系数。
#[test]
fn off_table_wrap_angle_leaves_items_unchecked() {
    let mut input = audit_case_input();
    input.wrap_angle_deg = 130.0;
    input.has_wear_plate = false;
    let res = SaddleZickEngine::evaluate(&input);
    assert_eq!(res.passed, None, "表外角度不得下合格结论");
    assert!(res.checks.iter().any(|c| c.passed.is_none()));
    let unchecked: Vec<&SaddleZickCheckItem> =
        res.checks.iter().filter(|c| c.passed.is_none()).collect();
    assert!(unchecked.len() >= 3, "轴向/剪切/周向分项均应未校核");
    assert!(res.note.contains("未校核分项"));
}

/// 无效输入（L ≤ 2A / NaN / 包角越界 / φ 越界）显式 Some(false)，不 panic。
#[test]
fn invalid_inputs_fail_explicitly() {
    let mut short = audit_case_input();
    short.shell_length_mm = 2400.0; // < 2A = 2500
    let res = SaddleZickEngine::evaluate(&short);
    assert_eq!(res.passed, Some(false));
    assert!(res.note.contains("输入无效"));
    assert!(res.checks.is_empty());

    let mut nan = audit_case_input();
    nan.saddle_load_n = f64::NAN;
    let res = SaddleZickEngine::evaluate(&nan);
    assert_eq!(res.passed, Some(false));

    let mut angle = audit_case_input();
    angle.wrap_angle_deg = 110.0; // 超出 120~150 适用范围
    let res = SaddleZickEngine::evaluate(&angle);
    assert_eq!(res.passed, Some(false));
    assert!(res.note.contains("120°~150°"));

    let mut phi = audit_case_input();
    phi.weld_phi = 1.5; // 不再静默夹入 [0.6,1]
    let res = SaddleZickEngine::evaluate(&phi);
    assert_eq!(res.passed, Some(false));
    assert!(res.note.contains("焊接接头系数"));
}

/// 加强圈在鞍座平面：轴向 K=1、剪切 K3=0.319，且 σ7/σ8 按式(24)/(25) 数值锁定。
#[test]
fn ring_at_saddle_plane_switches_coefficients() {
    let input = SaddleZickInput {
        inner_diameter_mm: 2400.0,
        nominal_thickness_mm: 14.0,
        effective_thickness_mm: 14.0,
        shell_length_mm: 8000.0,
        head_depth_mm: 600.0,
        saddle_offset_a_mm: 1000.0,
        saddle_load_n: 220_000.0,
        design_pressure_mpa: 1.0,
        ring: Some(SaddleZickRingInput {
            location: SaddleZickRingLocation::AtSaddlePlane,
            side: SaddleZickRingSide::Inner,
            combined_area_a0_mm2: 5000.0,
            combined_inertia_i0_mm4: 2.0e7,
            dist_e_mm: 60.0,
            dist_d_mm: 80.0,
            ring_allowable_mpa: 170.0,
        }),
        ..SaddleZickInput::default()
    };
    let res_ring = SaddleZickEngine::evaluate(&input);
    assert!(res_ring.ring_at_saddle_plane);
    // τ = 0.319×220000/(1207×14) = 4.16 MPa（远小于无圈 15.24）
    assert!(
        (res_ring.tau_max_mpa - 4.16).abs() < 0.02,
        "有圈 K3=0.319，τ={}",
        res_ring.tau_max_mpa
    );
    // σ7 = −K8F/A0 + C4·K7·F·Ra·e/I0 = −15.00 − 42.22 = −57.22
    assert!(
        (check_actual(&res_ring, "σ7") - 57.22).abs() < 0.05,
        "σ7={}",
        check_actual(&res_ring, "σ7")
    );
    // σ8 = −K8F/A0 + C5·K7·F·Ra·d/I0 = −15.00 + 56.29 = 41.29
    assert!(
        (check_actual(&res_ring, "σ8") - 41.29).abs() < 0.05,
        "σ8={}",
        check_actual(&res_ring, "σ8")
    );
    // 有圈时轴向应力用 K1=K2=1（鞍座处应力显著小于无圈 0.107/0.192 档）
    let mut bare = input.clone();
    bare.ring = None;
    let res_bare = SaddleZickEngine::evaluate(&bare);
    assert!(res_bare.sigma_2_mpa > res_ring.sigma_2_mpa);
    assert!(!res_bare.ring_at_saddle_plane);
}

/// 腹板 σ9（式(26)/(27)）与有效垫板分流（式(28)）数值锁定。
#[test]
fn web_sigma9_matches_formulas_26_to_28() {
    let mut input = SaddleZickInput {
        inner_diameter_mm: 2400.0,
        nominal_thickness_mm: 14.0,
        effective_thickness_mm: 14.0,
        shell_length_mm: 8000.0,
        head_depth_mm: 600.0,
        saddle_offset_a_mm: 1000.0,
        saddle_load_n: 220_000.0,
        design_pressure_mpa: 1.0,
        saddle_height_h_mm: 600.0,
        web_thickness_b0_mm: 16.0,
        saddle_material_allowable_mpa: Some(160.0), // Q235 20℃ 表1
        ..SaddleZickInput::default()
    };
    let res = SaddleZickEngine::evaluate(&input);
    // Hs = min(600, 1207/3) = 402.33；Fs = 0.204×220000 = 44880
    // σ9 = 44880/(402.33×16) = 6.97 MPa；限值 (2/3)×160 = 106.7
    assert!(
        (check_actual(&res, "σ9") - 6.98).abs() < 0.03,
        "σ9={}",
        check_actual(&res, "σ9")
    );
    let web = res
        .checks
        .iter()
        .find(|c| c.name.contains("σ9"))
        .unwrap_or(&res.checks[0]);
    assert_eq!(web.passed, Some(true));
    assert!((web.limit_mpa - 106.67).abs() < 0.01);

    // 有效垫板：式(28) 分母加 br·δre
    input.has_wear_plate = true;
    input.wear_plate_thickness_mm = 14.0;
    input.wear_plate_width_mm = 500.0;
    input.wear_plate_wrap_angle_deg = 132.0;
    let res_pad = SaddleZickEngine::evaluate(&input);
    assert!(
        (check_actual(&res_pad, "σ9") - 3.51).abs() < 0.02,
        "式(28) σ9={}",
        check_actual(&res_pad, "σ9")
    );
}

/// 鞍座压应力（式(30)/(31) 分支）数值锁定。
#[test]
fn saddle_compression_matches_formulas_30_and_31() {
    let input = SaddleZickInput {
        inner_diameter_mm: 2400.0,
        nominal_thickness_mm: 14.0,
        effective_thickness_mm: 14.0,
        shell_length_mm: 8000.0,
        head_depth_mm: 600.0,
        saddle_offset_a_mm: 1000.0,
        saddle_load_n: 220_000.0,
        design_pressure_mpa: 1.0,
        saddle_compression: Some(SaddleZickCompressionInput {
            seismic_force_fev_n: 20_000.0,
            friction_force_ffs_n: 80_000.0, // FEv ≤ Ffs → 式(30)
            saddle_height_h_mm: 600.0,
            shell_center_height_hv_mm: 1807.0,
            compression_area_asa_mm2: 30_000.0,
            section_modulus_zr_mm3: 3.0e6,
            saddle_allowable_mpa: 160.0,
            thermal_friction_coeff: 0.3, // 钢对钢静摩擦 → 同步校核式(32)
        }),
        ..SaddleZickInput::default()
    };
    let res = SaddleZickEngine::evaluate(&input);
    // 式(30)：−7.333 − 2.000 − 0.172 = −9.505（第二项分母 2Zr、第三项分母
    // Asa·(L−A)，均按官标 zick_nbt47042 已签核实现口径）
    assert!(
        (check_actual(&res, "σsa 鞍座压应力（地震工况）") - 9.51).abs() < 0.02,
        "σsa={}",
        check_actual(&res, "σsa 鞍座压应力（地震工况）")
    );
    let comp = res
        .checks
        .iter()
        .find(|c| c.name.contains("σsa 鞍座压应力（地震工况）"))
        .unwrap_or(&res.checks[0]);
    assert!(comp.formula_ref.contains("式(30)"));
    // 式(33)：地震工况限值 K0·[σ]_sa = 1.2 × 160 = 192 MPa
    assert!((comp.limit_mpa - 192.0).abs() < 1e-9);
    assert_eq!(comp.passed, Some(true));
    // 式(32)：温变压应力 = 220000/30000 + 220000*0.3*600/3e6 = 7.333 + 13.2 = 20.533，限值 160
    let therm = res
        .checks
        .iter()
        .find(|c| c.name.contains("温度变化"))
        .unwrap_or(&res.checks[0]);
    assert!((therm.actual_mpa - 20.533).abs() < 0.02);
    assert!((therm.limit_mpa - 160.0).abs() < 1e-9);
    assert_eq!(therm.passed, Some(true));

    // 滑动分支（FEv > Ffs）必须选式(31)
    let mut sliding = input.clone();
    sliding.saddle_compression = Some(SaddleZickCompressionInput {
        seismic_force_fev_n: 20_000.0,
        friction_force_ffs_n: 5_000.0,
        saddle_height_h_mm: 600.0,
        shell_center_height_hv_mm: 1807.0,
        compression_area_asa_mm2: 30_000.0,
        section_modulus_zr_mm3: 3.0e6,
        saddle_allowable_mpa: 160.0,
        thermal_friction_coeff: 0.0,
    });
    let res_s = SaddleZickEngine::evaluate(&sliding);
    let comp_s = res_s
        .checks
        .iter()
        .find(|c| c.name.contains("σsa 鞍座压应力（地震工况）"))
        .unwrap_or(&res_s.checks[0]);
    assert!(
        comp_s.formula_ref.contains("式(31)"),
        "滑动工况必须选式(31)"
    );
}

/// 未输入腹板/鞍座本体几何时相关分项显式未校核（None），不臆造。
#[test]
fn missing_saddle_body_inputs_leave_items_unchecked() {
    let mut input = audit_case_input();
    input.has_wear_plate = false;
    input.web_thickness_b0_mm = 16.0; // 只给了 b0，缺 H 与 [σ]_sa
    let res = SaddleZickEngine::evaluate(&input);
    let web = res
        .checks
        .iter()
        .find(|c| c.name.contains("σ9"))
        .unwrap_or(&res.checks[0]);
    assert_eq!(web.passed, None);
    assert!(web.note.contains("未完整给出") || web.note.contains("未校核"));
}

/// 官标式(22)/(23) 垫板边缘 σ6′ 必须使用圆筒有效厚度 δe，绝不得误用更厚的垫板 δre。
#[test]
fn sigma6_prime_uses_shell_thickness_not_wear_plate_thickness() {
    let input = SaddleZickInput {
        inner_diameter_mm: 2400.0,
        nominal_thickness_mm: 12.0,
        effective_thickness_mm: 10.0,
        shell_length_mm: 8000.0,
        head_depth_mm: 600.0,
        saddle_offset_a_mm: 1250.0,
        wrap_angle_deg: 120.0,
        saddle_width_b_mm: 250.0,
        saddle_load_n: 220_000.0,
        design_pressure_mpa: 1.0,
        has_wear_plate: true,
        wear_plate_thickness_mm: 18.0, // 故意显著大于 δe=10
        wear_plate_width_mm: 500.0,
        wear_plate_wrap_angle_deg: 132.0,
        ..SaddleZickInput::default()
    };
    let res = SaddleZickEngine::evaluate(&input);
    assert!(res.wear_plate_effective);
    // 按 δe=10、K6′(132°, A/Ra≥1)=0.043、b2=250+1.56√(1206×12)=437.65 复算式(23)：
    // 膜项 220000/(4×10×437.65)=12.567，弯项 12×0.043×220000×1206/(8000×100)=171.156 → 183.72 MPa
    // 若误用 δre=18 会错算成 ~60 MPa！
    assert!(
        (res.sigma_6_prime_mpa - 183.72).abs() < 0.2,
        "σ6′ 必须按筒体 δe=10 计算（约 183.72 MPa），实际 {}",
        res.sigma_6_prime_mpa
    );
}

/// A = 0 极限工况：式(4) 展开有限，M2 与轴向应力均不得出现 NaN。
#[test]
fn a_zero_limit_produces_finite_m2_and_axial_stresses() {
    let input = SaddleZickInput {
        saddle_offset_a_mm: 0.0,
        ..SaddleZickInput::default()
    };
    let res = SaddleZickEngine::evaluate(&input);
    assert!(res.saddle_moment_nmm.is_finite(), "A=0 时 M2 必须有限");
    assert!(res.saddle_moment_nmm > 0.0, "A=0 时展开极限 M2 > 0");
    assert!(res.sigma_1_mpa.is_finite() && res.sigma_2_mpa.is_finite());
    assert!(res.checks.iter().all(|c| c.actual_mpa.is_finite()));
}

/// 7.7.4.2.2 d)：加强圈靠近鞍座平面时，σ6 按表 5 中 A/Ra ≤ 0.5 查取 K6。
#[test]
fn near_saddle_ring_uses_k6_at_a_over_ra_le_half() {
    let input = SaddleZickInput {
        saddle_offset_a_mm: 1250.0, // A/Ra > 1.0
        ring: Some(SaddleZickRingInput {
            location: SaddleZickRingLocation::NearSaddlePlane,
            side: SaddleZickRingSide::Outer,
            combined_area_a0_mm2: 5000.0,
            combined_inertia_i0_mm4: 2.0e7,
            dist_e_mm: 60.0,
            dist_d_mm: 80.0,
            ring_allowable_mpa: 170.0,
        }),
        ..SaddleZickInput::default()
    };
    let res = SaddleZickEngine::evaluate(&input);
    let s6 = res
        .checks
        .iter()
        .find(|c| c.name.contains("σ6 鞍座边角"))
        .unwrap_or(&res.checks[0]);
    assert!(s6.formula_ref.contains("A/Ra≤0.5"));
    assert!(
        s6.note.contains("K6=0.013"),
        "120° 且 A/Ra≤0.5 应取 K6=0.013，实际 {}",
        s6.note
    );
}
