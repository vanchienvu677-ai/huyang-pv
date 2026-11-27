//! HuyangPV 标准 JSON-RPC 2.0 over stdio MCP Server
//!
//! 暴露工具面（对齐 SolidCraft AI/MCP 自检闭环）：
//! - `list_commands`：列出 `PvEngine::registered_commands()`
//! - `inspect_tree`：输出整机装配树、净重/操作重/试压重、重心与 TSG 21 划类
//! - `check_clash`：输出三维硬碰撞与 50mm 安全净距告警
//! - `compute_quote`：执行湖阳 14 列报价与焊材定额核算
//! - `export_step`：导出 STEP AP214（支持 `PipingSimplified` / `AssemblyInstanced` / `FullExpanded`）
//! - `export_dxf`：导出 AutoCAD R12 (`AC1009`) 2D DXF 工程图
//! - `export_fabrication_dxf`：导出独立车间制造排板与开孔下料图 DXF (`AC1009`)
//! - `screenshot`：调用 `pv-viewport` 纯 Rust CPU 软光栅化器无头输出 PNG 预览图
//! - `execute`：直接分派任意 `EngineCommand` JSON 至 `PvEngine`

use pv_engine::{
    DwgExportOptions, DwgVersion, DxfExportOptions, DxfTextEncoding, EngineCommand,
    FabricationDxfOptions, PvEngine, StepExportMode, StepExportOptions,
};
use pv_fab_quote::PricingProfile;
use pv_viewport::save_headless_png;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

/// 运行基于标准输入/输出行分隔 JSON-RPC 2.0 的 MCP 服务主循环
pub fn run_stdio_mcp(engine: &mut PvEngine) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let line = line_res.map_err(|e| format!("读取 stdin 失败: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("JSON 解析失败: {e}") }
                });
                let _ = writeln!(out, "{err_resp}");
                let _ = out.flush();
                continue;
            }
        };

        if let Some(resp) = handle_mcp_request(engine, &req) {
            let _ = writeln!(out, "{resp}");
            let _ = out.flush();
        }
    }
    Ok(())
}

/// 工作区白名单根：`PVSTUDIO_WORKSPACE` 显式指定，否则进程启动目录。
/// 所有 MCP 落盘/读取路径（含 `execute` 内嵌命令的路径字段）必须落在根内。
fn workspace_root() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("PVSTUDIO_WORKSPACE")
        && !p.trim().is_empty()
    {
        return Ok(PathBuf::from(p));
    }
    std::env::current_dir().map_err(|e| format!("无法确定工作区根: {e}"))
}

/// 解析并校验白名单路径（纯函数，便于测试）：拒绝 `..` 逃逸、根外绝对路径与符号链接逃逸。
///
/// 符号链接复核对**目标尚不存在**的路径同样生效——否则"根内链接 → 根外目录"会被导出前的
/// create_dir_all 顺着链接写到根外。返回规范化后的根内绝对路径。
fn resolve_workspace_path_in(root: &Path, raw: &str) -> Result<PathBuf, String> {
    use std::path::Component;
    let root_c = root
        .canonicalize()
        .map_err(|_| format!("工作区根 {} 不存在或不可访问", root.display()))?;
    let given = Path::new(raw);
    let joined = if given.is_absolute() {
        given.to_path_buf()
    } else {
        root_c.join(given)
    };

    // 词法规范化：`.` 丢弃，`..` 只能回退一个普通段（回退到根以上即逃逸）
    let mut parts: Vec<Component> = Vec::new();
    for comp in joined.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !parts
                    .last()
                    .is_some_and(|c| matches!(c, Component::Normal(_)))
                {
                    return Err(format!("路径 {raw} 逃逸工作区根 {}", root_c.display()));
                }
                parts.pop();
            }
            c => parts.push(c),
        }
    }
    let mut norm = PathBuf::new();
    let mut it = parts.iter().peekable();
    if let Some(Component::Prefix(p)) = it.next() {
        // Windows 盘符：须与根目录符拼成绝对前缀，单独 push 会丢盘符
        norm = PathBuf::from(format!("{}{}", p.as_os_str().to_string_lossy(), std::path::MAIN_SEPARATOR_STR));
    } else if it.peek().is_some() {
        // 无盘符的绝对路径：首段是根目录符
        norm = PathBuf::from(std::path::MAIN_SEPARATOR_STR);
    }
    for comp in it {
        if let Component::Normal(n) = comp {
            norm.push(n);
        }
    }
    // 符号链接复核（先于根内判定）：取最深"存在"的祖先（symlink_metadata，不跟随链接）规范化为
    // 真实位置，再判定是否在根内。顺序很重要——绝对路径可能经由链接到达根本身（如 macOS 的
    // /var → /private/var），先做词法前缀比对会误拒；而"根内链接 → 根外目录"即使目标文件
    // 尚不存在也必须拒绝，否则导出前的 create_dir_all 会顺着链接把文件写到根外。
    let (ancestor, rest) = split_deepest_existing(&norm);
    let real = std::fs::canonicalize(&ancestor)
        .map_err(|_| format!("路径 {raw} 经失效符号链接或不可访问，已拒绝"))?;
    let mut resolved = real;
    for seg in rest {
        resolved.push(seg);
    }
    if !resolved.starts_with(&root_c) {
        return Err(format!(
            "路径 {raw} 超出工作区白名单 {}（含经符号链接逃逸；如需扩展请设置 PVSTUDIO_WORKSPACE）",
            root_c.display()
        ));
    }
    Ok(resolved)
}

/// 最深的"存在"祖先（不跟随符号链接）及其后尚不存在的尾段（保持原顺序）
fn split_deepest_existing(p: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    let mut ancestor = p.to_path_buf();
    let mut rest = Vec::new();
    while std::fs::symlink_metadata(&ancestor).is_err() {
        let (Some(name), Some(parent)) = (ancestor.file_name(), ancestor.parent()) else {
            break;
        };
        rest.push(name.to_os_string());
        ancestor = parent.to_path_buf();
    }
    rest.reverse();
    (ancestor, rest)
}

/// 以当前工作区根校验路径
fn resolve_workspace_path(raw: &str) -> Result<PathBuf, String> {
    resolve_workspace_path_in(&workspace_root()?, raw)
}

/// `execute` 旁路封堵：点名命令内全部落盘/读取路径字段，供逐个过白名单。
/// **穷举 match、无通配臂**——新增命令变体不入此函数即编译失败，不靠 JSON 键名扫描（换个字段名就绕过）。
fn command_path_fields(cmd: &EngineCommand) -> Vec<&str> {
    match cmd {
        // 落盘/读取路径字段（逐个点名，新增带路径的变体时必须在此登记）
        EngineCommand::SaveDocument { path } | EngineCommand::ExportGhpv { path } | EngineCommand::LoadDocument { path } | EngineCommand::ExportSw6Transfer { path } | EngineCommand::ExportNozzleDataCsv { path } => vec![path.as_str()],
        EngineCommand::LoadReferenceMesh { path, .. } | EngineCommand::ExportStep { path, .. } | EngineCommand::ExportDxf { path, .. } | EngineCommand::ExportDwg { path, .. } | EngineCommand::ExportFabricationDxf { path, .. } | EngineCommand::ExportVisibleProjectionDxf { path, .. } | EngineCommand::ExportFeaInp { path, .. } | EngineCommand::ExportPdmsMacro { path, .. } | EngineCommand::ExportHtmlDelivery { path, .. } => vec![path.as_str()],
        EngineCommand::ExportFoundationPackage { dxf_path, csv_path, .. } => vec![dxf_path.as_str(), csv_path.as_str()],
        EngineCommand::ExportDeliveryBundle { output_dir, .. } | EngineCommand::ExportPartDrawings { output_dir, .. } => vec![output_dir.as_str()],
        // 内嵌命令递归点名：BatchTransaction 的子命令可能携带路径字段
        EngineCommand::BatchTransaction { commands, .. } => commands
            .iter()
            .flat_map(command_path_fields)
            .collect(),
        EngineCommand::GenerateCappCard { output_md_path } => vec![output_md_path.as_deref().unwrap_or_default()],
        EngineCommand::CrossCheckSw6 { sw6_json_path } => vec![sw6_json_path.as_str()],
        EngineCommand::NewEmptyDocument | EngineCommand::OpenPreset { .. } | EngineCommand::AddAssemblyPoint { .. } | EngineCommand::ToggleOrientation { .. } | EngineCommand::AppendMainComponent { .. } | EngineCommand::UpdateMainComponent { .. } |
        EngineCommand::AttachToMain { .. } | EngineCommand::DeleteNode { .. } | EngineCommand::FlipEllipticalHead { .. } | EngineCommand::SetPartVisual { .. } | EngineCommand::SetMfgStage { .. } | EngineCommand::UpdateMfgStatus { .. } |
        EngineCommand::SetWorkMode { .. } | EngineCommand::UpdateLining { .. } | EngineCommand::ToggleStressTubeBundle | EngineCommand::AddReviewNote { .. } | EngineCommand::ToggleNoteResolved { .. } | EngineCommand::SaveCheckpoint { .. } |
        EngineCommand::RestoreCheckpoint { .. } | EngineCommand::ShowAllParts | EngineCommand::IsolatePart { .. } | EngineCommand::AutoAssignColors | EngineCommand::ComputeQuote { .. } | EngineCommand::UpdatePricingProfile { .. } |
        EngineCommand::InspectWeldSummary | EngineCommand::BatchAddTowerPlatforms { .. } | EngineCommand::RunStorageTankCalc { .. } | EngineCommand::RunSphereTankCalc { .. } | EngineCommand::RunSiloCalc { .. } | EngineCommand::RunWoundTubeCalc { .. } |
        EngineCommand::InsertMainComponent { .. } | EngineCommand::MoveMainComponent { .. } | EngineCommand::DuplicateNode { .. } | EngineCommand::UpdateAttachment { .. } | EngineCommand::UpdateAssemblyPoint { .. } | EngineCommand::DuplicateAssemblyPoint { .. } |
        EngineCommand::DeleteAssemblyPoint { .. } | EngineCommand::BatchAttachNozzles { .. } | EngineCommand::ApplyNozzleSchedule { .. } | EngineCommand::GenerateFromWizard { .. } | EngineCommand::UpdateProjectMeta { .. } | EngineCommand::UpdateMaterialPreset { .. } |
        EngineCommand::SetNodeCladAndDesignCond { .. } | EngineCommand::SetPlatformDetailSpec { .. } | EngineCommand::UpdateEnterpriseProfile { .. } | EngineCommand::InsertReusableComponent { .. } | EngineCommand::ApplyMaterialToNode { .. } | EngineCommand::ApplyMaterialToAllShells { .. } |
        EngineCommand::ToggleReferenceMeshesVisible | EngineCommand::ClearReferenceMeshes | EngineCommand::Undo | EngineCommand::Redo | EngineCommand::ToggleSubPartVisible { .. } | EngineCommand::IsolateSubPart { .. } | EngineCommand::SetComponentStandard { .. } => Vec::new(),
    }
}

/// 处理单条 MCP JSON-RPC 请求（无 `id` 的通知返回 `None`）
#[must_use]
pub fn handle_mcp_request(engine: &mut PvEngine, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    // 通知类消息无需响应
    let req_id = id?;

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "pvstudio-mcp", "version": env!("CARGO_PKG_VERSION") }
        })),
        "tools/list" => Ok(json!({ "tools": mcp_tool_definitions() })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            dispatch_tool_call(engine, name, &args)
        }
        _ => Err((-32601, format!("不支持的 MCP 方法: {method}"))),
    };

    match result {
        Ok(res) => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": res
        })),
        Err((code, msg)) => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": code, "message": msg }
        })),
    }
}

fn mcp_tool_definitions() -> Value {
    json!([
        {
            "name": "list_commands",
            "description": "列出 PVStudio 中央引擎注册的全部命令",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "inspect_tree",
            "description": "查询当前激活压力容器文档的装配树、三态重量、重心与 TSG 21 划类",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "check_clash",
            "description": "检查当前压力容器三维硬碰撞与 50mm 安全净距告警",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "compute_quote",
            "description": "执行 14 列报价与焊材定额核算（可选传入 PricingProfile JSON）",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile": { "type": "object", "description": "可选 PricingProfile 覆盖对象" }
                }
            }
        },
        {
            "name": "export_step",
            "description": "导出 ISO 10303-21 STEP AP214 模型（支持 piping_simplified / assembly_instanced / full_expanded）",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "mode": { "type": "string", "enum": ["piping_simplified", "assembly_instanced", "full_expanded"] }
                }
            }
        },
        {
            "name": "export_dxf",
            "description": "导出 AutoCAD R12 (AC1009) 2D DXF 施工图（含展开排板与四大工程表）",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "include_unfold": { "type": "boolean" }
                }
            }
        },
        {
            "name": "export_dwg",
            "description": "导出原生二进制 AutoCAD 2018 (AC1032) .dwg 2D 工程施工图（零外部转换器依赖）",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" }
                }
            }
        },
        {
            "name": "export_part_drawings",
            "description": "批量导出独立部件图集（管板/支座/裙座/法兰人孔/筒节封头，同步输出 DXF 与原生 DWG）",
            "inputSchema": {
                "type": "object",
                "required": ["output_dir"],
                "properties": {
                    "output_dir": { "type": "string" },
                    "also_export_dwg": { "type": "boolean" }
                }
            }
        },
        {
            "name": "export_fabrication_dxf",
            "description": "导出 AutoCAD R12 (AC1009) 独立车间制造排板与开孔下料图 DXF（壳体/裙座按板宽分幅、纵环缝错缝、马鞍相贯开孔曲线、封头与环板下料）",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "plate_width_mm": { "type": "number", "description": "钢板标准幅宽（mm，默认 2000）" },
                    "min_long_seam_stagger_mm": { "type": "number", "description": "相邻筒节 A 类纵缝最小错缝弧长（mm，默认 300）" }
                }
            }
        },
        {
            "name": "screenshot",
            "description": "使用纯 Rust 无头 CPU 软光栅化器渲染当前设备 PNG 预览图",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" }
                }
            }
        },
        {
            "name": "build_from_spec",
            "description": "按 DesignSpec JSON 经命令引擎构建设备并返回自检首报（差异/DRC/不变量）",
            "inputSchema": {
                "type": "object",
                "required": ["spec_json"],
                "properties": { "spec_json": { "type": "object", "description": "DesignSpec（见 export_designspec_schema）" } }
            }
        },
        {
            "name": "extract_spec",
            "description": "从当前激活文档反提 DesignSpec（模型 → 规格方向）",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "selfcheck",
            "description": "对当前激活文档按给定 DesignSpec 执行自检（差异/DRC/不变量），不重新构建",
            "inputSchema": {
                "type": "object",
                "required": ["spec_json"],
                "properties": { "spec_json": { "type": "object" } }
            }
        },
        {
            "name": "export_designspec_schema",
            "description": "导出 DesignSpec JSON Schema（宿主 Agent 生成规格的契约）",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "record_correction",
            "description": "记录用户对规划建议值的修正（建议值→确认值，仅存本地 corrections.jsonl）",
            "inputSchema": {
                "type": "object",
                "required": ["field_path", "suggested", "confirmed"],
                "properties": {
                    "field_path": { "type": "string", "description": "DesignSpec 点位路径" },
                    "suggested": { "type": "string" },
                    "confirmed": { "type": "string" }
                }
            }
        },
        {
            "name": "save_template",
            "description": "把当前文档存为参数化参考底模（供规划器检索继承）",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" } }
            }
        },
        {
            "name": "list_templates",
            "description": "列出参考底模库（空库自动从内置预置播种）",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "plan_from_template",
            "description": "确定性模板规划器：自然语言/CSV → DesignSpec（零 LLM，底模检索继承）",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "nl": { "type": "string" },
                    "csv": { "type": "string" }
                }
            }
        },
        {
            "name": "execute",
            "description": "分派强类型 EngineCommand JSON 执行建模、切换模板或报工",
            "inputSchema": {
                "type": "object",
                "required": ["command"],
                "properties": {
                    "command": { "type": "object" }
                }
            }
        }
    ])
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

fn dispatch_tool_call(
    engine: &mut PvEngine,
    name: &str,
    args: &Value,
) -> Result<Value, (i32, String)> {
    let payload: Value = match name {
        "list_commands" => serde_json::to_value(PvEngine::registered_commands())
            .map_err(|e| (-32603, format!("序列化命令列表失败: {e}")))?,
        "inspect_tree" => {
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
            json!({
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
            })
        }
        "check_clash" => {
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
            json!({
                "clash_count": alerts.len(),
                "alerts": alerts,
            })
        }
        "compute_quote" => {
            let profile_override: Option<PricingProfile> = match args.get("profile") {
                Some(v) if !v.is_null() => Some(
                    serde_json::from_value(v.clone())
                        .map_err(|e| (-32602, format!("PricingProfile 参数无效: {e}")))?,
                ),
                _ => None,
            };
            engine.dispatch(EngineCommand::ComputeQuote { profile_override });
            let Some(tab) = engine.current() else {
                return Err((-32000, "当前无激活文档".to_string()));
            };
            match &tab.quote_cache {
                Some(report) => serde_json::to_value(report.as_ref())
                    .map_err(|e| (-32603, format!("序列化报价报告失败: {e}")))?,
                None => json!({ "status": engine.status_message }),
            }
        }
        "export_step" => {
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let path = resolve_workspace_path(raw).map_err(|e| (-32002, e))?;
            let mode = match args.get("mode").and_then(Value::as_str) {
                Some("piping_simplified") => StepExportMode::PipingSimplified,
                Some("full_expanded") => StepExportMode::FullExpanded,
                _ => StepExportMode::AssemblyInstanced,
            };
            let path_str = path.display().to_string();
            engine.dispatch(EngineCommand::ExportStep {
                path: path_str.clone(),
                options: StepExportOptions {
                    mode,
                    ..Default::default()
                },
            });
            json!({ "path": path_str, "status": engine.status_message })
        }
        "export_dxf" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?
                .to_string();
            let path = resolve_workspace_path(&path).map_err(|e| (-32002, e))?;
            let path = path.to_string_lossy().into_owned();
            let include_unfold = args
                .get("include_unfold")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            engine.dispatch(EngineCommand::ExportDxf {
                path: path.to_string(),
                options: DxfExportOptions {
                    include_unfold_sheet: include_unfold,
                    ..Default::default()
                },
            });
            json!({ "path": path, "status": engine.status_message })
        }
        "export_dwg" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?
                .to_string();
            let path = resolve_workspace_path(&path).map_err(|e| (-32002, e))?;
            let path = path.to_string_lossy().into_owned();
            engine.dispatch(EngineCommand::ExportDwg {
                path: path.clone(),
                options: DwgExportOptions::default(),
            });
            json!({ "path": path, "status": engine.status_message })
        }
        "export_part_drawings" => {
            let raw_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 output_dir 参数".to_string()))?;
            let dir = resolve_workspace_path(raw_dir).map_err(|e| (-32002, e))?;
            let dir_str = dir.to_string_lossy().into_owned();
            let also_export_dwg = args
                .get("also_export_dwg")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            engine.dispatch(EngineCommand::ExportPartDrawings {
                output_dir: dir_str.clone(),
                encoding: DxfTextEncoding::AutoCadUnicode,
                also_export_dwg,
                dwg_version: DwgVersion::R2018,
            });
            json!({ "output_dir": dir_str, "status": engine.status_message })
        }
        "export_fabrication_dxf" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?
                .to_string();
            let path = resolve_workspace_path(&path).map_err(|e| (-32002, e))?;
            let path = path.to_string_lossy().into_owned();
            let mut options = FabricationDxfOptions::default();
            if let Some(pw) = args.get("plate_width_mm").and_then(Value::as_f64) {
                options.plate_width_mm = pw;
            }
            if let Some(st) = args.get("min_long_seam_stagger_mm").and_then(Value::as_f64) {
                options.min_long_seam_stagger_mm = st;
            }
            engine.dispatch(EngineCommand::ExportFabricationDxf {
                path: path.to_string(),
                options,
            });
            json!({ "path": path, "status": engine.status_message })
        }
        "screenshot" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?
                .to_string();
            let path = resolve_workspace_path(&path).map_err(|e| (-32002, e))?;
            let path = path.to_string_lossy().into_owned();
            let w = args.get("width").and_then(Value::as_u64).unwrap_or(800).clamp(64, 4096) as u32;
            let h = args.get("height").and_then(Value::as_u64).unwrap_or(600).clamp(64, 4096) as u32;
            let Some(tab) = engine.current() else {
                return Err((-32000, "当前无激活文档".to_string()));
            };
            let out_path = Path::new(&path);
            if let Some(parent) = out_path.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)
                    .map_err(|e| (-32000, format!("创建截图目录失败: {e}")))?;
            }
            save_headless_png(
                &tab.scene,
                &tab.viewport,
                tab.doc.work_mode,
                tab.selected_node,
                w,
                h,
                out_path,
            )
            .map_err(|e| (-32000, e))?;
            json!({ "path": path, "width": w, "height": h })
        }
        "build_from_spec" => {
            let spec_val = args
                .get("spec_json")
                .ok_or_else(|| (-32602, "缺少 spec_json 参数".to_string()))?;
            let spec = pv_model::spec::parse_spec_json(&spec_val.to_string())
                .map_err(|e| (-32602, format!("DesignSpec 解析失败: {e}")))?;
            let report = pv_engine::selfcheck::build_from_spec(engine, &spec)
                .map_err(|e| (-32000, format!("构建失败: {e:?}")))?;
            serde_json::to_value(report_summary(&report))
                .map_err(|e| (-32603, format!("序列化自检报告失败: {e}")))?
        }
        "extract_spec" => {
            let Some(tab) = engine.current() else {
                return Err((-32000, "当前无激活文档".to_string()));
            };
            let spec = pv_model::spec::extract_spec(&tab.doc, None)
                .map_err(|e| (-32000, format!("反提失败: {e:?}")))?;
            serde_json::to_value(&spec)
                .map_err(|e| (-32603, format!("序列化规格失败: {e}")))?
        }
        "selfcheck" => {
            let spec_val = args
                .get("spec_json")
                .ok_or_else(|| (-32602, "缺少 spec_json 参数".to_string()))?;
            let spec = pv_model::spec::parse_spec_json(&spec_val.to_string())
                .map_err(|e| (-32602, format!("DesignSpec 解析失败: {e}")))?;
            let idx = engine.active_tab;
            let report = pv_engine::selfcheck::run_selfcheck_on_tab(engine, &spec, idx);
            serde_json::to_value(report_summary(&report))
                .map_err(|e| (-32603, format!("序列化自检报告失败: {e}")))?
        }
        "export_designspec_schema" => {
            let schema = schemars::schema_for!(pv_model::spec::DesignSpec);
            serde_json::to_value(&schema)
                .map_err(|e| (-32603, format!("序列化 Schema 失败: {e}")))?
        }
        "record_correction" => {
            let field_path = args.get("field_path").and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 field_path".to_string()))?;
            let suggested = args.get("suggested").and_then(Value::as_str).unwrap_or("");
            let confirmed = args.get("confirmed").and_then(Value::as_str).unwrap_or("");
            let root = workspace_root().map_err(|e| (-32000, e))?;
            let id = pv_storage::correction_store::append_correction(&root, field_path, suggested, confirmed)
                .map_err(|e| (-32000, e))?;
            json!({ "id": id, "stored": "corrections.jsonl（仅本地）" })
        }
        "save_template" => {
            let name = args.get("name").and_then(Value::as_str).unwrap_or("未命名底模");
            let Some(tab) = engine.current() else {
                return Err((-32000, "当前无激活文档".to_string()));
            };
            let root = workspace_root().map_err(|e| (-32000, e))?;
            let tid = pv_storage::template_store::save_template_from_doc(&root, name, &tab.doc)
                .map_err(|e| (-32000, e))?;
            json!({ "template_id": tid })
        }
        "list_templates" => {
            let root = workspace_root().map_err(|e| (-32000, e))?;
            pv_storage::template_store::seed_from_presets_if_empty(&root)
                .map_err(|e| (-32000, e))?;
            let list = pv_storage::template_store::load_templates(&root)
                .map_err(|e| (-32000, e))?;
            serde_json::to_value(list.iter().map(|t| json!({
                "template_id": t.template_id, "name": t.name,
                "kind": format!("{:?}", t.kind),
                "di_mm": t.di_mm, "shell_length_mm": t.shell_length_mm,
                "thickness_mm": t.thickness_mm, "material": t.material,
            })).collect::<Vec<_>>())
                .map_err(|e| (-32603, format!("序列化底模失败: {e}")))?
        }
        "plan_from_template" => {
            let nl = args.get("nl").and_then(Value::as_str).map(str::to_string);
            let csv = args.get("csv").and_then(Value::as_str).map(str::to_string);
            let root = workspace_root().map_err(|e| (-32000, e))?;
            pv_storage::template_store::seed_from_presets_if_empty(&root)
                .map_err(|e| (-32000, e))?;
            let templates = pv_storage::template_store::load_templates(&root)
                .map_err(|e| (-32000, e))?;
            use pv_engine::planner::Planner as _;
            let spec = pv_engine::planner::TemplatePlanner
                .plan(&pv_engine::planner::PlannerInput { nl, csv, templates })
                .map_err(|e| (-32000, format!("规划失败: {e:?}")))?;
            serde_json::to_value(&spec)
                .map_err(|e| (-32603, format!("序列化规格失败: {e}")))?
        }
        "execute" => {
            let cmd_val = args
                .get("command")
                .ok_or_else(|| (-32602, "缺少 command 参数".to_string()))?;
            let cmd: EngineCommand = serde_json::from_value(cmd_val.clone())
                .map_err(|e| (-32602, format!("EngineCommand 解析失败: {e}")))?;
            // 旁路封堵：命令内全部路径字段由穷举 match 点名后逐个过白名单
            for p in command_path_fields(&cmd) {
                resolve_workspace_path(p).map_err(|e| (-32002, e))?;
            }
            let outcome = engine.dispatch_with_outcome(cmd);
            json!({
                "ok": outcome.ok,
                "status": outcome.message,
                "active_tab": outcome.active_tab,
                "scene_revision": outcome.scene_revision,
            })
        }
        _ => return Err((-32601, format!("未知工具: {name}"))),
    };

    let text = serde_json::to_string_pretty(&payload)
        .map_err(|e| (-32603, format!("格式化输出失败: {e}")))?;
    Ok(json!({
        "content": [{ "type": "text", "text": text }]
    }))
}

#[cfg(test)]
mod workspace_tests {
    use super::*;

    fn temp_root(tag: &str) -> Result<PathBuf, String> {
        let dir = std::env::temp_dir().join(format!("pv_ws_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).map_err(|e| format!("建夹具失败: {e}"))?;
        Ok(dir)
    }

    /// 工作区内的相对路径、含 `..` 但折返后仍在根内的路径、根内绝对路径：全部放行
    #[test]
    fn in_workspace_paths_are_accepted() -> Result<(), String> {
        let root = temp_root("ok")?;
        let canon = root.canonicalize().map_err(|e| e.to_string())?;
        for raw in ["out/a.step", "out/../out/b.step", "out/./c.step"] {
            let got = resolve_workspace_path_in(&root, raw)?;
            assert!(got.starts_with(&canon), "{raw} → {} 不在根内", got.display());
        }
        let abs = root.join("out").join("d.step").display().to_string();
        let got = resolve_workspace_path_in(&root, &abs)?;
        assert!(got.starts_with(&canon));
        Ok(())
    }

    /// `..` 逃逸与根外绝对路径一律拒绝
    #[test]
    fn escapes_are_rejected() -> Result<(), String> {
        let root = temp_root("esc")?;
        for raw in ["../evil.step", "out/../../../evil.step", "/tmp/evil.step"] {
            assert!(resolve_workspace_path_in(&root, raw).is_err(), "{raw} 应被拒绝");
        }
        Ok(())
    }

    /// 符号链接逃逸：根内 link → 根外目录。**目标文件尚不存在时也必须拒绝**——
    /// 否则 create_dir_all 会顺着链接把文件写到根外（第 1 代只在目标已存在时复核）。
    /// 指向根内的正常符号链接放行；失效链接拒绝。
    #[cfg(unix)]
    #[test]
    fn symlinked_directory_escape_is_rejected_even_for_new_files() -> Result<(), String> {
        let root = temp_root("sym")?;
        let outside = std::env::temp_dir().join(format!("pv_ws_sym_{}_outside", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).map_err(|e| e.to_string())?;
        std::fs::write(outside.join("existing.step"), "x").map_err(|e| e.to_string())?;
        std::os::unix::fs::symlink(&outside, root.join("link")).map_err(|e| e.to_string())?;

        assert!(resolve_workspace_path_in(&root, "link/existing.step").is_err(), "已有目标经链接逃逸应拒绝");
        assert!(
            resolve_workspace_path_in(&root, "link/new.step").is_err(),
            "目标尚不存在时同样必须拒绝（否则会写到根外）"
        );
        assert!(resolve_workspace_path_in(&root, "link").is_err(), "链接目录本身指向根外，应拒绝");

        std::os::unix::fs::symlink(root.join("out"), root.join("alias")).map_err(|e| e.to_string())?;
        assert!(resolve_workspace_path_in(&root, "alias/new.step").is_ok(), "指向根内的链接应放行");

        std::os::unix::fs::symlink(outside.join("missing"), root.join("dangling")).map_err(|e| e.to_string())?;
        assert!(resolve_workspace_path_in(&root, "dangling/new.step").is_err(), "失效链接应拒绝");
        let _ = std::fs::remove_dir_all(&outside);
        Ok(())
    }

    /// `execute` 旁路：命令内全部路径字段由穷举 match 点名（无通配臂，新增变体不入此函数即编译失败）
    #[test]
    fn command_path_fields_are_enumerated() {
        let cmd = EngineCommand::GenerateCappCard {
            output_md_path: Some("../x.md".to_string()),
        };
        assert_eq!(command_path_fields(&cmd), vec!["../x.md"]);
        assert!(command_path_fields(&EngineCommand::NewEmptyDocument).is_empty());
        assert!(command_path_fields(&EngineCommand::ExportStep {
            path: "a.step".to_string(),
            options: Default::default(),
        })
        .len() == 1);
    }
}
