//! 确定性模板规划器契约：同义词/数值抽取/CSV 两区协议/TBD 语义/歧义报错。
use pv_ai::planner::{Planner, PlannerError, PlannerInput, TemplatePlanner};
use pv_engine::selfcheck::SelfcheckReport;
use pv_model::spec::{EquipmentKind, Provenance};
use pv_model::spec::{NozzleSpec, Sourced};

fn plan_nl(nl: &str) -> Result<pv_model::spec::DesignSpec, String> {
    TemplatePlanner
        .plan(&PlannerInput {
            nl: Some(nl.to_string()),
            csv: None,
            templates: Vec::new(),
        })
        .map_err(|e| format!("{e:?}"))
}

/// 型式同义词 + 关键工程数值抽取（全部 UserGiven 来源）
#[test]
fn nl_horizonal_vessel_with_numbers() -> Result<(), String> {
    let spec = plan_nl(
        "帮我建一台卧式储罐 V-201，内径1600，长4000，壁厚14，设计压力1.0MPa，设计温度120℃，材质Q345R，介质为水",
    )?;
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
    assert_eq!(
        plan_nl("U形管换热器 E-202")?.kind,
        EquipmentKind::UTubeHeatExchanger
    );
    assert_eq!(
        plan_nl("固定管板换热器")?.kind,
        EquipmentKind::FixedHeatExchanger
    );
    assert_eq!(
        plan_nl("立式容器 V-1102")?.kind,
        EquipmentKind::VerticalVessel
    );
    assert_eq!(
        plan_nl("常压储罐 T-301，内径9000")?.kind,
        EquipmentKind::AtmosphericStorageTank
    );
    assert_eq!(
        plan_nl("喷淋塔 T-101，常压")?.kind,
        EquipmentKind::SprayTower
    );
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
    assert_eq!(
        spec.nozzles[1].material.as_ref().map(|m| m.value.clone()),
        Some("20#".to_string())
    );
    Ok(())
}

/// 底模检索：给定模板摘要时按型式+Di 接近度继承参数（来源 TemplateInherited）
#[test]
fn template_inheritance_by_closeness() -> Result<(), String> {
    let templates = vec![
        pv_ai::planner::TemplateDigest {
            template_id: "tpl-v1101".to_string(),
            name: "立式罐A".to_string(),
            kind: EquipmentKind::VerticalVessel,
            di_mm: 1200.0,
            shell_length_mm: 3000.0,
            thickness_mm: 10.0,
            material: "Q345R".to_string(),
        },
        pv_ai::planner::TemplateDigest {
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
        matches!(
            spec.shell.thickness_mm.provenance,
            Provenance::TemplateInherited { .. }
        ),
        "壁厚应从底模继承: {:?}",
        spec.shell.thickness_mm.provenance
    );
    assert!((spec.shell.thickness_mm.value - 12.0).abs() < 1e-9);
    assert_eq!(spec.template_ref.as_deref(), Some("tpl-v1102"));
    Ok(())
}

/// refine 只做有依据的修正：①采纳 DRC 自己给出的外伸建议值；②负外伸改回引擎默认外伸。
/// 改动一律标 EngineeringDefault 待确认，其余 DRC 提示转为待澄清；无可修项返回 None 交回宿主。
#[test]
fn refine_adopts_only_drc_backed_fixes() -> Result<(), String> {
    let drc_issue =
        |severity, tag: &str, title: &str, message: &str| pv_calc::validation::ValidationIssue {
            severity,
            node_id: None,
            component_tag: tag.to_string(),
            title: title.to_string(),
            message: message.to_string(),
        };
    use pv_calc::validation::IssueSeverity as Sev;

    // ① 负外伸（Error）→ 引擎默认 150
    let mut spec =
        plan_nl("卧式容器 V-920，内径1600，长4000，壁厚14，设计压力1.0MPa，设计温度100℃")?;
    spec.nozzles.push(NozzleSpec {
        name: "N1".to_string(),
        dn_mm: Sourced::user(100.0),
        projection_mm: Some(Sourced::user(-50.0)),
        ..Default::default()
    });
    let report = SelfcheckReport {
        diffs: vec![],
        drc: vec![drc_issue(
            Sev::Error,
            "N1",
            "[SEC-25] 接管外伸长度为负",
            "接管外伸高度 -50.0mm 不允许为负值",
        )],
        invariant_failures: vec![],
        converged: false,
        tab_index: 0,
    };
    let refined = TemplatePlanner
        .refine(spec.clone(), &report)
        .ok_or("应给出修正")?;
    let n1 = refined
        .nozzles
        .iter()
        .find(|n| n.name == "N1")
        .ok_or("N1 应保留")?;
    assert!((n1.projection_mm.as_ref().map(|p| p.value).unwrap_or(0.0) - 150.0).abs() < 1e-9);

    // ② DRC 建议值（Warning）→ 采纳并标待确认；同批其余提示转待澄清
    let mut with_two = spec.clone();
    with_two.nozzles[0].projection_mm = Some(Sourced::user(150.0));
    with_two.nozzles.push(NozzleSpec {
        name: "N2".to_string(),
        dn_mm: Sourced::user(50.0),
        ..Default::default()
    });
    let report = SelfcheckReport {
        diffs: vec![],
        drc: vec![
            drc_issue(
                Sev::Warning,
                "N1",
                "[DRC] 接管操作净空",
                "可用净空 -684mm < 动态需求 125mm。建议外伸增至 ≥959mm",
            ),
            drc_issue(
                Sev::Warning,
                "N2",
                "[DRC] 接管操作净空",
                "可用净空 10mm < 动态需求 125mm。",
            ),
        ],
        invariant_failures: vec![],
        converged: true,
        tab_index: 0,
    };
    let refined = TemplatePlanner
        .refine(with_two, &report)
        .ok_or("应给出修正")?;
    let n1 = refined
        .nozzles
        .iter()
        .find(|n| n.name == "N1")
        .ok_or("N1 应保留")?;
    let proj = n1.projection_mm.as_ref().ok_or("N1 应有外伸")?;
    assert!(
        (proj.value - 959.0).abs() < 1e-9,
        "应采纳 DRC 建议值 959，实际 {}",
        proj.value
    );
    assert!(
        matches!(
            proj.provenance,
            Provenance::EngineeringDefault {
                needs_confirm: true
            }
        ),
        "采纳值须标工程默认待确认"
    );
    assert!(
        refined.open_questions.iter().any(|q| q.contains("N2")),
        "无建议值的 DRC 提示应转为待澄清：{:?}",
        refined.open_questions
    );

    // ③ 无可修项 → None
    let clean = SelfcheckReport {
        diffs: vec![],
        drc: vec![],
        invariant_failures: vec![],
        converged: true,
        tab_index: 0,
    };
    assert!(
        TemplatePlanner
            .refine(plan_nl("卧式容器 V-921")?, &clean)
            .is_none()
    );
    Ok(())
}

/// 假传输：记录请求、返回预置文本或预置错误（L4 不含任何网络代码）
#[derive(Default)]
struct FakeTransport {
    requests: std::cell::RefCell<Vec<RecordedRequest>>,
    response: String,
    error: Option<String>,
}

struct RecordedRequest {
    url: String,
    authorization: String,
    body: String,
}

impl pv_ai::planner::RemoteTransport for FakeTransport {
    fn post_json(&self, url: &str, authorization: &str, body: &str) -> Result<String, String> {
        self.requests.borrow_mut().push(RecordedRequest {
            url: url.to_string(),
            authorization: authorization.to_string(),
            body: body.to_string(),
        });
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        Ok(self.response.clone())
    }
}

/// BYOK 契约（假 key + 假传输，零真实调用）：凭证只进 Authorization 头、不进规格产物；
/// 提示词携带 Schema；远端文本按 DesignSpec 解析（容忍代码围栏）；配置校验与日志脱敏
#[test]
fn byok_contract_with_fake_key_and_fake_transport() -> Result<(), String> {
    use pv_ai::planner::{ByoRemotePlanner, ByokConfig};
    let fake_key = "sk-FAKE-not-a-real-key-0000";
    let config = ByokConfig {
        base_url: "https://example.invalid/v1".to_string(),
        api_key: fake_key.to_string(),
        model: "fake-model".to_string(),
    };
    config
        .validate()
        .map_err(|e| format!("合法配置不应报错: {e:?}"))?;
    assert!(!config.redacted().contains(fake_key), "脱敏输出不得含 key");
    for bad in [
        ByokConfig {
            base_url: "http://example.invalid/v1".into(),
            api_key: "k".into(),
            model: "m".into(),
        },
        ByokConfig {
            base_url: "https://example.invalid/v1".into(),
            api_key: String::new(),
            model: "m".into(),
        },
    ] {
        assert!(bad.validate().is_err(), "非 https 或空 key 必须拒绝");
    }

    // 远端返回的规格文本：用模板规划器的真实产物套上代码围栏，模拟模型输出
    let canned = plan_nl("卧式容器 V-901，内径1600，长4000，壁厚14，设计压力1.0MPa，设计温度100℃")?;
    let transport = FakeTransport {
        response: format!(
            "```json\n{}\n```",
            serde_json::to_string(&canned).unwrap_or_default()
        ),
        ..Default::default()
    };
    let input = PlannerInput {
        nl: Some(
            "卧式容器 V-901，内径1600，长4000，壁厚14，设计压力1.0MPa，设计温度100℃".to_string(),
        ),
        csv: None,
        templates: Vec::new(),
    };
    let spec = ByoRemotePlanner::new(config.clone(), &transport)
        .plan_remote(&input, r#"{"title":"DesignSpec"}"#)
        .map_err(|e| format!("假传输应成功: {e:?}"))?;
    assert_eq!(spec.kind, EquipmentKind::HorizontalVessel);
    assert!((spec.shell.di_mm.value - 1600.0).abs() < 1e-9);

    let sent = transport.requests.borrow();
    assert_eq!(sent.len(), 1, "恰一次请求");
    assert!(
        sent[0].url.starts_with("https://example.invalid/v1"),
        "URL {}",
        sent[0].url
    );
    assert_eq!(
        sent[0].authorization,
        format!("Bearer {fake_key}"),
        "凭证只应出现在 Authorization 头"
    );
    assert!(sent[0].body.contains("DesignSpec"), "提示词应携带 Schema");
    assert!(!sent[0].body.contains(fake_key), "凭证不得出现在提示词正文");
    assert!(
        !serde_json::to_string(&spec)
            .unwrap_or_default()
            .contains(fake_key),
        "凭证不得进入规格产物"
    );

    // 远端故障 → 结构化错误，且错误文本不带凭证
    let failing = FakeTransport {
        error: Some("503 upstream".to_string()),
        ..Default::default()
    };
    let err = ByoRemotePlanner::new(config, &failing)
        .plan_remote(&input, "{}")
        .err()
        .ok_or("远端故障应报错")?;
    assert!(
        matches!(err, PlannerError::Remote(_)),
        "应映射为 Remote：{err:?}"
    );
    assert!(!format!("{err:?}").contains(fake_key));
    Ok(())
}

/// 第2代隐含知识：NL 管口语义（方位→角度映射、人孔缺省 DN、补强标记）与两端封头解析。
/// 依据仍守红线：用户说的数值=UserGiven；方位/缺省 DN 等推导值=EngineeringDefault 待确认。
#[test]
fn nl_nozzle_and_head_semantics() -> Result<(), String> {
    let spec = plan_nl(
        "立式容器 V-401，内径1000，长3000，壁厚8，设计压力0.8MPa，设计温度100℃，两端标准椭圆封头，顶部DN100接管，底部DN50排净带补强",
    )?;
    assert_eq!(
        spec.nozzles.len(),
        2,
        "应解析出两条管口：{:?}",
        spec.nozzles
    );
    let top = spec
        .nozzles
        .iter()
        .find(|n| (n.dn_mm.value - 100.0).abs() < 1e-9)
        .ok_or("缺 DN100")?;
    assert!(
        (top.angle_deg.as_ref().map(|a| a.value).unwrap_or(-1.0) - 0.0).abs() < 1e-9,
        "顶部→0°"
    );
    assert!(!top.is_manhole);
    let bottom = spec
        .nozzles
        .iter()
        .find(|n| (n.dn_mm.value - 50.0).abs() < 1e-9)
        .ok_or("缺 DN50")?;
    assert!(
        (bottom.angle_deg.as_ref().map(|a| a.value).unwrap_or(-1.0) - 180.0).abs() < 1e-9,
        "底部→180°"
    );
    assert!(bottom.has_repad, "带补强应解析");
    assert_eq!(spec.nozzles[0].name, "N1");
    assert_eq!(spec.nozzles[1].name, "N2");
    assert_eq!(spec.heads.len(), 2, "两端椭圆封头→2封头");
    assert!(
        spec.heads
            .iter()
            .all(|h| h.kind == pv_model::spec::HeadKind::Elliptical)
    );
    // 推导值必须标待确认，不得冒充用户给定
    assert!(
        matches!(
            bottom.angle_deg.as_ref().map(|a| &a.provenance),
            Some(Provenance::EngineeringDefault { .. })
        ),
        "方位→角度是推导映射，应标 EngineeringDefault"
    );
    Ok(())
}

/// 人孔缺省 DN450 标待确认（HG/T 21516 常规规格，表原文未录前不作标准宣称）；位号用 M 序
#[test]
fn manhole_defaults_to_dn450_with_confirm() -> Result<(), String> {
    let spec = plan_nl(
        "卧式容器 V-402，内径1800，长5000，壁厚12，设计压力1.0MPa，设计温度100℃，顶部人孔，侧面DN80接管",
    )?;
    assert_eq!(spec.nozzles.len(), 2);
    let m = spec
        .nozzles
        .iter()
        .find(|n| n.is_manhole)
        .ok_or("人孔未识别")?;
    assert_eq!(m.name, "M1", "人孔位号应为 M 序");
    assert!((m.dn_mm.value - 450.0).abs() < 1e-9);
    assert!(
        matches!(
            m.dn_mm.provenance,
            Provenance::EngineeringDefault {
                needs_confirm: true
            }
        ),
        "缺省 DN450 须标待确认"
    );
    let n = spec
        .nozzles
        .iter()
        .find(|n| !n.is_manhole)
        .ok_or("接管未识别")?;
    assert_eq!(n.name, "N1");
    assert!((n.dn_mm.value - 80.0).abs() < 1e-9);
    assert!(
        matches!(
            n.angle_deg.as_ref().map(|a| &a.provenance),
            Some(Provenance::EngineeringDefault { .. })
        ),
        "侧面→90° 应标待确认"
    );
    Ok(())
}

/// 材料别名归一与 handbook 同口径（304→S30408），归一不改来源（用户说的仍是用户给的）
#[test]
fn material_alias_matches_handbook() -> Result<(), String> {
    let spec =
        plan_nl("立式容器 V-403，内径1200，长3200，壁厚10，设计压力1.6MPa，设计温度200℃，材质304")?;
    assert_eq!(spec.shell.material.value, "S30408");
    assert!(matches!(
        spec.shell.material.provenance,
        Provenance::UserGiven
    ));
    let l = plan_nl("卧式容器 V-405，内径1600，长4000，壁厚14，材质316L")?;
    assert_eq!(l.shell.material.value, "S31603");
    Ok(())
}

/// CSV 法兰选型列（第 10~12 列）解析为 NozzleFlangeSpec
#[test]
fn csv_parses_flange_columns() -> Result<(), String> {
    let csv = "型式 = 卧式容器\n位号 = V-404\n内径 = 1600\n直段长 = 4000\n壁厚 = 14\n设计压力 = 1.6\n设计温度 = 120\n\n位号,DN,外伸,壁厚,轴向,方位角,补强,PN,材料,法兰标准,型式,密封面\nN1,100,150,4,1200,0,0,1.6,20#,HG/T 20592-2009,PL,FF\n";
    let spec = TemplatePlanner
        .plan(&PlannerInput {
            nl: None,
            csv: Some(csv.to_string()),
            templates: Vec::new(),
        })
        .map_err(|e| format!("{e:?}"))?;
    let n1 = spec.nozzles.first().ok_or("缺管口")?;
    let fl = n1.flange.as_ref().ok_or("缺法兰选型")?;
    assert_eq!(fl.standard, "HG/T 20592-2009");
    assert_eq!(fl.flange_type, "PL");
    assert_eq!(fl.facing, "FF");
    Ok(())
}

/// 回归：筒长带 `L=` 前缀必须能解析（原实现只 trim 等号，遇字母 L 整段失败）
#[test]
fn nl_length_with_l_prefix() -> Result<(), String> {
    let spec = plan_nl("卧式储罐 V-301，筒体长 L=3000，内径 1600，壁厚 14")?;
    assert!(
        (spec.shell.straight_length_mm.value - 3000.0).abs() < 1e-9,
        "L=3000 应解析为 3000，实得 {}",
        spec.shell.straight_length_mm.value
    );
    Ok(())
}

/// 回归：单字关键词"高"不得把"高 20 英寸"这类无关小数字误当筒长
/// （PDF 导入 straight_length_mm=20 的根因）
#[test]
fn nl_single_char_keyword_ignores_non_length_number() -> Result<(), String> {
    let spec = plan_nl("卧式储罐高 20 英寸，筒体长 3000mm，内径 1600，壁厚 14")?;
    assert!(
        (spec.shell.straight_length_mm.value - 3000.0).abs() < 1e-9,
        "应取『筒体长 3000mm』而非『高 20』，实得 {}",
        spec.shell.straight_length_mm.value
    );
    Ok(())
}
