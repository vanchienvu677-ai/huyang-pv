//! 规格构建器（L4）：DesignSpec → BuildPlan → 引擎执行 → 反提 diff=∅ 的 round-trip 契约。
use pv_engine::spec_builder::{BuildStep, plan_spec, run_plan};
use pv_model::spec::{
    self, DesignSpec, EquipmentKind, HeadKind, HeadSpec, NozzleSpec, Provenance, ShellSpec,
    Sourced, SupportKind, SupportsSpec, diff_specs, extract_spec,
};

fn u<T>(v: T) -> Sourced<T> {
    Sourced {
        value: v,
        provenance: Provenance::UserGiven,
    }
}

/// 全字段填满的规格（无 None 可选字段——round-trip 要求 planner 产出完整规格）
fn full_spec(kind: EquipmentKind) -> DesignSpec {
    let (di, len, thk) = match kind {
        EquipmentKind::AtmosphericStorageTank => (9000.0, 9600.0, 6.0),
        EquipmentKind::SprayTower => (2400.0, 12000.0, 8.0),
        _ => (1600.0, 4000.0, 14.0),
    };
    DesignSpec {
        spec_version: 1,
        identity: spec::EquipmentIdentity {
            equipment_tag: "V-901".to_string(),
            equipment_name: "测试容器".to_string(),
            client: "合成测试".to_string(),
            company_name: None,
            design_code: None,
        },
        kind,
        conditions: spec::DesignConditions {
            design_pressure_a_mpa: u(1.0),
            design_pressure_b_mpa: Some(u(1.0)),
            design_temp_a_c: u(120.0),
            design_temp_b_c: Some(u(120.0)),
            corr_allow_a_mm: u(1.0),
            corr_allow_b_mm: Some(u(1.0)),
            medium: "水".to_string(),
            fluid_density_kg_m3: Some(u(1000.0)),
            weld_joint_efficiency: u(0.85),
            design_life_years: Some(10),
        },
        shell: ShellSpec {
            di_mm: u(di),
            straight_length_mm: u(len),
            thickness_mm: u(thk),
            material: u("Q345R".to_string()),
        },
        heads: if kind.uses_wizard() {
            // 向导型式断言双封头（两端等厚），验证 AlignHeadThickness 对齐能力
            vec![
                HeadSpec {
                    kind: HeadKind::Elliptical,
                    thickness_mm: u(thk + 2.0),
                    material: u("Q345R".to_string()),
                },
                HeadSpec {
                    kind: HeadKind::Elliptical,
                    thickness_mm: u(thk + 2.0),
                    material: u("Q345R".to_string()),
                },
            ]
        } else {
            vec![HeadSpec {
                kind: HeadKind::Elliptical,
                thickness_mm: u(thk + 2.0),
                material: u("Q345R".to_string()),
            }]
        },
        nozzles: vec![
            NozzleSpec {
                name: "N1".to_string(),
                dn_mm: u(100.0),
                projection_mm: Some(u(150.0)),
                wall_thickness_mm: Some(u(4.0)),
                axial_offset_mm: Some(u(len * 0.3)),
                angle_deg: Some(u(0.0)),
                has_repad: false,
                pn_mpa: Some(u(1.0)),
                is_manhole: false,
                material: Some(u("20#".to_string())),
                flange: None,
            },
            NozzleSpec {
                name: "N2".to_string(),
                dn_mm: u(50.0),
                projection_mm: Some(u(120.0)),
                wall_thickness_mm: Some(u(3.5)),
                axial_offset_mm: Some(u(len * 0.7)),
                angle_deg: Some(u(180.0)),
                has_repad: false,
                pn_mpa: Some(u(1.0)),
                is_manhole: false,
                material: Some(u("20#".to_string())),
                flange: None,
            },
        ],
        supports: match kind {
            EquipmentKind::HorizontalVessel | EquipmentKind::FixedHeatExchanger
            | EquipmentKind::UTubeHeatExchanger => Some(SupportsSpec {
                kind: SupportKind::Saddle,
                count: 2,
                material: u("Q235B".to_string()),
            }),
            EquipmentKind::VerticalVessel => Some(SupportsSpec {
                kind: SupportKind::SupportLug,
                count: 4,
                material: u("Q235B".to_string()),
            }),
            _ => None,
        },
        lining: None,
        template_ref: None,
        open_questions: Vec::new(),
    }
}

/// 5 种向导型式 + 2 种非向导型式：构建后反提，规格断言的字段必须零差异
#[test]
fn all_seven_kinds_round_trip_clean() -> Result<(), String> {
    let kinds = [
        EquipmentKind::VerticalVessel,
        EquipmentKind::HorizontalVessel,
        EquipmentKind::Tower,
        EquipmentKind::FixedHeatExchanger,
        EquipmentKind::UTubeHeatExchanger,
        EquipmentKind::AtmosphericStorageTank,
        EquipmentKind::SprayTower,
    ];
    for kind in kinds {
        let spec = full_spec(kind);
        let plan =
            plan_spec(&spec).map_err(|e| format!("{kind:?} 计划失败: {e:?}"))?;
        let mut engine = pv_engine::PvEngine::new();
        let before_tabs = engine.tabs.len();
        let (tab_idx, _receipts) =
            run_plan(&mut engine, &plan, &spec).map_err(|e| format!("{kind:?} 构建失败: {e:?}"))?;
        if engine.tabs.len() != before_tabs + 1 {
            return Err(format!("{kind:?} 应新建一个标签页"));
        }
        let doc = engine.tabs[tab_idx].doc.clone();
        let actual = extract_spec(&doc, Some(kind))
            .map_err(|e| format!("{kind:?} 反提失败: {e:?}"))?;
        let diffs = diff_specs(&spec, &actual);
        if !diffs.is_empty() {
            return Err(format!("{kind:?} round-trip 差异: {diffs:?}"));
        }
    }
    Ok(())
}

/// 向导域越界在计划期拒绝（Di<300）
#[test]
fn plan_rejects_out_of_wizard_domain() {
    let mut spec = full_spec(EquipmentKind::HorizontalVessel);
    spec.shell.di_mm = u(200.0);
    assert!(plan_spec(&spec).is_err());
}

/// 失败清理：手工构造"空文档后定位圆筒"的必败计划，标签页必须被关闭回收
#[test]
fn failure_closes_created_tab() {
    let mut engine = pv_engine::PvEngine::new();
    let before = engine.tabs.len();
    let plan = vec![BuildStep::Dispatch(Box::new(pv_engine::EngineCommand::NewEmptyDocument)), BuildStep::LocateCylinderShell];
    let spec = full_spec(EquipmentKind::VerticalVessel);
    let result = run_plan(&mut engine, &plan, &spec);
    assert!(result.is_err(), "空文档无圆筒，定位必须失败");
    assert_eq!(engine.tabs.len(), before, "失败后新建标签页必须被关闭");
}

/// meta 合并保真：换热器 spec 未给 design_code 时，向导写入的 GB/T 151 组合规范串不得被覆盖
#[test]
fn meta_merge_preserves_wizard_design_code() -> Result<(), String> {
    let spec = full_spec(EquipmentKind::FixedHeatExchanger);
    let plan = plan_spec(&spec).map_err(|e| format!("计划失败: {e:?}"))?;
    let mut engine = pv_engine::PvEngine::new();
    let (tab_idx, _) =
        run_plan(&mut engine, &plan, &spec).map_err(|e| format!("构建失败: {e:?}"))?;
    let doc = engine.tabs[tab_idx].doc.clone();
    assert!(
        doc.meta.design_code.contains("GB/T 151"),
        "向导规范串被覆盖：{}",
        doc.meta.design_code
    );
    assert_eq!(doc.meta.equipment_tag, "V-901");
    assert!((doc.meta.design_pressure_a_mpa - 1.0).abs() < 1e-9);
    Ok(())
}
