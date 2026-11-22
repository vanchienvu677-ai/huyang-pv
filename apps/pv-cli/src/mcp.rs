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
    DxfExportOptions, EngineCommand, FabricationDxfOptions, PvEngine, StepExportMode,
    StepExportOptions,
};
use pv_fab_quote::PricingProfile;
use pv_viewport::save_headless_png;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::Path;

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
            "serverInfo": { "name": "huyang-pv-mcp", "version": env!("CARGO_PKG_VERSION") }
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
            "description": "列出 HuyangPV 中央引擎注册的全部命令",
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
            "description": "执行湖阳 14 列报价与焊材定额核算（可选传入 PricingProfile JSON）",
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
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let mode = match args.get("mode").and_then(Value::as_str) {
                Some("piping_simplified") => StepExportMode::PipingSimplified,
                Some("full_expanded") => StepExportMode::FullExpanded,
                _ => StepExportMode::AssemblyInstanced,
            };
            engine.dispatch(EngineCommand::ExportStep {
                path: path.to_string(),
                options: StepExportOptions {
                    mode,
                    ..Default::default()
                },
            });
            json!({ "path": path, "status": engine.status_message })
        }
        "export_dxf" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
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
        "export_fabrication_dxf" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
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
                .ok_or_else(|| (-32602, "缺少 path 参数".to_string()))?;
            let w = args.get("width").and_then(Value::as_u64).unwrap_or(800).clamp(64, 4096) as u32;
            let h = args.get("height").and_then(Value::as_u64).unwrap_or(600).clamp(64, 4096) as u32;
            let Some(tab) = engine.current() else {
                return Err((-32000, "当前无激活文档".to_string()));
            };
            let out_path = Path::new(path);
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
        "execute" => {
            let cmd_val = args
                .get("command")
                .ok_or_else(|| (-32602, "缺少 command 参数".to_string()))?;
            let cmd: EngineCommand = serde_json::from_value(cmd_val.clone())
                .map_err(|e| (-32602, format!("EngineCommand 解析失败: {e}")))?;
            engine.dispatch(cmd);
            json!({ "status": engine.status_message })
        }
        _ => return Err((-32601, format!("未知工具: {name}"))),
    };

    let text = serde_json::to_string_pretty(&payload)
        .map_err(|e| (-32603, format!("格式化输出失败: {e}")))?;
    Ok(json!({
        "content": [{ "type": "text", "text": text }]
    }))
}
