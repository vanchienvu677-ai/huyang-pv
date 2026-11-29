//! DesignSpec（L1）类型契约：结构默认值、来源标注、静态校验（含向导域）、版本兼容。
use pv_model::spec::{
    DesignSpec, EquipmentKind, HeadKind, HeadSpec, NozzleSpec, Provenance, ShellSpec, Sourced,
    SupportKind, SupportsSpec, parse_spec_json, validate_spec,
};

fn sourced<T: Clone>(v: T) -> Sourced<T> {
    Sourced {
        value: v,
        provenance: Provenance::UserGiven,
    }
}

/// 最小合法卧式容器规格（全部用户给定来源）
fn minimal_valid_spec() -> DesignSpec {
    DesignSpec {
        spec_version: 1,
        identity: Default::default(),
        kind: EquipmentKind::HorizontalVessel,
        conditions: pv_model::spec::DesignConditions {
            design_pressure_a_mpa: sourced(1.0),
            design_temp_a_c: sourced(120.0),
            corr_allow_a_mm: sourced(1.0),
            weld_joint_efficiency: sourced(0.85),
            ..Default::default()
        },
        shell: ShellSpec {
            di_mm: sourced(1600.0),
            straight_length_mm: sourced(4000.0),
            thickness_mm: sourced(14.0),
            material: sourced("Q345R".to_string()),
        },
        heads: vec![HeadSpec {
            kind: HeadKind::Elliptical,
            thickness_mm: sourced(16.0),
            material: sourced("Q345R".to_string()),
        }],
        nozzles: vec![NozzleSpec {
            name: "N1".to_string(),
            dn_mm: sourced(100.0),
            ..Default::default()
        }],
        supports: Some(SupportsSpec {
            kind: SupportKind::Saddle,
            count: 2,
            material: sourced("Q235B".to_string()),
        }),
        lining: None,
        template_ref: None,
        open_questions: Vec::new(),
    }
}

#[test]
fn valid_spec_passes_validation() {
    let issues = validate_spec(&minimal_valid_spec());
    assert!(issues.is_empty(), "最小合法规格不应有问题：{issues:?}");
}

/// 评审 A2：向导域越界必须在静态校验拦截（Di∈[300,12000]、L∈[500,40000]、δ∈[4,150]）
#[test]
fn wizard_domain_out_of_range_is_rejected() {
    let mut spec = minimal_valid_spec();
    spec.shell.di_mm = sourced(200.0); // < 300
    let issues = validate_spec(&spec);
    assert!(
        issues
            .iter()
            .any(|i| i.is_out_of_range() && i.field_path().contains("di_mm"))
    );

    let mut spec = minimal_valid_spec();
    spec.shell.straight_length_mm = sourced(100.0); // < 500
    assert!(validate_spec(&spec).iter().any(|i| i.is_out_of_range()));

    let mut spec = minimal_valid_spec();
    spec.shell.thickness_mm = sourced(200.0); // > 150
    assert!(validate_spec(&spec).iter().any(|i| i.is_out_of_range()));
}

/// 非向导型式（常压储罐走 AppendMainComponent）只查正值，不受向导域约束
#[test]
fn non_wizard_kind_only_requires_positive() {
    let mut spec = minimal_valid_spec();
    spec.kind = EquipmentKind::AtmosphericStorageTank;
    spec.shell.di_mm = sourced(9000.0);
    spec.shell.straight_length_mm = sourced(9600.0);
    spec.shell.thickness_mm = sourced(6.0);
    assert!(validate_spec(&spec).is_empty());
}

#[test]
fn tbd_value_must_be_listed_by_path() {
    let mut spec = minimal_valid_spec();
    spec.shell.thickness_mm = Sourced {
        value: 0.0,
        provenance: Provenance::Tbd,
    };
    let issues = validate_spec(&spec);
    assert!(
        issues
            .iter()
            .any(|i| i.field_path() == "shell.thickness_mm" && i.is_tbd_unlisted()),
        "TBD 值未列入 open_questions 必须按字段路径报问题：{issues:?}"
    );
    // 泛泛一句不指名字段的待澄清，不算罗列（硬规则：拿不到依据就 Tbd 并列入待澄清，严禁静默猜值）
    spec.open_questions.push("壁厚待用户提供".to_string());
    assert!(
        validate_spec(&spec).iter().any(|i| i.is_tbd_unlisted()),
        "未指明字段路径的待澄清不能满足硬规则"
    );
    spec.sync_open_questions();
    assert!(!validate_spec(&spec).iter().any(|i| i.is_tbd_unlisted()));
    assert!(
        spec.open_questions
            .iter()
            .any(|q| q.contains("shell.thickness_mm")),
        "同步后应逐项点名：{:?}",
        spec.open_questions
    );
}

/// 每个 Tbd 字段（含管口与设计条件）都被逐项点名——路径全集来自来源标注，新增字段不漏
#[test]
fn sync_lists_every_tbd_path_exactly() {
    let mut spec = minimal_valid_spec();
    spec.conditions.design_temp_a_c = Sourced {
        value: 0.0,
        provenance: Provenance::Tbd,
    };
    spec.nozzles[0].dn_mm = Sourced {
        value: 0.0,
        provenance: Provenance::Tbd,
    };
    spec.nozzles[0].pn_mpa = Some(Sourced {
        value: 1.0,
        provenance: Provenance::Tbd,
    });
    spec.open_questions
        .push("介质毒性分级待工艺确认".to_string());
    spec.sync_open_questions();
    let tbd = pv_model::spec::tbd_paths(&spec);
    let mut expected = vec![
        "conditions.design_temp_a_c",
        "nozzles.{N1}.dn_mm",
        "nozzles.{N1}.pn_mpa",
    ];
    expected.sort();
    assert_eq!(tbd, expected, "TBD 路径全集应恰为三处");
    for p in &tbd {
        assert!(
            spec.open_questions.iter().any(|q| q.contains(p)),
            "{p} 未被点名"
        );
    }
    // 人工补充的问题保留，不被派生问题挤掉
    assert!(spec.open_questions.iter().any(|q| q.contains("毒性分级")));
    assert!(validate_spec(&spec).iter().all(|i| !i.is_tbd_unlisted()));
}

#[test]
fn duplicate_nozzle_tags_rejected() {
    let mut spec = minimal_valid_spec();
    spec.nozzles.push(NozzleSpec {
        name: "N1".to_string(),
        ..Default::default()
    });
    assert!(validate_spec(&spec).iter().any(|i| i.is_duplicate_tag()));
}

/// 向导只支持 ≤2 个封头；0 个（两端开放）也放行（Builder 场景）
#[test]
fn heads_at_most_two() {
    let mut spec = minimal_valid_spec();
    for _ in 0..3 {
        spec.heads.push(HeadSpec {
            kind: HeadKind::Elliptical,
            thickness_mm: sourced(10.0),
            material: sourced("Q345R".to_string()),
        });
    }
    assert!(
        validate_spec(&spec)
            .iter()
            .any(|i| i.field_path() == "heads.len()")
    );
}

/// serde 兼容：JSON round-trip；未知字段容忍（serde 默认）；spec_version 高于当前拒绝
#[test]
fn json_round_trip_and_version_gate() {
    let spec = minimal_valid_spec();
    let json = serde_json::to_string(&spec).unwrap_or_default();
    assert!(parse_spec_json(&json).is_ok());
    let higher = json.replace("\"spec_version\":1", "\"spec_version\":99");
    let bad = parse_spec_json(&higher);
    assert!(
        bad.is_err(),
        "更高 spec_version 必须拒绝（文件较新请升级）: {bad:?}"
    );
}

/// 来源标注序列化保真（StandardLookup 带标准号+表号）
#[test]
fn provenance_survives_serialization() {
    let mut spec = minimal_valid_spec();
    spec.shell.thickness_mm = Sourced {
        value: 14.0,
        provenance: Provenance::StandardLookup {
            std_id: "GB/T 150.3-2024".to_string(),
            table: "式(3-1) 最小厚度".to_string(),
        },
    };
    let json = serde_json::to_string(&spec).unwrap_or_default();
    assert!(json.contains("GB/T 150.3-2024"), "来源标注必须随 JSON 落盘");
    let back: DesignSpec = serde_json::from_str(&json).unwrap_or_else(|_| minimal_valid_spec());
    assert!(matches!(
        back.shell.thickness_mm.provenance,
        Provenance::StandardLookup { .. }
    ));
}
