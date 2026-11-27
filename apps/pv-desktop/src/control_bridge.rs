//! 桌面端本地回环 MCP/JSON-RPC 控制通道（对标 SolidCraft `127.0.0.1:27878` 在线实时协同）
//!
//! - 默认绑定 `127.0.0.1:27888`（仅本机回环，禁止公网监听）
//! - 支持 `GET /health` 健康探活 与 `POST /rpc` JSON-RPC 2.0 调度
//! - 所有引擎命令均在桌面主线程执行并即时同步 3D 视口与活动徽标

use pv_engine::PvEngine;
use pv_engine::ai_tools::{AiToolContext, ai_tool_definitions, dispatch_ai_tool};
use pv_model::NodeId;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// 默认桌面控制端口
pub const DEFAULT_CONTROL_PORT: u16 = 27888;
const MAX_RPC_BODY_BYTES: usize = 8 * 1024 * 1024;

/// 桌面端 AI 协同实时活动与游标状态（内置 Agent 与外部 MCP 共享更新）
#[derive(Debug, Clone)]
pub struct AgentActivityState {
    /// 是否显示视口右上角 AI 协同活动徽标
    pub cursor_visible: bool,
    /// 外部或内置 AI 变更/触及构件时是否自动高亮并选中对应节点
    pub auto_focus_touched: bool,
    /// 当前是否正在后台推理或执行
    pub is_busy: bool,
    /// 当前或最近一次执行状态说明
    pub last_summary: String,
    /// 最近一次调用的工具名
    pub last_tool: String,
    /// 最近触及的构件节点 ID
    pub last_touched_node: Option<NodeId>,
    /// 最近一次活动时间戳
    pub last_active_at: Option<Instant>,
    /// 累计执行的工具次数
    pub call_count: u64,
    /// 本地控制桥接端口（`None` 表示禁用或绑定失败）
    pub bridge_port: Option<u16>,
    /// 本地控制桥接启动提示
    pub bridge_status: String,
}

impl Default for AgentActivityState {
    fn default() -> Self {
        Self {
            cursor_visible: true,
            auto_focus_touched: true,
            is_busy: false,
            last_summary: String::new(),
            last_tool: String::new(),
            last_touched_node: None,
            last_active_at: None,
            call_count: 0,
            bridge_port: None,
            bridge_status: "未启用".to_string(),
        }
    }
}

impl AgentActivityState {
    /// 记录一次 AI 工具调用活动
    pub fn record_activity(
        &mut self,
        tool: impl Into<String>,
        summary: impl Into<String>,
        touched: Option<NodeId>,
    ) {
        self.last_tool = tool.into();
        self.last_summary = summary.into();
        self.last_touched_node = touched;
        self.last_active_at = Some(Instant::now());
        self.call_count = self.call_count.saturating_add(1);
    }

    /// 是否在当前时刻显示活动徽标（正在运行，或距上次 AI 活动未超过 8 秒）
    #[must_use]
    pub fn should_show_badge(&self) -> bool {
        if !self.cursor_visible {
            return false;
        }
        if self.is_busy {
            return true;
        }
        self.last_active_at
            .is_some_and(|t| t.elapsed() <= Duration::from_secs(8))
    }
}

struct PendingRpc {
    request: Value,
    reply_tx: mpsc::SyncSender<Option<Value>>,
}

/// 桌面端后台回环控制桥接器
pub struct ControlBridge {
    rx: mpsc::Receiver<PendingRpc>,
    shutdown: Arc<AtomicBool>,
    pub bound_port: u16,
}

impl Drop for ControlBridge {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }
}

impl ControlBridge {
    /// 启动本地回环监听线程（仅绑 `127.0.0.1`）
    pub fn start(port: u16, repaint_ctx: egui::Context) -> Result<Self, String> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = TcpListener::bind(addr)
            .map_err(|e| format!("绑定本地控制端口 127.0.0.1:{port} 失败: {e}"))?;
        let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        let _ = listener.set_nonblocking(true);

        let (tx, rx) = mpsc::channel::<PendingRpc>();
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&shutdown);

        std::thread::Builder::new()
            .name("pv-control-bridge".to_string())
            .spawn(move || {
                while !stop_flag.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _peer)) => {
                            let tx_clone = tx.clone();
                            let ctx_clone = repaint_ctx.clone();
                            std::thread::spawn(move || {
                                handle_http_connection(stream, &tx_clone, &ctx_clone, actual_port);
                            });
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(35));
                        }
                        Err(_) => {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })
            .map_err(|e| format!("启动控制桥接线程失败: {e}"))?;

        Ok(Self {
            rx,
            shutdown,
            bound_port: actual_port,
        })
    }

    /// 在桌面主线程每帧排空并执行外部 MCP / RPC 请求
    pub fn drain_and_execute(
        &self,
        engine: &mut PvEngine,
        activity: &mut AgentActivityState,
        ws_root: Option<&PathBuf>,
    ) -> bool {
        let mut processed_any = false;
        while let Ok(item) = self.rx.try_recv() {
            processed_any = true;
            let resp = execute_rpc_on_desktop(engine, activity, &item.request, ws_root);
            let _ = item.reply_tx.send(resp);
        }
        processed_any
    }
}

fn execute_rpc_on_desktop(
    engine: &mut PvEngine,
    activity: &mut AgentActivityState,
    req: &Value,
    ws_root: Option<&PathBuf>,
) -> Option<Value> {
    let req_id = req.get("id")?.clone();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    let result: Result<Value, (i32, String)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": {
                "name": "pvstudio-desktop-mcp",
                "version": env!("CARGO_PKG_VERSION"),
                "connectedDesktop": true
            }
        })),
        "tools/list" => {
            let mut defs = ai_tool_definitions().as_array().cloned().unwrap_or_default();
            defs.push(json!({
                "name": "agent_cursor",
                "description": "配置桌面端视口 AI 协同活动徽标与构件自动高亮聚焦（仅桌面直连模式可用）",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "show": { "type": "boolean" },
                        "auto_focus": { "type": "boolean" }
                    }
                }
            }));
            Ok(json!({ "tools": defs }))
        }
        "tools/call" => {
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

            if tool_name == "agent_cursor" {
                if let Some(show) = args.get("show").and_then(Value::as_bool) {
                    activity.cursor_visible = show;
                }
                if let Some(af) = args.get("auto_focus").and_then(Value::as_bool) {
                    activity.auto_focus_touched = af;
                }
                let payload = json!({
                    "show": activity.cursor_visible,
                    "auto_focus": activity.auto_focus_touched,
                    "call_count": activity.call_count,
                });
                let text = serde_json::to_string_pretty(&payload).unwrap_or_default();
                Ok(json!({ "content": [{ "type": "text", "text": text }] }))
            } else {
                let ctx = AiToolContext {
                    workspace_root: ws_root.map(PathBuf::as_path),
                    allow_disk_io: true,
                };
                match dispatch_ai_tool(engine, tool_name, &args, &ctx) {
                    Ok(res) => {
                        if activity.auto_focus_touched
                            && let Some(nid) = res.touched_node_id
                            && let Some(tab) = engine.current_mut()
                        {
                            tab.selected_node = Some(nid);
                        }
                        activity.record_activity(
                            tool_name.to_string(),
                            res.summary_line.clone(),
                            res.touched_node_id,
                        );
                        let text = serde_json::to_string_pretty(&res.payload)
                            .map_err(|e| (-32603, format!("格式化输出失败: {e}")));
                        text.map(|t| json!({ "content": [{ "type": "text", "text": t }] }))
                    }
                    Err((code, msg)) => Err((code, msg)),
                }
            }
        }
        _ => Err((-32601, format!("不支持的 MCP 方法: {method}"))),
    };

    match result {
        Ok(res) => Some(json!({ "jsonrpc": "2.0", "id": req_id, "result": res })),
        Err((code, msg)) => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": code, "message": msg }
        })),
    }
}

fn handle_http_connection(
    mut stream: TcpStream,
    tx: &mpsc::Sender<PendingRpc>,
    repaint_ctx: &egui::Context,
    port: u16,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() || request_line.is_empty() {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");

    let mut content_len: usize = 0;
    loop {
        let mut hline = String::new();
        if reader.read_line(&mut hline).is_err() {
            return;
        }
        let trimmed = hline.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
            && let Ok(len) = v.trim().parse::<usize>()
        {
            content_len = len;
        }
    }

    if method.eq_ignore_ascii_case("GET") && path == "/health" {
        let body = json!({
            "ok": true,
            "app": "pv-desktop",
            "version": env!("CARGO_PKG_VERSION"),
            "pid": std::process::id(),
            "port": port,
        })
        .to_string();
        write_http_json(&mut stream, "200 OK", &body);
        return;
    }

    if !method.eq_ignore_ascii_case("POST") || path != "/rpc" {
        write_http_json(
            &mut stream,
            "404 Not Found",
            r#"{"error":"use GET /health or POST /rpc"}"#,
        );
        return;
    }

    if content_len == 0 || content_len > MAX_RPC_BODY_BYTES {
        write_http_json(
            &mut stream,
            "400 Bad Request",
            r#"{"error":"invalid or oversized Content-Length"}"#,
        );
        return;
    }

    let mut body = vec![0u8; content_len];
    if reader.read_exact(&mut body).is_err() {
        write_http_json(&mut stream, "400 Bad Request", r#"{"error":"incomplete body"}"#);
        return;
    }

    let req: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let err = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("JSON 解析失败: {e}") }
            })
            .to_string();
            write_http_json(&mut stream, "200 OK", &err);
            return;
        }
    };

    let (reply_tx, reply_rx) = mpsc::sync_channel::<Option<Value>>(1);
    if tx.send(PendingRpc { request: req, reply_tx }).is_err() {
        write_http_json(
            &mut stream,
            "503 Service Unavailable",
            r#"{"error":"desktop event loop closed"}"#,
        );
        return;
    }
    repaint_ctx.request_repaint();

    match reply_rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Some(resp)) => write_http_json(&mut stream, "200 OK", &resp.to_string()),
        Ok(None) => write_http_json(&mut stream, "204 No Content", ""),
        Err(_) => {
            let err = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32000, "message": "桌面端主线程响应超时" }
            })
            .to_string();
            write_http_json(&mut stream, "200 OK", &err);
        }
    }
}

fn write_http_json(stream: &mut TcpStream, status: &str, body: &str) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body.as_bytes());
    }
    let _ = stream.flush();
}
