//! HuyangPV 标准 JSON-RPC 2.0 over stdio MCP Server（双模：桌面实时直连 + 本地无头回退）
//!
//! 统一复用 `pv_ai::runtime::ai_tools` 工具核心（含 `inspect_design` / `measure` / `batch` /
//! `check_parameters` / `skill_reference` / `describe_command` / `screenshot` / `build_from_spec` 等）：
//! - 若指定桌面控制地址（默认 `127.0.0.1:27888`）在线，自动透传请求至桌面实时视口；
//! - 若桌面未运行或传 `--headless`，无缝以本地无头 `PvEngine` 执行并严格执行工作区路径白名单。

use pv_ai::runtime::ai_tools::{AiToolContext, ai_tool_definitions, dispatch_ai_tool};
use pv_engine::{EngineCommand, PvEngine, command_path_fields};
use pv_ext::mcp::{McpPermissionLevel, ToolRiskDomain, check_permission};
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 默认桌面控制端口（与 `pv-desktop` `DEFAULT_CONTROL_PORT` 对齐）
pub const DEFAULT_DESKTOP_CONTROL_ADDR: &str = "127.0.0.1:27888";

/// 运行纯无头 stdio MCP 服务主循环
pub fn run_stdio_mcp(engine: &mut PvEngine) -> Result<(), String> {
    run_stdio_mcp_with_bridge(engine, None)
}

/// 运行支持桌面在线桥接的 stdio MCP 服务主循环（`bridge_addr = Some("127.0.0.1:27888")` 时优先透传）
pub fn run_stdio_mcp_with_bridge(
    engine: &mut PvEngine,
    bridge_addr: Option<&str>,
) -> Result<(), String> {
    run_stdio_mcp_with_options(engine, bridge_addr, McpPermissionLevel::FullAccess)
}

/// 运行支持桌面在线桥接与权限分级的 stdio MCP 服务主循环
pub fn run_stdio_mcp_with_options(
    engine: &mut PvEngine,
    bridge_addr: Option<&str>,
    permission: McpPermissionLevel,
) -> Result<(), String> {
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

        // 权限分级预检先于桌面桥接透传，杜绝通过桌面实时连线绕过 read_only / canvas_reversible 约束
        let resp_opt = if let Some(denied) = enforce_mcp_permission(&req, permission) {
            Some(denied)
        } else if let Some(addr) = bridge_addr
            && let Some(forwarded) = try_forward_to_desktop(addr, &req)
        {
            forwarded
        } else {
            handle_mcp_request_with_permission(engine, &req, permission)
        };

        if let Some(resp) = resp_opt {
            let _ = writeln!(out, "{resp}");
            let _ = out.flush();
        }
    }
    Ok(())
}

fn load_desktop_control_token(port: u16) -> Option<String> {
    if let Ok(env_tok) = std::env::var("PVSTUDIO_CONTROL_TOKEN") {
        let trimmed = env_tok.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let dir = {
        #[cfg(windows)]
        {
            std::env::var("LOCALAPPDATA")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(|s| PathBuf::from(s).join("PVStudio").join("control"))
                .unwrap_or_else(|| std::env::temp_dir().join("pvstudio-control"))
        }
        #[cfg(not(windows))]
        {
            std::env::var("HOME")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(|s| PathBuf::from(s).join(".pvstudio").join("control"))
                .unwrap_or_else(|| std::env::temp_dir().join("pvstudio-control"))
        }
    };
    let raw = std::fs::read_to_string(dir.join(format!("{port}.token"))).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn try_forward_to_desktop(addr: &str, req: &Value) -> Option<Option<Value>> {
    let sock_addr = parse_loopback_addr(addr)?;
    let token = load_desktop_control_token(sock_addr.port())?;
    // 150ms 快速探活，未打开桌面端时零卡顿回退 headless
    let mut stream = TcpStream::connect_timeout(&sock_addr, Duration::from_millis(150)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let body = req.to_string();
    let http_req = format!(
        "POST /rpc HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(http_req.as_bytes()).ok()?;
    stream.flush().ok()?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).ok()?;
    if !status_line.contains(" 200 ") && !status_line.contains(" 204 ") {
        return None;
    }

    let mut content_len: usize = 0;
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).ok()?;
        let t = h.trim();
        if t.is_empty() {
            break;
        }
        if let Some((k, v)) = t.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
            && let Ok(n) = v.trim().parse::<usize>()
        {
            content_len = n;
        }
    }
    if status_line.contains(" 204 ") || content_len == 0 {
        return Some(None);
    }
    let mut resp_buf = vec![0u8; content_len.min(16 * 1024 * 1024)];
    reader.read_exact(&mut resp_buf).ok()?;
    let resp_val: Value = serde_json::from_slice(&resp_buf).ok()?;
    Some(Some(resp_val))
}

fn parse_loopback_addr(addr: &str) -> Option<SocketAddr> {
    let sock_addr: SocketAddr = addr.parse().ok()?;
    sock_addr.ip().is_loopback().then_some(sock_addr)
}

/// 工作区白名单根：`PVSTUDIO_WORKSPACE` 显式指定，否则进程启动目录
fn workspace_root() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("PVSTUDIO_WORKSPACE")
        && !p.trim().is_empty()
    {
        return Ok(PathBuf::from(p));
    }
    std::env::current_dir().map_err(|e| format!("无法确定工作区根: {e}"))
}

/// 解析并校验工作区白名单路径（委托给 `pv-engine::ai_tools::resolve_workspace_path_in`）
pub fn resolve_workspace_path_in(root: &Path, raw: &str) -> Result<PathBuf, String> {
    pv_ai::runtime::ai_tools::resolve_workspace_path_in(root, raw)
}

fn is_known_ai_tool_name(name: &str) -> bool {
    matches!(
        name,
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
    )
}

/// 判定 MCP 工具调用的风险域（用于 `pv_ext::mcp::check_permission` 三级权限分级校验；未知/异常均 fail-closed）
#[must_use]
pub fn classify_tool_domain(name: &str, args: &Value) -> ToolRiskDomain {
    classify_tool_domain_with_depth(name, args, 0)
}

fn classify_tool_domain_with_depth(name: &str, args: &Value, depth: u8) -> ToolRiskDomain {
    if depth >= 8 {
        return ToolRiskDomain::HighRisk;
    }
    match name {
        "skill_reference"
        | "list_commands"
        | "describe_command"
        | "inspect_design"
        | "measure"
        | "check_parameters"
        | "documents"
        | "inspect_tree"
        | "check_clash"
        | "compute_quote"
        | "extract_spec"
        | "selfcheck"
        | "export_designspec_schema"
        | "list_templates"
        | "plan_from_template" => ToolRiskDomain::Read,
        "undo" | "redo" | "save_checkpoint" | "restore_checkpoint" | "new_design"
        | "build_from_spec" => ToolRiskDomain::CoreMutation,
        "open"
        | "save"
        | "export_step"
        | "export_dxf"
        | "export_dwg"
        | "export_part_drawings"
        | "export_fabrication_dxf"
        | "export_mesh"
        | "export_hlr_dxf"
        | "screenshot"
        | "record_correction"
        | "save_template" => ToolRiskDomain::ExportIo,
        "execute" => match args.get("command") {
            Some(cmd_val) => {
                if let Ok(cmd) = serde_json::from_value::<EngineCommand>(cmd_val.clone()) {
                    if !command_path_fields(&cmd).is_empty() {
                        ToolRiskDomain::ExportIo
                    } else if cmd.is_document_mutating() {
                        ToolRiskDomain::CoreMutation
                    } else {
                        ToolRiskDomain::Read
                    }
                } else {
                    // ExportCommand 文件导出域及未识别指令统一按高风险外写/拦截域（fail-closed）处置
                    ToolRiskDomain::ExportIo
                }
            }
            None => ToolRiskDomain::HighRisk,
        },
        "batch" => {
            let Some(steps) = args.get("commands").and_then(Value::as_array) else {
                return ToolRiskDomain::HighRisk;
            };
            let mut domain = ToolRiskDomain::Read;
            for step in steps {
                let sub = if let Some(cmd_name) = step.get("command").and_then(Value::as_str) {
                    let step_params = step.get("params").cloned().unwrap_or_else(|| json!({}));
                    if is_known_ai_tool_name(cmd_name) {
                        classify_tool_domain_with_depth(cmd_name, &step_params, depth + 1)
                    } else {
                        // 对齐 handlers.rs::parse_batch_step：非工具名的 command 按 EngineCommand JSON 包装为 execute
                        let wrapped = if step_params.as_object().is_none_or(|m| m.is_empty()) {
                            Value::String(cmd_name.to_string())
                        } else {
                            json!({ cmd_name: step_params })
                        };
                        classify_tool_domain_with_depth(
                            "execute",
                            &json!({ "command": wrapped }),
                            depth + 1,
                        )
                    }
                } else if let Some(step_name) = step
                    .get("name")
                    .or_else(|| step.get("tool"))
                    .and_then(Value::as_str)
                {
                    let step_args = step
                        .get("arguments")
                        .or_else(|| step.get("args"))
                        .unwrap_or(&Value::Null);
                    classify_tool_domain_with_depth(step_name, step_args, depth + 1)
                } else if step.is_object() || step.is_string() {
                    // 直接传 EngineCommand JSON（如 {"UpdateProjectMeta": {...}}）
                    classify_tool_domain_with_depth(
                        "execute",
                        &json!({ "command": step }),
                        depth + 1,
                    )
                } else {
                    ToolRiskDomain::HighRisk
                };
                match sub {
                    ToolRiskDomain::HighRisk => return ToolRiskDomain::HighRisk,
                    ToolRiskDomain::ExportIo => domain = ToolRiskDomain::ExportIo,
                    ToolRiskDomain::CoreMutation => {
                        if domain == ToolRiskDomain::Read {
                            domain = ToolRiskDomain::CoreMutation;
                        }
                    }
                    ToolRiskDomain::Read => {}
                }
            }
            domain
        }
        // 未识别工具与空工具名一律按最高风险域阻断（fail-closed）
        _ => ToolRiskDomain::HighRisk,
    }
}

/// 统一 MCP `tools/call` 权限校验（供桌面透传入口与本地无头执行入口共同前置调用）
fn enforce_mcp_permission(req: &Value, permission: McpPermissionLevel) -> Option<Value> {
    let req_id = req.get("id")?.clone();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    if method != "tools/call" {
        return None;
    }
    let params = req.get("params").cloned().unwrap_or(Value::Null);
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let domain = classify_tool_domain(name, &args);
    let decision = check_permission(permission, domain);
    if decision.allowed {
        None
    } else {
        Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": {
                "code": -32002,
                "message": decision.denial_reason.unwrap_or("当前权限级别拒绝该工具调用")
            }
        }))
    }
}

/// 处理单条 MCP JSON-RPC 请求（无 `id` 的通知返回 `None`；默认全权模式）
#[must_use]
pub fn handle_mcp_request(engine: &mut PvEngine, req: &Value) -> Option<Value> {
    handle_mcp_request_with_permission(engine, req, McpPermissionLevel::FullAccess)
}

/// 处理单条 MCP JSON-RPC 请求（按指定权限级别校验工具风险域）
#[must_use]
pub fn handle_mcp_request_with_permission(
    engine: &mut PvEngine,
    req: &Value,
    permission: McpPermissionLevel,
) -> Option<Value> {
    let req_id = req.get("id")?.clone();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "pvstudio-mcp", "version": env!("CARGO_PKG_VERSION") }
        })),
        "tools/list" => Ok(json!({ "tools": ai_tool_definitions() })),
        "tools/call" => {
            if let Some(denied) = enforce_mcp_permission(req, permission) {
                return Some(denied);
            }
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let root = match workspace_root() {
                Ok(r) => r,
                Err(e) => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": { "code": -32000, "message": e }
                    }));
                }
            };
            let ctx = AiToolContext {
                workspace_root: Some(&root),
                allow_disk_io: permission >= McpPermissionLevel::FullAccess,
            };
            dispatch_ai_tool(engine, name, &args, &ctx).and_then(|res| {
                serde_json::to_string_pretty(&res.payload)
                    .map_err(|e| (-32603, format!("格式化输出失败: {e}")))
                    .map(|text| json!({ "content": [{ "type": "text", "text": text }] }))
            })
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

#[cfg(test)]
mod workspace_tests {
    use super::*;
    use pv_engine::ExportCommand;

    #[test]
    fn desktop_bridge_addresses_must_be_loopback() {
        assert!(parse_loopback_addr("127.0.0.1:27888").is_some());
        assert!(parse_loopback_addr("[::1]:27888").is_some());
        assert!(parse_loopback_addr("192.0.2.1:27888").is_none());
    }

    fn temp_root(tag: &str) -> Result<PathBuf, String> {
        let dir = std::env::temp_dir().join(format!("pv_ws_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).map_err(|e| format!("建夹具失败: {e}"))?;
        Ok(dir)
    }

    #[test]
    fn in_workspace_paths_are_accepted() -> Result<(), String> {
        let root = temp_root("ok")?;
        let canon = root.canonicalize().map_err(|e| e.to_string())?;
        for raw in ["out/a.step", "out/../out/b.step", "out/./c.step"] {
            let got = resolve_workspace_path_in(&root, raw)?;
            assert!(
                got.starts_with(&canon),
                "{raw} → {} 不在根内",
                got.display()
            );
        }
        let abs = root.join("out").join("d.step").display().to_string();
        let got = resolve_workspace_path_in(&root, &abs)?;
        assert!(got.starts_with(&canon));
        Ok(())
    }

    #[test]
    fn escapes_are_rejected() -> Result<(), String> {
        let root = temp_root("esc")?;
        for raw in ["../evil.step", "out/../../../evil.step", "/tmp/evil.step"] {
            assert!(
                resolve_workspace_path_in(&root, raw).is_err(),
                "{raw} 应被拒绝"
            );
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_directory_escape_is_rejected_even_for_new_files() -> Result<(), String> {
        let root = temp_root("sym")?;
        let outside =
            std::env::temp_dir().join(format!("pv_ws_sym_{}_outside", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).map_err(|e| e.to_string())?;
        std::fs::write(outside.join("existing.step"), "x").map_err(|e| e.to_string())?;
        std::os::unix::fs::symlink(&outside, root.join("link")).map_err(|e| e.to_string())?;

        assert!(resolve_workspace_path_in(&root, "link/existing.step").is_err());
        assert!(resolve_workspace_path_in(&root, "link/new.step").is_err());
        assert!(resolve_workspace_path_in(&root, "link").is_err());

        std::os::unix::fs::symlink(root.join("out"), root.join("alias"))
            .map_err(|e| e.to_string())?;
        assert!(resolve_workspace_path_in(&root, "alias/new.step").is_ok());

        std::os::unix::fs::symlink(outside.join("missing"), root.join("dangling"))
            .map_err(|e| e.to_string())?;
        assert!(resolve_workspace_path_in(&root, "dangling/new.step").is_err());
        let _ = std::fs::remove_dir_all(&outside);
        Ok(())
    }

    #[test]
    fn command_path_fields_are_enumerated() {
        // 导出/文件 I/O 域路径提取（ExportCommand）
        let capp = ExportCommand::GenerateCappCard {
            output_md_path: Some("../x.md".to_string()),
        };
        assert_eq!(
            pv_engine::export_command_path_fields(&capp),
            vec!["../x.md"]
        );
        assert_eq!(
            pv_engine::export_command_path_fields(&ExportCommand::ExportStep {
                path: "a.step".to_string(),
                options: Default::default(),
            })
            .len(),
            1
        );
        // 纯文档原语域：LoadReferenceMesh 为仅存的输入 I/O 路径之一
        let load_ref = EngineCommand::LoadReferenceMesh {
            path: "ref.stl".to_string(),
            scale: 1.0,
        };
        assert_eq!(command_path_fields(&load_ref), vec!["ref.stl"]);
        assert!(command_path_fields(&EngineCommand::NewEmptyDocument).is_empty());
    }

    #[test]
    fn mcp_permission_levels_enforce_risk_domains() {
        let mut engine = PvEngine::new();
        let read_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "inspect_design", "arguments": {} }
        });
        let mutate_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "undo", "arguments": {} }
        });
        let export_req = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "export_step", "arguments": { "path": "out.stp" } }
        });

        // read_only：允许只读，拒绝 CoreMutation 与 ExportIo
        let r1 = handle_mcp_request_with_permission(
            &mut engine,
            &read_req,
            McpPermissionLevel::ReadOnly,
        );
        assert!(r1.as_ref().is_some_and(|v| v.get("result").is_some()));
        let r2 = handle_mcp_request_with_permission(
            &mut engine,
            &mutate_req,
            McpPermissionLevel::ReadOnly,
        );
        assert_eq!(
            r2.as_ref().and_then(|v| v["error"]["code"].as_i64()),
            Some(-32002)
        );
        let r3 = handle_mcp_request_with_permission(
            &mut engine,
            &export_req,
            McpPermissionLevel::ReadOnly,
        );
        assert_eq!(
            r3.as_ref().and_then(|v| v["error"]["code"].as_i64()),
            Some(-32002)
        );

        // canvas_reversible：允许 CoreMutation，拒绝 ExportIo
        let c2 = handle_mcp_request_with_permission(
            &mut engine,
            &mutate_req,
            McpPermissionLevel::CanvasReversible,
        );
        assert!(c2.as_ref().is_some_and(|v| v.get("result").is_some()));
        let c3 = handle_mcp_request_with_permission(
            &mut engine,
            &export_req,
            McpPermissionLevel::CanvasReversible,
        );
        assert_eq!(
            c3.as_ref().and_then(|v| v["error"]["code"].as_i64()),
            Some(-32002)
        );

        // 标准 Schema 的 batch {command, params} / EngineCommand JSON 不得在 read_only 下绕过拦截
        let batch_mutate = json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "batch",
                "arguments": {
                    "commands": [
                        { "command": "inspect_design", "params": {} },
                        { "command": "undo", "params": {} }
                    ]
                }
            }
        });
        let b_ro = handle_mcp_request_with_permission(
            &mut engine,
            &batch_mutate,
            McpPermissionLevel::ReadOnly,
        );
        assert_eq!(
            b_ro.as_ref().and_then(|v| v["error"]["code"].as_i64()),
            Some(-32002)
        );

        let batch_direct_cmd = json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "batch",
                "arguments": {
                    "commands": [
                        { "NewEmptyDocument": null }
                    ]
                }
            }
        });
        assert_eq!(
            classify_tool_domain("batch", &batch_direct_cmd["params"]["arguments"]),
            ToolRiskDomain::CoreMutation
        );
        assert!(enforce_mcp_permission(&batch_direct_cmd, McpPermissionLevel::ReadOnly).is_some());

        // 未知工具必须 fail-closed 判为 HighRisk
        assert_eq!(
            classify_tool_domain("unknown_danger_tool", &json!({})),
            ToolRiskDomain::HighRisk
        );
        let unknown_req = json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": { "name": "unknown_danger_tool", "arguments": {} }
        });
        assert!(enforce_mcp_permission(&unknown_req, McpPermissionLevel::ReadOnly).is_some());
        // P0 回归：read_only 下经 execute 保存方案快照必须被拒（不得旁路写入）
        let cp_cmd = EngineCommand::SaveCheckpoint {
            label: "x".to_string(),
        };
        let cp_exec = json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "execute",
                "arguments": {
                    "command": serde_json::to_value(&cp_cmd).unwrap_or(Value::Null)
                }
            }
        });
        assert_eq!(
            classify_tool_domain("execute", &cp_exec["params"]["arguments"]),
            ToolRiskDomain::CoreMutation,
            "保存方案快照经 execute 必须归为文档变更域"
        );
        assert!(
            enforce_mcp_permission(&cp_exec, McpPermissionLevel::ReadOnly).is_some(),
            "只读权限不得经 execute 保存方案快照"
        );
        assert!(
            enforce_mcp_permission(&unknown_req, McpPermissionLevel::CanvasReversible).is_some()
        );
    }
}
