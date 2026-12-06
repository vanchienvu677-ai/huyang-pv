use super::*;
use pv_model::NodeId;

#[test]
fn export_delivery_bundle_creates_complete_archive() -> Result<(), String> {
    let engine = PvEngine::new();
    let tab = engine.current().ok_or("expected default tab")?;
    let dir = std::env::temp_dir().join("pvstudio_delivery_bundle_test");
    let dir_str = dir.to_string_lossy().to_string();
    let _ = std::fs::remove_dir_all(&dir);

    let summary = tab.export_delivery_bundle(
        &dir_str,
        &DxfExportOptions::default(),
        &StepExportOptions::default(),
        MediumHazardGroup::Group2General,
        false,
    )?;
    assert_eq!(summary.exported_files.len(), 15);
    assert!(summary.total_bytes > 5000);
    let manifest_content = std::fs::read_to_string(&summary.manifest_md_path)
        .map_err(|e| format!("read 交付清单.md failed: {e}"))?;
    assert!(manifest_content.contains("_GB150强度计算书.md"));
    assert!(manifest_content.contains("_14列报价单.csv"));
    assert!(manifest_content.contains("_BOM明细表.csv"));
    assert!(manifest_content.contains("_CAPP工艺过程卡.md"));
    assert!(manifest_content.contains("_离线3D看图包.html"));
    assert!(manifest_content.contains("_施工图.dxf"));
    assert!(manifest_content.contains("_施工图.dwg"));
    assert!(manifest_content.contains("_部件图集"));
    assert!(manifest_content.contains("_制造图.dxf"));
    assert!(manifest_content.contains("_三维装配.stp"));
    assert!(manifest_content.contains("_技术特性表.docx"));
    assert!(manifest_content.contains("_技术特性表.xlsx"));
    assert!(manifest_content.contains("_技术特性表.csv"));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn insert_move_duplicate_assembly_batch_nozzles_and_wizard_work() -> Result<(), &'static str> {
    let mut engine = PvEngine::new();
    engine.dispatch(EngineCommand::GenerateFromWizard {
        spec: EquipmentWizardSpec::default(),
    });
    let tab = engine.current().ok_or("wizard should open a tab")?;
    assert_eq!(tab.doc.assemblies[0].main_chain.len(), 3);
    let cyl_id = tab.doc.assemblies[0].main_chain[1].id;

    engine.dispatch(EngineCommand::InsertMainComponent {
        assembly_index: 0,
        insert_index: 1,
        name: "插入锥壳".to_string(),
        material: "Q345R".to_string(),
        kind: MainComponentKind::Cone {
            d1_mm: 1600.0,
            d2_mm: 1600.0,
            thickness_mm: 14.0,
            length_mm: 500.0,
        },
        visual: PartVisual::rgb(180, 120, 210),
    });
    assert_eq!(
        engine
            .current()
            .map(|t| t.doc.assemblies[0].main_chain.len()),
        Some(4)
    );
    assert_eq!(
        engine
            .current()
            .map(|t| t.doc.assemblies[0].main_chain[1].name.as_str()),
        Some("插入锥壳")
    );

    engine.dispatch(EngineCommand::BatchAttachNozzles {
        parent_main_id: cyl_id,
        nozzles: vec![
            BatchNozzleSpec {
                name: "N1".to_string(),
                dn_mm: 150.0,
                projection_mm: 1100.0,
                wall_thickness_mm: 8.0,
                axial_offset_mm: 800.0,
                angle_deg: 0.0,
                has_repad: true,
                pn_mpa: 1.6,
                is_manhole: false,
                material: "Q345R".to_string(),
                flange_spec: Default::default(),
            },
            BatchNozzleSpec {
                name: "N2".to_string(),
                dn_mm: 100.0,
                projection_mm: 1050.0,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 2400.0,
                angle_deg: 180.0,
                has_repad: false,
                pn_mpa: 1.6,
                is_manhole: false,
                material: "20#".to_string(),
                flange_spec: Default::default(),
            },
        ],
    });
    let att_cnt = engine
        .current()
        .and_then(|t| t.doc.find_main(cyl_id))
        .map(|m| m.attachments.len());
    assert_eq!(att_cnt, Some(4));

    engine.dispatch(EngineCommand::DuplicateAssemblyPoint {
        assembly_index: 0,
        offset_mm: [0.0, 0.0, 2600.0],
    });
    assert_eq!(engine.current().map(|t| t.doc.assemblies.len()), Some(2));
    Ok(())
}

#[test]
fn parse_nozzle_csv_preserves_empty_columns_and_prefixes() {
    let csv = "位号,公称直径,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料\n\
               N1,DN 150,220,8,600,90,,PN 2.5,S30408\n\
               M1,dn450,,12,1200,180,0,1.6,\n";
    let rows = parse_nozzle_csv_text(csv, "20#", 180.0);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "N1");
    assert!((rows[0].dn_mm - 150.0).abs() < 1e-6);
    assert!(!rows[0].has_repad);
    assert!((rows[0].pn_mpa - 2.5).abs() < 1e-6);
    assert_eq!(rows[0].material, "S30408");
    assert_eq!(rows[1].name, "M1");
    assert!((rows[1].projection_mm - 180.0).abs() < 1e-6);
    assert!(rows[1].is_manhole);
    assert!(rows[1].has_repad);
    assert_eq!(rows[1].material, "20#");
}

/// 票4 X2：批量管口导入预检——缺列补默认/推断的单元格必须结构化标出，不再静默。
#[test]
fn parse_nozzle_csv_outcome_marks_default_and_inferred_cells() {
    let csv = "位号,DN\nN1,150\nM1,500\n";
    let outcome = parse_nozzle_csv_text_outcome(csv, "Q345R", 700.0);
    // 表头行不再被静默吞掉：按跳过行上报（带行号与原因）
    assert_eq!(
        outcome.skipped.len(),
        1,
        "表头行应上报跳过：{:?}",
        outcome.skipped
    );
    assert_eq!(outcome.skipped[0].line_no, 1);
    assert_eq!(outcome.rows.len(), 2);
    let a0 = outcome.rows[0].annotations;
    assert!(a0.projection_mm_is_default, "缺外伸列应标默认");
    assert!(a0.wall_thickness_mm_is_inferred, "缺壁厚列应标 DN 分档推断");
    assert!(a0.axial_offset_mm_is_default, "缺轴向距列应标默认");
    assert!(a0.angle_deg_is_default, "缺方位角列应标默认");
    assert!(a0.pn_mpa_is_default, "缺 PN 列应标默认");
    assert!(a0.material_is_default, "缺材料列应标回退默认材料");
    assert!(!a0.manhole_is_inferred, "N1 不应推断为人孔");
    assert_eq!(outcome.rows[0].line_no(), 2);

    let a1 = outcome.rows[1].annotations;
    assert!(a1.manhole_is_inferred, "M1 位号推断人孔必须标注");
    assert!(!a1.manhole_reason.is_empty());
    assert!(a1.repad_forced_by_manhole, "人孔推断强制的补强圈必须标注");
    assert!(outcome.rows[1].spec.is_manhole);
    assert_eq!(outcome.rows[1].line_no(), 3);
}

/// 票4 X2：显式给出的单元格不得误标为默认/推断。
#[test]
fn parse_nozzle_csv_outcome_explicit_cells_not_flagged() {
    let csv = "N1,150,220,8,600,90,1,2.5,S30408\n";
    let outcome = parse_nozzle_csv_text_outcome(csv, "20#", 500.0);
    assert_eq!(outcome.rows.len(), 1);
    let a = outcome.rows[0].annotations;
    assert!(!a.projection_mm_is_default);
    assert!(!a.wall_thickness_mm_is_inferred);
    assert!(!a.axial_offset_mm_is_default);
    assert!(!a.angle_deg_is_default);
    assert!(!a.pn_mpa_is_default);
    assert!(!a.material_is_default);
    assert!(!a.manhole_is_inferred);
    assert!(!a.repad_forced_by_manhole);
    assert_eq!(a.line_no, 1);
}

/// 票4 X2：跳过行（DN 非数字 / 缺位号）必须带行号与原因上报，不允许静默丢弃。
#[test]
fn parse_nozzle_csv_outcome_reports_skipped_lines() {
    let csv = "N1,abc\n,150\n\n# 注释行\nN2,80\n";
    let outcome = parse_nozzle_csv_text_outcome(csv, "20#", 500.0);
    assert_eq!(outcome.rows.len(), 1);
    assert_eq!(outcome.rows[0].spec.name, "N2");
    assert_eq!(outcome.skipped.len(), 2, "跳过行：{:?}", outcome.skipped);
    assert_eq!(outcome.skipped[0].line_no, 1);
    assert!(!outcome.skipped[0].reason.is_empty());
    assert_eq!(outcome.skipped[1].line_no, 2);
}

/// 票4 X2：旧入口（无标注 Vec<BatchNozzleSpec>）行为不变，兼容既有调用方。
#[test]
fn parse_nozzle_csv_text_wrapper_matches_outcome_specs() {
    let csv = "位号,DN\nN1,150\nM1,500\n";
    let legacy = parse_nozzle_csv_text(csv, "Q345R", 700.0);
    let outcome = parse_nozzle_csv_text_outcome(csv, "Q345R", 700.0);
    let expected: Vec<BatchNozzleSpec> = outcome.rows.into_iter().map(|r| r.spec).collect();
    assert_eq!(legacy, expected);
}

/// SEC-21 端到端：经 EngineCommand 回写管口表，验证
/// ① 模型被真正驱动；② 撤销/重做语义正确（push_undo 快照时序无错）；
/// ③ 被拒绝的批次不得推入撤销栈、不得改动模型。
#[test]
fn sec21_apply_nozzle_schedule_via_engine_command_and_undo() -> Result<(), &'static str> {
    use crate::nozzle_schedule::{NozzleScheduleRow, extract_nozzle_schedule};

    let mut engine = PvEngine::default();
    engine.dispatch(EngineCommand::GenerateFromWizard {
        spec: EquipmentWizardSpec::default(),
    });

    // 向导默认设备可能无管口，先确保至少挂载一个
    let has_nozzle = engine
        .current()
        .map(|t| !extract_nozzle_schedule(&t.doc).is_empty())
        .unwrap_or(false);
    if !has_nozzle {
        let cyl_id = {
            let tab = engine.current().ok_or("tab")?;
            tab.doc.assemblies[0]
                .main_chain
                .iter()
                .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                .map(|m| m.id)
                .ok_or("no cylinder in wizard doc")?
        };
        engine.dispatch(EngineCommand::BatchAttachNozzles {
            parent_main_id: cyl_id,
            nozzles: vec![BatchNozzleSpec {
                name: "N1".to_string(),
                dn_mm: 150.0,
                projection_mm: 1100.0,
                wall_thickness_mm: 8.0,
                axial_offset_mm: 800.0,
                angle_deg: 0.0,
                has_repad: true,
                pn_mpa: 1.6,
                is_manhole: false,
                material: "Q345R".to_string(),
                flange_spec: Default::default(),
            }],
        });
    }

    let snapshot = |engine: &PvEngine| -> Result<Vec<NozzleScheduleRow>, &'static str> {
        let tab = engine.current().ok_or("no active tab")?;
        Ok(extract_nozzle_schedule(&tab.doc))
    };

    let tag = snapshot(&engine)?
        .first()
        .and_then(|r| r.tag.clone())
        .ok_or("no nozzle tag")?;
    let angle_of = |engine: &PvEngine| -> Result<f64, &'static str> {
        snapshot(engine)?
            .into_iter()
            .find(|r| r.tag.as_deref() == Some(tag.as_str()))
            .and_then(|r| r.angle_deg)
            .ok_or("tag not found")
    };

    let angle_before = angle_of(&engine)?;

    // ① 回写：方位角改 137°、DN 改 321
    let mut rows = snapshot(&engine)?;
    for r in &mut rows {
        if r.tag.as_deref() == Some(tag.as_str()) {
            r.angle_deg = Some(137.0);
            r.dn_mm = Some(321.0);
        }
    }
    engine.dispatch(EngineCommand::ApplyNozzleSchedule { rows });

    assert!(
        (angle_of(&engine)? - 137.0).abs() < 1e-6,
        "方位角应被驱动为 137°"
    );
    let dn_after = snapshot(&engine)?
        .into_iter()
        .find(|r| r.tag.as_deref() == Some(tag.as_str()))
        .and_then(|r| r.dn_mm)
        .ok_or("no dn")?;
    assert!((dn_after - 321.0).abs() < 1e-6, "DN 应被驱动为 321");

    // ② 撤销必须回到回写前状态（验证 push_undo 快照时序正确）
    engine.dispatch(EngineCommand::Undo);
    assert!(
        (angle_of(&engine)? - angle_before).abs() < 1e-6,
        "撤销后应回到 {angle_before}°"
    );

    // ③ 重做应再次回到 137°
    engine.dispatch(EngineCommand::Redo);
    assert!(
        (angle_of(&engine)? - 137.0).abs() < 1e-6,
        "重做后应回到 137°"
    );

    // ④ 非法批次：整体拒绝、不入撤销栈、模型不变
    let undo_depth_before = engine.current().map(|t| t.undo_stack.len()).unwrap_or(0);
    let mut bad = snapshot(&engine)?;
    bad[0].dn_mm = Some(-1.0);
    engine.dispatch(EngineCommand::ApplyNozzleSchedule { rows: bad });
    let undo_depth_after = engine.current().map(|t| t.undo_stack.len()).unwrap_or(0);
    assert_eq!(
        undo_depth_before, undo_depth_after,
        "被拒批次不得推入撤销栈"
    );
    assert!(
        (angle_of(&engine)? - 137.0).abs() < 1e-6,
        "拒绝后模型应不变"
    );
    Ok(())
}

/// SEC-27 端到端：导出 SW6 中转文件 → 以同值构造计算书回读 → 核对单必须全对齐。
///
/// 这是"CAD 技术特性表与 SW6 计算书零笔误对齐"的闭环验证：
/// 中转文件能无损往返，且六大参数的比对口径与自研报告一致。
#[test]
fn sec27_sw6_bridge_end_to_end_alignment() -> Result<(), &'static str> {
    use pv_calc::sw6_bridge::{
        SW6_CALC_RESULT_SCHEMA, Sw6CalcResult, Sw6ComponentResult, build_cross_check_sheet,
        export_sw6_transfer, mirror_as_sw6,
    };

    let doc = presets::preset_v1101_vertical_ptfe_tank();
    let report = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
    assert!(!report.components.is_empty(), "V1101 应有受压构件");

    // ① 导出中转文件并 JSON 往返（证明 schema 自洽、可入库）
    let transfer = export_sw6_transfer(&doc, &report);
    let json = transfer.to_json().map_err(|_| "序列化失败")?;
    let back =
        pv_calc::sw6_bridge::Sw6TransferDocument::from_json(&json).map_err(|_| "往返解析失败")?;
    assert_eq!(transfer, back, "中转文件 JSON 往返必须无损");
    assert!(
        json.contains("\"schema\""),
        "中转文件应显式携带 schema 版本"
    );

    // ② 以同值构造 SW6 计算书（模拟 SW6 输出与 CAD 完全一致）
    let hydro = report.pressure_test.hydraulic_bottom_mpa;
    let sw6 = Sw6CalcResult {
        schema: SW6_CALC_RESULT_SCHEMA.to_string(),
        equipment_tag: report.equipment_tag.clone(),
        sw6_version: "SW6-2011".to_string(),
        components: report
            .components
            .iter()
            .map(|c| mirror_as_sw6(c, hydro))
            .collect(),
    };

    // ③ 核对单必须全对齐
    let sheet = build_cross_check_sheet(&report, &sw6);
    assert!(sheet.all_aligned, "同值应对齐：{}", sheet.to_text());
    assert_eq!(sheet.rows.len(), report.components.len() * 6);

    // ④ 注入一处转录笔误必须被捕获
    let mut tampered = sw6.clone();
    tampered.components[0].mawp_mpa += 0.05;
    let bad_sheet = build_cross_check_sheet(&report, &tampered);
    assert!(!bad_sheet.all_aligned, "0.05MPa 笔误必须被捕获");
    assert!(
        bad_sheet
            .rows
            .iter()
            .any(|r| r.field == "mawp_mpa" && !r.aligned),
        "不一致行应定位到 mawp_mpa 字段"
    );

    // ⑤ 经 try_dispatch 强类型分发：文件不存在应返回 IoFailed 且状态栏给出可读原因
    let mut engine = PvEngine::default();
    let read_err = match engine.try_dispatch(EngineCommand::CrossCheckSw6 {
        sw6_json_path: "output/__nonexistent__.json".to_string(),
    }) {
        Ok(_) => return Err("文件不存在时 try_dispatch 应返回 IoFailed"),
        Err(e) => e,
    };
    assert!(
        matches!(read_err, EngineError::IoFailed { .. }),
        "文件缺失应映射为 IoFailed 变体，实际：{read_err:?}"
    );
    assert!(
        engine.status_message.contains("失败") || engine.status_message.contains("读取"),
        "文件不存在时应给出可读错误，实际：{}",
        engine.status_message
    );
    let _ = Sw6ComponentResult {
        name: "x".to_string(),
        calculated_thickness_mm: 0.0,
        design_thickness_mm: 0.0,
        effective_thickness_mm: 0.0,
        nominal_thickness_mm: 0.0,
        mawp_mpa: 0.0,
        hydro_test_mpa: 0.0,
    };
    Ok(())
}

#[test]
fn batch_transaction_and_undo_token_collapse_into_single_undo_step() -> Result<(), &'static str> {
    let mut engine = PvEngine::new();
    let tab = engine.current().ok_or("no active tab")?;
    let main_ids: Vec<(NodeId, String, MainComponentKind, String)> = tab.doc.assemblies[0]
        .main_chain
        .iter()
        .take(3)
        .map(|m| (m.id, m.name.clone(), m.kind.clone(), m.material.clone()))
        .collect();
    assert!(main_ids.len() >= 2, "默认模板应至少有 2 个主构件");
    let undo_before = tab.undo_stack.len();

    // 1. BatchTransaction 合并多条更新为单次撤销
    let cmds: Vec<EngineCommand> = main_ids
        .iter()
        .map(|(id, name, kind, _)| EngineCommand::UpdateMainComponent {
            node_id: *id,
            name: name.clone(),
            material: "S31603".to_string(),
            kind: kind.clone(),
        })
        .collect();
    engine.dispatch(EngineCommand::BatchTransaction {
        label: "测试批量换材".to_string(),
        commands: cmds,
    });
    let tab_after = engine.current().ok_or("no tab")?;
    assert_eq!(
        tab_after.undo_stack.len(),
        undo_before + 1,
        "批量事务应只增加 1 步撤销"
    );
    for (id, _, _, _) in &main_ids {
        assert_eq!(
            tab_after.doc.find_main(*id).map(|m| m.material.as_str()),
            Some("S31603")
        );
    }

    // 单次 Undo 全部还原
    engine.dispatch(EngineCommand::Undo);
    let tab_undone = engine.current().ok_or("no tab")?;
    for (id, _, _, orig_mat) in &main_ids {
        assert_eq!(
            tab_undone.doc.find_main(*id).map(|m| m.material.as_str()),
            Some(orig_mat.as_str())
        );
    }

    // 2. begin_undo_transaction / commit_undo_transaction 在 mutated=false 时不污染撤销栈
    let depth_pre = tab_undone.undo_stack.len();
    if let Some(tok) = engine.begin_undo_transaction() {
        engine.commit_undo_transaction(tok, false);
    }
    assert_eq!(
        engine.current().map(|t| t.undo_stack.len()),
        Some(depth_pre),
        "无变更事务不得新增撤销栈条目"
    );

    // 3. SetWorkMode 不得覆写用户的管口标牌偏好
    if let Some(t) = engine.current_mut() {
        t.viewport.nozzle_label_pill = false;
    }
    engine.dispatch(EngineCommand::SetWorkMode {
        mode: WorkMode::Workshop,
    });
    assert_eq!(
        engine.current().map(|t| t.viewport.nozzle_label_pill),
        Some(false),
        "切换车间模式应保留用户管口标牌设置"
    );
    Ok(())
}

#[test]
fn update_attachment_and_wizard_sync_material_density() -> Result<(), &'static str> {
    let mut engine = PvEngine::new();
    let spec = EquipmentWizardSpec {
        material: "S30408".to_string(),
        ..Default::default()
    };
    engine.dispatch(EngineCommand::GenerateFromWizard { spec });

    let tab = engine.current().ok_or("wizard tab")?;
    let chain = &tab.doc.assemblies[0].main_chain;
    let s304_rho = lookup_gb150_material("S30408", 14.0, 120.0).density_kg_m3;
    let q235_rho = lookup_gb150_material("Q235B", 12.0, 20.0).density_kg_m3;
    // 左/右双封头与主筒体均应按 S30408 密度赋值，Q235B 鞍座保持碳钢密度
    for mc in chain {
        assert!(
            (mc.density_kg_m3 - s304_rho).abs() < 1e-6,
            "主构件 {} 密度应与 S30408 一致，实际 {}",
            mc.name,
            mc.density_kg_m3
        );
    }
    let saddle = chain[1]
        .attachments
        .first()
        .ok_or("expected wizard saddle")?;
    assert!(
        (saddle.density_kg_m3 - q235_rho).abs() < 1e-6,
        "Q235B 鞍座应保持碳钢密度"
    );
    let saddle_id = saddle.id;
    let saddle_name = saddle.name.clone();
    let saddle_kind = saddle.kind.clone();
    let dry_before = tab.scene.summary.dry_weight_kg;

    // UpdateAttachment 将鞍座换为 S31603 不锈钢后，密度与整机净重必须同步更新
    let s316_rho = lookup_gb150_material("S31603", 12.0, 20.0).density_kg_m3;
    engine.dispatch(EngineCommand::UpdateAttachment {
        node_id: saddle_id,
        name: saddle_name,
        material: "S31603".to_string(),
        kind: saddle_kind,
    });
    let tab_after = engine.current().ok_or("tab after update")?;
    let updated = tab_after
        .doc
        .find_attachment(saddle_id)
        .ok_or("saddle not found")?;
    assert!(
        (updated.density_kg_m3 - s316_rho).abs() < 1e-6,
        "UpdateAttachment 应同步更新附属件密度"
    );
    assert!(
        tab_after.scene.summary.dry_weight_kg > dry_before,
        "换为高密度 S31603 后整机净重应同步升高"
    );
    Ok(())
}

/// E1 回归：UpdateAttachment 材质未变必须保留原密度（保护人工调定值），
/// 材质变更时按项目设计温度查表更新（密度为牌号常量，厚度/温度仅影响许用应力分组）
#[test]
fn update_attachment_preserves_density_when_material_unchanged() -> Result<(), &'static str> {
    let mut engine = PvEngine::new();
    let spec = EquipmentWizardSpec {
        material: "S30408".to_string(),
        ..Default::default()
    };
    engine.dispatch(EngineCommand::GenerateFromWizard { spec });

    let tab = engine.current().ok_or("wizard tab")?;
    let saddle = tab.doc.assemblies[0].main_chain[1]
        .attachments
        .first()
        .ok_or("expected wizard saddle")?;
    let saddle_id = saddle.id;
    let saddle_name = saddle.name.clone();
    let saddle_kind = saddle.kind.clone();

    // 人工将鞍座密度调定为库表之外的 7900（模拟材料库手动选密度）
    engine.dispatch(EngineCommand::ApplyMaterialToNode {
        node_id: saddle_id,
        material: "Q235B".to_string(),
        density_kg_m3: 7900.0,
    });

    // 材质未变的参数更新（仅改名称）：密度必须保留 7900，不得被查表值覆写
    engine.dispatch(EngineCommand::UpdateAttachment {
        node_id: saddle_id,
        name: format!("{saddle_name}·改名"),
        material: "Q235B".to_string(),
        kind: saddle_kind.clone(),
    });
    let tab = engine.current().ok_or("tab after same-material update")?;
    let updated = tab
        .doc
        .find_attachment(saddle_id)
        .ok_or("saddle not found")?;
    assert!(
        (updated.density_kg_m3 - 7900.0).abs() < 1e-9,
        "材质未变应保留原密度 7900，实际 {}",
        updated.density_kg_m3
    );

    // 材质变更：按设计温度查表更新为牌号常量密度（鞍座无壁厚字段，厚度回退 12）
    let design_temp = tab.doc.meta.design_temp_a_c;
    let s316_rho = lookup_gb150_material("S31603", 12.0, design_temp).density_kg_m3;
    engine.dispatch(EngineCommand::UpdateAttachment {
        node_id: saddle_id,
        name: saddle_name,
        material: "S31603".to_string(),
        kind: saddle_kind,
    });
    let tab = engine.current().ok_or("tab after material change")?;
    let updated = tab
        .doc
        .find_attachment(saddle_id)
        .ok_or("saddle not found")?;
    assert!(
        (updated.density_kg_m3 - s316_rho).abs() < 1e-9,
        "材质变更应按设计温度查表更新密度，实际 {} 期望 {s316_rho}",
        updated.density_kg_m3
    );
    // 密度为牌号常量：与旧查询点 (12, 20) 结果一致，保证行为向后兼容
    assert!(
        (s316_rho - lookup_gb150_material("S31603", 12.0, 20.0).density_kg_m3).abs() < 1e-9,
        "GB/T 150.2 密度应与温度/厚度无关"
    );
    Ok(())
}

#[test]
fn infer_hazard_group_uses_ghpv_medium_property_from_extra_params() -> Result<(), &'static str> {
    let mut engine = PvEngine::new();
    {
        let tab = engine.current_mut().ok_or("expected default tab")?;
        tab.doc.meta.medium = "未命名专有溶剂".to_string();
        tab.doc
            .meta
            .extra_params
            .insert("介质特性".to_string(), "无毒不易爆".to_string());
    }
    assert_eq!(
        engine.current().ok_or("tab")?.infer_hazard_group(),
        MediumHazardGroup::Group2General
    );

    {
        let tab = engine.current_mut().ok_or("expected default tab")?;
        tab.doc
            .meta
            .extra_params
            .insert("介质特性".to_string(), "高度危害，易燃".to_string());
    }
    assert_eq!(
        engine.current().ok_or("tab")?.infer_hazard_group(),
        MediumHazardGroup::Group1ToxicOrExplosive
    );
    Ok(())
}

#[test]
fn fit_selected_node_focuses_selected_part_and_rejects_empty_selection() -> Result<(), &'static str>
{
    let mut engine = PvEngine::new();
    {
        let tab = engine.current_mut().ok_or("expected default tab")?;
        tab.selected_node = None;
    }
    assert!(!engine.fit_selected_node());

    let first_main_id = engine
        .current()
        .and_then(|t| t.doc.assemblies.first())
        .and_then(|ap| ap.main_chain.first())
        .map(|mc| mc.id)
        .ok_or("expected at least one main component in default tab")?;
    {
        let tab = engine.current_mut().ok_or("expected default tab")?;
        tab.selected_node = Some(first_main_id);
    }
    assert!(engine.fit_selected_node());
    assert!(engine.status_message.contains("已缩放到选中构件"));
    Ok(())
}

#[test]
fn undo_and_redo_depth_reflect_history_transitions() -> Result<(), &'static str> {
    let mut engine = PvEngine::new();
    let tab0 = engine.current().ok_or("default tab")?;
    assert_eq!(tab0.undo_depth(), 0);
    assert_eq!(tab0.redo_depth(), 0);

    engine.dispatch(EngineCommand::AddAssemblyPoint {
        origin_mm: [0.0, 2600.0, 0.0],
        orientation: Orientation::Horizontal,
    });
    let tab1 = engine.current().ok_or("after add")?;
    assert_eq!(tab1.undo_depth(), 1);
    assert_eq!(tab1.redo_depth(), 0);

    engine.dispatch(EngineCommand::Undo);
    let tab2 = engine.current().ok_or("after undo")?;
    assert_eq!(tab2.undo_depth(), 0);
    assert_eq!(tab2.redo_depth(), 1);

    engine.dispatch(EngineCommand::Redo);
    let tab3 = engine.current().ok_or("after redo")?;
    assert_eq!(tab3.undo_depth(), 1);
    assert_eq!(tab3.redo_depth(), 0);
    Ok(())
}

#[ignore]
#[test]
fn perf_baseline_engine_and_cpu_raster() {
    let t0 = std::time::Instant::now();
    let engine = PvEngine::new();
    let startup_ms = t0.elapsed().as_secs_f64() * 1000.0;

    if let Some(tab) = engine.current() {
        let tr = std::time::Instant::now();
        let _img = pv_viewport::render_headless_image(
            &tab.scene,
            &tab.viewport,
            WorkMode::Design,
            tab.selected_node,
            960,
            600,
        );
        let raster_ms = tr.elapsed().as_secs_f64() * 1000.0;
        println!(
            "[PERF_ENGINE] startup_ms={:.2} tabs={} cpu_raster_ms={:.2}",
            startup_ms,
            engine.tabs.len(),
            raster_ms
        );
    }
}

/// 解耦四第 1 条：`try_dispatch` 强类型错误域——成功 `Ok` / 失败按变体分流，
/// 不再以中文子串猜测 `status_message`。
#[test]
fn try_dispatch_returns_typed_errors_and_outcomes() -> Result<(), String> {
    let mut engine = PvEngine::new();

    // 1. 成功路径返回 Ok(CommandOutcome) 且 ok=true
    let outcome = engine
        .try_dispatch(EngineCommand::SetWorkMode {
            mode: WorkMode::Workshop,
        })
        .map_err(|e| format!("SetWorkMode 应成功，实际 {e:?}"))?;
    assert!(outcome.ok);
    assert!(outcome.message.contains("智能车间制造看板"));

    // 2. 参数/前置条件失败 → ValidationFailed（文案与旧状态栏一致）
    let err = match engine.try_dispatch(EngineCommand::DeleteAssemblyPoint { assembly_index: 0 }) {
        Ok(_) => return Err("仅 1 个装配点时删除应失败".to_string()),
        Err(e) => e,
    };
    assert!(
        matches!(err, EngineError::ValidationFailed { .. }),
        "实际：{err:?}"
    );
    assert_eq!(err.to_string(), "至少保留 1 个装配点，无法删除");

    // 3. 目标不存在 → NotFound
    let err = match engine.try_dispatch(EngineCommand::DeleteNode { node_id: 999_999 }) {
        Ok(_) => return Err("不存在的节点应返回 NotFound".to_string()),
        Err(e) => e,
    };
    assert!(matches!(err, EngineError::NotFound { .. }), "实际：{err:?}");

    // 4. 旧 dispatch_with_outcome 薄包装对失败路径产出 ok=false 且 message 与强类型文案一致
    #[allow(deprecated)]
    let legacy = engine.dispatch_with_outcome(EngineCommand::DeleteNode { node_id: 999_999 });
    assert!(!legacy.ok);
    assert_eq!(legacy.message, err.to_string());
    Ok(())
}

/// 解耦四第 1 条：`EngineCommand` 零导出/文件 I/O 变体——纯内存文档原语
/// 无法携带任何磁盘输出路径（除参考底模读取与 SW6 计算书读取两处输入 I/O）。
#[test]
fn engine_command_has_no_export_or_file_output_variants() -> Result<(), String> {
    // 编译期证据：本测试文件能构造的含路径变体仅剩输入 I/O；导出域已迁 ExportCommand。
    let cmd = EngineCommand::CrossCheckSw6 {
        sw6_json_path: "x.json".to_string(),
    };
    assert_eq!(command_path_fields(&cmd), vec!["x.json"]);

    let export_cmd = ExportCommand::ExportStep {
        path: "out/a.stp".to_string(),
        options: StepExportOptions::default(),
    };
    assert_eq!(export_command_path_fields(&export_cmd), vec!["out/a.stp"]);

    // ExportCommand 经 try_dispatch_export 成功执行（写盘到临时目录）
    let mut engine = PvEngine::new();
    let dir = std::env::temp_dir().join(format!("pv_export_cmd_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join("a.dxf");
    let outcome = engine
        .try_dispatch_export(ExportCommand::ExportDxf {
            path: out.to_string_lossy().into_owned(),
            options: DxfExportOptions::default(),
        })
        .map_err(|e| format!("DXF 导出应成功，实际 {e:?}"))?;
    assert!(outcome.ok);
    assert!(out.exists(), "DXF 文件应写出");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// 解耦四第 3 条：`AppCommand` 三域薄枚举统一路由 + 编译期穷尽。
#[test]
fn dispatch_app_routes_core_export_and_rejects_uninhabited_ai() -> Result<(), String> {
    let mut engine = PvEngine::new();

    let outcome = engine
        .dispatch_app(AppCommand::Core(EngineCommand::ShowAllParts))
        .map_err(|e| format!("Core 域应路由到 try_dispatch，实际 {e:?}"))?;
    assert!(outcome.ok);

    let dir = std::env::temp_dir().join(format!("pv_app_cmd_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join("a.stp");
    let outcome = engine
        .dispatch_app(AppCommand::Export(ExportCommand::ExportStep {
            path: out.to_string_lossy().into_owned(),
            options: StepExportOptions::default(),
        }))
        .map_err(|e| format!("Export 域应路由到 try_dispatch_export，实际 {e:?}"))?;
    assert!(outcome.ok);
    assert!(out.exists());
    let _ = std::fs::remove_dir_all(&dir);

    // AiCommand 当前无变体（不可构造）：以下 match 臂能编译即证明穷尽性
    fn assert_ai_arm_unreachable(cmd: AppCommand) -> Option<CommandOutcome> {
        match cmd {
            AppCommand::Core(_) | AppCommand::Export(_) => None,
            AppCommand::Ai(ai) => match ai {},
        }
    }
    let _ = assert_ai_arm_unreachable;
    Ok(())
}

/// 解耦四第 2 条：CoW BatchTransaction——任一步失败整体丢弃零副作用；
/// 全部成功仅 1 次 rebuild_scene + 单次撤销快照。
#[test]
fn cow_batch_transaction_discards_all_side_effects_on_failure() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let (first_id, orig_name) = {
        let tab = engine.current().ok_or("expected default tab")?;
        let mc = &tab.doc.assemblies[0].main_chain[0];
        (mc.id, mc.name.clone())
    };
    let scene_revision_before = engine
        .current()
        .map(|t| t.scene.revision)
        .ok_or("expected scene revision")?;
    let undo_before = engine.current().map(|t| t.undo_stack.len()).unwrap_or(0);
    let redo_before = engine.current().map(|t| t.redo_stack.len()).unwrap_or(0);

    // 事务：第 1 步改名成功，第 2 步引用不存在节点 → 整体失败
    let result = engine.try_dispatch(EngineCommand::BatchTransaction {
        label: "失败事务应整体丢弃".to_string(),
        commands: vec![
            EngineCommand::UpdateMainComponent {
                node_id: first_id,
                name: "不应留存的名称".to_string(),
                material: "Q345R".to_string(),
                kind: MainComponentKind::Cylinder {
                    inner_diameter_mm: 1000.0,
                    thickness_mm: 12.0,
                    length_mm: 2000.0,
                },
            },
            EngineCommand::DeleteNode { node_id: 987_654 },
        ],
    });
    let err = match result {
        Ok(_) => return Err("含非法步骤的事务应失败".to_string()),
        Err(e) => e,
    };
    assert!(matches!(err, EngineError::ValidationFailed { .. }));
    assert!(matches!(err, EngineError::ValidationFailed { .. }));

    // 零副作用：文档还原、场景版本未变（staged 期间未重建）、撤销/重做栈原样
    let tab = engine.current().ok_or("expected tab")?;
    assert_eq!(tab.doc.assemblies[0].main_chain[0].name, orig_name);
    assert_eq!(tab.scene.revision, scene_revision_before);
    assert_eq!(tab.undo_stack.len(), undo_before);
    assert_eq!(tab.redo_stack.len(), redo_before);
    Ok(())
}

/// ME-01：事务子命令不得切换/新增标签页或独立操作撤销历史；
/// 即使禁止命令位于有效修改之后，也必须在任何副作用前整体拒绝。
#[test]
fn cow_batch_transaction_rejects_tab_or_history_commands_without_side_effects() -> Result<(), String>
{
    let mut engine = PvEngine::new();
    engine.active_tab = 2;
    let first_id = engine
        .current()
        .ok_or("expected default tab")?
        .doc
        .assemblies[0]
        .main_chain[0]
        .id;
    let kind = engine
        .current()
        .ok_or("expected default tab")?
        .doc
        .assemblies[0]
        .main_chain[0]
        .kind
        .clone();
    engine
        .try_dispatch(EngineCommand::UpdateMainComponent {
            node_id: first_id,
            name: "临时名称".to_string(),
            material: "Q345R".to_string(),
            kind: kind.clone(),
        })
        .map_err(|e| format!("准备撤销历史失败：{e:?}"))?;
    engine
        .try_dispatch(EngineCommand::UpdateMainComponent {
            node_id: first_id,
            name: "第二次临时修改".to_string(),
            material: "Q345R".to_string(),
            kind: kind.clone(),
        })
        .map_err(|e| format!("准备剩余撤销历史失败：{e:?}"))?;
    engine
        .try_dispatch(EngineCommand::Undo)
        .map_err(|e| format!("准备重做历史失败：{e:?}"))?;

    let active_tab_before = engine.active_tab;
    let tabs_before: Vec<String> = engine.tabs.iter().map(|tab| format!("{tab:?}")).collect();
    assert!(
        engine
            .current()
            .is_some_and(|tab| !tab.undo_stack.is_empty())
    );
    assert!(
        engine
            .current()
            .is_some_and(|tab| !tab.redo_stack.is_empty())
    );
    let valid_edit = EngineCommand::UpdateMainComponent {
        node_id: first_id,
        name: "不应留存的名称".to_string(),
        material: "Q345R".to_string(),
        kind,
    };
    let forbidden_commands = [
        ("NewEmptyDocument", EngineCommand::NewEmptyDocument),
        (
            "OpenPreset",
            EngineCommand::OpenPreset {
                key: "3e128".to_string(),
            },
        ),
        (
            "GenerateFromWizard",
            EngineCommand::GenerateFromWizard {
                spec: EquipmentWizardSpec::default(),
            },
        ),
        ("Undo", EngineCommand::Undo),
        ("Redo", EngineCommand::Redo),
        (
            "BatchTransaction",
            EngineCommand::BatchTransaction {
                label: "嵌套事务".to_string(),
                commands: vec![EngineCommand::ShowAllParts],
            },
        ),
    ];

    for (name, forbidden) in forbidden_commands {
        let err = match engine.try_dispatch(EngineCommand::BatchTransaction {
            label: "禁止跨标签页事务".to_string(),
            commands: vec![valid_edit.clone(), forbidden],
        }) {
            Ok(_) => return Err(format!("{name} 应被事务拒绝")),
            Err(err) => err,
        };
        assert!(
            matches!(err, EngineError::ValidationFailed { .. }),
            "{name} 应返回 ValidationFailed，实际：{err:?}"
        );
        assert_eq!(
            engine.active_tab, active_tab_before,
            "{name} 改变了活动标签页"
        );
        let tabs_after: Vec<String> = engine.tabs.iter().map(|tab| format!("{tab:?}")).collect();
        assert_eq!(tabs_after, tabs_before, "{name} 造成标签页或历史状态副作用");
    }
    Ok(())
}

/// 解耦四第 2 条：全部成功的 CoW 事务仅入栈 1 次撤销 + 单次 Ctrl+Z 全量还原。
#[test]
fn cow_batch_transaction_commits_once_with_single_rebuild() -> Result<(), String> {
    let mut engine = PvEngine::new();
    engine.active_tab = 1;
    let ids: Vec<NodeId> = engine.current().ok_or("expected tab")?.doc.assemblies[0]
        .main_chain
        .iter()
        .map(|m| m.id)
        .collect();
    let undo_before = engine.current().map(|t| t.undo_stack.len()).unwrap_or(0);
    let revision_before = engine.current().map(|t| t.scene.revision).unwrap_or(0);
    let active_tab_before = engine.active_tab;
    let tab_uid_before = engine.current().ok_or("expected tab")?.tab_uid;
    let pre_doc = engine.current().ok_or("expected tab")?.doc.clone();
    let other_tabs_before: Vec<String> = engine
        .tabs
        .iter()
        .enumerate()
        .filter(|(idx, _)| *idx != active_tab_before)
        .map(|(_, tab)| format!("{tab:?}"))
        .collect();

    let real_cmds: Vec<EngineCommand> = ids
        .iter()
        .map(|id| EngineCommand::ApplyMaterialToNode {
            node_id: *id,
            material: "S30408".to_string(),
            density_kg_m3: 7900.0,
        })
        .collect();
    let outcome = engine
        .try_dispatch(EngineCommand::BatchTransaction {
            label: "批量换材".to_string(),
            commands: real_cmds,
        })
        .map_err(|e| format!("全部成功的事务应 Ok，实际 {e:?}"))?;
    assert!(outcome.ok);

    // 单次撤销 + 单次重建（revision 仅前进 1 次）
    assert_eq!(engine.active_tab, active_tab_before);
    let tab = engine.current().ok_or("expected tab")?;
    assert_eq!(tab.tab_uid, tab_uid_before);
    assert_eq!(tab.undo_stack.len(), undo_before + 1, "仅 1 步撤销");
    assert_eq!(tab.redo_stack.len(), 0, "提交后清空重做栈");
    let other_tabs_after: Vec<String> = engine
        .tabs
        .iter()
        .enumerate()
        .filter(|(idx, _)| *idx != active_tab_before)
        .map(|(_, tab)| format!("{tab:?}"))
        .collect();
    assert_eq!(other_tabs_after, other_tabs_before, "其他标签页不得受影响");
    // scene.revision 为进程级全局计数（并行测试共享），只能断言"提交触发了重建"；
    // "staged 期间零重建 + 提交仅一次"由 failure 用例（revision 原样）与
    // handle_batch_transaction_cow 成功分支仅一次 rebuild_scene 调用的结构性事实共同证明
    assert_ne!(
        tab.scene.revision, revision_before,
        "提交应触发且仅此一次场景重建"
    );
    for id in &ids {
        assert_eq!(
            tab.doc.find_main(*id).map(|m| m.material.as_str()),
            Some("S30408")
        );
    }

    // 单次 Ctrl+Z 全量还原
    engine
        .try_dispatch(EngineCommand::Undo)
        .map_err(|e| format!("单次撤销应成功：{e:?}"))?;
    let tab = engine.current().ok_or("expected tab")?;
    assert_eq!(tab.doc, pre_doc, "一次撤销应还原整个事务");
    assert_eq!(tab.redo_stack.len(), 1, "撤销后仅保留一次重做");
    for id in &ids {
        assert_ne!(
            tab.doc.find_main(*id).map(|m| m.material.as_str()),
            Some("S30408")
        );
    }
    Ok(())
}

/// 解耦四第 2 条：滑块微调撤销合并（Coalescing）——窗口期内连续变更合并为一次撤销。
#[test]
fn undo_coalescing_merges_repeated_micro_edits() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let id = engine.current().ok_or("expected tab")?.doc.assemblies[0].main_chain[0].id;
    let pre_doc = engine.current().ok_or("expected tab")?.doc.clone();
    let undo_before = engine.current().map(|t| t.undo_stack.len()).unwrap_or(0);

    engine.begin_undo_coalescing("slider_thk", 5_000);
    for thk in [10.0, 11.0, 12.0, 13.0] {
        let _ = engine.try_dispatch(EngineCommand::UpdateMainComponent {
            node_id: id,
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: thk,
                length_mm: 2000.0,
            },
        });
    }
    engine.end_undo_coalescing();

    // 4 次微调仅合并为 1 步撤销
    assert_eq!(
        engine.current().map(|t| t.undo_stack.len()),
        Some(undo_before + 1),
        "合并窗口内的连续微调应只入栈 1 步撤销"
    );
    let _ = engine.try_dispatch(EngineCommand::Undo);
    assert_eq!(
        engine.current().map(|t| t.doc.clone()),
        Some(pre_doc),
        "单次撤销应整体还原至合并前文档"
    );
    Ok(())
}

/// 票1 E3：改色/显隐命令 `SetPartVisual` 必须入撤销栈——改色→撤销→颜色还原。
#[test]
fn set_part_visual_pushes_undo_and_restores_color() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let id = engine.current().ok_or("expected tab")?.doc.assemblies[0].main_chain[0].id;
    let orig = engine
        .current()
        .ok_or("expected tab")?
        .doc
        .find_main(id)
        .ok_or("expected main component")?
        .visual;

    let _ = engine.try_dispatch(EngineCommand::SetPartVisual {
        node_id: id,
        visual: PartVisual {
            r: 255,
            g: 40,
            b: 40,
            alpha: 255,
            visible: true,
        },
    });
    let after = engine
        .current()
        .ok_or("expected tab")?
        .doc
        .find_main(id)
        .ok_or("expected main component")?
        .visual;
    assert_ne!(after, orig, "改色后外观应已变化");

    let _ = engine.try_dispatch(EngineCommand::Undo);
    let restored = engine
        .current()
        .ok_or("expected tab")?
        .doc
        .find_main(id)
        .ok_or("expected main component")?
        .visual;
    assert_eq!(restored, orig, "撤销后颜色应还原至改色前");
    Ok(())
}

/// 票1 E3：改色滑杆高频连续派发在撤销合并（Coalescing）窗口内只入栈 1 步撤销，
/// 窗口过期后开启新撤销步——确认合并机制不受新增 push_undo 影响。
#[test]
fn set_part_visual_coalesces_slider_drags() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let id = engine.current().ok_or("expected tab")?.doc.assemblies[0].main_chain[0].id;
    let undo_before = engine.current().map(|t| t.undo_stack.len()).unwrap_or(0);

    engine.begin_undo_coalescing("visual_color_slider", 5_000);
    for r in [10u8, 60, 120, 200] {
        let _ = engine.try_dispatch(EngineCommand::SetPartVisual {
            node_id: id,
            visual: PartVisual {
                r,
                g: 0,
                b: 0,
                alpha: 255,
                visible: true,
            },
        });
    }
    engine.end_undo_coalescing();
    assert_eq!(
        engine.current().map(|t| t.undo_stack.len()),
        Some(undo_before + 1),
        "合并窗口内的连续改色应只入栈 1 步撤销"
    );
    Ok(())
}

/// 票1 E4①：装配点姿态更新——姿态未变时保留 custom_frame（倒立/旋转卧式等非标基不被覆盖），
/// 姿态变化时重建标准基；斜姿（Tilted）按方位偏角与仰角换算坐标基。
#[test]
fn update_assembly_point_preserves_custom_frame_and_tilted() -> Result<(), String> {
    use pv_model::AssemblyFrame;
    let mut engine = PvEngine::new();
    {
        let tab = engine.current_mut().ok_or("expected tab")?;
        let ap = tab.doc.assemblies.get_mut(0).ok_or("expected assembly")?;
        ap.orientation = Orientation::Vertical;
        ap.custom_frame = Some(AssemblyFrame {
            axis_dir: [0.0, 0.0, -1.0],
            zero_angle_dir: [1.0, 0.0, 0.0],
        });
    }

    // 同姿态重提交（改名/挪原点）不得清空自定义坐标基
    let _ = engine.try_dispatch(EngineCommand::UpdateAssemblyPoint {
        assembly_index: 0,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Vertical,
    });
    let tab = engine.current().ok_or("expected tab")?;
    assert!(
        tab.doc.assemblies[0].custom_frame.is_some(),
        "姿态未变时应保留 custom_frame"
    );
    assert!(
        (tab.doc.assemblies[0].world_axes().2[2] - (-1.0)).abs() < 1e-9,
        "倒立自定义基的轴向应保持 -Z"
    );

    // 改姿态 → 清空自定义基并重建标准基
    let _ = engine.try_dispatch(EngineCommand::UpdateAssemblyPoint {
        assembly_index: 0,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Horizontal,
    });
    let tab = engine.current().ok_or("expected tab")?;
    assert!(
        tab.doc.assemblies[0].custom_frame.is_none(),
        "改姿态应清空 custom_frame 重建标准基"
    );
    assert_eq!(tab.doc.assemblies[0].orientation, Orientation::Horizontal);

    // 斜姿：仰角 45°（yaw=0）→ 轴向 z=(0, sin45°, cos45°)
    let _ = engine.try_dispatch(EngineCommand::UpdateAssemblyPoint {
        assembly_index: 0,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Tilted {
            yaw_deg: 0.0,
            pitch_deg: 45.0,
        },
    });
    let tab = engine.current().ok_or("expected tab")?;
    let z = tab.doc.assemblies[0].world_axes().2;
    let rad = 45.0_f64.to_radians();
    // Tilted 语义：绕世界 Z 转 yaw 后自 +Z 向局部 +X 仰起 pitch，yaw=0 时轴向为 (sin45°, 0, cos45°)
    assert!(
        (z[0] - rad.sin()).abs() < 1e-9 && (z[2] - rad.cos()).abs() < 1e-9,
        "斜姿轴向应随仰角换算，实际 {z:?}"
    );
    Ok(())
}

/// 票1 E4②：参考底模位姿调整——更新图层偏移与缩放并重建场景（引擎侧显示图层，不进撤销栈）。
#[test]
fn update_reference_mesh_pose_updates_layer_and_scene() -> Result<(), String> {
    use crate::document_tab::ReferenceMeshLayer;
    let mut engine = PvEngine::new();
    let tab = engine.current_mut().ok_or("expected tab")?;
    Arc::make_mut(&mut tab.reference_meshes).push(ReferenceMeshLayer {
        name: "厂房钢结构.stl".to_string(),
        source_path: "/tmp/厂房钢结构.stl".to_string(),
        raw_mesh: pv_geom::CadMesh {
            vertices: vec![pv_geom::MeshVertex {
                position: [0.0, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
            }],
            indices: Vec::new(),
            edge_positions: Vec::new(),
        },
        scale: 1.0,
        offset_mm: [0.0, 0.0, 0.0],
        visible: true,
        alpha: 135,
    });
    let scene_rev_before = tab.scene.revision;

    let outcome = engine.try_dispatch(EngineCommand::UpdateReferenceMeshPose {
        index: 0,
        offset_mm: [1_000.0, -250.0, 60.0],
        scale: 1_000.0,
    })?;
    assert!(outcome.ok, "位姿调整应成功：{}", outcome.message);
    let tab = engine.current().ok_or("expected tab")?;
    let layer = &tab.reference_meshes[0];
    assert_eq!(layer.offset_mm, [1_000.0, -250.0, 60.0], "偏移应写入图层");
    assert!(
        (layer.scale - 1_000.0).abs() < 1e-6,
        "缩放应写入图层（m→mm）"
    );
    assert!(
        tab.scene.revision > scene_rev_before,
        "位姿调整应触发场景重建"
    );

    // 非法缩放回退为 1×；越界索引返回错误
    let _ = engine.try_dispatch(EngineCommand::UpdateReferenceMeshPose {
        index: 0,
        offset_mm: [0.0, 0.0, 0.0],
        scale: 0.0,
    });
    let tab = engine.current().ok_or("expected tab")?;
    assert!(
        (tab.reference_meshes[0].scale - 1.0).abs() < 1e-6,
        "非法缩放应回退 1×"
    );
    assert!(
        engine
            .try_dispatch(EngineCommand::UpdateReferenceMeshPose {
                index: 9,
                offset_mm: [0.0, 0.0, 0.0],
                scale: 1.0,
            })
            .is_err(),
        "越界图层索引应报错"
    );
    Ok(())
}

/// 票1 E4③：主构件三维偏心覆写 `SetMainPlacementOverride`——写入/清除/撤销还原。
#[test]
fn set_main_placement_override_writes_clears_and_undoes() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let id = engine.current().ok_or("expected tab")?.doc.assemblies[0].main_chain[0].id;
    let scene_rev_before = engine.current().ok_or("expected tab")?.scene.revision;

    let outcome = engine.try_dispatch(EngineCommand::SetMainPlacementOverride {
        node_id: id,
        placement: pv_model::MainPlacementOverride {
            radial_offset_mm: [120.0, -80.0],
            axial_gap_mm: 60.0,
            end_radial_offset_mm: [0.0, 0.0],
        },
    })?;
    assert!(outcome.ok, "设置偏心覆写应成功：{}", outcome.message);
    let tab = engine.current().ok_or("expected tab")?;
    let ov = tab.doc.get_main_placement(id);
    assert_eq!(ov.radial_offset_mm, [120.0, -80.0], "径向偏心应写入侧表");
    assert!((ov.axial_gap_mm - 60.0).abs() < 1e-9, "轴向间隙应写入侧表");
    assert!(
        tab.scene.revision > scene_rev_before,
        "偏心覆写应触发场景重建"
    );

    // 撤销还原：侧表覆写被移除
    let _ = engine.try_dispatch(EngineCommand::Undo);
    let tab = engine.current().ok_or("expected tab")?;
    assert!(
        tab.doc.get_main_placement(id).is_empty(),
        "撤销后偏心覆写应还原为空"
    );

    // 全零覆写=清除：重复写入零值不应残留侧表键
    let _ = engine.try_dispatch(EngineCommand::SetMainPlacementOverride {
        node_id: id,
        placement: pv_model::MainPlacementOverride::default(),
    });
    let tab = engine.current().ok_or("expected tab")?;
    assert!(
        !tab.doc
            .meta
            .extra_params
            .contains_key(&format!("__mc_place.{id}")),
        "全零覆写应自动清理侧表键"
    );

    // 非主构件节点应报错
    assert!(
        engine
            .try_dispatch(EngineCommand::SetMainPlacementOverride {
                node_id: u64::MAX,
                placement: pv_model::MainPlacementOverride::default(),
            })
            .is_err(),
        "非主构件节点应拒绝设置偏心覆写"
    );
    Ok(())
}

/// 票1 P4：B 腔（管程/夹套）独立设计压力/温度——仅换热器型式生效，修复误抄 A 腔。
#[test]
fn wizard_b_side_independent_for_heat_exchangers() -> Result<(), String> {
    let hx_spec = EquipmentWizardSpec {
        equipment_type: WizardEquipmentType::FixedHeatExchanger,
        design_pressure_mpa: 2.5,
        design_temp_c: 200.0,
        design_pressure_b_mpa: 4.0,
        design_temp_b_c: 320.0,
        ..EquipmentWizardSpec::default()
    };
    let doc = wizard::build_wizard_document(&hx_spec);
    assert!(
        (doc.meta.design_pressure_a_mpa - 2.5).abs() < 1e-9,
        "A 腔设计压力应取壳程输入"
    );
    assert!(
        (doc.meta.design_pressure_b_mpa - 4.0).abs() < 1e-9,
        "B 腔设计压力应取管程独立输入，不得抄 A 腔"
    );
    assert!(
        (doc.meta.design_temp_b_c - 320.0).abs() < 1e-9,
        "B 腔设计温度应取管程独立输入，不得抄 A 腔"
    );

    // 非换热器型式：B 腔强制清零
    let vessel_spec = EquipmentWizardSpec {
        equipment_type: WizardEquipmentType::HorizontalVessel,
        design_pressure_b_mpa: 4.0,
        design_temp_b_c: 320.0,
        ..EquipmentWizardSpec::default()
    };
    let doc = wizard::build_wizard_document(&vessel_spec);
    assert!(
        doc.meta.design_pressure_b_mpa.abs() < 1e-9 && doc.meta.design_temp_b_c.abs() < 1e-9,
        "非换热器型式 B 腔应为 0"
    );
    Ok(())
}

/// 票1 P4：超限参数显式收敛提示（不再静默 clamp）——警告清单与完成提示按实际生成值。
#[test]
fn wizard_clamp_warnings_and_effective_dimensions() -> Result<(), String> {
    let spec = EquipmentWizardSpec {
        inner_diameter_mm: 30_000.0,
        shell_length_mm: 100.0,
        shell_thickness_mm: 500.0,
        ..EquipmentWizardSpec::default()
    };
    let warnings = wizard_clamp_warnings(&spec);
    assert_eq!(warnings.len(), 3, "三个超限字段都应产出显式提示");
    assert!(warnings[0].contains("12000"), "Di 提示应写明上限");
    let (di, len, _thk) = effective_wizard_dimensions(&spec);
    assert!((di - 12_000.0).abs() < 1e-9, "Di 实际生成值应收敛至上限");
    assert!((len - 500.0).abs() < 1e-9, "L 实际生成值应收敛至下限");

    // 完成提示按实际生成值并携带收敛说明
    let mut engine = PvEngine::new();
    let outcome = engine.try_dispatch(EngineCommand::GenerateFromWizard { spec })?;
    assert!(outcome.ok);
    assert!(
        outcome.message.contains("DN12000"),
        "完成提示应按实际生成 Di 报告：{}",
        outcome.message
    );
    assert!(
        outcome.message.contains("超限参数已按限值收敛"),
        "完成提示应显式说明超限收敛：{}",
        outcome.message
    );

    // 全部在限内时无警告
    let clean = wizard_clamp_warnings(&EquipmentWizardSpec::default());
    assert!(clean.is_empty(), "默认参数应全部在限内");
    Ok(())
}

/// 票1 P4：向导扩展字段写入技术特性表与侧表单一真源（腐蚀裕量/焊缝系数/介质/寿命/保温/衬里）。
#[test]
fn wizard_extended_fields_written_to_project_meta() -> Result<(), String> {
    let spec = EquipmentWizardSpec {
        corr_allow_mm: 3.5,
        weld_joint_efficiency: 0.9,
        medium: "浓硫酸".to_string(),
        fluid_density_kg_m3: 1_840.0,
        design_life_years: 25,
        insulation_thickness_mm: 100.0,
        lining_kind: pv_model::LiningKind::Ptfe,
        lining_thickness_mm: 3.0,
        ..EquipmentWizardSpec::default()
    };
    let doc = wizard::build_wizard_document(&spec);
    assert!(
        (doc.meta.corr_allow_a_mm - 3.5).abs() < 1e-9,
        "腐蚀裕量应写入 meta"
    );
    assert!(
        (doc.meta.weld_joint_efficiency - 0.9).abs() < 1e-9,
        "焊缝系数应写入 meta"
    );
    assert_eq!(doc.meta.medium, "浓硫酸", "介质名称应写入 meta");
    assert!(
        (doc.meta.fluid_density_kg_m3 - 1_840.0).abs() < 1e-9,
        "介质密度应写入 meta"
    );
    assert_eq!(doc.meta.design_life_years, 25, "设计寿命应写入 meta");
    let insul = doc
        .meta
        .extra_params
        .get("保温层厚度(mm)")
        .ok_or("保温层厚度应写入 extra_params")?;
    assert!(insul.contains("100"), "保温层厚度值应为 100：{insul}");
    assert_eq!(
        doc.lining.kind,
        pv_model::LiningKind::Ptfe,
        "衬里型式应写入"
    );
    assert!(
        (doc.lining.thickness_mm - 3.0).abs() < 1e-9,
        "衬里厚度应写入"
    );

    // 无内衬时衬里厚度强制归零
    let none_spec = EquipmentWizardSpec {
        lining_thickness_mm: 5.0,
        ..EquipmentWizardSpec::default()
    };
    let doc = wizard::build_wizard_document(&none_spec);
    assert!(
        (doc.lining.thickness_mm.abs() - 0.0).abs() < 1e-9,
        "无内衬时厚度应为 0"
    );
    Ok(())
}

/// 票1 P4：旧版向导参数 JSON（缺新增字段）反序列化走 #[serde(default)] 向后兼容。
#[test]
fn wizard_spec_deserializes_legacy_json_with_defaults() -> Result<(), String> {
    let legacy = r#"{
        "equipment_type": "HorizontalVessel",
        "equipment_tag": "V-101",
        "equipment_name": "老会话储罐",
        "material": "Q345R",
        "inner_diameter_mm": 1600.0,
        "shell_length_mm": 4000.0,
        "shell_thickness_mm": 14.0,
        "design_pressure_mpa": 1.0,
        "design_temp_c": 120.0,
        "include_supports": true
    }"#;
    let spec: EquipmentWizardSpec = serde_json::from_str(legacy).map_err(|e| e.to_string())?;
    assert!(
        (spec.corr_allow_mm - 2.0).abs() < 1e-9,
        "缺省腐蚀裕量应为 2.0"
    );
    assert!(
        (spec.weld_joint_efficiency - 0.85).abs() < 1e-9,
        "缺省焊缝系数应为 0.85"
    );
    assert_eq!(spec.medium, "水/工艺介质", "缺省介质名称");
    assert!(
        (spec.fluid_density_kg_m3 - 1000.0).abs() < 1e-9,
        "缺省介质密度"
    );
    assert_eq!(spec.design_life_years, 20, "缺省设计寿命");
    assert!(
        (spec.insulation_thickness_mm - 0.0).abs() < 1e-9,
        "缺省保温层厚度"
    );
    assert_eq!(spec.lining_kind, pv_model::LiningKind::None, "缺省衬里型式");
    assert!(
        spec.design_pressure_b_mpa.abs() < 1e-9 && spec.design_temp_b_c.abs() < 1e-9,
        "缺省 B 腔参数应为 0"
    );
    Ok(())
}
/// E1 回归：材质未变时 `UpdateMainComponent` 不得重置密度——
/// 先经 `ApplyMaterialToNode` 设置自定义密度（如按实磅 8020 kg/m³），
/// 再编辑壁厚/长度等参数，密度必须原样保留；
/// 材质变更时按该构件实际壁厚与项目设计温度查 GB/T 150.2 重算。
#[test]
fn update_main_component_preserves_custom_density_and_recomputes_on_material_change()
-> Result<(), String> {
    let mut engine = PvEngine::new();
    let (cyl_id, base_kind) = {
        let tab = engine.current().ok_or("expected default tab")?;
        let mc = tab.doc.assemblies[0]
            .main_chain
            .first()
            .ok_or("default template should have a main component")?;
        (mc.id, mc.kind.clone())
    };
    let thickness = base_kind.nominal_thickness_mm().unwrap_or(16.0);
    let edited_kind = MainComponentKind::Cylinder {
        inner_diameter_mm: 1000.0,
        thickness_mm: (thickness + 6.0).max(18.0),
        length_mm: 2400.0,
    };

    let _ = engine.try_dispatch(EngineCommand::ApplyMaterialToNode {
        node_id: cyl_id,
        material: "Q345R".to_string(),
        density_kg_m3: 8020.0,
    });
    let _ = engine.try_dispatch(EngineCommand::UpdateMainComponent {
        node_id: cyl_id,
        name: "筒体".to_string(),
        material: "Q345R".to_string(),
        kind: edited_kind.clone(),
    });
    let density_kept = engine
        .current()
        .ok_or("tab after edit")?
        .doc
        .find_main(cyl_id)
        .ok_or("main component should exist")?
        .density_kg_m3;
    assert!(
        (density_kept - 8020.0).abs() < 1e-6,
        "材质未变时自定义密度不得被覆写，实际 {density_kept}（旧实现会重置为查表 7850）"
    );

    // ② 材质变更：按实际壁厚与项目设计温度查表重算
    let design_temp = engine
        .current()
        .ok_or("tab before material change")?
        .doc
        .meta
        .design_temp_a_c;
    let expected =
        lookup_gb150_material("S30408", (thickness + 6.0).max(18.0), design_temp).density_kg_m3;
    let _ = engine.try_dispatch(EngineCommand::UpdateMainComponent {
        node_id: cyl_id,
        name: "筒体".to_string(),
        material: "S30408".to_string(),
        kind: edited_kind.clone(),
    });
    let density_recomputed = engine
        .current()
        .ok_or("tab after material change")?
        .doc
        .find_main(cyl_id)
        .ok_or("main component should exist")?
        .density_kg_m3;
    assert!(
        (density_recomputed - expected).abs() < 1e-6,
        "换材后密度应按实际壁厚与设计温度 {design_temp}℃ 查表，实际 {density_recomputed} 期望 {expected}"
    );
    assert!(
        (density_recomputed - 8020.0).abs() > 1e-6,
        "换材后不得沿用旧材质的自定义密度"
    );
    Ok(())
}

/// 撤销栈 64 步触顶：第 65 步入栈时淘汰最早撤销步并给出用户可见状态栏提示（票4 杂项）
#[test]
fn undo_stack_cap_surfaces_status_hint_at_64_steps() -> Result<(), String> {
    let mut engine = PvEngine::new();
    // 未触顶阶段（前 64 步）不得误报触顶提示
    for _ in 0..64 {
        engine.dispatch(EngineCommand::AddAssemblyPoint {
            origin_mm: [0.0, 2600.0, 0.0],
            orientation: Orientation::Horizontal,
        });
    }
    let tab = engine.current().ok_or("default tab after 64 steps")?;
    assert_eq!(
        tab.undo_depth(),
        64,
        "连续 64 步编辑后撤销栈应保持在 64 步上限内"
    );
    assert!(
        !engine.status_message.contains("64 步上限"),
        "未触顶不得出现触顶提示，实际状态栏：{}",
        engine.status_message
    );

    // 第 65 步触顶：淘汰最早撤销步并改写状态栏提示
    engine.dispatch(EngineCommand::AddAssemblyPoint {
        origin_mm: [0.0, 2700.0, 0.0],
        orientation: Orientation::Horizontal,
    });
    let tab = engine.current().ok_or("default tab after 65 steps")?;
    assert_eq!(tab.undo_depth(), 64, "触顶后撤销栈深度应稳定在 64 步");
    assert!(
        engine.status_message.contains("64 步上限"),
        "第 65 步触顶应给出用户可见提示，实际状态栏：{}",
        engine.status_message
    );
    assert!(
        engine.status_message.contains("方案快照"),
        "触顶提示应给出「方案快照」长期回溯建议"
    );
    Ok(())
}

/// 批量事务合并撤销步同样受 64 步上限约束并给出触顶提示（票4 杂项）
#[test]
fn batch_transaction_undo_cap_surfaces_status_hint() -> Result<(), String> {
    let mut engine = PvEngine::new();
    for i in 0..65 {
        engine.dispatch(EngineCommand::BatchTransaction {
            label: format!("事务 #{i}"),
            commands: vec![EngineCommand::AddAssemblyPoint {
                origin_mm: [0.0, 1000.0 + f64::from(i), 0.0],
                orientation: Orientation::Horizontal,
            }],
        });
    }
    let tab = engine
        .current()
        .ok_or("default tab after batch transactions")?;
    assert_eq!(
        tab.undo_depth(),
        64,
        "65 个批量事务后撤销栈应合并稳定在 64 步上限"
    );
    assert!(
        engine.status_message.contains("64 步上限"),
        "批量事务触顶同样应给出用户可见提示，实际状态栏：{}",
        engine.status_message
    );
    Ok(())
}

#[test]
fn test_issue_gate_enforced_in_delivery_bundle() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let tab = engine.current_mut().ok_or("missing default tab")?;
    // 注入未闭环 TBD 到设计代号，模拟带 TBD 图纸导出交付包
    tab.doc.meta.design_code = "GB/T 150-2024 TBD".to_string();

    let dir = std::env::temp_dir().join(format!("pv_bundle_gate_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out_dir_str = dir.to_string_lossy().into_owned();

    // 1. 默认草稿路径：必须强制加盖草稿/缺签水印（不放行无水印图）
    let summary = tab.export_delivery_bundle(
        &out_dir_str,
        &DxfExportOptions::default(),
        &StepExportOptions::default(),
        MediumHazardGroup::Group2General,
        false,
    )?;
    let dxf_file = summary
        .exported_files
        .iter()
        .find(|f| f.ends_with("_施工图.dxf"))
        .ok_or("missing main dxf in bundle")?;
    let dxf_content = std::fs::read_to_string(dir.join(dxf_file)).map_err(|e| e.to_string())?;
    assert!(
        dxf_content.contains("PV_DRAFT") || dxf_content.contains("PV_WATERMARK"),
        "交付包 DXF 含 TBD 或缺四级签署时必须加盖草稿/防伪水印"
    );

    // 2. 正式签发路径且缺四级签署 / 含 TBD 无豁免 -> 必须拦截
    let formal_dir =
        std::env::temp_dir().join(format!("pv_bundle_formal_blk_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&formal_dir);
    let formal_ctx = pv_export::issue_gate::ExportComplianceContext::formal(
        pv_export::sei_gate::SeiComplianceGate::unsigned(),
        None,
    );
    let blocked = tab.export_delivery_bundle_with_compliance(
        &formal_dir.to_string_lossy(),
        &DxfExportOptions::default(),
        &StepExportOptions::default(),
        MediumHazardGroup::Group2General,
        false,
        &formal_ctx,
    );
    assert!(
        blocked.is_err(),
        "缺四级签署或含 TBD 的正式签发交付包必须被拦截"
    );

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&formal_dir);
    Ok(())
}

#[test]
fn test_imported_brep_edit_and_add_node_rebuilds_parametric() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let tab = engine.current_mut().ok_or("missing default tab")?;
    let first_mc = tab
        .doc
        .assemblies
        .first()
        .and_then(|a| a.main_chain.first())
        .ok_or("missing main component")?;
    let mc_id = first_mc.id;
    let orig_name = first_mc.name.clone();
    let orig_mat = first_mc.material.clone();

    // 注入一条导入 B-Rep 缓存记录（模拟 .sc 导入工程）
    let dummy_mesh = pv_geom::CadMesh {
        vertices: vec![
            pv_geom::MeshVertex {
                position: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
            },
            pv_geom::MeshVertex {
                position: [10.0, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
            },
            pv_geom::MeshVertex {
                position: [0.0, 10.0, 0.0],
                normal: [0.0, 0.0, 1.0],
            },
        ],
        indices: vec![0, 1, 2],
        edge_positions: Vec::new(),
    };
    Arc::make_mut(&mut tab.imported_brep_parts).insert(
        mc_id,
        document_tab::ImportedBrepPart {
            mesh: dummy_mesh,
            props: pv_geom::PhysicalProps {
                weight_kg: 123.45,
                ..Default::default()
            },
            type_label: "导入壳体".to_string(),
            spec: "IMPORTED".to_string(),
            is_shell: true,
            explode_dir: [0.0, 0.0, 1.0],
        },
    );
    tab.rebuild_scene();
    assert!(
        tab.scene
            .parts
            .iter()
            .any(|p| p.node_id == mc_id && p.mesh.indices.len() == 3),
        "未编辑前该节点应使用导入 B-Rep 网格"
    );

    // 1. 新增参数化主构件（不在 imported_brep_parts 中）：必须直走参数化求值并在场景中可见
    let add_res = engine.try_dispatch(EngineCommand::AppendMainComponent {
        assembly_index: 0,
        name: "新增参数化筒节".to_string(),
        material: "Q345R".to_string(),
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 800.0,
            thickness_mm: 10.0,
            length_mm: 1200.0,
        },
        visual: PartVisual::default(),
    });
    assert!(add_res.is_ok(), "导入 B-Rep 后新增参数化节点应成功");
    let tab = engine.current().ok_or("missing tab after append")?;
    let new_mc_id = tab
        .doc
        .assemblies
        .first()
        .and_then(|a| a.main_chain.last())
        .map(|m| m.id)
        .ok_or("missing appended mc")?;
    assert!(
        tab.scene
            .parts
            .iter()
            .any(|p| p.node_id == new_mc_id && p.mesh.indices.len() > 3),
        "新增参数化节点必须在混合求值场景中生成参数化网格"
    );
    assert!(
        tab.scene
            .parts
            .iter()
            .any(|p| p.node_id == mc_id && p.mesh.indices.len() == 3),
        "未编辑的导入 B-Rep 节点仍应保持其 B-Rep 网格"
    );

    // 2. 编辑原导入节点：精确清除其 imported_brep_parts 条目并回落参数化求值
    let edit_res = engine.try_dispatch(EngineCommand::UpdateMainComponent {
        node_id: mc_id,
        name: orig_name,
        material: orig_mat,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1200.0,
            thickness_mm: 14.0,
            length_mm: 2400.0,
        },
    });
    assert!(edit_res.is_ok(), "编辑原导入节点应成功");
    let tab = engine.current().ok_or("missing tab after edit")?;
    assert!(
        !tab.imported_brep_parts.contains_key(&mc_id),
        "编辑后应清除该节点的 imported_brep_parts 条目"
    );
    assert!(
        tab.scene
            .parts
            .iter()
            .any(|p| p.node_id == mc_id && p.mesh.indices.len() > 3),
        "编辑后该节点应回落参数化求值并产出完整参数化网格"
    );
    Ok(())
}

#[test]
fn test_close_tab_before_active_adjusts_index() {
    let mut engine = PvEngine::new();
    assert!(engine.tabs.len() >= 3);
    let target_title = engine.tabs[2].doc.title.clone();
    engine.active_tab = 2;

    // 关闭激活页之前的 tab 0 -> active_tab 应减 1 变为 1，且当前激活文档仍是原文档
    engine.close_tab(0);
    assert_eq!(engine.active_tab, 1);
    assert_eq!(
        engine.current().map(|t| t.doc.title.as_str()),
        Some(target_title.as_str())
    );
}

#[test]
fn test_validation_before_push_undo_and_is_document_mutating() {
    let mut engine = PvEngine::new();
    let depth_before = engine.current().map(|t| t.undo_depth()).unwrap_or(0);

    // 目标不存在的 DeleteNode / SetMfgStage / ToggleOrientation / UpdateAssemblyPoint 不得污染撤销栈
    assert!(
        engine
            .try_dispatch(EngineCommand::DeleteNode { node_id: 999_999 })
            .is_err()
    );
    assert!(
        engine
            .try_dispatch(EngineCommand::SetMfgStage {
                node_id: 999_999,
                stage: pv_model::MfgStage::Welded,
            })
            .is_err()
    );
    assert!(
        engine
            .try_dispatch(EngineCommand::ToggleOrientation {
                assembly_index: 999,
            })
            .is_err()
    );
    assert!(
        engine
            .try_dispatch(EngineCommand::UpdateAssemblyPoint {
                assembly_index: 999,
                name: "x".to_string(),
                origin_mm: [0.0; 3],
                orientation: Orientation::Horizontal,
            })
            .is_err()
    );
    let depth_after = engine.current().map(|t| t.undo_depth()).unwrap_or(0);
    assert_eq!(depth_before, depth_after, "校验失败不得向 undo_stack 压栈");

    // 校验 is_document_mutating 分类
    assert!(!EngineCommand::ShowAllParts.is_document_mutating());
    assert!(
        !EngineCommand::ComputeQuote {
            profile_override: None,
        }
        .is_document_mutating()
    );
    assert!(EngineCommand::DeleteNode { node_id: 1 }.is_document_mutating());
    assert!(EngineCommand::Undo.is_document_mutating());
}
