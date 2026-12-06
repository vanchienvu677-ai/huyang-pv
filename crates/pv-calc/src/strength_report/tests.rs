use super::*;
use pv_model::presets;

#[test]
fn strength_report_evaluates_presets_with_full_standard_citations() {
    for doc in [
        presets::preset_3e_128_kettle_exchanger(),
        presets::preset_v1101_vertical_ptfe_tank(),
        presets::preset_spherical_tank(),
    ] {
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, true);
        assert!(!rep.components.is_empty());
        for c in &rep.components {
            assert!(
                c.standard_basis.contains('《') && c.standard_basis.contains("-20"),
                "校核依据标准缺少完整名称或年号: {}",
                c.standard_basis
            );
            assert!(
                c.material_standard.contains('《') && c.material_standard.contains("-20"),
                "材料标准缺少完整名称或年号: {}",
                c.material_standard
            );
        }
        let md = StrengthReportEngine::to_markdown(&rep);
        assert!(md.contains("压力容器强度校核与设计计算书"));
        assert!(md.contains("TSG 21-2016 《固定式压力容器安全技术监察规程》"));
    }
}

#[test]
fn stiffening_ring_inertia_reports_actual_value_only() {
    // V-1101（外加强圈1：h=95, t=14, 扁钢）与 S-401（仓壁加强圈：h=120, t=12, 扁钢）
    // 应各自产出一行实有惯性矩；扁钢 I = t·h³/12，可手算复核
    let mut found = 0;
    for doc in [
        presets::preset_v1101_vertical_ptfe_tank(),
        presets::preset_s401_industrial_silo(),
    ] {
        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(
            !rep.stiffening_rings.is_empty(),
            "{} 应记录加强圈实有惯性矩",
            doc.meta.equipment_tag
        );
        for r in &rep.stiffening_rings {
            found += 1;
            assert!(r.inertia_mm4 > 0.0, "实有惯性矩必须为正");
            assert_eq!(r.profile_kind, "扁钢");
            assert!(!r.position.is_empty());
            // 扁钢：I = t·h³/12
            let expected = r.thickness_mm * r.height_mm.powi(3) / 12.0;
            assert!(
                (r.inertia_mm4 - expected).abs() < 1e-6 * expected.max(1.0),
                "{} 实有 I={:.0} 与手算 {:.0} 不符",
                r.name,
                r.inertia_mm4,
                expected
            );
            // 与管口弹窗同一函数：形心距取 h/2
            assert!((r.centroid_mm - r.height_mm * 0.5).abs() < 1e-6);
            assert!(r.count >= 1);
        }
        // 报告书三处输出都要带这一节，且不得出现“合格/不合格”字样（无 I_req 判据）
        let md = StrengthReportEngine::to_markdown(&rep);
        assert!(md.contains("七、外/内压加强圈截面惯性矩实有值"));
        assert!(md.contains("I_req 判据待 GB/T 150.3-2024 原文接入"));
        assert!(md.contains(&r_name_of(&rep)));
        let csv = StrengthReportEngine::to_csv(&rep);
        assert!(csv.contains("实有惯性矩I(mm4)"));
        assert!(csv.contains("仅实有值(I_req待标准原文)"));
        // 可视化公式视图（CalculateView）也应带上这一节
        let fr = StrengthReportEngine::to_formula_report(&rep);
        assert!(
            fr.sections
                .iter()
                .any(|sec| sec.heading.contains("加强圈截面惯性矩"))
        );
    }
    assert!(found >= 2, "至少两个预设应产出加强圈行，实际 {found}");
}

/// 取报告里第一个加强圈名称（供断言用）
fn r_name_of(rep: &StrengthCalcReport) -> String {
    rep.stiffening_rings
        .first()
        .map(|r| r.name.clone())
        .unwrap_or_default()
}

#[test]
fn chair_rib_cap_check_reaches_all_four_exports() {
    // Y-101 塔器（圈座螺栓座）应产出筋板/盖板校核，且四种输出都能看到
    let doc = presets::preset_y101_spray_tower();
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let Some(tw) = &rep.tower_wind else {
        return;
    };
    assert!(
        tw.chair_check.is_some(),
        "Y-101 带圈座螺栓座，应有筋板/盖板校核"
    );
    let Some(chk) = &tw.chair_check else {
        return;
    };
    assert!(chk.bolt_tension_n > 0.0);
    assert!(chk.rib_stress_mpa > 0.0 && chk.cap_stress_mpa > 0.0);
    assert!(chk.is_ring_cap, "Y-101 默认圈座");
    // 与内核派生尺寸一致：筋板截面积 = n1·δ_G·l2' = 2×16×150
    assert!((chk.rib_stress_mpa - chk.bolt_tension_n / 4800.0).abs() < 1e-6);

    let md = StrengthReportEngine::to_markdown(&rep);
    assert!(md.contains("地脚螺栓座筋板压应力"));
    assert!(md.contains("地脚螺栓座盖板最大应力"));
    let csv = StrengthReportEngine::to_csv(&rep);
    assert!(csv.contains("螺栓座校核（NB/T 47041-2014 7.13.3/7.13.4）"));
    assert!(csv.contains("筋板σ_G(MPa)"));
    let fr = StrengthReportEngine::to_formula_report(&rep);
    assert!(
        fr.sections
            .iter()
            .any(|sec| sec.heading.contains("塔式容器风载"))
    );
    let Some(tower) = fr
        .sections
        .iter()
        .find(|sec| sec.heading.contains("塔式容器风载"))
    else {
        return;
    };
    assert!(
        tower.steps.iter().any(|st| st.symbol_lhs == "σ_G"),
        "公式视图应有筋板步"
    );
    assert!(
        tower.steps.iter().any(|st| st.symbol_lhs == "σ_z"),
        "公式视图应有盖板步"
    );
}

#[test]
fn strength_report_evaluates_y101_atmospheric_spray_tower_with_wind_seismic() {
    let doc = presets::preset_y101_spray_tower();
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let Some(tw) = &rep.tower_wind else {
        return;
    };
    assert!(tw.skirt_top_moment_knm > 0.0 && tw.skirt_top_moment_knm < tw.governing_moment_knm);
    // 审核 A4：近似公式阶段判定恒为 None（未校核），应力数值断言保留
    assert!(tw.foundation_bearing_stress_mpa > 0.0);
    assert_eq!(tw.foundation_passed, None);
    assert!(tw.base_ring_min_thickness_mm > 0.0);
    assert_eq!(tw.base_ring_passed, None);
    assert!(
        rep.components
            .iter()
            .all(|c| c.standard_basis.contains("NB/T 47003.1-2022"))
    );
    let md = StrengthReportEngine::to_markdown(&rep);
    assert!(md.contains("盛水试漏"));
    assert!(md.contains("NB/T 47041-2014"));
    assert!(md.contains("基础环厚"));
}

#[test]
fn h1_opening_reinforcement_uses_corroded_d_op_and_nominal_b_width() -> Result<(), String> {
    let mut doc = presets::preset_3e_128_kettle_exchanger();
    doc.meta.corr_allow_a_mm = 2.0;
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let noz = rep
        .nozzle_checks
        .first()
        .ok_or_else(|| "3E-128 应包含接管开孔补强校核项".to_string())?;
    let shell = rep
        .components
        .iter()
        .find(|c| c.name == noz.parent_name)
        .ok_or_else(|| "未找到接管所属壳体".to_string())?;
    let d_op_expected = noz.dn_mm.max(15.0) + 2.0 * doc.meta.corr_allow_a_mm;
    let min_req = d_op_expected * shell.calculated_thickness_mm;
    if noz.required_area_mm2 + 0.1 < min_req {
        return Err(format!(
            "开孔补强所需面积未计入 2*C2: got={}, expected>={min_req:.2}",
            noz.required_area_mm2
        ));
    }
    Ok(())
}

#[test]
fn h2_unknown_material_and_s30403_are_strictly_handled() {
    let q304l = crate::handbook::lookup_gb150_material("304L", 16.0, 100.0);
    let q304 = crate::handbook::lookup_gb150_material("304", 16.0, 100.0);
    assert!(q304l.exact_match);
    assert_eq!(q304l.grade, "S30403");
    assert!(q304l.sigma_t_mpa < q304.sigma_t_mpa);

    let mut doc = presets::preset_3e_128_kettle_exchanger();
    if let Some(mc) = doc.assemblies.first_mut().and_then(|a| {
        a.main_chain
            .iter_mut()
            .find(|c| matches!(c.kind, MainComponentKind::Cylinder { .. }))
    }) {
        mc.material = "UNLISTED_EXOTIC_ALLOY_999".to_string();
    }
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    assert!(!rep.all_passed, "未命中标准表的材料禁止静默放行");
    assert!(
        rep.components
            .iter()
            .any(|c| !c.passed && c.formula_note.contains("TBD"))
    );
}

#[test]
fn h3_horizontal_atmospheric_vessel_includes_hydrostatic_head() {
    let mut doc = presets::preset_3e_128_kettle_exchanger();
    doc.meta.design_pressure_a_mpa = 0.0;
    doc.meta.design_code = "NB/T 47003.1-2022".to_string();
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    assert!(
        rep.components
            .iter()
            .any(|c| c.calculated_thickness_mm > 0.0),
        "卧式常压容器必须计入液柱静压，不得得出零计算壁厚"
    );
}

/// 审核 P0-2 回归：设计温度超出许用应力表覆盖上限时，壳体必须判不合格并说明原因，不得按 400℃ 值放行
#[test]
fn over_temperature_design_is_not_passed() {
    let mut doc = presets::preset_3e_128_kettle_exchanger();
    doc.meta.design_temp_a_c = 450.0;
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    assert!(!rep.all_passed, "450℃ 超出本库温度表，整机不得判合格");
    assert!(
        rep.components
            .iter()
            .any(|c| !c.passed && c.formula_note.contains("不得外推")),
        "应在元件备注中说明超温原因"
    );
}

/// 审核 P0-4 回归：内压圆筒超出 pc ≤ 0.4[σ]^tφ 适用范围时判不合格
#[test]
fn cylinder_beyond_formula_applicability_is_not_passed() {
    let mut doc = presets::preset_3e_128_kettle_exchanger();
    doc.meta.design_pressure_a_mpa = 80.0;
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    assert!(!rep.all_passed);
    assert!(
        rep.components.iter().any(|c| c.component_type == "圆筒体"
            && !c.passed
            && c.formula_note.contains("适用范围")),
        "超出适用范围的圆筒必须标注并判不合格"
    );
}

/// 审核 P0-4 回归：管板等无强度公式覆盖的受压元件必须列入未校核清单，并在计算书结论中披露
#[test]
fn unchecked_pressure_parts_are_disclosed() {
    let doc = presets::preset_3e_128_kettle_exchanger();
    let has_tubesheet = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .any(|m| matches!(m.kind, MainComponentKind::Tubesheet { .. }));
    assert!(has_tubesheet, "夹具前提：3E-128 应含管板");

    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    assert!(
        rep.unchecked_components.iter().any(|s| s.contains("管板")),
        "管板未被强度公式覆盖，必须列入未校核清单: {:?}",
        rep.unchecked_components
    );
    let md = StrengthReportEngine::to_markdown(&rep);
    assert!(
        md.contains("未纳入本计算书强度校核"),
        "Markdown 结论必须披露未校核元件"
    );
    assert!(
        !md.contains("全部受压/承重主件校核合格"),
        "存在未校核受压元件时不得声称全部合格"
    );

    let csv = StrengthReportEngine::to_csv(&rep);
    assert!(
        csv.contains("未纳入强度校核受压元件"),
        "CSV 必须输出未校核元件区段"
    );
    assert!(csv.contains("管板"), "CSV 必须点名管板");

    let fr = StrengthReportEngine::to_formula_report(&rep);
    assert!(
        fr.sections
            .iter()
            .any(|s| s.heading.contains("未纳入强度校核")
                && s.steps.iter().any(|st| st.substituted_rhs.contains("管板"))),
        "公式视图必须包含未校核受压元件章节并列出管板"
    );
}

/// 审核回归：锥壳半顶角 > 60° 及球壳/碟形封头分母无解时必须判不合格，且公式视图 MAWP 同步红叉
#[test]
fn cone_angle_and_sphere_or_dished_head_denominator_limits_are_enforced() {
    // 1. 锥壳半顶角 > 60°
    let mut cone_doc = presets::preset_3e_128_kettle_exchanger();
    for ap in &mut cone_doc.assemblies {
        for mc in &mut ap.main_chain {
            if let MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                length_mm,
                thickness_mm,
            } = &mut mc.kind
            {
                *d1_mm = 2000.0;
                *d2_mm = 500.0;
                *length_mm = 100.0;
                *thickness_mm = 80.0; // 在厚度表覆盖内且较厚，专门验证角度超限门禁
            }
        }
    }
    let cone_rep =
        StrengthReportEngine::evaluate(&cone_doc, MediumHazardGroup::Group2General, false);
    assert!(!cone_rep.all_passed);
    assert!(
        cone_rep
            .components
            .iter()
            .any(|c| c.component_type == "锥形壳体" && !c.passed && c.formula_note.contains("60°")),
        "半顶角超 60° 的锥壳必须判不合格并标注"
    );

    // 2. 球壳分母无解
    let mut sphere_doc = presets::preset_spherical_tank();
    sphere_doc.meta.design_pressure_a_mpa = 800.0;
    let sphere_rep =
        StrengthReportEngine::evaluate(&sphere_doc, MediumHazardGroup::Group2General, false);
    assert!(!sphere_rep.all_passed);
    assert!(
        sphere_rep
            .components
            .iter()
            .any(|c| c.component_type == "球形壳体"
                && !c.passed
                && c.formula_note.contains("无解")),
        "球壳分母无解必须判不合格"
    );

    // 3. 碟形封头分母无解
    let mut head_doc = presets::preset_spherical_tank();
    head_doc.meta.design_pressure_a_mpa = 800.0;
    if let Some(mc) = head_doc
        .assemblies
        .first_mut()
        .and_then(|a| a.main_chain.first_mut())
    {
        mc.kind = MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Torispherical,
            inner_diameter_mm: 1200.0,
            thickness_mm: 50.0,
            crown_radius_mm: 1080.0,
            knuckle_radius_mm: 120.0,
            straight_flange_mm: 40.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
        };
    }
    let head_rep =
        StrengthReportEngine::evaluate(&head_doc, MediumHazardGroup::Group2General, false);
    assert!(!head_rep.all_passed);
    assert!(
        head_rep
            .components
            .iter()
            .any(|c| c.component_type.contains("碟形封头")
                && !c.passed
                && c.formula_note.contains("无解")),
        "碟形封头分母无解必须判不合格"
    );

    // 4. 公式视图 MAWP 步在元件超温时不判绿勾
    let mut hot_doc = presets::preset_3e_128_kettle_exchanger();
    hot_doc.meta.design_temp_a_c = 450.0;
    let hot_rep = StrengthReportEngine::evaluate(&hot_doc, MediumHazardGroup::Group2General, false);
    let fr = StrengthReportEngine::to_formula_report(&hot_rep);
    assert!(
        fr.sections.iter().any(|s| s
            .steps
            .iter()
            .any(|st| st.symbol_lhs == "MAWP" && st.status_ok == Some(false))),
        "超温未校核元件的 MAWP 公式步骤不得显示绿勾"
    );
}

#[test]
fn tower_wind_seismic_supports_ghpv_native_and_bridged_extra_params() {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    // 加一个裙座，触发塔器风震评估
    if let Some(ap) = doc.assemblies.first_mut() {
        ap.main_chain.insert(
            0,
            pv_model::MainComponent {
                id: 9001,
                name: "裙座1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Skirt {
                    top_diameter_mm: 1600.0,
                    bottom_diameter_mm: 1600.0,
                    thickness_mm: 14.0,
                    height_mm: 3500.0,
                    overlap_bottom_head: true,
                    base_ring_od_mm: 1860.0,
                    base_ring_thickness_mm: 24.0,
                    anchor_bolt_count: 16,
                    anchor_bolt_size: "M36".to_string(),
                    anchor_bolt_circle_mm: 1760.0,
                    chair_spec: Default::default(),
                },
                visual: pv_model::PartVisual::default(),
                mfg: Default::default(),
                attachments: Vec::new(),
            },
        );
    }
    // 使用默认参数基线
    let rep_base = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    // 切换为高惠原生英文键 + kN/m² 风压写法（0.85 kN/m² -> 850 Pa，保温 80mm，抗震 8 度）
    doc.meta.extra_params.clear();
    doc.meta
        .extra_params
        .insert("BASEWINDPRESSURE".to_string(), "0.85".to_string());
    doc.meta
        .extra_params
        .insert("InsulationLayerA".to_string(), "80".to_string());
    doc.meta
        .extra_params
        .insert("SEISMICINTENSITY".to_string(), "8度(0.20g)".to_string());
    let rep_ghpv = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);

    // 再使用规范中文标准键验证二者等效
    doc.meta.extra_params.clear();
    doc.meta
        .extra_params
        .insert("基本风压Po(Pa)".to_string(), "850".to_string());
    doc.meta
        .extra_params
        .insert("保温层厚度(mm)".to_string(), "80".to_string());
    doc.meta
        .extra_params
        .insert("抗震设防烈度".to_string(), "8度(0.20g)".to_string());
    let rep_cn = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);

    assert!(rep_ghpv.tower_wind.is_some(), "带裙座塔器应产出风震评估");
    if let (Some(base), Some(gh), Some(cn)) = (
        rep_base.tower_wind.as_ref(),
        rep_ghpv.tower_wind.as_ref(),
        rep_cn.tower_wind.as_ref(),
    ) {
        assert!(
            gh.wind_base_moment_knm > base.wind_base_moment_knm,
            "850Pa+80mm保温风弯矩应大于 550Pa+0mm 基线"
        );
        assert!(
            gh.effective_wind_diameter_m > base.effective_wind_diameter_m,
            "InsulationLayerA=80 应计入迎风直径"
        );
        assert!(
            gh.seismic_alpha_max > base.seismic_alpha_max,
            "SEISMICINTENSITY=8度(0.20g) 应提升地震影响系数"
        );
        assert!(
            (gh.wind_base_moment_knm - cn.wind_base_moment_knm).abs() < 1e-6
                && (gh.seismic_base_moment_knm - cn.seismic_base_moment_knm).abs() < 1e-6,
            "高惠原生英文键与中文标准键计算结果必须严格一致"
        );
    }

    // 高惠常见的 SEISMICINTENSITY="不设防" + InsulationLayerA="1"(开关) + insuthicknessA="0" 不得误按 7 度设防
    doc.meta.extra_params.clear();
    doc.meta
        .extra_params
        .insert("SEISMICINTENSITY".to_string(), "不设防".to_string());
    doc.meta
        .extra_params
        .insert("InsulationLayerA".to_string(), "1".to_string());
    doc.meta
        .extra_params
        .insert("insuthicknessA".to_string(), "0".to_string());
    let rep_nonseismic =
        StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    if let Some(tw) = rep_nonseismic.tower_wind.as_ref() {
        assert_eq!(
            tw.seismic_alpha_max, 0.0,
            "SEISMICINTENSITY=不设防 时地震影响系数必须为 0"
        );
        assert_eq!(tw.seismic_base_moment_knm, 0.0, "不设防时地震弯矩必须为 0");
        assert!(
            (tw.effective_wind_diameter_m
                - rep_base
                    .tower_wind
                    .as_ref()
                    .map_or(0.0, |b| b.effective_wind_diameter_m))
            .abs()
                < 1e-6,
            "InsulationLayerA=1 开关不得被当成 1mm 保温层"
        );
    }
}

#[test]
fn test_opening_reinf_real_id_h1_repad_and_external_pressure() {
    use pv_model::{NozzleFlangeSpec, presets};
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    doc.meta.design_pressure_a_mpa = 0.6;
    doc.meta.design_temp_a_c = 100.0;
    doc.meta.corr_allow_a_mm = 1.0;

    if let Some(ap) = doc.assemblies.first_mut()
        && let Some(cyl) = ap
            .main_chain
            .iter_mut()
            .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
        && let Some(template) = cyl
            .attachments
            .iter()
            .find(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
            .cloned()
    {
        let mut n90 = template.clone();
        n90.id = 990_000;
        n90.name = "N-T1A-90".to_string();
        n90.material = "S30408".to_string();
        n90.density_kg_m3 = 7930.0;
        n90.kind = AttachmentKind::Nozzle {
            dn_mm: 100.0,
            projection_mm: 200.0,
            wall_thickness_mm: 6.0,
            axial_offset_mm: 400.0,
            angle_deg: 0.0,
            has_repad: true,
            pn_mpa: 1.6,
            is_manhole: false,
            flange_spec: NozzleFlangeSpec {
                pipe_series: "A".to_string(),
                tilt_angle_deg: 90.0,
                repad_od_mm: 260.0,
                repad_thickness_mm: 10.0,
                repad_material: "Q245R".to_string(),
                ..Default::default()
            },
        };
        cyl.attachments.push(n90);

        let mut n60 = template.clone();
        n60.id = 990_001;
        n60.name = "N-T1A-60".to_string();
        n60.material = "S30408".to_string();
        n60.density_kg_m3 = 7930.0;
        n60.kind = AttachmentKind::Nozzle {
            dn_mm: 100.0,
            projection_mm: 8.0,
            wall_thickness_mm: 6.0,
            axial_offset_mm: 600.0,
            angle_deg: 90.0,
            has_repad: true,
            pn_mpa: 1.6,
            is_manhole: false,
            flange_spec: NozzleFlangeSpec {
                pipe_series: "A".to_string(),
                tilt_angle_deg: 60.0,
                repad_od_mm: 260.0,
                repad_thickness_mm: 16.0,
                repad_material: "Q245R".to_string(),
                ..Default::default()
            },
        };
        cyl.attachments.push(n60);

        let mut n_bad = template;
        n_bad.id = 990_002;
        n_bad.name = "N-T1A-BADPAD".to_string();
        n_bad.material = "S30408".to_string();
        n_bad.density_kg_m3 = 7930.0;
        n_bad.kind = AttachmentKind::Nozzle {
            dn_mm: 100.0,
            projection_mm: 200.0,
            wall_thickness_mm: 6.0,
            axial_offset_mm: 800.0,
            angle_deg: 180.0,
            has_repad: true,
            pn_mpa: 1.6,
            is_manhole: false,
            flange_spec: NozzleFlangeSpec {
                pipe_series: "A".to_string(),
                tilt_angle_deg: 90.0,
                repad_od_mm: 260.0,
                repad_thickness_mm: 10.0,
                repad_material: "UNKNOWN-PAD-MAT".to_string(),
                ..Default::default()
            },
        };
        cyl.attachments.push(n_bad);
    }

    let rpt = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let n90 = rpt
        .nozzle_checks
        .iter()
        .find(|n| n.nozzle_tag == "N-T1A-90");
    let n60 = rpt
        .nozzle_checks
        .iter()
        .find(|n| n.nozzle_tag == "N-T1A-60");
    let nbad = rpt
        .nozzle_checks
        .iter()
        .find(|n| n.nozzle_tag == "N-T1A-BADPAD");
    assert!(n90.is_some() && n60.is_some() && nbad.is_some());
    if let (Some(c90), Some(c60), Some(cbad)) = (n90, n60, nbad) {
        assert!(c60.required_area_mm2 > c90.required_area_mm2 * 1.12);
        assert!(c60.nozzle_excess_a2_mm2 < c90.nozzle_excess_a2_mm2);
        assert!((c60.repad_area_ae_mm2 / c90.repad_area_ae_mm2 - 1.6).abs() < 0.05);
        assert!(!cbad.passed);
        assert!(cbad.note.contains("补强圈材料"));
    }

    doc.meta.design_pressure_a_mpa = -0.1;
    let ext_rpt = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let ext_noz = ext_rpt
        .nozzle_checks
        .iter()
        .find(|n| n.nozzle_tag == "N-T1A-60");
    assert!(ext_noz.is_some());
    if let Some(n) = ext_noz {
        assert!(!n.passed);
        assert!(n.note.contains("外压"));
    }
    assert!(!ext_rpt.all_passed);
}

#[test]
fn test_torispherical_uses_ri_and_all_passed_rejects_unchecked() {
    use pv_model::presets;
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    doc.meta.design_pressure_a_mpa = 0.6;
    if let Some(base_mc) = doc
        .assemblies
        .first()
        .and_then(|ap| ap.main_chain.first())
        .cloned()
    {
        let mut tha_eq = base_mc.clone();
        tha_eq.id = 990_010;
        tha_eq.name = "碟形封头-Ri1000".to_string();
        tha_eq.material = "Q345R".to_string();
        tha_eq.density_kg_m3 = 7850.0;
        tha_eq.kind = MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Torispherical,
            inner_diameter_mm: 1000.0,
            thickness_mm: 12.0,
            crown_radius_mm: 1000.0,
            knuckle_radius_mm: 100.0,
            straight_flange_mm: 25.0,
            flipped: false,
            standard: String::new(),
        };
        tha_eq.attachments.clear();

        let mut tha_ri = tha_eq.clone();
        tha_ri.id = 990_011;
        tha_ri.name = "碟形封头-Ri1200".to_string();
        tha_ri.kind = MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Torispherical,
            inner_diameter_mm: 1000.0,
            thickness_mm: 12.0,
            crown_radius_mm: 1200.0,
            knuckle_radius_mm: 100.0,
            straight_flange_mm: 25.0,
            flipped: false,
            standard: String::new(),
        };

        if let Some(ap) = doc.assemblies.first_mut() {
            ap.main_chain.push(tha_eq);
            ap.main_chain.push(tha_ri);
        }
    }
    let rpt = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let c_eq = rpt.components.iter().find(|c| c.name == "碟形封头-Ri1000");
    let c_ri = rpt.components.iter().find(|c| c.name == "碟形封头-Ri1200");
    assert!(c_eq.is_some() && c_ri.is_some());
    if let (Some(eq), Some(ri)) = (c_eq, c_ri) {
        assert!(ri.formula_note.contains("p·Ri·M"));
        assert!(ri.calculated_thickness_mm > eq.calculated_thickness_mm * 1.20);
    }

    if let Some(base_mc) = doc
        .assemblies
        .first()
        .and_then(|ap| ap.main_chain.first())
        .cloned()
    {
        let mut fc_mc = base_mc;
        fc_mc.id = 990_003;
        fc_mc.name = "未校核平盖".to_string();
        fc_mc.material = "Q345R".to_string();
        fc_mc.density_kg_m3 = 7850.0;
        fc_mc.kind = MainComponentKind::FlatCover {
            outer_diameter_mm: 1050.0,
            thickness_mm: 30.0,
        };
        fc_mc.attachments.clear();
        if let Some(ap) = doc.assemblies.first_mut() {
            ap.main_chain.push(fc_mc);
        }
    }
    let rpt2 = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    assert!(!rpt2.unchecked_components.is_empty());
    assert!(!rpt2.all_passed);
}

#[test]
fn test_g10_component_design_cond_overrides_project_pressure_in_calc() {
    use pv_model::presets;
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    doc.meta.design_pressure_a_mpa = 0.4;
    doc.meta.design_temp_a_c = 100.0;
    doc.meta.corr_allow_a_mm = 1.0;

    let target_cyl = doc
        .assemblies
        .first()
        .and_then(|ap| {
            ap.main_chain
                .iter()
                .find(|mc| matches!(mc.kind, MainComponentKind::Cylinder { .. }))
        })
        .map(|mc| (mc.id, mc.name.clone()));
    assert!(target_cyl.is_some());
    let (cyl_id, cyl_name) = target_cyl.unwrap_or_default();

    let base_rpt = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let base_cyl = base_rpt
        .components
        .iter()
        .find(|c| c.name == cyl_name)
        .cloned();
    assert!(base_cyl.is_some());

    doc.set_design_cond(
        cyl_id,
        &pv_model::ComponentDesignCondition {
            override_enabled: true,
            design_internal_p_mpa: 2.2,
            design_internal_t_c: 200.0,
            inner_corr_mm: 3.0,
            long_weld_phi: 0.85,
            mill_tolerance_mm: 0.8,
            ..Default::default()
        },
    );
    doc.set_main_extra_meta(
        cyl_id,
        &pv_model::MainPartExtraMeta {
            cyl_trim_start_len_mm: Some(24.0),
            cyl_trim_start_thk_mm: Some(12.0),
            ..Default::default()
        },
    );

    let ovr_rpt = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let ovr_cyl = ovr_rpt.components.iter().find(|c| c.name == cyl_name);
    assert!(ovr_cyl.is_some());
    if let (Some(base), Some(ovr)) = (base_cyl, ovr_cyl) {
        assert!(ovr.calculated_thickness_mm > base.calculated_thickness_mm * 3.5);
        assert!(ovr.design_thickness_mm - ovr.calculated_thickness_mm >= 2.99);
        assert!((ovr.joint_efficiency - 0.85).abs() < 1e-6);
        assert!(ovr.formula_note.contains("单件工况覆写"));
        assert!(ovr.formula_note.contains("始端削边"));
    }
}

/// S02 回归：卧式双鞍座自动接入 NB/T 47042 Zick 校核与渲染；表外包角/三鞍座显式未校核阻断 all_passed。
#[test]
fn saddle_zick_report_integration_and_unchecked_blocking() {
    use pv_model::{
        AssemblyPoint, Attachment, MainComponent, MfgStatus, PartVisual, SaddleDetailSpec,
    };

    let build_horiz = |wrap_deg: f64, extra_third_saddle: bool| -> PvDocument {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.equipment_tag = "V-HORIZ-ZICK".to_string();
        doc.meta.equipment_name = "卧式储罐".to_string();
        doc.meta.design_pressure_a_mpa = 0.8;
        doc.meta.design_temp_a_c = 80.0;
        doc.meta.corr_allow_a_mm = 1.0;
        doc.meta.weld_joint_efficiency = 0.85;
        doc.assemblies.clear();
        let ap_id = doc.alloc_id();
        let h1 = doc.alloc_id();
        let cyl = doc.alloc_id();
        let h2 = doc.alloc_id();
        let s1 = doc.alloc_id();
        let s2 = doc.alloc_id();
        let mut atts = vec![
            Attachment {
                id: s1,
                name: "左鞍座-F".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Saddle {
                    axial_offset_mm: 800.0,
                    center_height_mm: 1300.0,
                    wrap_angle_deg: wrap_deg,
                    width_mm: 250.0,
                    spec: SaddleDetailSpec::default(),
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: s2,
                name: "右鞍座-S".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Saddle {
                    axial_offset_mm: 5200.0,
                    center_height_mm: 1300.0,
                    wrap_angle_deg: wrap_deg,
                    width_mm: 250.0,
                    spec: SaddleDetailSpec {
                        is_sliding: true,
                        ..SaddleDetailSpec::default()
                    },
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
            },
        ];
        if extra_third_saddle {
            let s3 = doc.alloc_id();
            atts.push(Attachment {
                id: s3,
                name: "中鞍座".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Saddle {
                    axial_offset_mm: 3000.0,
                    center_height_mm: 1300.0,
                    wrap_angle_deg: wrap_deg,
                    width_mm: 250.0,
                    spec: SaddleDetailSpec::default(),
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
            });
        }
        let head = |id, name: &str, flipped| MainComponent {
            id,
            name: name.to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EllipticalHead {
                inner_diameter_mm: 2000.0,
                thickness_mm: 14.0,
                blank_thickness_mm: 16.0,
                min_formed_thickness_mm: 12.0,
                straight_flange_mm: 40.0,
                flipped,
                standard: "GB/T 25198-2023".to_string(),
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        };
        doc.assemblies.push(AssemblyPoint {
            id: ap_id,
            name: "卧式主体".to_string(),
            orientation: Orientation::Horizontal,
            origin_mm: [0.0, 0.0, 0.0],
            custom_frame: None,
            main_chain: vec![
                head(h1, "左封头", true),
                MainComponent {
                    id: cyl,
                    name: "主筒体".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: 2000.0,
                        thickness_mm: 14.0,
                        length_mm: 6000.0,
                    },
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                    attachments: atts,
                },
                head(h2, "右封头", false),
            ],
        });
        doc
    };

    // 1) 标准 120° 双鞍座：产出 Zick 校核结果并渲染进 Markdown
    let doc_ok = build_horiz(120.0, false);
    let rep_ok = StrengthReportEngine::evaluate(&doc_ok, MediumHazardGroup::Group2General, false);
    assert!(rep_ok.saddle_zick.is_some());
    assert_eq!(
        rep_ok.saddle_zick.as_ref().and_then(|s| s.passed),
        Some(true)
    );
    assert!(rep_ok.all_passed, "合规双鞍座卧罐应整机通过");
    let md = StrengthReportEngine::to_markdown(&rep_ok);
    assert!(md.contains("卧式容器双鞍座 Zick 局部应力校核"));
    assert!(md.contains("NB/T 47042-2014"));

    // 2) 表外包角 130°：Zick 存在未校核分项 → 记入 unchecked_components 且 all_passed=false
    let doc_off = build_horiz(130.0, false);
    let rep_off = StrengthReportEngine::evaluate(&doc_off, MediumHazardGroup::Group2General, false);
    assert_eq!(rep_off.saddle_zick.as_ref().and_then(|s| s.passed), None);
    assert!(
        rep_off
            .unchecked_components
            .iter()
            .any(|u| u.contains("未校核"))
    );
    assert!(!rep_off.all_passed, "表外包角未校核鞍座不得放行 all_passed");

    // 3) 三鞍座超静定：显式标未校核且阻断 all_passed
    let doc_three = build_horiz(120.0, true);
    let rep_three =
        StrengthReportEngine::evaluate(&doc_three, MediumHazardGroup::Group2General, false);
    assert!(rep_three.saddle_zick.is_none());
    assert!(
        rep_three
            .unchecked_components
            .iter()
            .any(|u| u.contains("超静定"))
    );
    assert!(!rep_three.all_passed, "多鞍座未校核不得放行 all_passed");
}
