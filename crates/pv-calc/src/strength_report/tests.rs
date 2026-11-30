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

        let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
        assert!(html.contains("@page"));
        assert!(html.contains("编制 / 设计"));
        assert!(html.contains("TSG 21-2016 《固定式压力容器安全技术监察规程》"));
        // P1-S5：强度计算书 HTML 必须携带 CSP meta（禁外链资源，仅放行内联脚本/样式）
        assert!(
            html.contains(r#"<meta http-equiv="Content-Security-Policy""#),
            "强度计算书 HTML 缺少 CSP meta"
        );
    }
}

/// P1-S5：设备名称等用户可控内容注入载荷后，计算书 HTML 必须转义。
#[test]
fn strength_report_escapes_user_controlled_equipment_name() {
    let mut doc = presets::preset_3e_128_kettle_exchanger();
    doc.meta.equipment_name = r#"<script>alert('r')</script>"#.to_string();
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, true);
    let html = StrengthReportEngine::to_printable_html(&rep, "示例设计单位");
    assert!(!html.contains("<script>alert"), "设备名载荷未被转义");
    assert!(html.contains("&lt;script&gt;"), "设备名应转义为 HTML 实体");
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
        let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
        assert!(html.contains("六、外/内压加强圈截面惯性矩实有值"));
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
    let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
    assert!(html.contains("地脚螺栓座校核"));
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
    let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
    assert!(html.contains("NB/T 47041-2014"));
    assert!(html.contains("混凝土基础承压"));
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

    let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
    assert!(
        html.contains("未纳入本计算书强度校核"),
        "HTML 正文必须披露未校核清单"
    );
    assert!(html.contains("管板"), "HTML 清单必须点名管板");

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

/// 审核回归：常压 + 大开孔 + 未校核元件时 HTML 徽章不得吞掉未校核元件提示
#[test]
fn atmospheric_oversized_nozzle_still_discloses_unchecked_parts_in_html() {
    let mut doc = presets::preset_3e_128_kettle_exchanger();
    doc.meta.design_pressure_a_mpa = 0.0;
    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            if let MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                ..
            } = &mut mc.kind
            {
                *thickness_mm = 30.0;
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle { dn_mm, .. } = &mut att.kind {
                        *dn_mm = (*inner_diameter_mm * 0.7).max(900.0);
                    }
                }
            }
        }
    }
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    assert!(rep.all_passed, "常压加厚壳体主件应合格");
    assert!(!rep.unchecked_components.is_empty(), "应存在管板等未校核件");
    assert!(
        rep.nozzle_checks.iter().any(|n| !n.passed),
        "应包含常压大开孔未通过项"
    );
    let html = StrengthReportEngine::to_printable_html(&rep, &doc.meta.company_name);
    assert!(
        html.contains("含大开孔待复核") && html.contains("个受压元件未校核"),
        "HTML 徽章必须同时披露大开孔与未校核元件数量"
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

/// 审核 P1-S5 回归：计算书 HTML 对设备名 / 介质名 / 公司名注入必须转义，
/// 不得产生可执行脚本
#[test]
fn printable_html_escapes_script_injection_in_user_fields() {
    let mut doc = presets::preset_3e_128_kettle_exchanger();
    doc.meta.equipment_name = "<script>alert(1)</script>".to_string();
    doc.meta.medium = "<img src=x onerror=alert(2)>".to_string();
    let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    let html = StrengthReportEngine::to_printable_html(&rep, "<script>co</script>");
    assert!(!html.contains("<script>alert"), "设备名注入未转义");
    assert!(!html.contains("<img src=x"), "介质名注入未转义");
    assert!(!html.contains("<script>co"), "公司名注入未转义");
    // 注入内容应以转义文本在场（证明是「被转义」而不是「字段未渲染」）
    assert!(
        html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "设备名应以 HTML 转义文本出现在计算书中"
    );
}
