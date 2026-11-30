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
    assert_eq!(summary.exported_files.len(), 12);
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

    // ⑤ 经 EngineCommand 分发不应 panic，且状态栏给出结论
    let mut engine = PvEngine::default();
    engine.dispatch(EngineCommand::CrossCheckSw6 {
        sw6_json_path: "output/__nonexistent__.json".to_string(),
    });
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
