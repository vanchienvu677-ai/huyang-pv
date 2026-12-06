use super::*;
use pv_model::{LiningSpec, presets};

fn attach_test_ladder(doc: &mut PvDocument, start: f64, end: f64, cage: bool) -> u64 {
    let id = doc.next_node_id;
    let Some(main) = doc
        .assemblies
        .first_mut()
        .and_then(|assembly| assembly.main_chain.first_mut())
    else {
        return 0;
    };
    main.attachments.push(pv_model::Attachment {
        id,
        name: "测试直梯".to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::Ladder {
            start_elevation_mm: start,
            end_elevation_mm: end,
            angle_deg: 0.0,
            width_mm: 450.0,
            is_spiral: false,
            has_safety_cage: cage,
            has_fall_arrester: false,
            intermediate_platform_elevations_mm: Vec::new(),
            standard_code: String::new(),
        },
        visual: pv_model::PartVisual::default(),
        mfg: pv_model::MfgStatus::default(),
    });
    id
}

#[test]
fn straight_ladder_protection_follows_selected_standard_edition() {
    let mut legacy_doc = presets::preset_v1101_vertical_ptfe_tank();
    let legacy_id = attach_test_ladder(&mut legacy_doc, 0.0, 8_000.0, false);
    assert!(legacy_doc.set_component_standard(legacy_id, "GB 4053.1-2009"));
    assert!(
        DocumentValidator::validate(&legacy_doc)
            .iter()
            .any(|issue| issue.title.contains("2009") && issue.severity == IssueSeverity::Error)
    );

    let mut modern_doc = presets::preset_v1101_vertical_ptfe_tank();
    let modern_id = attach_test_ladder(&mut modern_doc, 0.0, 12_000.0, true);
    assert!(modern_doc.set_component_standard(modern_id, "GB 4053.1-2025"));
    let issues = DocumentValidator::validate(&modern_doc);
    assert!(issues.iter().any(|issue| issue.title.contains("坠落保护")));
    assert!(issues.iter().any(|issue| issue.title.contains("梯间平台")));

    let mut protected_doc = presets::preset_v1101_vertical_ptfe_tank();
    let protected_id = attach_test_ladder(&mut protected_doc, 0.0, 9_000.0, true);
    assert!(protected_doc.set_component_standard(protected_id, "GB 4053.1-2025"));
    assert!(
        !DocumentValidator::validate(&protected_doc)
            .iter()
            .any(|issue| issue.title.contains("坠落保护"))
    );

    let mut segmented_doc = presets::preset_v1101_vertical_ptfe_tank();
    let segmented_id = attach_test_ladder(&mut segmented_doc, 0.0, 24_000.0, false);
    assert!(segmented_doc.set_component_standard(segmented_id, "GB 4053.1-2025"));
    if let Some(attachment) = segmented_doc.find_attachment_mut(segmented_id)
        && let AttachmentKind::Ladder {
            has_fall_arrester,
            intermediate_platform_elevations_mm,
            ..
        } = &mut attachment.kind
    {
        *has_fall_arrester = true;
        *intermediate_platform_elevations_mm = vec![12_000.0];
    }
    assert!(
        !DocumentValidator::validate(&segmented_doc)
            .iter()
            .any(|issue| issue.title.contains("坠落保护") || issue.title.contains("梯间平台"))
    );
}

#[test]
fn glass_flake_vent_hole_and_overheat_are_blocked() {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    doc.lining = LiningSpec {
        kind: LiningKind::GlassFlake,
        thickness_mm: 2.5,
        spark_test_kv: 10.0,
        vent_hole: true,
        extend_bolts: false,
    };
    doc.meta.design_temp_a_c = 150.0; // 超出玻璃鳞片 120℃ 耐温上限

    let issues = DocumentValidator::validate(&doc);
    assert!(
        issues
            .iter()
            .any(|i| i.severity == IssueSeverity::Error && i.title.contains("通气孔"))
    );
    assert!(
        issues
            .iter()
            .any(|i| i.severity == IssueSeverity::Error && i.title.contains("温度"))
    );
}

#[test]
fn tg_flange_triggers_errata_warning() {
    let mut doc = presets::preset_3e_128_kettle_exchanger();
    if let Some(ap) = doc.assemblies.first_mut() {
        for mc in &mut ap.main_chain {
            if let MainComponentKind::EquipmentFlange { facing, .. } = &mut mc.kind {
                *facing = "TG".to_string();
            }
        }
    }
    let issues = DocumentValidator::validate(&doc);
    assert!(issues.iter().any(|i| i.title.contains("勘误")));
}

/// SEC-13 回归：补强圈外缘覆盖焊缝必须**放行**（仅告警注入三门禁），
/// 而相贯切孔边缘净距不足仍须阻断。
///
/// 构造依据（V1101 筒体 Di=1200, δ=12, L=2600，人孔 DN450/壁 12/带补强圈）：
/// * 相贯孔边半径 = (450+2×12+2)/2 = 238mm，门禁 = max(2×12, 2×12, 40) = 40mm
/// * 补强圈外缘半径 = max(237×1.48, 237+45) = 350.8mm
/// * 取 ao = 380mm：孔边净距 142mm ≥ 40mm（合规）；补强圈净距 29.2mm < 40mm（触发门禁 B）
#[test]
fn sec13_repad_weld_coverage_is_released_with_three_gates() {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    if let Some(ap) = doc.assemblies.first_mut() {
        for mc in &mut ap.main_chain {
            if let MainComponentKind::Cylinder { .. } = mc.kind {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle {
                        axial_offset_mm,
                        has_repad,
                        ..
                    } = &mut att.kind
                        && *has_repad
                    {
                        *axial_offset_mm = 380.0;
                    }
                }
            }
        }
    }

    let issues = DocumentValidator::validate(&doc);

    // 门禁 B：补强圈覆盖焊缝 —— 必须放行（不得为 Error/Fatal）且注入三项工艺门禁
    let repad_issue = issues
        .iter()
        .find(|i| i.title.contains("[SEC-13]") && i.title.contains("补强圈覆盖"));
    assert!(
        repad_issue.is_some(),
        "应触发 SEC-13 补强圈覆盖门禁，实际：{issues:?}"
    );
    if let Some(repad_issue) = repad_issue {
        assert_eq!(
            repad_issue.severity,
            IssueSeverity::Warning,
            "补强圈覆盖焊缝属合规结构，严禁升级为 Error/Fatal 阻断出图"
        );
        assert!(repad_issue.message.contains("GB/T 150.3"), "应引用规范依据");
        assert!(repad_issue.message.contains("修磨平齐"), "应含余高磨平门禁");
        assert!(repad_issue.message.contains("100%"), "应含 100% 探伤门禁");
        assert!(repad_issue.message.contains("M10x1"), "应含试漏螺孔门禁");
    }

    // 门禁 A：相贯孔边净距 142mm ≥ 40mm，不得再报 DRC-1 阻断
    assert!(
        !issues.iter().any(|i| i.title.contains("[DRC-1]")),
        "孔边净距合规时不应触发 DRC-1，实际：{:?}",
        issues.iter().map(|i| &i.title).collect::<Vec<_>>()
    );
}

/// SEC-13 回归：相贯切孔边缘净距不足仍必须阻断（分层判定不能把孔边也一起放行）。
#[test]
fn sec13_hole_edge_violation_still_blocks() {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    if let Some(ap) = doc.assemblies.first_mut() {
        for mc in &mut ap.main_chain {
            if let MainComponentKind::Cylinder { .. } = mc.kind {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle {
                        axial_offset_mm,
                        has_repad,
                        ..
                    } = &mut att.kind
                        && *has_repad
                    {
                        // 孔边净距 = 100 − 238 < 0，压过筒节环焊缝，必须绝对阻断
                        *axial_offset_mm = 100.0;
                    }
                }
            }
        }
    }

    let issues = DocumentValidator::validate(&doc);
    let drc1 = issues.iter().find(|i| i.title.contains("[DRC-1]"));
    assert!(drc1.is_some(), "应触发 DRC-1 阻断，实际：{issues:?}");
    if let Some(drc1) = drc1 {
        assert_eq!(
            drc1.severity,
            IssueSeverity::Error,
            "开孔直接压焊缝必须为 Error 级绝对阻断"
        );
    }
}

/// SEC-15 回归：动态包络模型接入后，外伸不足须报 DRC-3 且告警含实盘推导链。
#[test]
fn sec15_dynamic_drc3_reports_full_derivation_chain() {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    if let Some(ap) = doc.assemblies.first_mut() {
        for mc in &mut ap.main_chain {
            if let MainComponentKind::Cylinder { .. } = mc.kind {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle { projection_mm, .. } = &mut att.kind {
                        *projection_mm = 660.0; // 可用净空仅 2mm，远不足
                    }
                }
            }
        }
    }

    let issues = DocumentValidator::validate(&doc);
    let drc3: Vec<_> = issues
        .iter()
        .filter(|i| i.title.contains("[DRC-3]"))
        .collect();
    assert!(!drc3.is_empty(), "外伸不足应触发 DRC-3，实际：{:?}", issues);

    // 告警必须包含完整的动态推导链，而非旧式的固定常数
    let msg = &drc3[0].message;
    assert!(msg.contains("动态需求"), "应说明为动态需求：{msg}");
    assert!(msg.contains("控制项"), "应指出控制性约束：{msg}");
    assert!(msg.contains("穿入行程"), "应给出穿入行程：{msg}");
    assert!(msg.contains("回转包络"), "应给出工具包络：{msg}");
    assert!(
        !msg.contains("120") && !msg.contains("180"),
        "告警不得再出现旧固定常数 120/180：{msg}"
    );

    // 外伸恢复到充足值后应不再触发
    if let Some(ap) = doc.assemblies.first_mut() {
        for mc in &mut ap.main_chain {
            if let MainComponentKind::Cylinder { .. } = mc.kind {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle { projection_mm, .. } = &mut att.kind {
                        *projection_mm = 1400.0;
                    }
                }
            }
        }
    }
    let relaxed = DocumentValidator::validate(&doc);
    assert!(
        !relaxed.iter().any(|i| i.title.contains("[DRC-3]")),
        "外伸充足后不应再触发 DRC-3"
    );
}

#[test]
fn sec08_sec25_and_drc_rules_trigger_properly() {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    doc.meta.design_pressure_a_mpa = 2.5;
    if let Some(ap) = doc.assemblies.first_mut() {
        for mc in &mut ap.main_chain {
            if let MainComponentKind::EllipticalHead { thickness_mm, .. } = &mut mc.kind {
                *thickness_mm = 4.0; // 计入 C3 冲压减薄后必然小于计算厚度
            }
            if let MainComponentKind::Cylinder { thickness_mm, .. } = &mut mc.kind {
                *thickness_mm = 1.5; // 小于碳钢 C2=2.0mm
            }
        }
    }
    let issues = DocumentValidator::validate(&doc);
    assert!(issues.iter().any(|i| i.title.contains("[SEC-08]")));
    assert!(issues.iter().any(|i| i.title.contains("[SEC-25]")));
}

#[test]
fn spherical_dished_head_uses_gb150_formulas_without_false_positive() {
    use pv_model::{
        AssemblyPoint, LiningSpec, MainComponent, MfgStatus, PartVisual, ProjectMeta, WorkMode,
    };

    // 1. 半球形封头按 4[σ]^t φ - P 计算（计算厚度约椭圆封头一半），取适当壁厚不应误报 SEC-08
    let make_hemi_doc = |thk: f64| PvDocument {
        schema_version: 1,
        title: "HEMI.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            design_pressure_a_mpa: 4.0,
            design_temp_a_c: 100.0,
            corr_allow_a_mm: 2.0,
            weld_joint_efficiency: 1.0,
            ..ProjectMeta::default()
        },
        lining: LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: 2,
                name: "半球顶封头".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::SphericalDishedHead {
                    head_kind: SphericalHeadKind::Hemispherical,
                    inner_diameter_mm: 2000.0,
                    thickness_mm: thk,
                    crown_radius_mm: 1000.0,
                    knuckle_radius_mm: 0.0,
                    straight_flange_mm: 0.0,
                    flipped: false,
                    standard: "GB/T 25198-2023".to_string(),
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
                attachments: Vec::new(),
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
        standard_snapshot: None,
    };
    let ok_issues = DocumentValidator::validate(&make_hemi_doc(16.0));
    assert!(
        !ok_issues.iter().any(|i| i.title.contains("[SEC-08]")),
        "半球封头 16mm 应满足 4MPa 计算要求，不应误报 SEC-08：{ok_issues:?}"
    );
    let thin_issues = DocumentValidator::validate(&make_hemi_doc(8.0));
    assert!(
        thin_issues.iter().any(|i| i.title.contains("[SEC-08]")),
        "过薄半球封头 8mm 应准确触发 SEC-08"
    );

    // 2. 碟形封头几何参数异常时触发 SEC-25 / 比例告警
    let mut tori_doc = make_hemi_doc(18.0);
    if let Some(mc) = tori_doc.assemblies[0].main_chain.first_mut() {
        mc.kind = MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Torispherical,
            inner_diameter_mm: 2000.0,
            thickness_mm: 18.0,
            crown_radius_mm: 2200.0,
            knuckle_radius_mm: 80.0,
            straight_flange_mm: 40.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
        };
    }
    let ratio_issues = DocumentValidator::validate(&tori_doc);
    assert!(
        ratio_issues
            .iter()
            .any(|i| i.title.contains("碟形封头几何比例"))
    );

    if let Some(mc) = tori_doc.assemblies[0].main_chain.first_mut() {
        mc.kind = MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Torispherical,
            inner_diameter_mm: 2000.0,
            thickness_mm: 18.0,
            crown_radius_mm: 1800.0,
            knuckle_radius_mm: 0.0,
            straight_flange_mm: 40.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
        };
    }
    let invalid_issues = DocumentValidator::validate(&tori_doc);
    assert!(invalid_issues.iter().any(|i| i.title.contains("[SEC-25]")));
}

#[test]
fn head_and_cone_nozzles_trigger_sec25_and_drc3() {
    use pv_model::{
        AssemblyPoint, Attachment, LiningSpec, MainComponent, MfgStatus, PartVisual, ProjectMeta,
        WorkMode,
    };

    // 1. 默认 V-1101 预设顶/底封头管口不应误报 [DRC-3]
    let base_doc = presets::preset_v1101_vertical_ptfe_tank();
    let base_issues = DocumentValidator::validate(&base_doc);
    assert!(
        !base_issues.iter().any(|i| i.title.contains("[DRC-3]")),
        "默认 V-1101 不应触发封头 DRC-3：{base_issues:?}"
    );

    // 2. 缩短上封头 N1(进料) 外伸至 380mm 时必须触发 [DRC-3]，恢复至 580mm 后消除
    let mut short_head_noz = base_doc.clone();
    for mc in &mut short_head_noz.assemblies[0].main_chain {
        if let MainComponentKind::EllipticalHead { flipped: false, .. } = mc.kind {
            for att in &mut mc.attachments {
                if let AttachmentKind::Nozzle { projection_mm, .. } = &mut att.kind {
                    *projection_mm = 380.0;
                }
            }
        }
    }
    let drc_issues = DocumentValidator::validate(&short_head_noz);
    assert!(
        drc_issues
            .iter()
            .any(|i| i.title.contains("[DRC-3]") && i.component_tag.contains("N1")),
        "封头接管外伸过短应触发 DRC-3：{drc_issues:?}"
    );

    // 3. 锥壳接管 DN 超出局部内径应触发 [SEC-25]
    let cone_doc = PvDocument {
        schema_version: 1,
        title: "CONE-VAL.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: 2,
                name: "变径锥壳".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cone {
                    d1_mm: 1200.0,
                    d2_mm: 600.0,
                    thickness_mm: 12.0,
                    length_mm: 800.0,
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
                attachments: vec![Attachment {
                    id: 3,
                    name: "NC_OVERSIZE".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 700.0,
                        projection_mm: 700.0,
                        wall_thickness_mm: 8.0,
                        axial_offset_mm: 720.0,
                        angle_deg: 0.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                }],
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
        standard_snapshot: None,
    };
    let cone_issues = DocumentValidator::validate(&cone_doc);
    assert!(
        cone_issues
            .iter()
            .any(|i| i.title.contains("[SEC-25]") && i.component_tag.contains("NC_OVERSIZE")),
        "锥壳局部小端超径开孔应触发 SEC-25：{cone_issues:?}"
    );
}

/// GB/T 150.4 DRC-5：筒节纵焊缝排版必须在多筒节预置上给出合规推荐，
/// 且 Info 级告警应包含排版依据与方位角序列。
///
/// 单筒节设备无相邻对，正确行为是**不产生** DRC-5 记录——一并断言。
#[test]
fn drc5_seam_layout_recommendation_is_reported() {
    // 单筒节：不得呈报（无相邻对需要错开）
    let single = DocumentValidator::validate(&presets::preset_v1101_vertical_ptfe_tank());
    assert!(
        !single.iter().any(|i| i.title.contains("[DRC-5]")),
        "单筒节设备不应呈报纵焊缝排版"
    );

    // 多筒节：必须呈报且合规
    let multi = DocumentValidator::validate(&presets::preset_3e_128_kettle_exchanger());
    let seam: Vec<_> = multi
        .iter()
        .filter(|i| i.title.contains("[DRC-5]"))
        .collect();
    assert!(!seam.is_empty(), "多筒节设备应呈报纵焊缝排版");
    assert!(
        !seam.iter().any(|i| i.severity == IssueSeverity::Error),
        "自动排版不应失败"
    );
    let info = seam.iter().find(|i| i.severity == IssueSeverity::Info);
    assert!(info.is_some(), "应有 Info 级排版呈报");
    if let Some(info) = info {
        assert!(info.message.contains("GB/T 150.4"), "应引用规范");
        assert!(info.message.contains("方位角"), "应给出方位角序列");
        assert!(info.message.contains("均匀分布"), "5 筒节应走均匀分布策略");
    }
}

/// DRC-5：厚壁多筒节必须仍满足 3δ 主导的错开要求。
#[test]
fn drc5_thick_wall_multi_course_still_compliant() {
    use crate::seam_layout::{ShellCourseSeamInput, recommend_longitudinal_seam_layout};
    let courses: Vec<_> = (0..6)
        .map(|i| ShellCourseSeamInput {
            name: format!("筒体{}", i + 1),
            inner_diameter_mm: 900.0,
            thickness_mm: 40.0, // 3δ = 120mm 主导
            length_mm: 1800.0,
            seam_angle_deg: 0.0,
        })
        .collect();
    let rec = recommend_longitudinal_seam_layout(&courses);
    assert!(rec.all_compliant, "6 节 δ=40 应合规");
    for &gap in &rec.adjacent_stagger_mm {
        assert!(gap >= 120.0, "弧长 {gap} 应 ≥3δ=120mm");
    }
}

#[test]
fn drc_flg_paired_equipment_flange_checks_facing_pn_and_bolts() {
    use pv_model::{
        AssemblyPoint, LiningSpec, MainComponent, MfgStatus, PartVisual, ProjectMeta, WorkMode,
    };

    let make_flange = |id: u64, name: &str, facing: &str, pn: f64, bolts: u32| MainComponent {
        id,
        name: name.to_string(),
        material: "16MnII".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 800.0,
            outer_diameter_mm: 940.0,
            height_mm: 100.0,
            bolt_count: bolts,
            facing: facing.to_string(),
            pn_mpa: pn,
            flipped: false,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    let wrap = |chain: Vec<MainComponent>| PvDocument {
        schema_version: 1,
        title: "FLG-PAIR.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Horizontal,
            custom_frame: None,
            main_chain: chain,
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 20,
        standard_snapshot: None,
    };

    // 1. T 与 G 正确配对且同 PN/螺栓数 → 不报 [DRC-FLG]
    let ok_issues = DocumentValidator::validate(&wrap(vec![
        make_flange(2, "法兰A", "T", 1.6, 24),
        make_flange(3, "法兰B", "G", 1.6, 24),
    ]));
    assert!(
        !ok_issues.iter().any(|i| i.title.contains("[DRC-FLG]")),
        "T/G 正确配对不应触发 [DRC-FLG]：{ok_issues:?}"
    );

    // 2. RF 与 TG 混配 + 螺栓数不一致 → 必须触发两条 [DRC-FLG] Error
    let bad_issues = DocumentValidator::validate(&wrap(vec![
        make_flange(2, "法兰A", "RF", 1.6, 24),
        MainComponent {
            id: 3,
            name: "垫片1".to_string(),
            material: "缠绕垫".to_string(),
            density_kg_m3: 2500.0,
            kind: MainComponentKind::Gasket {
                inner_diameter_mm: 810.0,
                outer_diameter_mm: 860.0,
                thickness_mm: 4.5,
                radial_expand_mm: 0.0,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        },
        make_flange(4, "法兰B", "TG", 2.5, 28),
    ]));
    assert!(
        bad_issues
            .iter()
            .any(|i| i.severity == IssueSeverity::Error && i.title.contains("密封面不匹配")),
        "RF/TG 混配应报密封面不匹配 Error：{bad_issues:?}"
    );
    assert!(
        bad_issues
            .iter()
            .any(|i| i.severity == IssueSeverity::Error && i.title.contains("螺栓数量不一致")),
        "PN/螺栓数不一致应报 Error：{bad_issues:?}"
    );
}

#[test]
fn top_saddle_does_not_falsely_trigger_drc4_against_bottom_nozzle() {
    use pv_model::{
        AssemblyPoint, Attachment, LiningSpec, MainComponent, MfgStatus, PartVisual, ProjectMeta,
        SaddleDetailSpec, WorkMode,
    };
    let doc = PvDocument {
        schema_version: 1,
        title: "TOP-SADDLE-DRC4.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Horizontal,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: 2,
                name: "筒体1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cylinder {
                    inner_diameter_mm: 800.0,
                    thickness_mm: 10.0,
                    length_mm: 2000.0,
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
                attachments: vec![
                    Attachment {
                        id: 3,
                        name: "顶鞍座".to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Saddle {
                            axial_offset_mm: 500.0,
                            center_height_mm: 600.0,
                            wrap_angle_deg: 120.0,
                            width_mm: 150.0,
                            spec: SaddleDetailSpec {
                                angle_deg: 0.0,
                                ..Default::default()
                            },
                        },
                        visual: PartVisual::default(),
                        mfg: MfgStatus::default(),
                    },
                    Attachment {
                        id: 4,
                        name: "N_BOT".to_string(),
                        material: "20#".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 50.0,
                            projection_mm: 650.0,
                            wall_thickness_mm: 5.0,
                            axial_offset_mm: 500.0,
                            angle_deg: 180.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: MfgStatus::default(),
                    },
                ],
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
        standard_snapshot: None,
    };
    let issues = DocumentValidator::validate(&doc);
    assert!(
        !issues.iter().any(|i| i.title.contains("[DRC-4]")),
        "0° 顶部鞍座与 180° 底部接管不应误报 DRC-4：{issues:?}"
    );
}

#[test]
fn drc_mawp_blocks_underrated_flange_at_design_temp() {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    let baseline = DocumentValidator::validate(&doc);
    assert!(
        !baseline.iter().any(|i| i.title.contains("[DRC-MAWP]")),
        "默认 V-1101 法兰等级充足，不应误报 [DRC-MAWP]：{baseline:?}"
    );

    // 将设计压力提高至 2.2 MPa、设计温度 200℃，超过 PN16 法兰折减后 MAWP (~1.328 MPa)
    doc.meta.design_pressure_a_mpa = 2.2;
    doc.meta.design_temp_a_c = 200.0;
    let issues = DocumentValidator::validate(&doc);
    assert!(
        issues
            .iter()
            .any(|i| i.severity == IssueSeverity::Error && i.title.contains("[DRC-MAWP]")),
        "超压法兰必须触发 [DRC-MAWP] Error 门禁：{issues:?}"
    );
}

#[test]
fn sec08_head_unknown_material_or_over_temp_warns_without_fallback() {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    if let Some(ap) = doc.assemblies.first_mut()
        && let Some(head) = ap
            .main_chain
            .iter_mut()
            .find(|m| matches!(m.kind, MainComponentKind::EllipticalHead { .. }))
    {
        head.material = "UNKNOWN-HEAD-MAT".to_string();
    }
    let issues = DocumentValidator::validate(&doc);
    assert!(
        issues
            .iter()
            .any(|i| i.title.contains("[SEC-08]") && i.message.contains("禁止静默回退")),
        "未知封头材料必须触发 [SEC-08] 告警：{issues:?}"
    );

    let mut over_temp_doc = presets::preset_v1101_vertical_ptfe_tank();
    over_temp_doc.meta.design_temp_a_c = 450.0;
    let ot_issues = DocumentValidator::validate(&over_temp_doc);
    assert!(
        ot_issues.iter().any(|i| i.title.contains("[SEC-08]")),
        "Q345R 超过 400℃ 温限时必须触发 [SEC-08] 告警：{ot_issues:?}"
    );
}
