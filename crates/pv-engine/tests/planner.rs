//! 确定性模板规划器契约：同义词/数值抽取/CSV 两区协议/TBD 语义/歧义报错。
use pv_engine::planner::{Planner, PlannerInput, TemplatePlanner};
use pv_model::spec::{EquipmentKind, Provenance};

fn plan_nl(nl: &str) -> Result<pv_model::spec::DesignSpec, String> {
    TemplatePlanner.plan(&PlannerInput {
        nl: Some(nl.to_string()),
        csv: None,
        templates: Vec::new(),
    })
    .map_err(|e| format!("{e:?}"))
}

/// 型式同义词 + 关键工程数值抽取（全部 UserGiven 来源）
#[test]
fn nl_horizonal_vessel_with_numbers() -> Result<(), String> {
    let spec = plan_nl("帮我建一台卧式储罐 V-201，内径1600，长4000，壁厚14，设计压力1.0MPa，设计温度120℃，材质Q345R，介质为水")?;
    assert_eq!(spec.kind, EquipmentKind::HorizontalVessel);
    assert_eq!(spec.identity.equipment_tag, "V-201");
    assert!((spec.shell.di_mm.value - 1600.0).abs() < 1e-9);
    assert!((spec.shell.straight_length_mm.value - 4000.0).abs() < 1e-9);
    assert!((spec.shell.thickness_mm.value - 14.0).abs() < 1e-9);
    assert!((spec.conditions.design_pressure_a_mpa.value - 1.0).abs() < 1e-9);
    assert!((spec.conditions.design_temp_a_c.value - 120.0).abs() < 1e-9);
    assert_eq!(spec.shell.material.value, "Q345R");
    assert!(matches!(spec.shell.di_mm.provenance, Provenance::UserGiven));
    Ok(())
}

/// 型式词典覆盖：换热器两型/塔/立式/常压储罐/喷淋塔
#[test]
fn nl_kind_synonyms() -> Result<(), String> {
    assert_eq!(plan_nl("U形管换热器 E-202")?.kind, EquipmentKind::UTubeHeatExchanger);
    assert_eq!(plan_nl("固定管板换热器")?.kind, EquipmentKind::FixedHeatExchanger);
    assert_eq!(plan_nl("立式容器 V-1102")?.kind, EquipmentKind::VerticalVessel);
    assert_eq!(plan_nl("常压储罐 T-301，内径9000")?.kind, EquipmentKind::AtmosphericStorageTank);
    assert_eq!(plan_nl("喷淋塔 T-101，常压")?.kind, EquipmentKind::SprayTower);
    Ok(())
}

/// 缺信息：数值落 TBD 并列入 open_questions，严禁猜值；经验默认标注待确认
#[test]
fn missing_values_become_tbd_with_open_questions() -> Result<(), String> {
    let spec = plan_nl("卧式容器 V-202")?;
    assert!(matches!(spec.shell.di_mm.provenance, Provenance::Tbd));
    assert!(
        !spec.open_questions.is_empty(),
        "TBD 必须列入待澄清：{spec:?}"
    );
    // 但可以给经验默认厚度（标注 EngineeringDefault 待确认）
    assert!(matches!(
        spec.shell.thickness_mm.provenance,
        Provenance::EngineeringDefault { .. }
    ));
    Ok(())
}

/// 无从判断型式：报 Ambiguous/NoKind 错误，不静默默认
#[test]
fn unknown_kind_is_error() {
    let err = plan_nl("随便建个东西");
    assert!(err.is_err(), "无法判断型式必须报错: {err:?}");
}

/// CSV 两区协议：键值头 + 管口表
#[test]
fn csv_two_zone_parsing() -> Result<(), String> {
    let csv = "# 设计数据表（合成）
型式 = 卧式容器
位号 = V-203
内径 = 2000
直段长 = 5000
壁厚 = 16
设计压力 = 1.6
设计温度 = 150
材料 = Q345R

位号,DN,外伸,壁厚,轴向,方位角,补强,PN,材料
N1,150,200,4.5,1000,0,1,1.6,20#
N2,80,150,4,3500,180,0,1.6,20#
";
    let spec = TemplatePlanner
        .plan(&PlannerInput {
            nl: None,
            csv: Some(csv.to_string()),
            templates: Vec::new(),
        })
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(spec.kind, EquipmentKind::HorizontalVessel);
    assert!((spec.shell.di_mm.value - 2000.0).abs() < 1e-9);
    assert_eq!(spec.nozzles.len(), 2);
    assert!((spec.nozzles[0].dn_mm.value - 150.0).abs() < 1e-9);
    assert!(spec.nozzles[0].has_repad);
    assert_eq!(spec.nozzles[1].material.as_ref().map(|m| m.value.clone()), Some("20#".to_string()));
    Ok(())
}

/// 底模检索：给定模板摘要时按型式+Di 接近度继承参数（来源 TemplateInherited）
#[test]
fn template_inheritance_by_closeness() -> Result<(), String> {
    let templates = vec![
        pv_engine::planner::TemplateDigest {
            template_id: "tpl-v1101".to_string(),
            name: "立式罐A".to_string(),
            kind: EquipmentKind::VerticalVessel,
            di_mm: 1200.0,
            shell_length_mm: 3000.0,
            thickness_mm: 10.0,
            material: "Q345R".to_string(),
        },
        pv_engine::planner::TemplateDigest {
            template_id: "tpl-v1102".to_string(),
            name: "立式罐B".to_string(),
            kind: EquipmentKind::VerticalVessel,
            di_mm: 1400.0,
            shell_length_mm: 3200.0,
            thickness_mm: 12.0,
            material: "Q345R".to_string(),
        },
    ];
    let spec = TemplatePlanner
        .plan(&PlannerInput {
            nl: Some("立式容器 V-905，内径1400".to_string()),
            csv: None,
            templates,
        })
        .map_err(|e| format!("{e:?}"))?;
    // 用户给了 Di=1400 → UserGiven；未给的壁厚从最接近底模(1400)继承
    assert!((spec.shell.di_mm.value - 1400.0).abs() < 1e-9);
    assert!(
        matches!(spec.shell.thickness_mm.provenance, Provenance::TemplateInherited { .. }),
        "壁厚应从底模继承: {:?}",
        spec.shell.thickness_mm.provenance
    );
    assert!((spec.shell.thickness_mm.value - 12.0).abs() < 1e-9);
    assert_eq!(spec.template_ref.as_deref(), Some("tpl-v1102"));
    Ok(())
}

/// refine：模板规划器对结构化差异报告无自动修正能力（返回 None 交回宿主）
#[test]
fn refine_returns_none_for_template_planner() {
    let report = pv_engine::selfcheck::SelfcheckReport {
        diffs: Vec::new(),
        drc_issues: Vec::new(),
        invariant_failures: Vec::new(),
        converged: true,
        tab_index: 0,
    };
    let spec = plan_nl("卧式容器 V-206").unwrap_or_default();
    assert!(TemplatePlanner.refine(spec, &report).is_none());
}
