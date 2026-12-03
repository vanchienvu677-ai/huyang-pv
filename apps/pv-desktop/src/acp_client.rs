//! 桌面端 ACP（Agent Client Protocol v1）本地代理直连客户端（零第三方异步运行时依赖）
//!
//! - 支持自动探测并连接本机 `codex-acp` / `claude-agent-acp` / `opencode acp` / `gemini --acp` 与自定义 ACP 命令
//! - 启动会话（`session/new`）时自动将同目录/工作区 `pv-cli mcp --connect 127.0.0.1:<port>` 注入 `mcpServers`，
//!   让外部订阅制 Coding/CAD Agent 直接读取与操控桌面端实时 3D 视口
//! - 完整支持 `session/update` 流式输出、工具调用状态追踪、`session/request_permission` 权限策略、
//!   `session/cancel` 中止以及 `session/set_model` 模型切换

use eframe::egui;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// 内置 ACP 本地代理预设类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpAgentPreset {
    Codex,
    ClaudeCode,
    OpenCode,
    Gemini,
    Custom,
}

impl AcpAgentPreset {
    /// 用于界面展示的简短名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::ClaudeCode => "Claude Code",
            Self::OpenCode => "OpenCode",
            Self::Gemini => "Gemini CLI",
            Self::Custom => "自定义",
        }
    }

    /// 默认可执行命令名
    #[must_use]
    pub const fn default_command(self) -> &'static str {
        match self {
            Self::Codex => "codex-acp",
            Self::ClaudeCode => "claude-agent-acp",
            Self::OpenCode => "opencode",
            Self::Gemini => "gemini",
            Self::Custom => "",
        }
    }

    /// 默认附加命令行参数
    #[must_use]
    pub const fn default_args(self) -> &'static [&'static str] {
        match self {
            Self::Codex | Self::ClaudeCode | Self::Custom => &[],
            Self::OpenCode => &["acp"],
            Self::Gemini => &["--acp"],
        }
    }
}

/// ACP 本地代理连接与安全配置
#[derive(Debug, Clone)]
pub struct AcpConfig {
    pub preset: AcpAgentPreset,
    pub custom_command: String,
    pub custom_args: String,
    /// 创建会话时是否自动注入 `huyang-pv` 实时 MCP Server
    pub attach_mcp_server: bool,
    /// 是否自动批准涉及 `huyang-pv` 只读查询、测距与截图的工具权限请求
    pub auto_approve_readonly_tools: bool,
    /// 是否自动批准涉及 `huyang-pv` 画布可逆建模/修改的工具权限请求
    pub auto_approve_mcp_tools: bool,
    /// 是否自动批准该 Agent 发起的其余本地操作权限（审核 P1-S3：高危类别
    /// 永不自动放行，见 `permission_is_dangerous`；本配置仅驻内存、不跨会话持久化）
    pub auto_approve_all: bool,
}

impl Default for AcpConfig {
    fn default() -> Self {
        let preset = discover_installed_presets()
            .into_iter()
            .find_map(|(p, found)| found.map(|_| p))
            .unwrap_or(AcpAgentPreset::Codex);
        Self {
            preset,
            custom_command: String::new(),
            custom_args: String::new(),
            attach_mcp_server: true,
            auto_approve_readonly_tools: true,
            auto_approve_mcp_tools: true,
            auto_approve_all: false,
        }
    }
}

impl AcpConfig {
    /// 解析当前预设或自定义配置对应的命令行与参数
    #[must_use]
    pub fn resolved_command_and_args(&self) -> (String, Vec<String>) {
        match self.preset {
            AcpAgentPreset::Custom => (
                self.custom_command.trim().to_string(),
                split_shell_words(&self.custom_args),
            ),
            other => (
                other.default_command().to_string(),
                other
                    .default_args()
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect(),
            ),
        }
    }
}

/// ACP 返回的可用模型元信息
#[derive(Debug, Clone)]
pub struct AcpModelInfo {
    pub model_id: String,
    pub name: String,
    pub description: String,
}

/// ACP 工具权限审批选项
#[derive(Debug, Clone)]
pub struct AcpPermissionOption {
    pub option_id: String,
    pub name: String,
    pub kind: String,
}

/// 待用户在 UI 确认的工具权限请求
#[derive(Debug, Clone)]
pub struct AcpPendingPermission {
    pub request_id: Value,
    pub title: String,
    pub kind: String,
    pub options: Vec<AcpPermissionOption>,
}

/// ACP 后台会话向桌面 UI 主线程发送的事件
#[derive(Debug, Clone)]
pub enum AcpEvent {
    Connected {
        agent_name: String,
        agent_version: String,
        session_id: String,
        current_model: Option<String>,
        available_models: Vec<AcpModelInfo>,
        mcp_attached: bool,
    },
    AuthStatus {
        kind: String,
        label: String,
    },
    Progress(String),
    TextDelta(String),
    ThoughtDelta(String),
    ToolCall {
        id: String,
        title: String,
        status: String,
    },
    PermissionRequested(AcpPendingPermission),
    PromptFinished {
        stop_reason: String,
    },
    ModelChanged(String),
    Error(String),
    Disconnected(String),
}

enum AcpCommand {
    SendPrompt(String),
    Cancel,
    ResetSession,
    SetModel(String),
    RespondPermission {
        request_id: Value,
        option_id: Option<String>,
    },
    Shutdown,
}

/// 扫描本机已安装的内置 ACP 代理可执行文件
#[must_use]
pub fn discover_installed_presets() -> Vec<(AcpAgentPreset, Option<PathBuf>)> {
    [
        AcpAgentPreset::Codex,
        AcpAgentPreset::ClaudeCode,
        AcpAgentPreset::OpenCode,
        AcpAgentPreset::Gemini,
    ]
    .into_iter()
    .map(|preset| {
        let path = resolve_executable_path(preset.default_command());
        (preset, path)
    })
    .collect()
}

/// 解析可执行文件绝对路径（兼顾 GUI 精简 PATH，探测常见 Homebrew / `~/.local/bin` 等路径）
#[must_use]
pub fn resolve_executable_path(cmd: &str) -> Option<PathBuf> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);
    if direct.components().count() > 1 || direct.is_absolute() {
        return direct.is_file().then(|| direct.to_path_buf());
    }

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        search_dirs.extend(std::env::split_paths(&path_var));
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(home);
        search_dirs.push(h.join(".local/bin"));
        search_dirs.push(h.join(".cargo/bin"));
        search_dirs.push(h.join("bin"));
    }
    search_dirs.push(PathBuf::from("/opt/homebrew/bin"));
    search_dirs.push(PathBuf::from("/usr/local/bin"));
    search_dirs.push(PathBuf::from("/usr/bin"));

    for dir in search_dirs {
        let candidate = dir.join(trimmed);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{trimmed}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

/// 查找用于作为 MCP Server 注入给 ACP Agent 的 `pv-cli` 可执行路径
#[must_use]
pub fn resolve_pv_cli_path(workspace_root: &Path) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("pv-cli");
        if sibling.is_file() {
            return Some(sibling);
        }
        #[cfg(windows)]
        {
            let sibling_exe = dir.join("pv-cli.exe");
            if sibling_exe.is_file() {
                return Some(sibling_exe);
            }
        }
    }

    for rel in ["target/release/pv-cli", "target/debug/pv-cli"] {
        let cand = workspace_root.join(rel);
        if cand.is_file() {
            return Some(cand);
        }
    }
    resolve_executable_path("pv-cli")
}

/// 桌面端 ACP 持久后台会话句柄（持有工作线程通道，Drop 时自动清理子进程）
#[derive(Debug)]
pub struct AcpSession {
    cmd_tx: mpsc::Sender<AcpCommand>,
    pub event_rx: mpsc::Receiver<AcpEvent>,
}

impl Drop for AcpSession {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(AcpCommand::Shutdown);
    }
}

impl AcpSession {
    /// 启动本地 ACP 代理子进程并完成 `initialize` 与 `session/new` 握手
    pub fn connect(
        config: &AcpConfig,
        workspace_root: &Path,
        control_port: Option<u16>,
        repaint_ctx: egui::Context,
    ) -> Result<Self, String> {
        let (raw_cmd, args) = config.resolved_command_and_args();
        if raw_cmd.is_empty() {
            return Err("未指定 ACP 代理可执行命令".to_string());
        }
        let exe_path = resolve_executable_path(&raw_cmd).ok_or_else(|| {
            format!("未在本机找到 ACP 命令「{raw_cmd}」，请检查是否已安装或填入完整路径")
        })?;

        let pv_cli_path = if config.attach_mcp_server {
            resolve_pv_cli_path(workspace_root)
        } else {
            None
        };

        let (cmd_tx, cmd_rx) = mpsc::channel::<AcpCommand>();
        let (event_tx, event_rx) = mpsc::channel::<AcpEvent>();

        let cfg_clone = config.clone();
        let ws_clone = workspace_root.to_path_buf();

        std::thread::Builder::new()
            .name("pv-acp-session".to_string())
            .spawn(move || {
                run_acp_worker(
                    &exe_path,
                    &args,
                    &cfg_clone,
                    &ws_clone,
                    pv_cli_path.as_deref(),
                    control_port,
                    cmd_rx,
                    event_tx,
                    repaint_ctx,
                );
            })
            .map_err(|e| format!("启动 ACP 后台线程失败: {e}"))?;

        Ok(Self { cmd_tx, event_rx })
    }

    /// 发送一条用户建模/问答指令
    pub fn send_prompt(&self, text: String) -> Result<(), String> {
        self.cmd_tx
            .send(AcpCommand::SendPrompt(text))
            .map_err(|_| "ACP 会话已断开".to_string())
    }

    /// 请求中止当前正在进行的推理轮次
    pub fn cancel(&self) {
        let _ = self.cmd_tx.send(AcpCommand::Cancel);
    }

    /// 重置上下文并创建全新的 `sessionId`
    pub fn reset_session(&self) {
        let _ = self.cmd_tx.send(AcpCommand::ResetSession);
    }

    /// 切换当前会话激活的模型
    pub fn set_model(&self, model_id: String) {
        let _ = self.cmd_tx.send(AcpCommand::SetModel(model_id));
    }

    /// 回传权限审批决定（`None` 表示取消/拒绝）
    pub fn respond_permission(&self, request_id: Value, option_id: Option<String>) {
        let _ = self.cmd_tx.send(AcpCommand::RespondPermission {
            request_id,
            option_id,
        });
    }
}

enum StdoutLine {
    Json(Value),
    Eof,
}

#[allow(clippy::too_many_arguments)]
fn run_acp_worker(
    exe_path: &Path,
    args: &[String],
    config: &AcpConfig,
    workspace_root: &Path,
    pv_cli_path: Option<&Path>,
    control_port: Option<u16>,
    cmd_rx: mpsc::Receiver<AcpCommand>,
    event_tx: mpsc::Sender<AcpEvent>,
    repaint_ctx: egui::Context,
) {
    let mut cmd = Command::new(exe_path);
    cmd.args(args)
        .current_dir(workspace_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // 为 Finder/GUI 启动补全常用路径，便于 ACP 代理及其派生的 MCP 子进程解析命令
    if let Some(merged_path) = build_augmented_path_env() {
        cmd.env("PATH", merged_path);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            emit_event(
                &event_tx,
                &repaint_ctx,
                AcpEvent::Error(format!("启动 ACP 进程失败（{}）: {e}", exe_path.display())),
            );
            return;
        }
    };

    let Some(mut stdin) = child.stdin.take() else {
        cleanup_child(&mut child);
        emit_event(
            &event_tx,
            &repaint_ctx,
            AcpEvent::Error("无法获取 ACP 进程标准输入句柄".to_string()),
        );
        return;
    };
    let Some(stdout) = child.stdout.take() else {
        cleanup_child(&mut child);
        emit_event(
            &event_tx,
            &repaint_ctx,
            AcpEvent::Error("无法获取 ACP 进程标准输出句柄".to_string()),
        );
        return;
    };
    if let Some(stderr) = child.stderr.take() {
        // 持续排空 stderr，防止子进程日志写满管道缓冲区引发阻塞
        let _ = std::thread::Builder::new()
            .name("pv-acp-stderr".to_string())
            .spawn(move || {
                let reader = BufReader::new(stderr);
                for _ in reader.lines() {}
            });
    }

    let (line_tx, line_rx) = mpsc::channel::<StdoutLine>();
    let ctx_reader = repaint_ctx.clone();
    let _ = std::thread::Builder::new()
        .name("pv-acp-stdout".to_string())
        .spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(raw) => {
                        let trimmed = raw.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                            let _ = line_tx.send(StdoutLine::Json(val));
                            ctx_reader.request_repaint();
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = line_tx.send(StdoutLine::Eof);
            ctx_reader.request_repaint();
        });

    emit_event(
        &event_tx,
        &repaint_ctx,
        AcpEvent::Progress(format!("正在握手 {} ...", config.preset.label())),
    );

    let mut next_id: u64 = 1;
    let init_id = next_id;
    next_id += 1;
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": init_id,
        "method": "initialize",
        "params": {
            "protocolVersion": 1,
            "clientCapabilities": {},
            "clientInfo": {
                "name": "pv-desktop",
                "version": env!("CARGO_PKG_VERSION")
            }
        }
    });
    if let Err(e) = send_json_line(&mut stdin, &init_req) {
        cleanup_child(&mut child);
        emit_event(&event_tx, &repaint_ctx, AcpEvent::Error(e));
        return;
    }

    let init_resp = match wait_for_response_id(
        &line_rx,
        init_id,
        Duration::from_secs(20),
        config,
        &mut stdin,
        &event_tx,
        &repaint_ctx,
    ) {
        Ok(v) => v,
        Err(e) => {
            cleanup_child(&mut child);
            emit_event(
                &event_tx,
                &repaint_ctx,
                AcpEvent::Error(format!("ACP initialize 握手失败: {e}")),
            );
            return;
        }
    };

    let (agent_name, agent_version) = parse_agent_info(&init_resp, config.preset.label());

    // 打开首个 session/new（附带 huyang-pv 实时 MCP）
    emit_event(
        &event_tx,
        &repaint_ctx,
        AcpEvent::Progress("正在创建 ACP 会话并挂载 PVStudio 实时控制服务...".to_string()),
    );
    let (session_id, mcp_attached) = match create_new_session(
        &mut next_id,
        &mut stdin,
        &line_rx,
        workspace_root,
        pv_cli_path,
        control_port,
        config,
        &agent_name,
        &agent_version,
        &event_tx,
        &repaint_ctx,
    ) {
        Ok(v) => v,
        Err(e) => {
            cleanup_child(&mut child);
            emit_event(&event_tx, &repaint_ctx, AcpEvent::Error(e));
            return;
        }
    };

    let mut active_session_id = session_id;
    let mut pending_prompt_id: Option<u64> = None;

    loop {
        // 1. 优先响应 UI 命令
        while let Ok(cmd_msg) = cmd_rx.try_recv() {
            match cmd_msg {
                AcpCommand::Shutdown => {
                    cleanup_child(&mut child);
                    return;
                }
                AcpCommand::SendPrompt(text) => {
                    let req_id = next_id;
                    next_id += 1;
                    let req = json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "method": "session/prompt",
                        "params": {
                            "sessionId": active_session_id,
                            "prompt": [{ "type": "text", "text": text }]
                        }
                    });
                    if let Err(e) = send_json_line(&mut stdin, &req) {
                        emit_event(&event_tx, &repaint_ctx, AcpEvent::Error(e));
                    } else {
                        pending_prompt_id = Some(req_id);
                        emit_event(
                            &event_tx,
                            &repaint_ctx,
                            AcpEvent::Progress(format!("{agent_name} 正在思考与调用工具...")),
                        );
                    }
                }
                AcpCommand::Cancel => {
                    let cancel_notif = json!({
                        "jsonrpc": "2.0",
                        "method": "session/cancel",
                        "params": { "sessionId": active_session_id }
                    });
                    let _ = send_json_line(&mut stdin, &cancel_notif);
                }
                AcpCommand::SetModel(model_id) => {
                    let req_id = next_id;
                    next_id += 1;
                    let req = json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "method": "session/set_model",
                        "params": {
                            "sessionId": active_session_id,
                            "modelId": model_id
                        }
                    });
                    if send_json_line(&mut stdin, &req).is_ok() {
                        emit_event(&event_tx, &repaint_ctx, AcpEvent::ModelChanged(model_id));
                    }
                }
                AcpCommand::ResetSession => {
                    if let Ok((new_sid, _)) = create_new_session(
                        &mut next_id,
                        &mut stdin,
                        &line_rx,
                        workspace_root,
                        pv_cli_path,
                        control_port,
                        config,
                        &agent_name,
                        &agent_version,
                        &event_tx,
                        &repaint_ctx,
                    ) {
                        active_session_id = new_sid;
                        pending_prompt_id = None;
                    }
                }
                AcpCommand::RespondPermission {
                    request_id,
                    option_id,
                } => {
                    let reply = build_permission_response(&request_id, option_id.as_deref());
                    let _ = send_json_line(&mut stdin, &reply);
                }
            }
        }

        // 2. 轮询代理返回消息
        match line_rx.recv_timeout(Duration::from_millis(25)) {
            Ok(StdoutLine::Json(msg)) => {
                if let Some(resp_id) = msg.get("id").and_then(Value::as_u64)
                    && pending_prompt_id == Some(resp_id)
                {
                    pending_prompt_id = None;
                    if let Some(err_obj) = msg.get("error") {
                        let err_msg = extract_rpc_error(err_obj);
                        emit_event(&event_tx, &repaint_ctx, AcpEvent::Error(err_msg));
                    } else {
                        let reason = msg["result"]["stopReason"]
                            .as_str()
                            .unwrap_or("end_turn")
                            .to_string();
                        emit_event(
                            &event_tx,
                            &repaint_ctx,
                            AcpEvent::PromptFinished {
                                stop_reason: reason,
                            },
                        );
                    }
                    continue;
                }
                handle_incoming_message(&msg, config, &mut stdin, &event_tx, &repaint_ctx);
            }
            Ok(StdoutLine::Eof) => {
                cleanup_child(&mut child);
                emit_event(
                    &event_tx,
                    &repaint_ctx,
                    AcpEvent::Disconnected("ACP 本地代理进程已退出".to_string()),
                );
                return;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                cleanup_child(&mut child);
                emit_event(
                    &event_tx,
                    &repaint_ctx,
                    AcpEvent::Disconnected("ACP 读取通道已关闭".to_string()),
                );
                return;
            }
        }

        let _ = mcp_attached;
    }
}

#[allow(clippy::too_many_arguments)]
fn create_new_session(
    next_id: &mut u64,
    stdin: &mut ChildStdin,
    line_rx: &mpsc::Receiver<StdoutLine>,
    workspace_root: &Path,
    pv_cli_path: Option<&Path>,
    control_port: Option<u16>,
    config: &AcpConfig,
    agent_name: &str,
    agent_version: &str,
    event_tx: &mpsc::Sender<AcpEvent>,
    repaint_ctx: &egui::Context,
) -> Result<(String, bool), String> {
    let req_id = *next_id;
    *next_id += 1;

    let (mcp_servers, mcp_attached) = build_mcp_servers_spec(pv_cli_path, control_port);
    let req = json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "method": "session/new",
        "params": {
            "cwd": workspace_root.display().to_string(),
            "mcpServers": mcp_servers
        }
    });
    send_json_line(stdin, &req)?;

    let resp = wait_for_response_id(
        line_rx,
        req_id,
        Duration::from_secs(20),
        config,
        stdin,
        event_tx,
        repaint_ctx,
    )
    .map_err(|e| format!("ACP session/new 失败: {e}"))?;

    let result = &resp["result"];
    let session_id = result["sessionId"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("session/new 响应缺少 sessionId: {resp}"))?
        .to_string();

    let (current_model, available_models) = parse_session_models(result);

    emit_event(
        event_tx,
        repaint_ctx,
        AcpEvent::Connected {
            agent_name: agent_name.to_string(),
            agent_version: agent_version.to_string(),
            session_id: session_id.clone(),
            current_model,
            available_models,
            mcp_attached,
        },
    );

    Ok((session_id, mcp_attached))
}

fn wait_for_response_id(
    line_rx: &mpsc::Receiver<StdoutLine>,
    target_id: u64,
    timeout: Duration,
    config: &AcpConfig,
    stdin: &mut ChildStdin,
    event_tx: &mpsc::Sender<AcpEvent>,
    repaint_ctx: &egui::Context,
) -> Result<Value, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err("等待 ACP 响应超时".to_string());
        }
        let remain = deadline.saturating_duration_since(now);
        match line_rx.recv_timeout(remain.min(Duration::from_millis(200))) {
            Ok(StdoutLine::Json(msg)) => {
                if msg.get("id").and_then(Value::as_u64) == Some(target_id) {
                    if let Some(err_obj) = msg.get("error") {
                        return Err(extract_rpc_error(err_obj));
                    }
                    return Ok(msg);
                }
                handle_incoming_message(&msg, config, stdin, event_tx, repaint_ctx);
            }
            Ok(StdoutLine::Eof) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("ACP 代理在响应前已退出".to_string());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

fn handle_incoming_message(
    msg: &Value,
    config: &AcpConfig,
    stdin: &mut ChildStdin,
    event_tx: &mpsc::Sender<AcpEvent>,
    repaint_ctx: &egui::Context,
) {
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    if method.is_empty() {
        return;
    }
    let params = msg.get("params").unwrap_or(&Value::Null);

    match method {
        "_auth/status_update" => {
            let status = &params["authStatus"];
            let kind = status["kind"].as_str().unwrap_or("").to_string();
            let label = status["label"].as_str().unwrap_or("").to_string();
            if !kind.is_empty() || !label.is_empty() {
                emit_event(event_tx, repaint_ctx, AcpEvent::AuthStatus { kind, label });
            }
        }
        "session/update" => {
            let upd = &params["update"];
            let kind = upd["sessionUpdate"].as_str().unwrap_or("");
            match kind {
                "agent_message_chunk" => {
                    if let Some(txt) = extract_content_text(&upd["content"])
                        && !txt.is_empty()
                    {
                        emit_event(event_tx, repaint_ctx, AcpEvent::TextDelta(txt));
                    }
                }
                "agent_thought_chunk" => {
                    if let Some(txt) = extract_content_text(&upd["content"])
                        && !txt.is_empty()
                    {
                        emit_event(event_tx, repaint_ctx, AcpEvent::ThoughtDelta(txt));
                    }
                }
                "tool_call" | "tool_call_update" => {
                    let id = upd["toolCallId"].as_str().unwrap_or("").to_string();
                    let title = upd["title"]
                        .as_str()
                        .or_else(|| upd["name"].as_str())
                        .unwrap_or("执行工具")
                        .to_string();
                    let status = upd["status"].as_str().unwrap_or("running").to_string();
                    emit_event(
                        event_tx,
                        repaint_ctx,
                        AcpEvent::ToolCall { id, title, status },
                    );
                }
                _ => {}
            }
        }
        "session/request_permission" => {
            if let Some(req_id) = msg.get("id").cloned() {
                let pending = parse_permission_request(req_id.clone(), params);
                if should_auto_approve_permission(config, &pending)
                    && let Some(opt_id) = pick_allow_option_id(&pending.options)
                {
                    let reply = build_permission_response(&req_id, Some(&opt_id));
                    let _ = send_json_line(stdin, &reply);
                    emit_event(
                        event_tx,
                        repaint_ctx,
                        AcpEvent::ToolCall {
                            id: format!("perm-{req_id}"),
                            title: format!("已自动放行：{}", pending.title),
                            status: "approved".to_string(),
                        },
                    );
                    return;
                }
                emit_event(
                    event_tx,
                    repaint_ctx,
                    AcpEvent::PermissionRequested(pending),
                );
            }
        }
        _ => {}
    }
}

/// 构造 `session/new` 所需 `mcpServers` 清单（自动连向桌面端实时桥接或无头回退）
#[must_use]
pub fn build_mcp_servers_spec(
    pv_cli_path: Option<&Path>,
    control_port: Option<u16>,
) -> (Vec<Value>, bool) {
    let Some(cli) = pv_cli_path else {
        return (Vec::new(), false);
    };
    let args = if let Some(port) = control_port {
        vec![
            "mcp".to_string(),
            "--connect".to_string(),
            format!("127.0.0.1:{port}"),
        ]
    } else {
        vec!["mcp".to_string(), "--headless".to_string()]
    };
    (
        vec![json!({
            "name": "huyang-pv",
            "command": cli.display().to_string(),
            "args": args,
            "env": []
        })],
        true,
    )
}

fn parse_agent_info(init_resp: &Value, fallback: &str) -> (String, String) {
    let info = &init_resp["result"]["agentInfo"];
    let name = info["title"]
        .as_str()
        .or_else(|| info["name"].as_str())
        .unwrap_or(fallback)
        .to_string();
    let version = info["version"].as_str().unwrap_or("").to_string();
    (name, version)
}

fn parse_session_models(result: &Value) -> (Option<String>, Vec<AcpModelInfo>) {
    let models_obj = &result["models"];
    let current = models_obj["currentModelId"].as_str().map(str::to_string);
    let list = models_obj["availableModels"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let model_id = item["modelId"].as_str()?.to_string();
                    let name = item["name"].as_str().unwrap_or(&model_id).to_string();
                    let description = item["description"].as_str().unwrap_or("").to_string();
                    Some(AcpModelInfo {
                        model_id,
                        name,
                        description,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (current, list)
}

fn parse_permission_request(request_id: Value, params: &Value) -> AcpPendingPermission {
    let tool = &params["toolCall"];
    let title = tool["title"]
        .as_str()
        .or_else(|| params["title"].as_str())
        .or_else(|| tool["kind"].as_str())
        .unwrap_or("未命名工具调用")
        .to_string();
    let kind = tool["kind"]
        .as_str()
        .or_else(|| params["kind"].as_str())
        .unwrap_or("other")
        .to_string();
    let options = params["options"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|o| {
                    let option_id = o["optionId"].as_str()?.to_string();
                    let name = o["name"].as_str().unwrap_or(&option_id).to_string();
                    let okind = o["kind"].as_str().unwrap_or("").to_string();
                    Some(AcpPermissionOption {
                        option_id,
                        name,
                        kind: okind,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    AcpPendingPermission {
        request_id,
        title,
        kind,
        options,
    }
}

fn is_readonly_permission_title(lower: &str) -> bool {
    const READONLY_TOOLS: [&str; 15] = [
        "inspect_design",
        "inspect_tree",
        "skill_reference",
        "list_commands",
        "describe_command",
        "measure",
        "check_parameters",
        "check_clash",
        "compute_quote",
        "screenshot",
        "extract_spec",
        "selfcheck",
        "export_designspec_schema",
        "list_templates",
        "agent_cursor",
    ];
    READONLY_TOOLS.iter().any(|k| lower.contains(k))
}

fn is_modeling_write_permission_title(lower: &str) -> bool {
    const WRITE_TOOLS: [&str; 9] = [
        "batch",
        "execute",
        "build_from_spec",
        "undo",
        "redo",
        "save_check",
        "restore_check",
        "new_design",
        "pvstudio",
    ];
    WRITE_TOOLS.iter().any(|k| lower.contains(k))
        || lower.contains("huyang-pv")
        || lower.contains("huyang_pv")
}

fn should_auto_approve_permission(config: &AcpConfig, req: &AcpPendingPermission) -> bool {
    // 审核 P1-S3：文件写删/终端子进程/网络外发类权限无论何种免审批开关都永不放行，
    // 自动批准仅限画布内只读查询或可逆建模操作
    if permission_is_dangerous(&req.title) {
        return false;
    }
    if config.auto_approve_all {
        return true;
    }
    let lower = req.title.to_ascii_lowercase();
    if is_readonly_permission_title(&lower) {
        return config.auto_approve_readonly_tools || config.auto_approve_mcp_tools;
    }
    if is_modeling_write_permission_title(&lower) {
        return config.auto_approve_mcp_tools;
    }
    false
}

/// 审核 P1-S3：高危权限关键词（文件写入/删除/终端/网络外发）——命中即禁止自动批准。
/// 关键词按整词避开建模白名单（inspect/measure/execute 等画布内可逆操作均不含这些词）。
#[must_use]
fn permission_is_dangerous(title: &str) -> bool {
    const DANGEROUS_KEYS: [&str; 12] = [
        "write", "delete", "remove", "mkdir", "save", "export", "bash", "shell", "terminal",
        "command ", "curl", "fetch",
    ];
    let lower = title.to_ascii_lowercase();
    DANGEROUS_KEYS.iter().any(|k| lower.contains(k))
}

fn pick_allow_option_id(options: &[AcpPermissionOption]) -> Option<String> {
    options
        .iter()
        .find(|o| o.kind == "allow_once")
        .or_else(|| options.iter().find(|o| o.kind == "allow_always"))
        .or_else(|| options.iter().find(|o| o.kind.starts_with("allow")))
        .map(|o| o.option_id.clone())
}

fn build_permission_response(request_id: &Value, option_id: Option<&str>) -> Value {
    match option_id {
        Some(oid) => json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "result": {
                "outcome": {
                    "outcome": "selected",
                    "optionId": oid
                }
            }
        }),
        None => json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "result": {
                "outcome": {
                    "outcome": "cancelled"
                }
            }
        }),
    }
}

fn extract_content_text(content: &Value) -> Option<String> {
    if let Some(s) = content["text"].as_str() {
        return Some(s.to_string());
    }
    content.as_str().map(str::to_string)
}

fn extract_rpc_error(err_obj: &Value) -> String {
    err_obj["message"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| format!("ACP 错误：{err_obj}"))
}

fn send_json_line(stdin: &mut ChildStdin, payload: &Value) -> Result<(), String> {
    let raw = serde_json::to_string(payload).map_err(|e| format!("序列化 ACP 请求失败: {e}"))?;
    writeln!(stdin, "{raw}").map_err(|e| format!("写入 ACP 标准输入失败: {e}"))?;
    stdin
        .flush()
        .map_err(|e| format!("刷新 ACP 标准输入失败: {e}"))
}

fn emit_event(tx: &mpsc::Sender<AcpEvent>, ctx: &egui::Context, ev: AcpEvent) {
    let _ = tx.send(ev);
    ctx.request_repaint();
}

fn cleanup_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn build_augmented_path_env() -> Option<std::ffi::OsString> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Ok(home) = std::env::var("HOME") {
        let local_bin = PathBuf::from(home).join(".local/bin");
        if !dirs.contains(&local_bin) {
            dirs.push(local_bin);
        }
    }
    for extra in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let p = PathBuf::from(extra);
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    std::env::join_paths(dirs).ok()
}

fn split_shell_words(raw: &str) -> Vec<String> {
    raw.split_whitespace().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_servers_spec_targets_live_port_or_headless() {
        let cli = PathBuf::from("/usr/local/bin/pv-cli");
        let (live, ok_live) = build_mcp_servers_spec(Some(&cli), Some(27888));
        assert!(ok_live);
        assert_eq!(live.len(), 1);
        assert_eq!(live[0]["name"], json!("huyang-pv"));
        assert_eq!(
            live[0]["args"],
            json!(["mcp", "--connect", "127.0.0.1:27888"])
        );

        let (headless, ok_hl) = build_mcp_servers_spec(Some(&cli), None);
        assert!(ok_hl);
        assert_eq!(headless[0]["args"], json!(["mcp", "--headless"]));

        let (none, ok_none) = build_mcp_servers_spec(None, Some(27888));
        assert!(!ok_none);
        assert!(none.is_empty());
    }

    #[test]
    fn permission_auto_approve_matches_huyang_pv_tools_only() {
        let cfg = AcpConfig::default();
        let pv_perm = AcpPendingPermission {
            request_id: json!(9),
            title: "Run huyang-pv/measure".to_string(),
            kind: "other".to_string(),
            options: vec![
                AcpPermissionOption {
                    option_id: "allow".to_string(),
                    name: "Allow".to_string(),
                    kind: "allow_once".to_string(),
                },
                AcpPermissionOption {
                    option_id: "deny".to_string(),
                    name: "Deny".to_string(),
                    kind: "reject_once".to_string(),
                },
            ],
        };
        assert!(should_auto_approve_permission(&cfg, &pv_perm));
        assert_eq!(
            pick_allow_option_id(&pv_perm.options),
            Some("allow".to_string())
        );

        let shell_perm = AcpPendingPermission {
            request_id: json!(10),
            title: "Run bash rm -rf".to_string(),
            kind: "execute".to_string(),
            options: pv_perm.options,
        };
        assert!(!should_auto_approve_permission(&cfg, &shell_perm));

        let resp_ok = build_permission_response(&json!(9), Some("allow"));
        assert_eq!(resp_ok["result"]["outcome"]["optionId"], json!("allow"));
        let resp_cancel = build_permission_response(&json!(9), None);
        assert_eq!(
            resp_cancel["result"]["outcome"]["outcome"],
            json!("cancelled")
        );
    }

    fn perm_with_title(request_id: i32, title: &str) -> AcpPendingPermission {
        AcpPendingPermission {
            request_id: json!(request_id),
            title: title.to_string(),
            kind: "other".to_string(),
            options: Vec::new(),
        }
    }

    /// 审核 P1-S3 回归：即使开启「全部免审批」，文件写删/终端/网络外发类权限
    /// 也必须转人工确认；画布内可逆建模操作保持自动放行
    #[test]
    fn auto_approve_all_never_covers_dangerous_categories() {
        let cfg = AcpConfig {
            auto_approve_all: true,
            ..AcpConfig::default()
        };

        // 高危类别（文件写删/终端/网络）一律拒绝自动放行
        for title in [
            "Write file /tmp/payload.txt",
            "Delete node backup.json",
            "Remove output/old.pvdoc",
            "Save project to disk",
            "Export STEP archive",
            "Run bash ls -la",
            "Open terminal session",
            "curl https://example.com",
            "Fetch remote resource",
        ] {
            assert!(
                !should_auto_approve_permission(&cfg, &perm_with_title(1, title)),
                "「{title}」属高危类别，auto_approve_all 也不得自动放行"
            );
        }

        // 画布内可逆建模操作保持自动放行
        for title in [
            "Run huyang-pv/inspect_design",
            "Run huyang-pv/measure",
            "Run huyang-pv/undo",
            "Run huyang-pv/check_parameters",
        ] {
            assert!(
                should_auto_approve_permission(&cfg, &perm_with_title(2, title)),
                "「{title}」属画布内可逆建模操作，应自动放行"
            );
        }

        // 建模白名单路径（未开 auto_approve_all）行为不变
        let cfg2 = AcpConfig {
            auto_approve_all: false,
            ..AcpConfig::default()
        };
        assert!(should_auto_approve_permission(
            &cfg2,
            &perm_with_title(3, "Run huyang-pv/measure")
        ));
        assert!(!should_auto_approve_permission(
            &cfg2,
            &perm_with_title(4, "Write file report.txt")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn acp_session_end_to_end_with_mock_stdio_agent() -> Result<(), String> {
        let script = r#"
while IFS= read -r line; do
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentInfo":{"title":"MockAgent","version":"0.1.0"}}}\n'
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"sess-mock-1","models":{"currentModelId":"m1","availableModels":[{"modelId":"m1","name":"Model 1","description":"fast"}]}}}\n'
      ;;
    *'"method":"session/prompt"'*)
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess-mock-1","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"思考中"}}}}\n'
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess-mock-1","update":{"sessionUpdate":"tool_call","toolCallId":"t1","title":"huyang-pv/inspect_design","status":"completed"}}}\n'
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess-mock-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"已检查容器"}}}}\n'
      printf '{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}\n'
      ;;
  esac
done
"#;
        let tmp_dir = std::env::temp_dir().join(format!("pv_acp_mock_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let script_path = tmp_dir.join("mock_acp.sh");
        std::fs::write(&script_path, format!("#!/bin/sh\n{script}")).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&script_path)
                .map_err(|e| e.to_string())?
                .permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script_path, perms).map_err(|e| e.to_string())?;
        }

        let cfg = AcpConfig {
            preset: AcpAgentPreset::Custom,
            custom_command: script_path.display().to_string(),
            custom_args: String::new(),
            attach_mcp_server: false,
            auto_approve_readonly_tools: true,
            auto_approve_mcp_tools: true,
            auto_approve_all: false,
        };
        let session = AcpSession::connect(&cfg, &tmp_dir, None, egui::Context::default())?;

        let mut got_connected = false;
        let mut got_text = String::new();
        let mut got_finished = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(ev) = session.event_rx.recv_timeout(Duration::from_millis(100)) {
                match ev {
                    AcpEvent::Connected {
                        agent_name,
                        session_id,
                        available_models,
                        ..
                    } => {
                        assert_eq!(agent_name, "MockAgent");
                        assert_eq!(session_id, "sess-mock-1");
                        assert_eq!(available_models.len(), 1);
                        got_connected = true;
                        session.send_prompt("检查当前设备".to_string())?;
                    }
                    AcpEvent::TextDelta(t) => got_text.push_str(&t),
                    AcpEvent::PromptFinished { stop_reason } => {
                        assert_eq!(stop_reason, "end_turn");
                        got_finished = true;
                        break;
                    }
                    AcpEvent::Error(e) => {
                        let _ = std::fs::remove_dir_all(&tmp_dir);
                        return Err(format!("收到意外错误事件: {e}"));
                    }
                    _ => {}
                }
            }
        }
        drop(session);
        let _ = std::fs::remove_dir_all(&tmp_dir);
        assert!(got_connected, "应收到 ACP Connected 事件");
        assert_eq!(got_text, "已检查容器");
        assert!(got_finished, "应收到 ACP PromptFinished 事件");
        Ok(())
    }

    #[test]
    fn permission_scopes_isolate_readonly_write_and_dangerous_ops() {
        let ro_req = AcpPendingPermission {
            request_id: json!(1),
            title: "huyang-pv inspect_design".to_string(),
            kind: "mcp".to_string(),
            options: Vec::new(),
        };
        let wr_req = AcpPendingPermission {
            request_id: json!(2),
            title: "huyang-pv batch".to_string(),
            kind: "mcp".to_string(),
            options: Vec::new(),
        };
        let danger_req = AcpPendingPermission {
            request_id: json!(3),
            title: "run bash command rm".to_string(),
            kind: "shell".to_string(),
            options: Vec::new(),
        };

        let mut cfg = AcpConfig {
            auto_approve_readonly_tools: true,
            auto_approve_mcp_tools: false,
            auto_approve_all: false,
            ..AcpConfig::default()
        };
        assert!(should_auto_approve_permission(&cfg, &ro_req));
        assert!(!should_auto_approve_permission(&cfg, &wr_req));
        assert!(!should_auto_approve_permission(&cfg, &danger_req));

        cfg.auto_approve_readonly_tools = false;
        assert!(!should_auto_approve_permission(&cfg, &ro_req));

        cfg.auto_approve_all = true;
        assert!(should_auto_approve_permission(&cfg, &wr_req));
        assert!(!should_auto_approve_permission(&cfg, &danger_req));
    }
}
