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

/// σT 薄膜应力纯函数：σT = pT·(Di+δe)/(2·δe)，限值 0.9·Rel·φ（GB/T 150.1 式(4-3) 液压试验）。
/// 数值为合成算术对照（非标准查表值）：pT=1.3, Di=1000, δe=10, φ=0.85, Rel=345
/// → σT = 1.3×1010/(2×10) = 1313/20 = 65.65 MPa（审核 C：原实现分母多乘 φ 得 77.235，
///   系把判据系数 φ 误入应力式——式(4-3)分母为 2δe，φ 仅出现在判据 0.9·Rel·φ 中）；
/// 限值 = 0.9×345×0.85 = 263.925 MPa → 通过。
#[test]
fn hydraulic_membrane_stress_formula_and_limit() {
    let r = PressureTestEngine::check_hydraulic_membrane_stress(1.3, 1000.0, 10.0, 0.85, 345.0);
    assert!((r.sigma_t_mpa - 65.65).abs() < 1e-3, "σT={}", r.sigma_t_mpa);
    assert!((r.limit_mpa - 263.925).abs() < 1e-9);
    assert!(r.passed);
    // 反例：薄壁大径必超限
    let bad = PressureTestEngine::check_hydraulic_membrane_stress(1.3, 4000.0, 6.0, 0.85, 345.0);
    assert!(!bad.passed);
}

/// 计算书必须如实陈述两件事（GB 150.1—2011 4.7.2.2 注 2 / 4.7.3 原文）：
/// ① 试验压力比值取各元件材料 [σ]/[σ]^t 的最小者，以及本机材料表覆盖到了哪些元件；
/// ② σT≤0.9ReLφ 校核的前提是"采用大于规定最低值的试验压力"——按最低值试压的设备不得被
///    写成"暂未完成该项校核，交付前须人工补核"（第 1 代曾如此无条件声明，属误导）。
#[test]
fn test_stress_report_states_ratio_coverage_and_conditional_check() -> Result<(), String> {
    let doc = preset_3e_128_kettle_exchanger();
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let md = StrengthReportEngine::to_markdown(&rep);
    if !md.contains("注 2") || !md.contains("最小") {
        return Err("计算书应说明试验压力比值按注 2 取各元件最小值".to_string());
    }
    if !md.contains("仅当采用高于") || !md.contains("0.9") {
        return Err(
            "计算书应说明 4.7.3 应力校核的前提条件（仅当采用高于规定最低值的试验压力）".to_string(),
        );
    }
    if md.contains("交付前须人工补核") {
        return Err(format!(
            "不得对按最低值试压的设备无条件声称应力校核未完成：{}",
            md.lines()
                .filter(|l| l.contains("应力校核"))
                .collect::<Vec<_>>()
                .join(" | ")
        ));
    }
    // 覆盖情况如实披露：紧固件材料不在许用应力表内，必须点名未覆盖，而不是假称已取"各元件"最小值
    if rep.test_ratio.uncovered.is_empty() || !md.contains("未计入") {
        return Err(format!(
            "应披露未计入比值的元件：{:?}",
            rep.test_ratio.uncovered
        ));
    }
    Ok(())
}

/// 注 2 原文：容器各元件（圆筒、封头、接管、法兰及紧固件等）所用材料不同时，应取各元件材料
/// [σ]/[σ]t 比值中最小者。构造 筒体 Q245R / 封头 Q345R / 接管 20#，300℃ 下三者比值互不相同
/// （封头 < 接管 < 筒体）：只看圆筒或漏掉封头都会把试验压力算高。
#[test]
fn pressure_test_ratio_covers_heads_and_nozzles() -> Result<(), String> {
    use pv_model::{
        Attachment, AttachmentKind, MainComponent, MainComponentKind, MfgStatus, NozzleFlangeSpec,
        PartVisual, presets,
    };
    let ratio = |m: &str, t: f64| {
        let q = lookup_gb150_material(m, t, 300.0);
        q.sigma_20_mpa / q.sigma_t_mpa
    };
    let (r_shell, r_head, r_noz) = (
        ratio("Q245R", 14.0),
        ratio("Q345R", 14.0),
        ratio("20#", 4.0),
    );
    if !(r_head < r_noz && r_noz < r_shell) {
        return Err(format!(
            "夹具前提不成立：封头 {r_head:.4} < 接管 {r_noz:.4} < 筒体 {r_shell:.4}"
        ));
    }

    let mut doc = presets::empty_document(1);
    doc.meta.design_pressure_a_mpa = 1.0;
    doc.meta.design_temp_a_c = 300.0;
    doc.meta.corr_allow_a_mm = 1.0;
    doc.meta.weld_joint_efficiency = 0.85;
    let density = |m: &str| lookup_gb150_material(m, 14.0, 20.0).density_kg_m3;
    // 先分配全部节点 ID，再组装（避免闭包可变借用 doc）
    let ids = [
        doc.alloc_id(),
        doc.alloc_id(),
        doc.alloc_id(),
        doc.alloc_id(),
    ];
    let head = |id: pv_model::NodeId, name: &str, flipped: bool| MainComponent {
        id,
        name: name.to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: density("Q345R"),
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: 1000.0,
            thickness_mm: 14.0,
            blank_thickness_mm: 16.0,
            min_formed_thickness_mm: 12.9,
            straight_flange_mm: 25.0,
            flipped,
            standard: "GB/T 25198-2014 EHA".to_string(),
        },
        visual: PartVisual::rgb(74, 162, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    doc.assemblies[0].main_chain = vec![
        head(ids[0], "下椭圆封头", true),
        MainComponent {
            id: ids[1],
            name: "筒体1".to_string(),
            material: "Q245R".to_string(),
            density_kg_m3: density("Q245R"),
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: 14.0,
                length_mm: 2000.0,
            },
            visual: PartVisual::rgb(112, 186, 232),
            mfg: MfgStatus::default(),
            attachments: vec![Attachment {
                id: ids[2],
                name: "N1".to_string(),
                material: "20#".to_string(),
                density_kg_m3: density("20#"),
                kind: AttachmentKind::Nozzle {
                    dn_mm: 100.0,
                    projection_mm: 150.0,
                    wall_thickness_mm: 4.0,
                    axial_offset_mm: 1000.0,
                    angle_deg: 90.0,
                    has_repad: false,
                    pn_mpa: 1.0,
                    is_manhole: false,
                    flange_spec: NozzleFlangeSpec::default(),
                },
                visual: PartVisual::rgb(46, 198, 92),
                mfg: MfgStatus::default(),
            }],
        },
        head(ids[3], "上椭圆封头", false),
    ];

    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let got = rep.pressure_test.stress_ratio;
    if (got - r_head).abs() > 5e-4 {
        return Err(format!(
            "试验压力比值应为封头 Q345R 的 {r_head:.4}，实际 {got:.4}（只看筒体得 {r_shell:.4}，漏封头得 {r_noz:.4}）"
        ));
    }
    let covered = &rep.test_ratio.covered;
    if !covered.iter().any(|c| c.contains("封头")) || !covered.iter().any(|c| c == "N1") {
        return Err(format!("已计入元件应含封头与接管：{covered:?}"));
    }
    Ok(())
}

/// 划类文案如实：当前引擎全部调用点把设计压力当"工作压力"传入（模型未单独录入工作压力），
/// 理由文案不得写成"工作压力 x MPa"；只有工作压力确与设计压力不同（单独录入）时才这么写。
#[test]
fn classification_reason_text_is_truthful() {
    use pv_calc::compliance::{
        ChamberClassificationInput, MediumHazardGroup, MediumPhase, Tsg21Classifier,
    };
    let input = |working: f64, design: f64| ChamberClassificationInput {
        chamber_name: "主腔".to_string(),
        working_pressure_mpa: working,
        design_pressure_mpa: design,
        volume_m3: 10.0,
        inner_diameter_mm: 2000.0,
        hazard_group: MediumHazardGroup::Group2General,
        phase: MediumPhase::GasOrLiquefiedGas,
        is_simple_vessel_eligible: false,
    };
    let same = Tsg21Classifier::classify_chamber(&input(0.05, 0.05));
    assert!(
        same.reason.contains("设计压力") && !same.reason.contains("工作压力 0.05"),
        "工作压力位传的是设计压力时文案应如实：{}",
        same.reason
    );
    let distinct = Tsg21Classifier::classify_chamber(&input(0.08, 0.05));
    assert!(
        distinct.reason.contains("工作压力"),
        "工作压力确有单独录入时应写工作压力：{}",
        distinct.reason
    );
}

/// GB 150.1—2011 4.7.1.6 / 4.7.2.3（原文核对）：外压容器和真空容器以内压进行压力试验，
/// pT = 1.25p（液压，式 4-5）/ 1.10p（气压，式 4-6）——**不乘 [σ]/[σ]t 比值**。
/// 第 2 代前仓库对 p≤0 一律判"常压设备充水试漏"，真空容器（如 -0.1 MPa）试验压力完全错位。
#[test]
fn vacuum_vessel_gets_external_design_test_pressure() -> Result<(), String> {
    use pv_calc::compliance::{PressureTestBasis, PressureTestEngine};
    // 引擎层：p=-0.1 → 液压 0.125 / 气压 0.11，不乘比值，非常压
    let r = PressureTestEngine::calculate_with_static_head(
        -0.1,
        189.0,
        189.0,
        PressureTestBasis::GbT150Vessel,
        0.0,
        1000.0,
    );
    if r.is_atmospheric {
        return Err("真空容器不得判为常压充水试漏（4.7.1.6）".to_string());
    }
    if (r.hydraulic_mpa - 0.13).abs() > 5e-3 || (r.pneumatic_mpa.unwrap_or(0.0) - 0.11).abs() > 5e-3
    {
        return Err(format!(
            "外压试验压力应 1.25×0.1=0.125 / 1.10×0.1=0.11 MPa，实际液压 {} 气压 {:?}",
            r.hydraulic_mpa, r.pneumatic_mpa
        ));
    }
    if (r.stress_ratio - 1.0).abs() > 1e-9 {
        return Err("4.7.2.3 试验压力不乘应力比".to_string());
    }
    // 整机层：p<0 的文档计算书耐压段须出现"以内压试验"，且不得写"常压设备充水试漏"
    let mut doc = preset_3e_128_kettle_exchanger();
    doc.meta.design_pressure_a_mpa = -0.1;
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, true);
    let md = StrengthReportEngine::to_markdown(&rep);
    if !md.contains("以内压试验") {
        return Err("真空容器计算书应说明按 4.7.1.6 以内压试验".to_string());
    }
    if md.contains("常压设备，充水试漏") {
        return Err("真空容器不得输出常压充水试漏文案".to_string());
    }
    Ok(())
}

/// p=0 真常压容器维持 NB/T 47003.1 充水试漏口径不回归
#[test]
fn true_atmospheric_vessel_keeps_water_fill() -> Result<(), String> {
    let mut doc = preset_3e_128_kettle_exchanger();
    doc.meta.design_pressure_a_mpa = 0.0;
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let md = StrengthReportEngine::to_markdown(&rep);
    if !md.contains("盛水试漏") && !md.contains("充水试漏") {
        return Err("p=0 常压容器应维持充水试漏口径".to_string());
    }
    Ok(())
}
