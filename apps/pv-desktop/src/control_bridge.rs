//! 桌面端本地回环 MCP/JSON-RPC 控制通道（对标 SolidCraft `127.0.0.1:27878` 在线实时协同）
//!
//! - 默认绑定 `127.0.0.1:27888`（仅本机回环，禁止公网监听）
//! - 支持 `GET /health` 健康探活 与 `POST /rpc` JSON-RPC 2.0 调度
//! - 所有引擎命令均在桌面主线程执行并即时同步 3D 视口与活动徽标

use pv_ai::runtime::ai_tools::{AiToolContext, ai_tool_definitions, dispatch_ai_tool};
use pv_engine::PvEngine;
use pv_model::NodeId;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// 默认桌面控制端口
pub const DEFAULT_CONTROL_PORT: u16 = 27888;
const MAX_RPC_BODY_BYTES: usize = 8 * 1024 * 1024;
const MAX_CONCURRENT_CONNS: usize = 16;
const MAX_HEADER_LINES: usize = 64;
const MAX_REQUEST_LINE_BYTES: usize = 8 * 1024;
const MAX_HEADER_LINE_BYTES: usize = 8 * 1024;
const MAX_HEADER_BYTES: usize = 32 * 1024;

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

struct ActiveConnGuard {
    counter: Arc<AtomicUsize>,
}

impl Drop for ActiveConnGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

/// 桌面端后台回环控制桥接器
pub struct ControlBridge {
    rx: mpsc::Receiver<PendingRpc>,
    shutdown: Arc<AtomicBool>,
    token_path: Option<PathBuf>,
    pub bound_port: u16,
}

impl Drop for ControlBridge {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(p) = &self.token_path {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl ControlBridge {
    /// 获取会话签发的随机 Bearer Token 文件路径（仅用于展示保护状态，绝不读出明文）
    #[must_use]
    pub fn token_path(&self) -> Option<&Path> {
        self.token_path.as_deref()
    }

    /// 启动本地回环监听线程（仅绑 `127.0.0.1`，并签发 256-bit 随机 Bearer Token）
    pub fn start(port: u16, repaint_ctx: egui::Context) -> Result<Self, String> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = TcpListener::bind(addr)
            .map_err(|e| format!("绑定本地控制端口 127.0.0.1:{port} 失败: {e}"))?;
        let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        let _ = listener.set_nonblocking(true);

        let token = generate_session_token_hex()?;
        let token_path = write_control_token_file(actual_port, &token)?;
        let expected_token = Arc::new(token);

        let (tx, rx) = mpsc::channel::<PendingRpc>();
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&shutdown);
        let active_conns = Arc::new(AtomicUsize::new(0));

        std::thread::Builder::new()
            .name("pv-control-bridge".to_string())
            .spawn(move || {
                while !stop_flag.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _peer)) => {
                            let prev = active_conns.fetch_add(1, Ordering::AcqRel);
                            if prev >= MAX_CONCURRENT_CONNS {
                                active_conns.fetch_sub(1, Ordering::AcqRel);
                                write_http_json(
                                    &mut stream,
                                    "503 Service Unavailable",
                                    r#"{"error":"too many concurrent control connections"}"#,
                                );
                                continue;
                            }
                            let guard = ActiveConnGuard {
                                counter: Arc::clone(&active_conns),
                            };
                            let tx_clone = tx.clone();
                            let ctx_clone = repaint_ctx.clone();
                            let token_clone = Arc::clone(&expected_token);
                            std::thread::spawn(move || {
                                let _guard = guard;
                                handle_http_connection(
                                    stream,
                                    &tx_clone,
                                    &ctx_clone,
                                    actual_port,
                                    &token_clone,
                                );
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
            .map_err(|e| {
                let _ = std::fs::remove_file(&token_path);
                format!("启动控制桥接线程失败: {e}")
            })?;

        Ok(Self {
            rx,
            shutdown,
            token_path: Some(token_path),
            bound_port: actual_port,
        })
    }

    /// 在桌面主线程排空并执行外部 MCP / RPC 请求（每帧有预算，剩余留到下一帧）
    ///
    /// 性能修复：原实现 `while try_recv()` 无界排空，请求积压时一帧内连续执行多个同步
    /// 工具（几何重建/导出/自检），造成 30s 级 UI 卡顿。现每帧最多处理
    /// `MAX_RPC_PER_FRAME` 条，并对总耗时设置 `RPC_FRAME_BUDGET` 上限；超出预算时
    /// 剩余请求保留在队列中，返回 `true` 请求下一帧重绘。
    ///
    /// 注意：单个请求本身若耗时很长，时间预算无法中断它（同步调用栈），
    /// 仍需后续把重任务移入后台线程。本补丁解决的是"多请求连续占用一帧"的问题。
    pub fn drain_and_execute(
        &self,
        engine: &mut PvEngine,
        activity: &mut AgentActivityState,
        ws_root: Option<&PathBuf>,
        read_only_review: bool,
        allow_disk_io: bool,
    ) -> bool {
        const MAX_RPC_PER_FRAME: usize = 4;
        const RPC_FRAME_BUDGET: Duration = Duration::from_millis(8);

        let mut processed_any = false;
        let mut queue_has_more = false;
        let frame_start = Instant::now();
        let mut processed = 0usize;

        loop {
            // 达到条数上限：队列可能仍有剩余，标记请求下一帧重绘
            if processed >= MAX_RPC_PER_FRAME {
                queue_has_more = true;
                break;
            }
            // 已处理至少一条后才检查时间预算，保证每帧至少推进一条，避免队列饿死
            if processed > 0 && frame_start.elapsed() >= RPC_FRAME_BUDGET {
                queue_has_more = true;
                break;
            }
            // 队列空：正常退出，不标记有剩余
            let Ok(item) = self.rx.try_recv() else { break };

            processed_any = true;
            processed += 1;
            let call_start = Instant::now();
            let tool_name = item
                .request
                .get("params")
                .and_then(|p| p.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let resp = execute_rpc_on_desktop(
                engine,
                activity,
                &item.request,
                ws_root,
                read_only_review,
                allow_disk_io,
            );
            let elapsed_ms = call_start.elapsed().as_secs_f64() * 1000.0;
            if elapsed_ms > 50.0 {
                // 慢调用埋点：写入诊断日志文件，便于定位具体高耗时工具
                eprintln!(
                    "[rpc-slow] tool={tool_name} elapsed={elapsed_ms:.0}ms (budget={}ms)",
                    RPC_FRAME_BUDGET.as_millis()
                );
            }
            let _ = item.reply_tx.send(resp);
        }

        // 队列仍有剩余时返回 true，确保 ctx.request_repaint() 被调用，剩余请求不会卡住
        processed_any || queue_has_more
    }
}

/// 判定 MCP 工具是否属于只读查询/视图辅助（审图只读模式下允许放行）
pub(crate) fn is_readonly_mcp_tool(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "skill_reference"
            | "list_commands"
            | "describe_command"
            | "inspect_design"
            | "measure"
            | "check_parameters"
            | "inspect_tree"
            | "check_clash"
            | "compute_quote"
            | "screenshot"
            | "extract_spec"
            | "selfcheck"
            | "export_designspec_schema"
            | "list_templates"
            | "agent_cursor"
    )
}

pub(crate) fn execute_rpc_on_desktop(
    engine: &mut PvEngine,
    activity: &mut AgentActivityState,
    req: &Value,
    ws_root: Option<&PathBuf>,
    read_only_review: bool,
    allow_disk_io: bool,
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
            let mut defs = ai_tool_definitions()
                .as_array()
                .cloned()
                .unwrap_or_default();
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
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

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
            } else if read_only_review && !is_readonly_mcp_tool(tool_name) {
                let msg =
                    format!("当前处于审图批注只读模式，已拦截写模型控制桥接工具「{tool_name}」");
                engine.status_message = msg.clone();
                Err((-32000, msg))
            } else {
                let ctx = AiToolContext {
                    workspace_root: ws_root.map(PathBuf::as_path),
                    allow_disk_io,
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

fn control_token_dir() -> PathBuf {
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        return PathBuf::from(local).join("PVStudio").join("control");
    }
    #[cfg(not(windows))]
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home).join(".pvstudio").join("control");
    }
    std::env::temp_dir().join("pvstudio-control")
}

fn write_control_token_file(port: u16, token: &str) -> Result<PathBuf, String> {
    let dir = control_token_dir();
    write_token_to_path(&dir, &dir.join(format!("{port}.token")), token)
}

fn write_token_to_path(dir: &Path, path: &Path, token: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("创建控制通道密钥目录失败 {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("写入控制通道 Token 失败 {}: {e}", path.display()))?;
        f.write_all(token.as_bytes())
            .map_err(|e| format!("写入控制通道 Token 失败 {}: {e}", path.display()))?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, token.as_bytes())
            .map_err(|e| format!("写入控制通道 Token 失败 {}: {e}", path.display()))?;
    }
    Ok(path.to_path_buf())
}

fn generate_session_token_hex() -> Result<String, String> {
    let mut random_bytes = [0u8; 32];
    getrandom::fill(&mut random_bytes)
        .map_err(|error| format!("生成控制通道随机令牌失败: {error}"))?;
    let mut out = String::with_capacity(random_bytes.len() * 2);
    for byte in random_bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out)
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<Option<String>> {
    let mut bytes = Vec::with_capacity(128);
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if bytes.is_empty() {
                return Ok(None);
            }
            return String::from_utf8(bytes)
                .map(Some)
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error));
        }

        let line_end = available
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(available.len(), |index| index + 1);
        if bytes.len().saturating_add(line_end) > max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "HTTP 行超出长度上限",
            ));
        }
        bytes.extend_from_slice(&available[..line_end]);
        reader.consume(line_end);
        if bytes.last() == Some(&b'\n') {
            return String::from_utf8(bytes)
                .map(Some)
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error));
        }
    }
}

#[must_use]
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[must_use]
fn is_allowed_host(host: &str, port: u16) -> bool {
    let h = host.trim();
    h.eq_ignore_ascii_case(&format!("127.0.0.1:{port}"))
        || h.eq_ignore_ascii_case(&format!("localhost:{port}"))
        || h.eq_ignore_ascii_case(&format!("[::1]:{port}"))
        || h.eq_ignore_ascii_case("127.0.0.1")
        || h.eq_ignore_ascii_case("localhost")
}

fn handle_http_connection(
    mut stream: TcpStream,
    tx: &mpsc::Sender<PendingRpc>,
    repaint_ctx: &egui::Context,
    port: u16,
    expected_token: &str,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let request_line = match read_bounded_line(&mut reader, MAX_REQUEST_LINE_BYTES) {
        Ok(Some(line)) if line.ends_with('\n') => line,
        Ok(_) => {
            write_http_json(
                &mut stream,
                "400 Bad Request",
                r#"{"error":"invalid request line"}"#,
            );
            return;
        }
        Err(_) => {
            write_http_json(
                &mut stream,
                "431 Request Header Fields Too Large",
                r#"{"error":"request line too large"}"#,
            );
            return;
        }
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");

    let mut content_len: usize = 0;
    let mut host_header: Option<String> = None;
    let mut origin_present = false;
    let mut bearer_token: Option<String> = None;
    let mut header_count = 0usize;
    let mut header_bytes = 0usize;
    loop {
        let hline = match read_bounded_line(&mut reader, MAX_HEADER_LINE_BYTES) {
            Ok(Some(line)) if line.ends_with('\n') => line,
            Ok(Some(_)) => {
                write_http_json(
                    &mut stream,
                    "400 Bad Request",
                    r#"{"error":"incomplete header line"}"#,
                );
                return;
            }
            Ok(None) => return,
            Err(_) => {
                write_http_json(
                    &mut stream,
                    "431 Request Header Fields Too Large",
                    r#"{"error":"header line too large"}"#,
                );
                return;
            }
        };
        let trimmed = hline.trim();
        if trimmed.is_empty() {
            break;
        }
        header_bytes = header_bytes.saturating_add(hline.len());
        if header_bytes > MAX_HEADER_BYTES {
            write_http_json(
                &mut stream,
                "431 Request Header Fields Too Large",
                r#"{"error":"headers too large"}"#,
            );
            return;
        }
        header_count += 1;
        if header_count > MAX_HEADER_LINES {
            write_http_json(
                &mut stream,
                "431 Request Header Fields Too Large",
                r#"{"error":"too many headers"}"#,
            );
            return;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("content-length") {
                if let Ok(len) = val.parse::<usize>() {
                    content_len = len;
                }
            } else if key.eq_ignore_ascii_case("host") {
                host_header = Some(val.to_string());
            } else if key.eq_ignore_ascii_case("origin") {
                origin_present = true;
            } else if key.eq_ignore_ascii_case("authorization")
                && let Some(tok) = val
                    .strip_prefix("Bearer ")
                    .or_else(|| val.strip_prefix("bearer "))
            {
                bearer_token = Some(tok.trim().to_string());
            }
        }
    }

    if !host_header
        .as_deref()
        .is_some_and(|h| is_allowed_host(h, port))
    {
        write_http_json(
            &mut stream,
            "403 Forbidden",
            r#"{"error":"missing or disallowed Host header"}"#,
        );
        return;
    }
    if origin_present {
        write_http_json(
            &mut stream,
            "403 Forbidden",
            r#"{"error":"browser Origin header rejected"}"#,
        );
        return;
    }

    if method.eq_ignore_ascii_case("GET") && path == "/health" {
        let body = json!({
            "ok": true,
            "app": "pv-desktop",
            "version": env!("CARGO_PKG_VERSION"),
            "build": option_env!("PVSTUDIO_BUILD_ID").unwrap_or("dev"),
            "pid": std::process::id(),
            "port": port,
            "auth": "bearer",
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

    let authorized = bearer_token
        .as_deref()
        .is_some_and(|tok| constant_time_eq(tok.as_bytes(), expected_token.as_bytes()));
    if !authorized {
        write_http_json(
            &mut stream,
            "401 Unauthorized",
            r#"{"error":"missing or invalid Bearer token"}"#,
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
        write_http_json(
            &mut stream,
            "400 Bad Request",
            r#"{"error":"incomplete body"}"#,
        );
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
    if tx
        .send(PendingRpc {
            request: req,
            reply_tx,
        })
        .is_err()
    {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn bounded_line_reader_rejects_overlong_lines() {
        let mut reader = BufReader::new(Cursor::new(b"0123456789\n"));
        assert!(read_bounded_line(&mut reader, 8).is_err());
    }

    #[test]
    fn bounded_line_reader_accepts_limit_and_preserves_next_line() -> std::io::Result<()> {
        let mut reader = BufReader::new(Cursor::new(b"12345678\nnext\n"));
        assert_eq!(
            read_bounded_line(&mut reader, 9)?.as_deref(),
            Some("12345678\n")
        );
        assert_eq!(
            read_bounded_line(&mut reader, 8)?.as_deref(),
            Some("next\n")
        );
        Ok(())
    }

    #[test]
    fn session_token_is_64_hex_chars_and_unique() -> Result<(), String> {
        let t1 = generate_session_token_hex()?;
        let t2 = generate_session_token_hex()?;
        assert_eq!(t1.len(), 64);
        assert_eq!(t2.len(), 64);
        assert!(t1.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(t1, t2);
        Ok(())
    }

    #[test]
    fn constant_time_eq_checks_exact_bytes_and_length() {
        assert!(constant_time_eq(b"abcdef012345", b"abcdef012345"));
        assert!(!constant_time_eq(b"abcdef012345", b"abcdef012346"));
        assert!(!constant_time_eq(b"short", b"longer"));
        assert!(!constant_time_eq(b"", b"a"));
    }

    #[test]
    fn host_allowlist_accepts_loopback_and_blocks_non_loopback() {
        assert!(is_allowed_host("127.0.0.1:27888", 27888));
        assert!(is_allowed_host("localhost:27888", 27888));
        assert!(is_allowed_host("[::1]:27888", 27888));
        assert!(is_allowed_host("127.0.0.1", 27888));
        assert!(!is_allowed_host("remote.invalid:27888", 27888));
        assert!(!is_allowed_host("other-host.local:27888", 27888));
        assert!(!is_allowed_host("127.0.0.1:9999", 27888));
    }

    #[test]
    fn write_token_to_path_persists_exact_token() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pv_ctrl_tok_test_{}", std::process::id()));
        let tok_path = dir.join("27888.token");
        let token = generate_session_token_hex()?;
        let written = write_token_to_path(&dir, &tok_path, &token)?;
        let read_back = std::fs::read_to_string(&written)
            .map_err(|e| format!("读取测试 Token 文件失败: {e}"))?;
        assert_eq!(read_back, token);
        let _ = std::fs::remove_file(&written);
        let _ = std::fs::remove_dir(&dir);
        Ok(())
    }
}
