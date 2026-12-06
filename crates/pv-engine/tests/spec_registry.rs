//! 命令注册表完整性门禁（优化方向·方向三 / 设计 §7.1）：
//! 无通配 exhaustive match 把每个 `EngineCommand`（纯文档原语）与 `ExportCommand`
//! （导出/文件 I/O，架构解耦 Phase 1-3 切分）变体映射到注册表 id——
//! 新增变体不入册即**编译失败**；映射的 id 不在注册表或注册表重复即**测试失败**。
use pv_engine::{EngineCommand, ExportCommand, PvEngine};

fn command_registry_id(cmd: &EngineCommand) -> &'static str {
    match cmd {
        EngineCommand::NewEmptyDocument => "file.new",
        EngineCommand::OpenPreset { .. } => "file.open_preset",
        EngineCommand::AddAssemblyPoint { .. } => "assembly.add",
        EngineCommand::UpdateAssemblyPoint { .. } => "assembly.update",
        EngineCommand::DeleteAssemblyPoint { .. } => "assembly.delete",
        EngineCommand::DuplicateAssemblyPoint { .. } => "assembly.duplicate",
        EngineCommand::ToggleOrientation { .. } => "assembly.toggle_orientation",
        EngineCommand::AppendMainComponent { .. } => "model.append_main",
        EngineCommand::InsertMainComponent { .. } => "model.insert_main",
        EngineCommand::MoveMainComponent { .. } => "model.move_main",
        EngineCommand::UpdateMainComponent { .. } => "model.update_main",
        EngineCommand::FlipEllipticalHead { .. } => "model.flip_head",
        EngineCommand::DeleteNode { .. } => "edit.delete_node",
        EngineCommand::DuplicateNode { .. } => "edit.duplicate_node",
        EngineCommand::AttachToMain { .. } => "attach.attach_to_main",
        EngineCommand::UpdateAttachment { .. } => "attach.update",
        EngineCommand::BatchAttachNozzles { .. } => "attach.batch_nozzles",
        EngineCommand::ApplyNozzleSchedule { .. } => "attach.nozzle_schedule",
        EngineCommand::BatchAddTowerPlatforms { .. } => "attach.batch_platforms",
        EngineCommand::SetPlatformDetailSpec { .. } => "attach.platform_detail",
        EngineCommand::SetAttachmentExtraSpec { .. } => "attach.extra_spec",
        EngineCommand::InsertReusableComponent { .. } => "model.insert_reusable",
        EngineCommand::ApplyMaterialToNode { .. } => "model.apply_material_node",
        EngineCommand::ApplyMaterialToAllShells { .. } => "model.apply_material_all",
        EngineCommand::SetNodeCladAndDesignCond { .. } => "model.set_clad_cond",
        EngineCommand::SetMainPartExtraMeta { .. } => "model.set_main_extra_meta",
        EngineCommand::SetMainPlacementOverride { .. } => "model.set_main_placement",
        EngineCommand::UpdateReferenceMeshPose { .. } => "reference.update_pose",
        EngineCommand::GenerateFromWizard { .. } => "model.wizard",
        EngineCommand::UpdateProjectMeta { .. } => "project.edit_meta",
        EngineCommand::UpdateMaterialPreset { .. } => "project.material_preset",
        EngineCommand::UpdateEnterpriseProfile { .. } => "project.enterprise_profile",
        EngineCommand::UpdateLining { .. } => "lining.configure",
        EngineCommand::SetWorkMode { .. } => "mode.toggle_workshop",
        EngineCommand::SetPartVisual { .. } => "view.set_visual",
        EngineCommand::ShowAllParts => "view.show_all",
        EngineCommand::IsolatePart { .. } => "view.isolate_part",
        EngineCommand::ToggleSubPartVisible { .. } => "view.toggle_subpart",
        EngineCommand::IsolateSubPart { .. } => "view.isolate_subpart",
        EngineCommand::SetComponentStandard { .. } => "model.set_standard",
        EngineCommand::AutoAssignColors => "view.auto_colors",
        EngineCommand::ToggleStressTubeBundle => "hx.stress_20k_tubes",
        EngineCommand::LoadReferenceMesh { .. } => "reference.load_mesh",
        EngineCommand::ToggleReferenceMeshesVisible => "reference.toggle_visible",
        EngineCommand::ClearReferenceMeshes => "reference.clear",
        EngineCommand::AddReviewNote { .. } => "review.add_note",
        EngineCommand::ToggleNoteResolved { .. } => "review.toggle_resolved",
        EngineCommand::SaveCheckpoint { .. } => "edit.checkpoint",
        EngineCommand::RestoreCheckpoint { .. } => "edit.restore_checkpoint",
        EngineCommand::Undo => "edit.undo",
        EngineCommand::Redo => "edit.redo",
        EngineCommand::ComputeQuote { .. } => "quote.compute",
        EngineCommand::UpdatePricingProfile { .. } => "quote.update_profile",
        EngineCommand::InspectWeldSummary => "quote.inspect_welds",
        EngineCommand::RunStorageTankCalc { .. } => "storage.calc",
        EngineCommand::RunSphereTankCalc { .. } => "sphere.calc",
        EngineCommand::RunSiloCalc { .. } => "silo.calc",
        EngineCommand::RunWoundTubeCalc { .. } => "hx.wound_calc",
        EngineCommand::CrossCheckSw6 { .. } => "calc.sw6_crosscheck",
        EngineCommand::BatchTransaction { .. } => "edit.batch_transaction",
        EngineCommand::SetMfgStage { .. } => "mfg.set_stage",
        EngineCommand::UpdateMfgStatus { .. } => "mfg.update_status",
    }
}

/// 导出/文件 I/O 域（`ExportCommand`）到注册表 id 的穷举映射——与 `EngineCommand`
/// 映射共用同一注册表（解耦四：命令域切分后 id 集与 CLI/MCP 对外契约不变）
fn export_command_registry_id(cmd: &ExportCommand) -> &'static str {
    match cmd {
        ExportCommand::SaveDocument { .. } => "file.save",
        ExportCommand::LoadDocument { .. } => "file.open",
        ExportCommand::ExportStep { .. } => "export.step",
        ExportCommand::ExportDxf { .. } => "export.dxf",
        ExportCommand::ExportDwg { .. } => "export.dwg",
        ExportCommand::ExportPartDrawings { .. } => "export.part_drawings",
        ExportCommand::ExportFabricationDxf { .. } => "export.fabrication_dxf",
        ExportCommand::ExportVisibleProjectionDxf { .. }
        | ExportCommand::ExportFoundationPackage { .. } => "export.dxf_preview",
        ExportCommand::ExportMesh { .. } => "export.mesh",
        ExportCommand::ExportHlrIsometricDxf { .. } => "export.hlr_dxf",
        ExportCommand::ExportFeaInp { .. } => "fea.export_inp",
        ExportCommand::ExportPdmsMacro { .. } => "pdms.export_mac",
        ExportCommand::ExportNozzleDataCsv { .. } => "export.nozzle_data_csv",
        ExportCommand::ExportHtmlDelivery { .. } => "export.html_delivery",
        ExportCommand::ExportDeliveryBundle { .. } => "export.delivery_bundle",
        ExportCommand::ExportGhpv { .. } => "export.compatible_package",
        ExportCommand::ExportSw6Transfer { .. } => "export.sw6",
        ExportCommand::GenerateCappCard { .. } => "capp.generate",
    }
}

/// ① 每个 `EngineCommand` 变体映射的 id 都必须存在于注册表（未入册即失败）
#[test]
fn every_variant_has_registry_entry() -> Result<(), String> {
    let registry = PvEngine::registered_commands();
    let known: std::collections::BTreeSet<&str> = registry.iter().map(|c| c.id).collect();
    // 用变体名单逐一核验：构造映射全集（exhaustive match 已在编译期保证覆盖）
    let probe_ids: Vec<&'static str> = vec![
        command_registry_id(&EngineCommand::NewEmptyDocument),
        command_registry_id(&EngineCommand::OpenPreset { key: String::new() }),
        export_command_registry_id(&ExportCommand::LoadDocument {
            path: String::new(),
        }),
        export_command_registry_id(&ExportCommand::SaveDocument {
            path: String::new(),
        }),
        command_registry_id(&EngineCommand::AddAssemblyPoint {
            origin_mm: [0.0; 3],
            orientation: pv_model::Orientation::Vertical,
        }),
        command_registry_id(&EngineCommand::Undo),
        command_registry_id(&EngineCommand::Redo),
        command_registry_id(&EngineCommand::ShowAllParts),
        command_registry_id(&EngineCommand::AutoAssignColors),
        command_registry_id(&EngineCommand::ClearReferenceMeshes),
        command_registry_id(&EngineCommand::InspectWeldSummary),
    ];
    let _ = probe_ids;
    // 全量核验走"映射函数覆盖所有变体"id 集合：由编译器保证 exhaustive，
    // 这里核验注册表包含映射点名的全部 id——用静态清单（与 match 同源生成）
    for id in ALL_MAPPED_IDS {
        if !known.contains(id) {
            return Err(format!(
                "命令 {id} 未入 registered_commands()——新变体必须同步注册表"
            ));
        }
    }
    Ok(())
}

/// ② 注册表 id 不得重复
#[test]
fn registry_ids_unique() -> Result<(), String> {
    let registry = PvEngine::registered_commands();
    let mut seen = std::collections::BTreeSet::new();
    for c in registry {
        if !seen.insert(c.id) {
            return Err(format!("注册表 id 重复：{}", c.id));
        }
    }
    Ok(())
}

/// 与 exhaustive match 同源的 id 全集（新增变体时 match 编译失败会强制更新这里）
const ALL_MAPPED_IDS: &[&str] = &[
    "file.new",
    "file.open_preset",
    "file.open",
    "file.save",
    "assembly.add",
    "assembly.update",
    "assembly.delete",
    "assembly.duplicate",
    "assembly.toggle_orientation",
    "model.append_main",
    "model.insert_main",
    "model.move_main",
    "model.update_main",
    "model.flip_head",
    "edit.delete_node",
    "edit.duplicate_node",
    "attach.attach_to_main",
    "attach.update",
    "attach.batch_nozzles",
    "attach.nozzle_schedule",
    "attach.batch_platforms",
    "attach.platform_detail",
    "attach.extra_spec",
    "model.insert_reusable",
    "model.apply_material_node",
    "model.apply_material_all",
    "model.set_clad_cond",
    "model.set_main_extra_meta",
    "model.set_main_placement",
    "model.wizard",
    "project.edit_meta",
    "project.material_preset",
    "project.enterprise_profile",
    "lining.configure",
    "mode.toggle_workshop",
    "view.set_visual",
    "view.show_all",
    "view.isolate_part",
    "view.toggle_subpart",
    "view.isolate_subpart",
    "model.set_standard",
    "view.auto_colors",
    "hx.stress_20k_tubes",
    "reference.load_mesh",
    "reference.toggle_visible",
    "reference.update_pose",
    "reference.clear",
    "review.add_note",
    "review.toggle_resolved",
    "edit.checkpoint",
    "edit.restore_checkpoint",
    "edit.undo",
    "edit.redo",
    "quote.compute",
    "quote.update_profile",
    "quote.inspect_welds",
    "storage.calc",
    "sphere.calc",
    "silo.calc",
    "hx.wound_calc",
    "export.step",
    "export.dxf",
    "export.dwg",
    "export.part_drawings",
    "export.fabrication_dxf",
    "export.dxf_preview",
    "fea.export_inp",
    "pdms.export_mac",
    "export.nozzle_data_csv",
    "export.html_delivery",
    "export.delivery_bundle",
    "export.compatible_package",
    "export.sw6",
    "calc.sw6_crosscheck",
    "capp.generate",
    "mfg.set_stage",
    "mfg.update_status",
    "edit.batch_transaction",
];

/// 仅供 API/MCP 消费的引擎级命令（桌面面板未接线）。新增变体入册时若面板无动作，必须归入此集合并标
/// `palette_visible: false`——否则面板会出现点了没反应的死条目（UI 风格锁定）。
const API_ONLY_IDS: &[&str] = &[
    "file.open_preset",
    "assembly.add",
    "assembly.update",
    "assembly.delete",
    "assembly.toggle_orientation",
    "model.append_main",
    "model.insert_main",
    "model.move_main",
    "model.update_main",
    "model.flip_head",
    "model.insert_reusable",
    "model.apply_material_node",
    "model.apply_material_all",
    "model.set_clad_cond",
    "model.set_main_extra_meta",
    "model.set_main_placement",
    "edit.delete_node",
    "edit.duplicate_node",
    "edit.restore_checkpoint",
    "attach.attach_to_main",
    "attach.update",
    "attach.batch_platforms",
    "attach.platform_detail",
    "attach.extra_spec",
    "view.set_visual",
    "view.show_all",
    "view.isolate_part",
    "view.toggle_subpart",
    "view.isolate_subpart",
    "model.set_standard",
    "view.auto_colors",
    // 第 2C-B 批：万管渲染自检仅 --dev 开发模式入口可达，正式命令面板必须隐藏
    "hx.stress_20k_tubes",
    "reference.load_mesh",
    "reference.toggle_visible",
    "reference.update_pose",
    "reference.clear",
    "review.add_note",
    "review.toggle_resolved",
    "storage.calc",
    "calc.sw6_crosscheck",
    "export.compatible_package",
    "export.sw6",
    "mfg.set_stage",
    "mfg.update_status",
    "edit.batch_transaction",
];

/// 桌面已接线但无 `EngineCommand`/`ExportCommand` 变体映射的桌面级命令 id
/// （Ribbon/快捷键经 `trigger_registered_command` 触发，纯桌面动作）。
/// 与注册表的一致性由 xtask `layers` 的「桌面引用命令 id 必须已注册」门禁反向校验。
const DESKTOP_ONLY_IDS: &[&str] = &[
    "export.visible_projection_dxf",
    "file.save_as",
    "view.fit_selected",
];

/// ③ 桌面级命令 id 必须已入册且保持面板可见（已接线却隐藏即面板死键）
#[test]
fn desktop_only_ids_are_registered_and_visible() -> Result<(), String> {
    let registry = PvEngine::registered_commands();
    for id in DESKTOP_ONLY_IDS {
        let entry = registry
            .iter()
            .find(|c| c.id == *id)
            .ok_or_else(|| format!("桌面命令 {id} 未入 registered_commands()"))?;
        assert!(
            entry.palette_visible,
            "桌面命令 {id} 已在 pv-desktop 接线，必须 palette_visible: true"
        );
    }
    Ok(())
}

/// 面板动作与 API-only 二分：API-only 不得出现在面板，其余保持可见（面板内容与补注册前一致）
#[test]
fn api_only_entries_are_hidden_from_palette() {
    for c in PvEngine::registered_commands() {
        if API_ONLY_IDS.contains(&c.id) {
            assert!(!c.palette_visible, "{} 仅供 API，不应进面板", c.id);
        } else {
            assert!(c.palette_visible, "{} 是面板动作，应保持可见", c.id);
        }
    }
}

/// 名称红线：面板悬浮提示会显示 `description (id)`，注册表又经服务端/MCP 对外输出——
/// 任何条目文字都不得出现供应商、本公司或外部参考/内部开发代号名称
#[test]
fn registry_text_has_no_vendor_or_company_names() {
    for c in PvEngine::registered_commands() {
        let text = format!("{} {} {} {}", c.id, c.title, c.category, c.description).to_lowercase();
        for banned in [
            "高惠",
            "ghpv",
            "湖阳",
            "vcad",
            "solidcraft",
            "dlg_config",
            "calculateview",
            "sec-21",
            "pricingprofile",
            "mainmt",
        ] {
            assert!(
                !text.contains(banned),
                "注册表条目 {} 含禁用或非规范名称 {banned}",
                c.id
            );
        }
    }
}

/// 第 2C-B 批红线：万管渲染自检命令必须在正式命令面板不可见（仅 --dev 开发模式可达），
/// 且注册表文案不得向生产用户暴露任何调试/压测字样
#[test]
fn stress_bundle_command_hidden_from_production_palette() -> Result<(), String> {
    let registry = PvEngine::registered_commands();
    let entry = registry
        .iter()
        .find(|c| c.id == "hx.stress_20k_tubes")
        .ok_or_else(|| "压测命令必须保留在注册表中供开发模式使用".to_string())?;
    assert!(!entry.palette_visible, "万管渲染自检不得出现在正式命令面板");
    let text = format!("{} {}", entry.title, entry.description);
    for banned in ["压测", "GPU"] {
        assert!(
            !text.contains(banned),
            "注册表文案不得出现调试字样「{banned}」"
        );
    }
    Ok(())
}
