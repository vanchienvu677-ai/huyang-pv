//! HuyangPV AI 工具具体执行逻辑（对齐 SolidCraft：自检闭环 · 批量原子回滚 · 参数试算 · 精确测距）

use super::skill_ref::skill_reference_text;
use super::{AiToolContext, AiToolResult, resolve_workspace_path_in};
use pv_calc::validation::IssueSeverity;
use pv_engine::{
    DwgExportOptions, DwgVersion, DxfExportOptions, DxfTextEncoding, EngineCommand, ExportCommand,
    FabricationDxfOptions, HlrDxfOptions, HlrViewPreset, MeshExportFormat, MeshExportOptions,
    MeshExportQuality, PvEngine, StepExportMode, StepExportOptions, export_command_path_fields,
};
use pv_fab_quote::PricingProfile;
use pv_geom::{Aabb, mesh_pair_clearance_mm};
use pv_kernel::RenderPart;
use pv_model::NodeId;
use pv_viewport::{DisplayMode, StandardView, save_headless_png};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Instant;

#[cfg(test)]
mod tests;

pub(super) fn dispatch_inner(
    engine: &mut PvEngine,
    name: &str,
    args: &Value,
    ctx: &AiToolContext<'_>,
) -> Result<AiToolResult, (i32, String)> {
    let mut touched_node_id: Option<NodeId> = None;
    let mut summary_line = format!("完成工具 {name}");

    let payload: Value = match name {
        "skill_reference" => {
            let topic = args
                .get("topic")
                .or_else(|| args.get("skill"))
                .and_then(Value::as_str)
                .unwrap_or("overview");
            skill_reference_text(topic)
        }
        "list_commands" => handle_list_commands(args)?,
        "describe_command" => handle_describe_command(args)?,
        "inspect_design" => handle_inspect_design(engine, args)?,
        "measure" => handle_measure(engine, args, &mut summary_line)?,
        "batch" => return handle_batch(engine, args, ctx),
        "check_parameters" => return handle_check_parameters(engine, args, ctx),
        "undo" => {
            let _ = engine.try_dispatch(EngineCommand::Undo);
            summary_line = engine.status_message.clone();
            json!({ "ok": true, "status": engine.status_message })
        }
        "redo" => {
            let _ = engine.try_dispatch(EngineCommand::Redo);
            summary_line = engine.status_message.clone();
            json!({ "ok": true, "status": engine.status_message })
        }
        "save_checkpoint" => {
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("AI检查点")
                .to_string();
            let outcome = match engine.try_dispatch(EngineCommand::SaveCheckpoint { label }) {
                Ok(outcome) => outcome,
                Err(err) => outcome_from_error(engine, &err),
            };
            summary_line = outcome.message.clone();
            json!({ "ok": outcome.ok, "status": outcome.message })
        }
        "restore_checkpoint" => {
            let index = args
                .get("index")
                .and_then(Value::as_u64)
                .map(|v| v as usize)
                .unwrap_or(0);
            let outcome = match engine.try_dispatch(EngineCommand::RestoreCheckpoint { index }) {
                Ok(outcome) => outcome,
                Err(err) => outcome_from_error(engine, &err),
            };
            summary_line = outcome.message.clone();
            json!({ "ok": outcome.ok, "status": outcome.message })
        }
        "documents" => {
            let tabs: Vec<Value> = engine
                .tabs
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    json!({
                        "index": i,
                        "active": i == engine.active_tab,
                        "title": t.doc.title,
                        "equipment_tag": t.doc.meta.equipment_tag,
                        "source_path": t.source_path,
                        "dirty": t.doc.dirty,
                        "node_count": t.doc.total_node_count(),
                    })
                })
                .collect();
            json!({ "active_tab": engine.active_tab, "documents": tabs })
        }
        "new_design" => {
            if let Some(preset) = args.get("preset").and_then(Value::as_str) {
                let outcome = match engine.try_dispatch(EngineCommand::OpenPreset {
                    key: preset.to_string(),
                }) {
                    Ok(outcome) => outcome,
                    Err(err) => outcome_from_error(engine, &err),
                };
                summary_line = outcome.message.clone();
                json!({ "ok": outcome.ok, "status": outcome.message, "active_tab": outcome.active_tab })
            } else {
                let outcome = match engine.try_dispatch(EngineCommand::NewEmptyDocument) {
                    Ok(outcome) => outcome,
                    Err(err) => outcome_from_error(engine, &err),
                };
                summary_line = outcome.message.clone();
                json!({ "ok": outcome.ok, "status": outcome.message, "active_tab": outcome.active_tab })
            }
        }
        "open" => {
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let path = resolve_path_for_ctx(ctx, raw)?;
            let outcome = engine
                .try_dispatch_export(ExportCommand::LoadDocument {
                    path: path.to_string_lossy().into_owned(),
                })
                .map_err(|err| (-32000, err.to_string()))?;
            summary_line = outcome.message.clone();
            json!({ "ok": true, "status": outcome.message, "active_tab": outcome.active_tab })
        }
        "save" => {
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let path = resolve_path_for_ctx(ctx, raw)?;
            let outcome = engine
                .try_dispatch_export(ExportCommand::SaveDocument {
                    path: path.to_string_lossy().into_owned(),
                })
                .map_err(|err| (-32000, err.to_string()))?;
            summary_line = outcome.message.clone();
            json!({ "ok": true, "status": outcome.message, "path": path.display().to_string() })
        }
        "inspect_tree" => handle_inspect_tree(engine)?,
        "check_clash" => handle_check_clash(engine)?,
        "compute_quote" => handle_compute_quote(engine, args)?,
        "export_step" => {
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let path = resolve_path_for_ctx(ctx, raw)?;
            let mode = match args.get("mode").and_then(Value::as_str) {
                Some("piping_simplified") => StepExportMode::PipingSimplified,
                Some("full_expanded") => StepExportMode::FullExpanded,
                _ => StepExportMode::AssemblyInstanced,
            };
            let path_str = path.display().to_string();
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportStep {
                    path: path_str.clone(),
                    options: StepExportOptions {
                        mode,
                        ..Default::default()
                    },
                })
                .map_err(|err| (-32000, err.to_string()))?;
            summary_line = outcome.message.clone();
            json!({ "path": path_str, "status": outcome.message })
        }
        "export_dxf" => {
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let path = resolve_path_for_ctx(ctx, raw)?;
            let path_str = path.to_string_lossy().into_owned();
            let include_unfold = args
                .get("include_unfold")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportDxf {
                    path: path_str.clone(),
                    options: DxfExportOptions {
                        include_unfold_sheet: include_unfold,
                        ..Default::default()
                    },
                })
                .map_err(|err| (-32000, err.to_string()))?;
            summary_line = outcome.message.clone();
            json!({ "path": path_str, "status": outcome.message })
        }
        "export_dwg" => {
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let path = resolve_path_for_ctx(ctx, raw)?;
            let path_str = path.to_string_lossy().into_owned();
            let include_unfold = args
                .get("include_unfold")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportDwg {
                    path: path_str.clone(),
                    options: DwgExportOptions {
                        dxf_options: DxfExportOptions {
                            include_unfold_sheet: include_unfold,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                })
                .map_err(|err| (-32000, err.to_string()))?;
            summary_line = outcome.message.clone();
            json!({ "path": path_str, "status": outcome.message })
        }
        "export_part_drawings" => {
            let raw = args
                .get("output_dir")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 output_dir 参数".to_string()))?;
            let path = resolve_path_for_ctx(ctx, raw)?;
            let dir_str = path.to_string_lossy().into_owned();
            let also_export_dwg = args
                .get("also_export_dwg")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let selected_part_nos =
                args.get("selected_part_nos")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect::<Vec<_>>()
                    });
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportPartDrawings {
                    output_dir: dir_str.clone(),
                    encoding: DxfTextEncoding::default(),
                    also_export_dwg,
                    dwg_version: DwgVersion::R2018,
                    selected_part_nos,
                })
                .map_err(|err| (-32000, err.to_string()))?;
            summary_line = outcome.message.clone();
            json!({ "output_dir": dir_str, "also_export_dwg": also_export_dwg, "status": outcome.message })
        }
        "export_fabrication_dxf" => {
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let path = resolve_path_for_ctx(ctx, raw)?;
            let path_str = path.to_string_lossy().into_owned();
            let mut options = FabricationDxfOptions::default();
            if let Some(pw) = args.get("plate_width_mm").and_then(Value::as_f64) {
                options.plate_width_mm = pw;
            }
            if let Some(st) = args.get("min_long_seam_stagger_mm").and_then(Value::as_f64) {
                options.min_long_seam_stagger_mm = st;
            }
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportFabricationDxf {
                    path: path_str.clone(),
                    options,
                })
                .map_err(|err| (-32000, err.to_string()))?;
            summary_line = outcome.message.clone();
            json!({ "path": path_str, "status": outcome.message })
        }
        "export_mesh" => {
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let path = resolve_path_for_ctx(ctx, raw)?;
            let format = match args.get("format").and_then(Value::as_str) {
                Some("stl") => MeshExportFormat::StlBinary,
                Some("stla") => MeshExportFormat::StlAscii,
                Some("3mf") => MeshExportFormat::ThreeMf,
                Some("glb") => MeshExportFormat::Glb,
                _ => MeshExportFormat::from_extension(&path),
            };
            let quality = if let Some(c) = args.get("chord_mm").and_then(Value::as_f64) {
                MeshExportQuality::CustomChordMm(c)
            } else {
                match args.get("quality").and_then(Value::as_str) {
                    Some("fine") => MeshExportQuality::Fine,
                    Some("finest") => MeshExportQuality::Finest,
                    _ => MeshExportQuality::Standard,
                }
            };
            let include_fasteners = args
                .get("include_fasteners")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let path_str = path.to_string_lossy().into_owned();
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportMesh {
                    path: path_str.clone(),
                    options: MeshExportOptions {
                        format,
                        quality,
                        y_up_meters: true,
                        include_fasteners,
                    },
                })
                .map_err(|err| (-32000, err.to_string()))?;
            summary_line = outcome.message.clone();
            json!({ "path": path_str, "status": outcome.message })
        }
        "export_hlr_dxf" => {
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let path = resolve_path_for_ctx(ctx, raw)?;
            let view = match args.get("view").and_then(Value::as_str) {
                Some("iso_front_left") => HlrViewPreset::IsoFrontLeft,
                Some("front") => HlrViewPreset::Front,
                Some("top") => HlrViewPreset::Top,
                Some("right") => HlrViewPreset::Right,
                _ => HlrViewPreset::IsoFrontRight,
            };
            let show_hidden_lines = args
                .get("show_hidden_lines")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let path_str = path.to_string_lossy().into_owned();
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportHlrIsometricDxf {
                    path: path_str.clone(),
                    options: HlrDxfOptions {
                        view,
                        show_hidden_lines,
                        ..Default::default()
                    },
                })
                .map_err(|err| (-32000, err.to_string()))?;
            summary_line = outcome.message.clone();
            json!({ "path": path_str, "status": outcome.message })
        }
        "screenshot" => handle_screenshot(engine, args, ctx, &mut summary_line)?,
        "build_from_spec" => {
            let spec_val = args
                .get("spec_json")
                .ok_or_else(|| (-32602, "缺少 spec_json 参数".to_string()))?;
            let spec = pv_model::spec::parse_spec_json(&spec_val.to_string())
                .map_err(|e| (-32602, format!("DesignSpec 解析失败: {e}")))?;
            let report = pv_engine::selfcheck::build_from_spec(engine, &spec)
                .map_err(|e| (-32000, format!("构建失败: {e:?}")))?;
            summary_line = format!("按 DesignSpec 构建完成（converged={}）", report.converged);
            report_summary(&report)
        }
        "extract_spec" => {
            let Some(tab) = engine.current() else {
                return Err((-32000, "当前无激活文档".to_string()));
            };
            let spec = pv_model::spec::extract_spec(&tab.doc, None)
                .map_err(|e| (-32000, format!("反提失败: {e:?}")))?;
            serde_json::to_value(&spec).map_err(|e| (-32603, format!("序列化规格失败: {e}")))?
        }
        "selfcheck" => {
            let spec_val = args
                .get("spec_json")
                .ok_or_else(|| (-32602, "缺少 spec_json 参数".to_string()))?;
            let spec = pv_model::spec::parse_spec_json(&spec_val.to_string())
                .map_err(|e| (-32602, format!("DesignSpec 解析失败: {e}")))?;
            let idx = engine.active_tab;
            let report = pv_engine::selfcheck::run_selfcheck_on_tab(engine, &spec, idx);
            report_summary(&report)
        }
        "export_designspec_schema" => {
            let schema = schemars::schema_for!(pv_model::spec::DesignSpec);
            serde_json::to_value(&schema)
                .map_err(|e| (-32603, format!("序列化 Schema 失败: {e}")))?
        }
        "record_correction" => {
            let field_path = args
                .get("field_path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 field_path".to_string()))?;
            let suggested = args.get("suggested").and_then(Value::as_str).unwrap_or("");
            let confirmed = args.get("confirmed").and_then(Value::as_str).unwrap_or("");
            let root = effective_workspace_root(ctx)?;
            let id = pv_storage::correction_store::append_correction(
                &root, field_path, suggested, confirmed,
            )
            .map_err(|e| (-32000, e))?;
            json!({ "id": id, "stored": "corrections.jsonl（仅本地）" })
        }
        "save_template" => {
            let tmpl_name = args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("未命名底模");
            let Some(tab) = engine.current() else {
                return Err((-32000, "当前无激活文档".to_string()));
            };
            let root = effective_workspace_root(ctx)?;
            let tid =
                pv_storage::template_store::save_template_from_doc(&root, tmpl_name, &tab.doc)
                    .map_err(|e| (-32000, e))?;
            json!({ "template_id": tid })
        }
        "list_templates" => {
            let root = effective_workspace_root(ctx)?;
            pv_storage::template_store::seed_from_presets_if_empty(&root)
                .map_err(|e| (-32000, e))?;
            let list =
                pv_storage::template_store::load_templates(&root).map_err(|e| (-32000, e))?;
            serde_json::to_value(
                list.iter()
                    .map(|t| {
                        json!({
                            "template_id": t.template_id, "name": t.name,
                            "kind": format!("{:?}", t.kind),
                            "di_mm": t.di_mm, "shell_length_mm": t.shell_length_mm,
                            "thickness_mm": t.thickness_mm, "material": t.material,
                        })
                    })
                    .collect::<Vec<_>>(),
            )
            .map_err(|e| (-32603, format!("序列化底模失败: {e}")))?
        }
        "plan_from_template" => {
            let nl = args.get("nl").and_then(Value::as_str).map(str::to_string);
            let csv = args.get("csv").and_then(Value::as_str).map(str::to_string);
            let root = effective_workspace_root(ctx)?;
            pv_storage::template_store::seed_from_presets_if_empty(&root)
                .map_err(|e| (-32000, e))?;
            let templates =
                pv_storage::template_store::load_templates(&root).map_err(|e| (-32000, e))?;
            use crate::planner::Planner as _;
            let spec = crate::planner::TemplatePlanner
                .plan(&crate::planner::PlannerInput { nl, csv, templates })
                .map_err(|e| (-32000, format!("规划失败: {e:?}")))?;
            serde_json::to_value(&spec).map_err(|e| (-32603, format!("序列化规格失败: {e}")))?
        }
        "execute" => {
            let cmd_val = args
                .get("command")
                .ok_or_else(|| (-32602, "缺少 command 参数".to_string()))?;
            // 双命令域解析：纯文档变更原语 → EngineCommand；导出/文件 I/O → ExportCommand
            if let Ok(mut cmd) = serde_json::from_value::<EngineCommand>(cmd_val.clone()) {
                canonicalize_engine_command(&mut cmd, ctx)?;
                touched_node_id = command_target_node_id(&cmd);
                let outcome = engine
                    .try_dispatch(cmd)
                    .map_err(|err| (-32000, err.to_string()))?;
                summary_line = outcome.message.clone();
                json!({
                    "ok": outcome.ok,
                    "status": outcome.message,
                    "active_tab": outcome.active_tab,
                    "scene_revision": outcome.scene_revision,
                })
            } else {
                let mut cmd: ExportCommand = serde_json::from_value(cmd_val.clone())
                    .map_err(|e| (-32602, format!("EngineCommand/ExportCommand 解析失败: {e}")))?;
                canonicalize_export_command(&mut cmd, ctx)?;
                let outcome = engine
                    .try_dispatch_export(cmd)
                    .map_err(|err| (-32000, err.to_string()))?;
                summary_line = outcome.message.clone();
                json!({
                    "ok": outcome.ok,
                    "status": outcome.message,
                    "active_tab": outcome.active_tab,
                    "scene_revision": outcome.scene_revision,
                })
            }
        }
        _ => return Err((-32601, format!("未知工具: {name}"))),
    };

    let enriched = attach_selection_and_undo(payload, engine);
    Ok(AiToolResult {
        payload: enriched,
        touched_node_id,
        summary_line,
    })
}

fn effective_workspace_root(ctx: &AiToolContext<'_>) -> Result<PathBuf, (i32, String)> {
    if !ctx.allow_disk_io {
        return Err((-32002, "当前调用上下文禁用了磁盘读写".to_string()));
    }
    if let Some(root) = ctx.workspace_root {
        return Ok(root.to_path_buf());
    }
    std::env::current_dir().map_err(|e| (-32000, format!("无法确定工作区根: {e}")))
}

fn resolve_path_for_ctx(ctx: &AiToolContext<'_>, raw: &str) -> Result<PathBuf, (i32, String)> {
    let root = effective_workspace_root(ctx)?;
    resolve_workspace_path_in(&root, raw).map_err(|e| (-32002, e))
}

fn canonicalize_attachment_kind_paths(
    kind: &mut pv_model::AttachmentKind,
    ctx: &AiToolContext<'_>,
) -> Result<(), (i32, String)> {
    if let pv_model::AttachmentKind::CustomPart {
        shape: pv_model::CustomPartShape::ExternalMesh { mesh_path, .. },
        ..
    } = kind
    {
        *mesh_path = resolve_path_for_ctx(ctx, mesh_path)?
            .to_string_lossy()
            .into_owned();
    }
    Ok(())
}

fn canonicalize_engine_command(
    cmd: &mut EngineCommand,
    ctx: &AiToolContext<'_>,
) -> Result<(), (i32, String)> {
    match cmd {
        EngineCommand::LoadReferenceMesh { path, .. } => {
            *path = resolve_path_for_ctx(ctx, path)?
                .to_string_lossy()
                .into_owned();
        }
        EngineCommand::CrossCheckSw6 { sw6_json_path } => {
            *sw6_json_path = resolve_path_for_ctx(ctx, sw6_json_path)?
                .to_string_lossy()
                .into_owned();
        }
        EngineCommand::AttachToMain { kind, .. } | EngineCommand::UpdateAttachment { kind, .. } => {
            canonicalize_attachment_kind_paths(kind, ctx)?;
        }
        EngineCommand::InsertReusableComponent { item, .. } => match &mut item.payload {
            pv_model::ReusableComponentPayload::Main { .. } => {}
            pv_model::ReusableComponentPayload::Attachment { kind, .. } => {
                canonicalize_attachment_kind_paths(kind, ctx)?;
            }
            pv_model::ReusableComponentPayload::Composite { attachments, .. } => {
                for member in attachments {
                    canonicalize_attachment_kind_paths(&mut member.kind, ctx)?;
                }
            }
        },
        EngineCommand::BatchTransaction { commands, .. } => {
            for command in commands {
                canonicalize_engine_command(command, ctx)?;
            }
        }
        EngineCommand::NewEmptyDocument
        | EngineCommand::OpenPreset { .. }
        | EngineCommand::AddAssemblyPoint { .. }
        | EngineCommand::ToggleOrientation { .. }
        | EngineCommand::AppendMainComponent { .. }
        | EngineCommand::UpdateMainComponent { .. }
        | EngineCommand::DeleteNode { .. }
        | EngineCommand::FlipEllipticalHead { .. }
        | EngineCommand::SetPartVisual { .. }
        | EngineCommand::SetMfgStage { .. }
        | EngineCommand::UpdateMfgStatus { .. }
        | EngineCommand::SetWorkMode { .. }
        | EngineCommand::UpdateLining { .. }
        | EngineCommand::ToggleStressTubeBundle
        | EngineCommand::AddReviewNote { .. }
        | EngineCommand::ToggleNoteResolved { .. }
        | EngineCommand::SaveCheckpoint { .. }
        | EngineCommand::RestoreCheckpoint { .. }
        | EngineCommand::ShowAllParts
        | EngineCommand::IsolatePart { .. }
        | EngineCommand::ToggleSubPartVisible { .. }
        | EngineCommand::IsolateSubPart { .. }
        | EngineCommand::SetComponentStandard { .. }
        | EngineCommand::AutoAssignColors
        | EngineCommand::ComputeQuote { .. }
        | EngineCommand::UpdatePricingProfile { .. }
        | EngineCommand::InspectWeldSummary
        | EngineCommand::BatchAddTowerPlatforms { .. }
        | EngineCommand::RunStorageTankCalc { .. }
        | EngineCommand::RunSphereTankCalc { .. }
        | EngineCommand::RunSiloCalc { .. }
        | EngineCommand::RunWoundTubeCalc { .. }
        | EngineCommand::InsertMainComponent { .. }
        | EngineCommand::MoveMainComponent { .. }
        | EngineCommand::DuplicateNode { .. }
        | EngineCommand::UpdateAssemblyPoint { .. }
        | EngineCommand::DuplicateAssemblyPoint { .. }
        | EngineCommand::DeleteAssemblyPoint { .. }
        | EngineCommand::BatchAttachNozzles { .. }
        | EngineCommand::ApplyNozzleSchedule { .. }
        | EngineCommand::GenerateFromWizard { .. }
        | EngineCommand::UpdateProjectMeta { .. }
        | EngineCommand::UpdateMaterialPreset { .. }
        | EngineCommand::SetNodeCladAndDesignCond { .. }
        | EngineCommand::SetMainPartExtraMeta { .. }
        | EngineCommand::SetPlatformDetailSpec { .. }
        | EngineCommand::SetMainPlacementOverride { .. }
        | EngineCommand::UpdateEnterpriseProfile { .. }
        | EngineCommand::ApplyMaterialToNode { .. }
        | EngineCommand::ApplyMaterialToAllShells { .. }
        | EngineCommand::ToggleReferenceMeshesVisible
        | EngineCommand::UpdateReferenceMeshPose { .. }
        | EngineCommand::ClearReferenceMeshes
        | EngineCommand::Undo
        | EngineCommand::Redo => {}
    }
    Ok(())
}

fn canonicalize_export_command(
    cmd: &mut ExportCommand,
    ctx: &AiToolContext<'_>,
) -> Result<(), (i32, String)> {
    let mut paths = export_command_path_fields(cmd)
        .into_iter()
        .map(|path| {
            resolve_path_for_ctx(ctx, path).map(|resolved| resolved.to_string_lossy().into_owned())
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter();
    let mut next_path = || {
        paths
            .next()
            .ok_or_else(|| (-32000, "导出命令路径字段与归一化结果不一致".to_string()))
    };
    match cmd {
        ExportCommand::SaveDocument { path }
        | ExportCommand::LoadDocument { path }
        | ExportCommand::ExportGhpv { path }
        | ExportCommand::ExportSw6Transfer { path }
        | ExportCommand::ExportNozzleDataCsv { path }
        | ExportCommand::ExportStep { path, .. }
        | ExportCommand::ExportDxf { path, .. }
        | ExportCommand::ExportDwg { path, .. }
        | ExportCommand::ExportFabricationDxf { path, .. }
        | ExportCommand::ExportVisibleProjectionDxf { path, .. }
        | ExportCommand::ExportMesh { path, .. }
        | ExportCommand::ExportHlrIsometricDxf { path, .. }
        | ExportCommand::ExportFeaInp { path, .. }
        | ExportCommand::ExportPdmsMacro { path, .. }
        | ExportCommand::ExportHtmlDelivery { path, .. } => {
            *path = next_path()?;
        }
        ExportCommand::ExportFoundationPackage {
            dxf_path, csv_path, ..
        } => {
            *dxf_path = next_path()?;
            *csv_path = next_path()?;
        }
        ExportCommand::ExportDeliveryBundle { output_dir, .. }
        | ExportCommand::ExportPartDrawings { output_dir, .. } => {
            *output_dir = next_path()?;
        }
        ExportCommand::GenerateCappCard { output_md_path } => {
            if output_md_path.is_some() {
                *output_md_path = Some(next_path()?);
            }
        }
    }
    Ok(())
}

fn handle_list_commands(args: &Value) -> Result<Value, (i32, String)> {
    let filter = args
        .get("filter")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let category = args
        .get("category")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let compact = args
        .get("compact")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|v| (v as usize).clamp(1, 500))
        .unwrap_or(200);

    let items: Vec<Value> = PvEngine::registered_commands()
        .iter()
        .filter(|c| {
            let cat_ok = category.is_none_or(|cat| c.category.contains(cat));
            let flt_ok = filter.as_ref().is_none_or(|f| {
                c.id.to_ascii_lowercase().contains(f)
                    || c.title.to_ascii_lowercase().contains(f)
                    || c.description.to_ascii_lowercase().contains(f)
            });
            cat_ok && flt_ok
        })
        .take(limit)
        .map(|c| {
            if compact {
                json!({ "id": c.id, "title": c.title, "category": c.category })
            } else {
                json!(c)
            }
        })
        .collect();

    Ok(json!({ "count": items.len(), "commands": items }))
}

fn handle_describe_command(args: &Value) -> Result<Value, (i32, String)> {
    let query = args
        .get("command")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| (-32602, "缺少 command 参数".to_string()))?;
    let q_lower = query.to_ascii_lowercase();

    let reg_match = PvEngine::registered_commands()
        .iter()
        .find(|c| c.id.eq_ignore_ascii_case(query) || c.title == query)
        .or_else(|| {
            PvEngine::registered_commands()
                .iter()
                .find(|c| c.id.to_ascii_lowercase().contains(&q_lower) || c.title.contains(query))
        });

    let full_schema = serde_json::to_value(schemars::schema_for!(EngineCommand))
        .map_err(|e| (-32603, format!("生成 EngineCommand Schema 失败: {e}")))?;
    let defs = full_schema.get("$defs").cloned().unwrap_or(Value::Null);
    let find_variant = |schema: &Value| -> Option<Value> {
        schema
            .get("oneOf")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter().find(|item| {
                    if let Some(const_v) = item.get("const").and_then(Value::as_str) {
                        return const_v.eq_ignore_ascii_case(query);
                    }
                    item.get("properties")
                        .and_then(Value::as_object)
                        .is_some_and(|props| props.keys().any(|k| k.eq_ignore_ascii_case(query)))
                })
            })
            .cloned()
    };
    let variant_schema = find_variant(&full_schema).or_else(|| {
        // 导出/文件 I/O 命令域变体（ExportCommand）
        serde_json::to_value(schemars::schema_for!(ExportCommand))
            .ok()
            .and_then(|export_schema| find_variant(&export_schema))
    });

    if reg_match.is_none() && variant_schema.is_none() {
        return Err((
            -32602,
            format!("未找到命令「{query}」，请先调用 list_commands 或查阅 EngineCommand 变体名"),
        ));
    }

    Ok(json!({
        "query": query,
        "registered_command": reg_match,
        "engine_command_variant_schema": variant_schema,
        "schema_defs_available": defs.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default(),
    }))
}

/// `EngineError` → 旧 `CommandOutcome` 形状（供 AI 工具 JSON 负载保持兼容）
fn outcome_from_error(
    engine: &PvEngine,
    err: &pv_engine::EngineError,
) -> pv_engine::CommandOutcome {
    pv_engine::CommandOutcome {
        ok: false,
        message: err.to_string(),
        active_tab: engine.active_tab,
        scene_revision: engine.current().map(|t| t.scene.revision).unwrap_or(0),
    }
}

fn handle_inspect_design(engine: &PvEngine, args: &Value) -> Result<Value, (i32, String)> {
    let Some(tab) = engine.current() else {
        return Err((-32000, "当前无激活文档".to_string()));
    };

    let measure = args.get("measure").and_then(Value::as_bool).unwrap_or(true);
    let include_drc = args
        .get("include_drc")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let include_clashes = args
        .get("include_clashes")
        .and_then(Value::as_bool)
        .unwrap_or(true);

    enum BodiesMode {
        Full,
        NamesOnly,
        None,
    }
    let bodies_mode = match args.get("bodies") {
        Some(Value::Bool(false)) => BodiesMode::None,
        Some(Value::String(s)) if s.eq_ignore_ascii_case("names") => BodiesMode::NamesOnly,
        _ => BodiesMode::Full,
    };

    let assemblies_json: Vec<Value> = match bodies_mode {
        BodiesMode::None => Vec::new(),
        BodiesMode::NamesOnly | BodiesMode::Full => {
            let names_only = matches!(bodies_mode, BodiesMode::NamesOnly);
            tab.doc
                .assemblies
                .iter()
                .enumerate()
                .map(|(ap_idx, ap)| {
                    let chain: Vec<Value> = ap
                        .main_chain
                        .iter()
                        .map(|mc| {
                            let atts: Vec<Value> = mc
                                .attachments
                                .iter()
                                .map(|att| {
                                    if names_only {
                                        json!({
                                            "id": att.id,
                                            "name": att.name,
                                            "type_label": att.kind.type_label(),
                                        })
                                    } else {
                                        let mut obj = json!({
                                            "id": att.id,
                                            "name": att.name,
                                            "material": att.material,
                                            "type_label": att.kind.type_label(),
                                            "spec": att.kind.spec_description(),
                                            "visible": att.visual.visible,
                                        });
                                        if measure {
                                            let m = measure_node_summary(
                                                &tab.scene.parts,
                                                tab.scene.props_by_id.get(&att.id).copied(),
                                                att.id,
                                            );
                                            if let Some(map) = obj.as_object_mut() {
                                                map.insert("measured".to_string(), m);
                                            }
                                        }
                                        obj
                                    }
                                })
                                .collect();
                            if names_only {
                                json!({
                                    "id": mc.id,
                                    "name": mc.name,
                                    "type_label": mc.kind.type_label(),
                                    "attachments": atts,
                                })
                            } else {
                                let mut obj = json!({
                                    "id": mc.id,
                                    "name": mc.name,
                                    "material": mc.material,
                                    "type_label": mc.kind.type_label(),
                                    "spec": mc.kind.spec_description(),
                                    "visible": mc.visual.visible,
                                    "attachments": atts,
                                });
                                if measure {
                                    let m = measure_node_summary(
                                        &tab.scene.parts,
                                        tab.scene.props_by_id.get(&mc.id).copied(),
                                        mc.id,
                                    );
                                    if let Some(map) = obj.as_object_mut() {
                                        map.insert("measured".to_string(), m);
                                    }
                                }
                                obj
                            }
                        })
                        .collect();
                    json!({
                        "index": ap_idx,
                        "id": ap.id,
                        "name": ap.name,
                        "orientation": format!("{:?}", ap.orientation),
                        "origin_mm": ap.origin_mm,
                        "main_chain": chain,
                    })
                })
                .collect()
        }
    };

    let drc_issues: Vec<Value> = if include_drc {
        tab.validate_engineering_gates()
            .into_iter()
            .map(|i| {
                json!({
                    "severity": format!("{:?}", i.severity),
                    "component_tag": i.component_tag,
                    "title": i.title,
                    "message": i.message,
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    let clashes: Vec<Value> = if include_clashes {
        tab.scene
            .clash_alerts
            .iter()
            .map(|c| {
                json!({
                    "part_a": c.part_a,
                    "part_b": c.part_b,
                    "is_hard_clash": c.is_hard_clash,
                    "message": c.message,
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    let s = &tab.scene.summary;
    Ok(json!({
        "title": tab.doc.title,
        "dirty": tab.doc.dirty,
        "meta": {
            "equipment_tag": tab.doc.meta.equipment_tag,
            "equipment_name": tab.doc.meta.equipment_name,
            "design_code": tab.doc.meta.design_code,
            "equipment_type": tab.doc.meta.equipment_type,
            "design_pressure_a_mpa": tab.doc.meta.design_pressure_a_mpa,
            "design_temp_a_c": tab.doc.meta.design_temp_a_c,
            "corr_allow_a_mm": tab.doc.meta.corr_allow_a_mm,
            "fluid_density_kg_m3": tab.doc.meta.fluid_density_kg_m3,
            "medium": tab.doc.meta.medium,
        },
        "summary": {
            "dry_weight_kg": s.dry_weight_kg,
            "operating_weight_kg": s.operating_weight_kg,
            "hydro_test_weight_kg": s.hydro_test_weight_kg,
            "total_internal_vol_m3": s.total_internal_vol_m3,
            "total_outer_area_m2": s.total_outer_area_m2,
            "cg_world_mm": s.cg_world_mm,
            "bbox": aabb_json(&tab.scene.total_aabb),
            "node_count": tab.doc.total_node_count(),
            "triangle_count": s.triangle_count,
            "instance_count": s.instance_count,
            "tsg21_category": s.tsg21_category,
            "quoted_total_cny": tab.quote_cache.as_ref().map(|q| q.columns.col14_display_cents()),
        },
        "assemblies": assemblies_json,
        "drc_issues": drc_issues,
        "clash_alerts": clashes,
        "checkpoints": tab.doc.checkpoints.iter().enumerate().map(|(i, c)| json!({"index": i, "label": c.label})).collect::<Vec<_>>(),
    }))
}

fn handle_measure(
    engine: &PvEngine,
    args: &Value,
    summary_line: &mut String,
) -> Result<Value, (i32, String)> {
    let Some(tab) = engine.current() else {
        return Err((-32000, "当前无激活文档".to_string()));
    };

    // 模式 1：测量两个节点之间的真实三维最小表面净距与中心距
    if let Some(items) = args.get("items").and_then(Value::as_array) {
        if items.len() != 2 {
            return Err((
                -32602,
                "measure.items 必须包含恰好 2 个节点引用（ID 或名称）".to_string(),
            ));
        }
        let (id_a, name_a) = resolve_node_ref(&tab.doc, &items[0])?;
        let (id_b, name_b) = resolve_node_ref(&tab.doc, &items[1])?;
        let parts_a: Vec<&RenderPart> = tab
            .scene
            .parts
            .iter()
            .filter(|p| p.node_id == id_a)
            .collect();
        let parts_b: Vec<&RenderPart> = tab
            .scene
            .parts
            .iter()
            .filter(|p| p.node_id == id_b)
            .collect();
        if parts_a.is_empty() || parts_b.is_empty() {
            return Err((
                -32000,
                format!("节点「{name_a}」或「{name_b}」缺少可测量的三维网格"),
            ));
        }
        let mut ab_a = Aabb::empty();
        for p in &parts_a {
            ab_a.union(&p.aabb);
        }
        let mut ab_b = Aabb::empty();
        for p in &parts_b {
            ab_b.union(&p.aabb);
        }
        let ca = ab_a.center();
        let cb = ab_b.center();
        let center_dist = f64::from((cb - ca).length());

        let mut min_surf_dist: Option<f64> = None;
        for pa in &parts_a {
            for pb in &parts_b {
                if let Some(d) =
                    mesh_pair_clearance_mm(&pa.mesh, &pa.aabb, &pb.mesh, &pb.aabb, 1.0e6)
                {
                    let df = f64::from(d);
                    min_surf_dist = Some(min_surf_dist.map_or(df, |cur| cur.min(df)));
                }
            }
        }
        let bbox_gap = aabb_min_gap_mm(&ab_a, &ab_b);
        *summary_line = format!(
            "已测距「{name_a}」↔「{name_b}」：最小表面净距 {:.2} mm，中心距 {:.2} mm",
            min_surf_dist.unwrap_or(bbox_gap),
            center_dist
        );
        return Ok(json!({
            "pair": [
                { "id": id_a, "name": name_a, "bbox": aabb_json(&ab_a) },
                { "id": id_b, "name": name_b, "bbox": aabb_json(&ab_b) },
            ],
            "min_surface_distance_mm": min_surf_dist,
            "bbox_min_gap_mm": bbox_gap,
            "center_distance_mm": center_dist,
            "colliding": min_surf_dist.is_some_and(|d| d <= 0.05),
        }));
    }

    // 模式 2：测量单个指定节点
    if let Some(node_val) = args.get("node").filter(|v| !v.is_null()) {
        let (nid, nname) = resolve_node_ref(&tab.doc, node_val)?;
        let props = tab.scene.props_by_id.get(&nid).copied();
        let m = measure_node_summary(&tab.scene.parts, props, nid);
        *summary_line = format!("已测量节点「{nname}」(#{nid})");
        return Ok(json!({
            "node_id": nid,
            "name": nname,
            "measurement": m,
        }));
    }

    // 模式 3：全机及各构件测量概览
    let summary_only = args
        .get("summary")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut node_list = Vec::new();
    for ap in &tab.doc.assemblies {
        for mc in &ap.main_chain {
            let m = measure_node_summary(
                &tab.scene.parts,
                tab.scene.props_by_id.get(&mc.id).copied(),
                mc.id,
            );
            node_list.push(json!({ "id": mc.id, "name": mc.name, "kind": "main", "measured": m }));
            if !summary_only {
                for att in &mc.attachments {
                    let am = measure_node_summary(
                        &tab.scene.parts,
                        tab.scene.props_by_id.get(&att.id).copied(),
                        att.id,
                    );
                    node_list.push(json!({ "id": att.id, "name": att.name, "kind": "attachment", "measured": am }));
                }
            }
        }
    }
    let s = &tab.scene.summary;
    *summary_line = format!("整机净重 {:.1} kg，包络见详情", s.dry_weight_kg);
    Ok(json!({
        "total": {
            "dry_weight_kg": s.dry_weight_kg,
            "operating_weight_kg": s.operating_weight_kg,
            "hydro_test_weight_kg": s.hydro_test_weight_kg,
            "total_internal_vol_m3": s.total_internal_vol_m3,
            "cg_world_mm": s.cg_world_mm,
            "bbox": aabb_json(&tab.scene.total_aabb),
            "node_count": tab.doc.total_node_count(),
            "triangle_count": s.triangle_count,
        },
        "nodes": node_list,
    }))
}

fn handle_batch(
    engine: &mut PvEngine,
    args: &Value,
    ctx: &AiToolContext<'_>,
) -> Result<AiToolResult, (i32, String)> {
    let steps = args
        .get("commands")
        .and_then(Value::as_array)
        .ok_or_else(|| (-32602, "batch 缺少 commands 数组".to_string()))?;
    let rollback_on_err = args
        .get("rollback")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let record_timings = args
        .get("timings")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let batch_start = Instant::now();
    let tx_token = engine.begin_undo_transaction();
    let mut results: Vec<Value> = Vec::with_capacity(steps.len());
    let mut timings: Vec<Value> = Vec::new();
    let mut mutated = false;
    let mut last_touched: Option<NodeId> = None;

    for (idx, step) in steps.iter().enumerate() {
        let step_start = Instant::now();
        let (step_cmd_name, step_params) = parse_batch_step(step)?;
        if matches!(step_cmd_name.as_str(), "batch" | "check_parameters") {
            if rollback_on_err && let Some(tok) = tx_token {
                engine.rollback_undo_transaction(tok);
            }
            return Err((
                -32602,
                format!("batch 第 {idx} 步禁止嵌套调用 {step_cmd_name}"),
            ));
        }

        let step_res = dispatch_inner(engine, &step_cmd_name, &step_params, ctx);
        let elapsed_ms = step_start.elapsed().as_secs_f64() * 1000.0;
        if record_timings {
            timings.push(json!({ "index": idx, "command": step_cmd_name, "ms": elapsed_ms }));
        }

        match step_res {
            Ok(res) => {
                // 对 `execute` 若内部 outcome.ok == false，视为步骤执行失败
                let exec_failed = res
                    .payload
                    .get("ok")
                    .and_then(Value::as_bool)
                    .is_some_and(|ok| !ok);
                if exec_failed {
                    let msg = res
                        .payload
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("命令执行返回 ok=false")
                        .to_string();
                    let rolled_back = if rollback_on_err && let Some(tok) = tx_token {
                        engine.rollback_undo_transaction(tok)
                    } else {
                        if let Some(tok) = tx_token {
                            engine.commit_undo_transaction(tok, mutated);
                        }
                        false
                    };
                    let err_detail = json!({
                        "failed_step": idx,
                        "command": step_cmd_name,
                        "error": msg,
                        "rolled_back": rolled_back,
                        "applied": results.len(),
                        "not_run": steps.len().saturating_sub(idx + 1),
                        "results": results,
                    });
                    return Err((
                        -32000,
                        serde_json::to_string_pretty(&err_detail).unwrap_or(msg),
                    ));
                }
                if res.touched_node_id.is_some() {
                    last_touched = res.touched_node_id;
                }
                if is_mutating_tool(&step_cmd_name) {
                    mutated = true;
                }
                results.push(res.payload);
            }
            Err((_code, msg)) => {
                let rolled_back = if rollback_on_err && let Some(tok) = tx_token {
                    engine.rollback_undo_transaction(tok)
                } else {
                    if let Some(tok) = tx_token {
                        engine.commit_undo_transaction(tok, mutated);
                    }
                    false
                };
                let err_detail = json!({
                    "failed_step": idx,
                    "command": step_cmd_name,
                    "error": msg,
                    "rolled_back": rolled_back,
                    "applied": results.len(),
                    "not_run": steps.len().saturating_sub(idx + 1),
                    "results": results,
                });
                return Err((
                    -32000,
                    serde_json::to_string_pretty(&err_detail).unwrap_or(msg),
                ));
            }
        }
    }

    if let Some(tok) = tx_token {
        engine.commit_undo_transaction(tok, mutated);
    }

    let mut expectation_report: Option<Value> = None;
    let mut expect_mismatch: Vec<String> = Vec::new();
    if let Some(exp) = args.get("expect").filter(|v| v.is_object())
        && let Some(tab) = engine.current()
    {
        let tol = exp
            .get("tol")
            .and_then(Value::as_f64)
            .unwrap_or(0.02)
            .clamp(1e-5, 0.5);
        let measured_wt = tab.scene.summary.dry_weight_kg;
        let measured_nodes = tab.doc.total_node_count();
        let measured_clashes = tab.scene.clash_alerts.len();
        let measured_bbox = &tab.scene.total_aabb;

        if let Some(exp_wt) = exp.get("dry_weight_kg").and_then(Value::as_f64) {
            let rel_err = (measured_wt - exp_wt).abs() / exp_wt.abs().max(1e-6);
            if rel_err > tol {
                expect_mismatch.push(format!(
                    "dry_weight_kg: 实测 {measured_wt:.2} kg, 预期 {exp_wt:.2} kg (偏差 {:.2}%)",
                    rel_err * 100.0
                ));
            }
        }
        if let Some(exp_nodes) = exp.get("node_count").and_then(Value::as_u64)
            && measured_nodes != exp_nodes as usize
        {
            expect_mismatch.push(format!(
                "node_count: 实测 {measured_nodes}, 预期 {exp_nodes}"
            ));
        }
        if let Some(max_c) = exp.get("max_clashes").and_then(Value::as_u64)
            && measured_clashes > max_c as usize
        {
            expect_mismatch.push(format!(
                "clashes: 实测 {measured_clashes} 处, 允许上限 {max_c}"
            ));
        }
        if let Some(exp_bb) = exp.get("bbox").and_then(Value::as_object) {
            for (axis_name, key, actual_arr) in [
                ("bbox.min", "min", measured_bbox.min),
                ("bbox.max", "max", measured_bbox.max),
            ] {
                if let Some(arr) = exp_bb.get(key).and_then(Value::as_array) {
                    for (k, v) in arr.iter().take(3).enumerate() {
                        if let Some(ev) = v.as_f64()
                            && (f64::from(actual_arr[k]) - ev).abs() > 1.0
                        {
                            expect_mismatch.push(format!(
                                "{axis_name}[{k}]: 实测 {:.2}, 预期 {ev:.2}",
                                actual_arr[k]
                            ));
                        }
                    }
                }
            }
        }

        expectation_report = Some(json!({
            "ok": expect_mismatch.is_empty(),
            "measured": {
                "dry_weight_kg": measured_wt,
                "node_count": measured_nodes,
                "clash_count": measured_clashes,
                "bbox": aabb_json(measured_bbox),
            },
            "expected": exp,
            "mismatch": expect_mismatch,
        }));
    }

    let mut payload = json!({
        "ok": true,
        "step_count": steps.len(),
        "results": results,
    });
    if let Some(map) = payload.as_object_mut() {
        if record_timings {
            map.insert("timings".to_string(), Value::Array(timings));
            map.insert(
                "total_ms".to_string(),
                json!(batch_start.elapsed().as_secs_f64() * 1000.0),
            );
        }
        if let Some(rep) = expectation_report {
            map.insert("expectation".to_string(), rep);
        }
    }
    if !expect_mismatch.is_empty() {
        // 按 SolidCraft 契约：expect 超差时保留已建模型，返回含 expectation 明细的错误
        return Err((
            -32000,
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| expect_mismatch.join("; ")),
        ));
    }

    let summary_line = format!("批量执行 {} 步成功完成", steps.len());
    Ok(AiToolResult {
        payload: attach_selection_and_undo(payload, engine),
        touched_node_id: last_touched,
        summary_line,
    })
}

fn handle_check_parameters(
    engine: &mut PvEngine,
    args: &Value,
    ctx: &AiToolContext<'_>,
) -> Result<AiToolResult, (i32, String)> {
    let Some(before_tab) = engine.current() else {
        return Err((-32000, "当前无激活文档".to_string()));
    };
    let before_snapshot = snapshot_trial_metrics(before_tab);

    let Some(tx) = engine.begin_undo_transaction() else {
        return Err((-32000, "无法开启参数试算事务".to_string()));
    };

    // 1. 应用设计条件/元数据试算字段（支持 changes 或 set 子对象，也支持平铺）
    let changes_obj = args
        .get("changes")
        .or_else(|| args.get("set"))
        .unwrap_or(args);
    if let Some(map) = changes_obj.as_object()
        && let Some(tab) = engine.current_mut()
    {
        let mut meta = tab.doc.meta.clone();
        let mut meta_changed = false;
        if let Some(v) = map.get("design_pressure_a_mpa").and_then(Value::as_f64) {
            meta.design_pressure_a_mpa = v;
            meta_changed = true;
        }
        if let Some(v) = map.get("design_temp_a_c").and_then(Value::as_f64) {
            meta.design_temp_a_c = v;
            meta_changed = true;
        }
        if let Some(v) = map.get("corr_allow_a_mm").and_then(Value::as_f64) {
            meta.corr_allow_a_mm = v;
            meta_changed = true;
        }
        if let Some(v) = map.get("fluid_density_kg_m3").and_then(Value::as_f64) {
            meta.fluid_density_kg_m3 = v;
            meta_changed = true;
        }
        if let Some(v) = map.get("medium").and_then(Value::as_str) {
            meta.medium = v.to_string();
            meta_changed = true;
        }
        if meta_changed {
            let _ = engine.try_dispatch(EngineCommand::UpdateProjectMeta { meta });
        }
    }

    // 2. 可选执行试算修改命令列表
    if let Some(cmds) = args.get("commands").and_then(Value::as_array) {
        for (idx, step) in cmds.iter().enumerate() {
            let (cname, cparams) = match parse_batch_step(step) {
                Ok(v) => v,
                Err(e) => {
                    engine.rollback_undo_transaction(tx);
                    return Err(e);
                }
            };
            if let Err((code, msg)) = dispatch_inner(engine, &cname, &cparams, ctx) {
                engine.rollback_undo_transaction(tx);
                return Err((code, format!("试算第 {idx} 步失败（已还原）: {msg}")));
            }
        }
    }

    let after_snapshot = match engine.current() {
        Some(t) => snapshot_trial_metrics(t),
        None => {
            engine.rollback_undo_transaction(tx);
            return Err((-32000, "试算后文档状态异常（已还原）".to_string()));
        }
    };

    let restored = engine.rollback_undo_transaction(tx);
    let wt_before = before_snapshot["dry_weight_kg"].as_f64().unwrap_or(0.0);
    let wt_after = after_snapshot["dry_weight_kg"].as_f64().unwrap_or(0.0);
    let op_before = before_snapshot["operating_weight_kg"]
        .as_f64()
        .unwrap_or(0.0);
    let op_after = after_snapshot["operating_weight_kg"]
        .as_f64()
        .unwrap_or(0.0);

    let payload = json!({
        "restored": restored,
        "before": before_snapshot,
        "after": after_snapshot,
        "delta": {
            "dry_weight_kg": wt_after - wt_before,
            "operating_weight_kg": op_after - op_before,
        }
    });
    let summary_line = format!(
        "参数试算完成并已无痕还原（净重变化 {:+.2} kg）",
        wt_after - wt_before
    );
    Ok(AiToolResult {
        payload: attach_selection_and_undo(payload, engine),
        touched_node_id: None,
        summary_line,
    })
}

fn handle_screenshot(
    engine: &PvEngine,
    args: &Value,
    ctx: &AiToolContext<'_>,
    summary_line: &mut String,
) -> Result<Value, (i32, String)> {
    let raw = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
    let path = resolve_path_for_ctx(ctx, raw)?;
    let w = args
        .get("width")
        .and_then(Value::as_u64)
        .unwrap_or(800)
        .clamp(64, 4096) as u32;
    let h = args
        .get("height")
        .and_then(Value::as_u64)
        .unwrap_or(600)
        .clamp(64, 4096) as u32;

    let Some(tab) = engine.current() else {
        return Err((-32000, "当前无激活文档".to_string()));
    };

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| (-32000, format!("创建截图目录失败: {e}")))?;
    }

    let mut vp = tab.viewport.clone();
    if let Some(view_str) = args.get("view").and_then(Value::as_str) {
        let std_view = match view_str.trim().to_ascii_lowercase().as_str() {
            "front" => Some(StandardView::Front),
            "back" => Some(StandardView::Back),
            "left" => Some(StandardView::Left),
            "right" => Some(StandardView::Right),
            "top" => Some(StandardView::Top),
            "bottom" => Some(StandardView::Bottom),
            "iso" | "home" => Some(StandardView::Isometric),
            "fit" => None,
            _ => None,
        };
        if let Some(sv) = std_view {
            vp.camera.set_standard_view(sv);
        }
        vp.camera.fit_aabb(&tab.scene.total_aabb);
    }
    if let Some(show_fg) = args.get("show_fasteners_gaskets").and_then(Value::as_bool) {
        vp.show_fasteners_gaskets = show_fg;
    }
    if args.get("xray").and_then(Value::as_bool) == Some(true) {
        vp.display_mode = DisplayMode::XrayShell;
    }

    save_headless_png(
        &tab.scene,
        &vp,
        tab.doc.work_mode,
        tab.selected_node,
        w,
        h,
        &path,
    )
    .map_err(|e| (-32000, e))?;

    let path_str = path.display().to_string();
    *summary_line = format!("已生成渲染截图 {path_str} ({w}x{h})");
    Ok(json!({ "path": path_str, "width": w, "height": h }))
}

fn handle_inspect_tree(engine: &PvEngine) -> Result<Value, (i32, String)> {
    let Some(tab) = engine.current() else {
        return Err((-32000, "当前无激活文档".to_string()));
    };
    let (done, total) = tab.doc.workshop_progress();
    let nodes: Vec<Value> = tab
        .doc
        .assemblies
        .iter()
        .flat_map(|ap| ap.main_chain.iter())
        .flat_map(|mc| {
            let head = json!({"id": mc.id, "name": mc.name, "kind": "main"});
            let atts: Vec<Value> = mc
                .attachments
                .iter()
                .map(|a| json!({"id": a.id, "name": a.name, "kind": "attachment"}))
                .collect();
            std::iter::once(head).chain(atts)
        })
        .collect();
    Ok(json!({
        "title": tab.doc.title,
        "equipment_tag": tab.doc.meta.equipment_tag,
        "equipment_name": tab.doc.meta.equipment_name,
        "node_count": tab.doc.total_node_count(),
        "workshop_done": done,
        "workshop_total": total,
        "dry_weight_kg": tab.scene.summary.dry_weight_kg,
        "operating_weight_kg": tab.scene.summary.operating_weight_kg,
        "hydro_test_weight_kg": tab.scene.summary.hydro_test_weight_kg,
        "cg_world_mm": tab.scene.summary.cg_world_mm,
        "instance_count": tab.scene.summary.instance_count,
        "tsg21_category": tab.scene.summary.tsg21_category,
        "nodes": nodes,
    }))
}

fn handle_check_clash(engine: &PvEngine) -> Result<Value, (i32, String)> {
    let Some(tab) = engine.current() else {
        return Err((-32000, "当前无激活文档".to_string()));
    };
    let alerts: Vec<Value> = tab
        .scene
        .clash_alerts
        .iter()
        .map(|c| {
            json!({
                "part_a": c.part_a,
                "part_b": c.part_b,
                "is_hard_clash": c.is_hard_clash,
                "message": c.message,
            })
        })
        .collect();
    Ok(json!({
        "clash_count": alerts.len(),
        "alerts": alerts,
    }))
}

fn handle_compute_quote(engine: &mut PvEngine, args: &Value) -> Result<Value, (i32, String)> {
    let profile_override: Option<PricingProfile> = match args.get("profile") {
        Some(v) if !v.is_null() => Some(
            serde_json::from_value(v.clone())
                .map_err(|e| (-32602, format!("PricingProfile 参数无效: {e}")))?,
        ),
        _ => None,
    };
    let _ = engine.try_dispatch(EngineCommand::ComputeQuote { profile_override });
    let Some(tab) = engine.current() else {
        return Err((-32000, "当前无激活文档".to_string()));
    };
    match &tab.quote_cache {
        Some(report) => serde_json::to_value(report.as_ref())
            .map_err(|e| (-32603, format!("序列化报价报告失败: {e}"))),
        None => Ok(json!({ "status": engine.status_message })),
    }
}

fn report_summary(report: &pv_engine::selfcheck::SelfcheckReport) -> Value {
    json!({
        "converged": report.converged,
        "tab_index": report.tab_index,
        "diff_count": report.diffs.len(),
        "diffs": report.diffs.iter().map(|d| json!({
            "field_path": d.field_path, "expected": d.expected, "actual": d.actual,
        })).collect::<Vec<_>>(),
        "drc_issues": report.drc_summaries(),
        "invariant_failures": report.invariant_failures,
    })
}

fn snapshot_trial_metrics(tab: &pv_engine::DocumentTab) -> Value {
    let issues = tab.validate_engineering_gates();
    let drc_errors = issues
        .iter()
        .filter(|i| matches!(i.severity, IssueSeverity::Error))
        .count();
    let drc_warnings = issues.len().saturating_sub(drc_errors);
    let s = &tab.scene.summary;
    json!({
        "dry_weight_kg": s.dry_weight_kg,
        "operating_weight_kg": s.operating_weight_kg,
        "hydro_test_weight_kg": s.hydro_test_weight_kg,
        "bbox": aabb_json(&tab.scene.total_aabb),
        "clash_count": tab.scene.clash_alerts.len(),
        "drc_errors": drc_errors,
        "drc_warnings": drc_warnings,
        "tsg21_category": s.tsg21_category,
        "drc_summaries": issues.iter().take(12).map(|i| format!("[{:?}] {}: {}", i.severity, i.component_tag, i.message)).collect::<Vec<_>>(),
    })
}

fn parse_batch_step(step: &Value) -> Result<(String, Value), (i32, String)> {
    if let Some(cmd_name) = step.get("command").and_then(Value::as_str) {
        let params = step.get("params").cloned().unwrap_or_else(|| json!({}));
        // 若 `command` 是 EngineCommand 变体名而非工具名，自动包装为 `execute`
        if matches!(
            cmd_name,
            "skill_reference"
                | "list_commands"
                | "describe_command"
                | "inspect_design"
                | "inspect_tree"
                | "measure"
                | "check_clash"
                | "compute_quote"
                | "export_step"
                | "export_dxf"
                | "export_dwg"
                | "export_part_drawings"
                | "export_fabrication_dxf"
                | "export_mesh"
                | "export_hlr_dxf"
                | "screenshot"
                | "build_from_spec"
                | "extract_spec"
                | "selfcheck"
                | "export_designspec_schema"
                | "record_correction"
                | "save_template"
                | "list_templates"
                | "plan_from_template"
                | "execute"
                | "undo"
                | "redo"
                | "save_checkpoint"
                | "restore_checkpoint"
                | "documents"
                | "open"
                | "save"
                | "new_design"
                | "batch"
                | "check_parameters"
        ) {
            return Ok((cmd_name.to_string(), params));
        }
        // 支持传 EngineCommand 变体名 + params
        let wrapped = if params.as_object().is_none_or(|m| m.is_empty()) {
            Value::String(cmd_name.to_string())
        } else {
            json!({ cmd_name: params })
        };
        return Ok(("execute".to_string(), json!({ "command": wrapped })));
    }
    // 也兼容直接传 EngineCommand JSON（如 {"UpdateProjectMeta": {...}}）
    if step.is_object() || step.is_string() {
        return Ok(("execute".to_string(), json!({ "command": step })));
    }
    Err((
        -32602,
        "batch 步骤格式无效，须为 {command, params} 或 EngineCommand JSON".to_string(),
    ))
}

fn is_mutating_tool(name: &str) -> bool {
    matches!(
        name,
        "execute" | "build_from_spec" | "save_checkpoint" | "restore_checkpoint" | "undo" | "redo"
    )
}

fn resolve_node_ref(
    doc: &pv_model::PvDocument,
    val: &Value,
) -> Result<(NodeId, String), (i32, String)> {
    if let Some(nid) = val.as_u64() {
        if let Some(mc) = doc.find_main(nid) {
            return Ok((mc.id, mc.name.clone()));
        }
        if let Some(att) = doc.find_attachment(nid) {
            return Ok((att.id, att.name.clone()));
        }
        return Err((-32000, format!("未找到节点 ID=#{nid}")));
    }
    let Some(name_raw) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
        return Err((
            -32602,
            "节点引用须为节点 ID（整数）或位号/名称字符串".to_string(),
        ));
    };
    let mut partial: Option<(NodeId, String)> = None;
    let q_lower = name_raw.to_ascii_lowercase();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if mc.name == name_raw || mc.name.eq_ignore_ascii_case(name_raw) {
                return Ok((mc.id, mc.name.clone()));
            }
            if partial.is_none() && mc.name.to_ascii_lowercase().contains(&q_lower) {
                partial = Some((mc.id, mc.name.clone()));
            }
            for att in &mc.attachments {
                if att.name == name_raw || att.name.eq_ignore_ascii_case(name_raw) {
                    return Ok((att.id, att.name.clone()));
                }
                if partial.is_none() && att.name.to_ascii_lowercase().contains(&q_lower) {
                    partial = Some((att.id, att.name.clone()));
                }
            }
        }
    }
    partial.ok_or_else(|| (-32000, format!("未找到名称匹配「{name_raw}」的构件")))
}

fn measure_node_summary(
    parts: &[RenderPart],
    props: Option<pv_geom::PhysicalProps>,
    nid: NodeId,
) -> Value {
    let mut aabb = Aabb::empty();
    let mut sub_parts = Vec::new();
    for p in parts.iter().filter(|p| p.node_id == nid) {
        aabb.union(&p.aabb);
        sub_parts.push(json!({
            "name": p.name,
            "type_label": p.type_label,
            "sub_part_key": p.sub_part_key,
            "visible": p.visual.visible,
            "triangles": p.mesh.indices.len() / 3,
        }));
    }
    let size = if aabb.is_valid() {
        [
            (aabb.max[0] - aabb.min[0]).max(0.0),
            (aabb.max[1] - aabb.min[1]).max(0.0),
            (aabb.max[2] - aabb.min[2]).max(0.0),
        ]
    } else {
        [0.0; 3]
    };
    json!({
        "weight_kg": props.map(|p| p.weight_kg),
        "solid_volume_m3": props.map(|p| p.solid_volume_m3),
        "internal_volume_m3": props.map(|p| p.internal_volume_m3),
        "outer_area_m2": props.map(|p| p.outer_area_m2),
        "cg_world_mm": props.map(|p| p.cg_world_mm),
        "bbox": aabb_json(&aabb),
        "size_mm": size,
        "render_parts": sub_parts,
    })
}

fn aabb_json(aabb: &Aabb) -> Value {
    if aabb.is_valid() {
        json!({ "min": aabb.min, "max": aabb.max })
    } else {
        Value::Null
    }
}

fn aabb_min_gap_mm(a: &Aabb, b: &Aabb) -> f64 {
    if !a.is_valid() || !b.is_valid() {
        return 0.0;
    }
    let mut sq = 0.0_f64;
    for k in 0..3 {
        let gap = if a.max[k] < b.min[k] {
            f64::from(b.min[k] - a.max[k])
        } else if b.max[k] < a.min[k] {
            f64::from(a.min[k] - b.max[k])
        } else {
            0.0
        };
        sq += gap * gap;
    }
    sq.sqrt()
}

fn attach_selection_and_undo(mut payload: Value, engine: &PvEngine) -> Value {
    if let Some(map) = payload.as_object_mut() {
        if let Some(tab) = engine.current() {
            let sel_json = tab.selected_node.map_or(Value::Null, |sid| {
                if let Some(mc) = tab.doc.find_main(sid) {
                    json!({
                        "id": mc.id,
                        "kind": "main",
                        "name": mc.name,
                        "type_label": mc.kind.type_label(),
                        "spec": mc.kind.spec_description(),
                    })
                } else if let Some(att) = tab.doc.find_attachment(sid) {
                    json!({
                        "id": att.id,
                        "kind": "attachment",
                        "name": att.name,
                        "type_label": att.kind.type_label(),
                        "spec": att.kind.spec_description(),
                    })
                } else {
                    json!({ "id": sid })
                }
            });
            map.entry("selection").or_insert(sel_json);
            map.entry("undo_depth")
                .or_insert_with(|| json!(tab.undo_depth()));
            map.entry("redo_depth")
                .or_insert_with(|| json!(tab.redo_depth()));
        }
    }
    payload
}

fn command_target_node_id(cmd: &EngineCommand) -> Option<NodeId> {
    match cmd {
        EngineCommand::AttachToMain { parent_main_id, .. }
        | EngineCommand::BatchAddTowerPlatforms { parent_main_id, .. }
        | EngineCommand::BatchAttachNozzles { parent_main_id, .. } => Some(*parent_main_id),
        EngineCommand::UpdateMainComponent { node_id, .. }
        | EngineCommand::MoveMainComponent { node_id, .. }
        | EngineCommand::DuplicateNode { node_id }
        | EngineCommand::UpdateAttachment { node_id, .. }
        | EngineCommand::DeleteNode { node_id }
        | EngineCommand::FlipEllipticalHead { node_id }
        | EngineCommand::SetPartVisual { node_id, .. }
        | EngineCommand::SetMfgStage { node_id, .. }
        | EngineCommand::UpdateMfgStatus { node_id, .. }
        | EngineCommand::IsolatePart { node_id }
        | EngineCommand::ToggleSubPartVisible { node_id, .. }
        | EngineCommand::IsolateSubPart { node_id, .. }
        | EngineCommand::SetComponentStandard { node_id, .. }
        | EngineCommand::ApplyMaterialToNode { node_id, .. } => Some(*node_id),
        EngineCommand::SetNodeCladAndDesignCond { node_id, .. }
        | EngineCommand::SetMainPartExtraMeta { node_id, .. }
        | EngineCommand::SetPlatformDetailSpec { node_id, .. }
            if *node_id != 0 =>
        {
            Some(*node_id)
        }
        _ => None,
    }
}

#[cfg(test)]
mod whitelist_tests {
    use super::*;
    use pv_model::{
        AttachmentKind, CustomPartShape, PartVisual, ReusableComponentItem,
        ReusableComponentPayload,
    };

    #[test]
    fn test_external_mesh_path_blocked_by_mcp_whitelist() -> Result<(), String> {
        let base = std::env::temp_dir().join(format!("pv_ext_mesh_wl_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ws = base.join("ws");
        std::fs::create_dir_all(&ws).map_err(|e| e.to_string())?;
        let mut engine = PvEngine::new();

        let parent_id = engine
            .current()
            .and_then(|t| t.doc.assemblies.first())
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id)
            .ok_or_else(|| "missing main component".to_string())?;

        // 1. AttachToMain 携带越界 ExternalMesh 路径 -> 必须被白名单拦截 (-32002)
        let mut cmd_attach = EngineCommand::AttachToMain {
            parent_main_id: parent_id,
            name: "越界外购件".to_string(),
            material: "Q345R".to_string(),
            kind: AttachmentKind::CustomPart {
                part_no: "EXT-01".to_string(),
                shape: CustomPartShape::ExternalMesh {
                    mesh_path: "/etc/passwd".to_string(),
                    scale: 1.0,
                },
                axial_offset_mm: 100.0,
                angle_deg: 0.0,
                radial_offset_mm: 0.0,
                rot_deg: [0.0; 3],
                override_weight_kg: None,
                is_purchased: true,
                remark: String::new(),
            },
            visual: PartVisual::default(),
        };
        let ctx_disk = AiToolContext {
            workspace_root: Some(&ws),
            allow_disk_io: true,
        };
        let err_attach = canonicalize_engine_command(&mut cmd_attach, &ctx_disk);
        assert_eq!(err_attach.err().map(|(c, _)| c), Some(-32002));

        // 2. UpdateAttachment 携带工作区内相对路径但 allow_disk_io = false -> 必须拦截 (-32002)
        let mut cmd_update = EngineCommand::UpdateAttachment {
            node_id: parent_id,
            name: "外购件".to_string(),
            material: "Q345R".to_string(),
            kind: AttachmentKind::CustomPart {
                part_no: "EXT-02".to_string(),
                shape: CustomPartShape::ExternalMesh {
                    mesh_path: "meshes/part.stl".to_string(),
                    scale: 1.0,
                },
                axial_offset_mm: 100.0,
                angle_deg: 0.0,
                radial_offset_mm: 0.0,
                rot_deg: [0.0; 3],
                override_weight_kg: None,
                is_purchased: true,
                remark: String::new(),
            },
        };
        let ctx_no_disk = AiToolContext {
            workspace_root: Some(&ws),
            allow_disk_io: false,
        };
        let err_no_disk = canonicalize_engine_command(&mut cmd_update, &ctx_no_disk);
        assert_eq!(err_no_disk.err().map(|(c, _)| c), Some(-32002));

        // 3. InsertReusableComponent 携带 ../ 穿越路径 -> 必须拦截 (-32002)
        let mut cmd_reuse = EngineCommand::InsertReusableComponent {
            item: ReusableComponentItem {
                code: "HY-EXT".to_string(),
                name: "越界复用件".to_string(),
                category: "接管人孔".to_string(),
                enterprise_drawing_no: "DWG-1".to_string(),
                tags: Vec::new(),
                notes: String::new(),
                payload: ReusableComponentPayload::Attachment {
                    name: "越界复用件".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::CustomPart {
                        part_no: "EXT-03".to_string(),
                        shape: CustomPartShape::ExternalMesh {
                            mesh_path: "../../secret.stl".to_string(),
                            scale: 1.0,
                        },
                        axial_offset_mm: 100.0,
                        angle_deg: 0.0,
                        radial_offset_mm: 0.0,
                        rot_deg: [0.0; 3],
                        override_weight_kg: None,
                        is_purchased: true,
                        remark: String::new(),
                    },
                    visual: PartVisual::default(),
                    platform_spec: None,
                },
            },
            parent_main_id: Some(parent_id),
        };
        let err_reuse = canonicalize_engine_command(&mut cmd_reuse, &ctx_disk);
        assert_eq!(err_reuse.err().map(|(c, _)| c), Some(-32002));

        // 4. 工作区内合法路径通过归一化
        std::fs::create_dir_all(ws.join("meshes")).map_err(|e| e.to_string())?;
        std::fs::write(ws.join("meshes/part.stl"), b"solid x\nendsolid x\n")
            .map_err(|e| e.to_string())?;
        canonicalize_engine_command(&mut cmd_update, &ctx_disk)
            .map_err(|(c, m)| format!("{c}: {m}"))?;
        if let EngineCommand::UpdateAttachment {
            kind:
                AttachmentKind::CustomPart {
                    shape: CustomPartShape::ExternalMesh { mesh_path, .. },
                    ..
                },
            ..
        } = cmd_update
        {
            assert!(mesh_path.ends_with("part.stl"));
        } else {
            return Err("unexpected command variant".to_string());
        }

        // 5. export_step 目标路径无激活文档时返回 -32000 而非静默成功
        engine.tabs.clear();
        let err_export = dispatch_inner(
            &mut engine,
            "export_step",
            &json!({ "path": "out.stp" }),
            &ctx_disk,
        );
        assert_eq!(err_export.err().map(|(c, _)| c), Some(-32000));

        let _ = std::fs::remove_dir_all(&base);
        Ok(())
    }
}
