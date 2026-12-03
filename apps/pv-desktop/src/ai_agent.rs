//! 桌面端内置多轮 Tool-Calling LLM 智能体与 OpenAI 兼容 HTTP 客户端（零第三方网络依赖）
//!
//! - 支持 DeepSeek / OpenAI / 通义千问(Qwen) / 本地 Ollama / 自定义 OpenAI 兼容端点
//! - 内置 `http://` 标准库 `TcpStream` 直连（本地大模型 & 回环测试零外部依赖）与 `https://` 安全 `curl` 通道
//! - 通过 `mpsc` 与主线程 `PvEngine` 协同多轮调用 `ai_tools::openai_tool_definitions()`，支持实时停止与撤销

use pv_ai::runtime::ai_tools::{
    AiToolContext, dispatch_ai_tool, openai_tool_definitions, skill_ref,
};
use pv_engine::PvEngine;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// 内置 LLM 服务商预设
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiProviderPreset {
    DeepSeek,
    OpenAi,
    Qwen,
    Ollama,
    Custom,
}

impl AiProviderPreset {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DeepSeek => "DeepSeek",
            Self::OpenAi => "OpenAI",
            Self::Qwen => "通义千问",
            Self::Ollama => "Ollama (本地)",
            Self::Custom => "自定义",
        }
    }

    #[must_use]
    pub const fn default_endpoint(self) -> &'static str {
        match self {
            Self::DeepSeek => "https://api.deepseek.com/v1",
            Self::OpenAi => "https://api.openai.com/v1",
            Self::Qwen => "https://dashscope.aliyuncs.com/compatible-mode/v1",
            Self::Ollama => "http://127.0.0.1:11434/v1",
            Self::Custom => "https://api.deepseek.com/v1",
        }
    }

    #[must_use]
    pub const fn default_model(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek-chat",
            Self::OpenAi => "gpt-4o",
            Self::Qwen => "qwen-plus",
            Self::Ollama => "qwen2.5:14b",
            Self::Custom => "deepseek-chat",
        }
    }
}

/// 智能体配置状态
#[derive(Debug, Clone)]
pub struct AiAgentConfig {
    pub enabled_llm: bool,
    pub provider: AiProviderPreset,
    pub api_endpoint: String,
    pub api_model: String,
    pub api_key: String,
    pub max_tool_rounds: usize,
    /// 推理采样温度（0.0 = 确定性工程输出，最高 1.0）
    pub temperature: f32,
    /// 单次 HTTP / HTTPS 请求超时秒数（默认 90 秒）
    pub request_timeout_secs: u64,
    /// 建模变更后是否支持将视口快照附带给支持视觉的多模态模型自检
    pub attach_viewport_screenshot: bool,
}

impl Default for AiAgentConfig {
    fn default() -> Self {
        let env_key = resolve_env_api_key().unwrap_or_default();
        Self {
            enabled_llm: !env_key.is_empty(),
            provider: AiProviderPreset::DeepSeek,
            api_endpoint: AiProviderPreset::DeepSeek.default_endpoint().to_string(),
            api_model: AiProviderPreset::DeepSeek.default_model().to_string(),
            api_key: String::new(),
            max_tool_rounds: 8,
            temperature: 0.1,
            request_timeout_secs: 90,
            attach_viewport_screenshot: false,
        }
    }
}

impl AiAgentConfig {
    /// 获取生效的 API Key（界面输入优先，否则读取环境变量 `PV_AI_API_KEY` / `DEEPSEEK_API_KEY` / `OPENAI_API_KEY`）
    #[must_use]
    pub fn effective_api_key(&self) -> String {
        let k = self.api_key.trim();
        if !k.is_empty() {
            return k.to_string();
        }
        resolve_env_api_key().unwrap_or_default()
    }

    /// 本地 Ollama 等本地 HTTP 服务允许免 Key；云端服务需具备有效 Key
    #[must_use]
    pub fn has_usable_credentials(&self) -> bool {
        if self.provider == AiProviderPreset::Ollama
            || self.api_endpoint.trim().starts_with("http://127.0.0.1")
            || self.api_endpoint.trim().starts_with("http://localhost")
        {
            return true;
        }
        !self.effective_api_key().is_empty()
    }
}

#[must_use]
pub fn resolve_env_api_key() -> Option<String> {
    for var in [
        "PV_AI_API_KEY",
        "DEEPSEEK_API_KEY",
        "OPENAI_API_KEY",
        "DASHSCOPE_API_KEY",
    ] {
        if let Ok(val) = std::env::var(var)
            && !val.trim().is_empty()
        {
            return Some(val.trim().to_string());
        }
    }
    None
}

/// 后台智能体线程向 UI 主线程发送的事件
#[derive(Debug, Clone)]
pub enum AgentEvent {
    Progress(String),
    ExecuteTool {
        call_id: String,
        tool_name: String,
        arguments: Value,
    },
    Finished {
        summary: String,
        review_items: Vec<String>,
    },
    Failed(String),
    TestConnectionResult(Result<String, String>),
}

/// 异步后台智能体运行句柄
#[derive(Debug)]
pub struct AiAgentRunner {
    pub event_rx: mpsc::Receiver<AgentEvent>,
    pub tool_reply_tx: Option<mpsc::Sender<(String, String)>>,
    pub cancel_flag: Arc<AtomicBool>,
}

impl Drop for AiAgentRunner {
    fn drop(&mut self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
    }
}

impl AiAgentRunner {
    /// 启动一次性「连接测试」后台探测
    pub fn start_connection_test(
        config: &AiAgentConfig,
        repaint_ctx: egui::Context,
    ) -> Result<Self, String> {
        let endpoint = config.api_endpoint.trim().to_string();
        let model = config.api_model.trim().to_string();
        let api_key = config.effective_api_key();
        if endpoint.is_empty() || model.is_empty() {
            return Err("接口地址或模型名称不能为空".to_string());
        }

        let (event_tx, event_rx) = mpsc::channel();
        let cancel_flag = Arc::new(AtomicBool::new(false));

        std::thread::Builder::new()
            .name("pv-ai-conn-test".to_string())
            .spawn(move || {
                let req = json!({
                    "model": model,
                    "messages": [{ "role": "user", "content": "请回复 OK" }],
                    "max_tokens": 16,
                    "temperature": 0.0
                });
                let res = post_chat_completions(&endpoint, &api_key, &req).map(|resp| {
                    let reply = resp["choices"][0]["message"]["content"]
                        .as_str()
                        .unwrap_or("OK")
                        .trim()
                        .to_string();
                    format!("连接成功（模型 {model} 返回：{reply}）")
                });
                let _ = event_tx.send(AgentEvent::TestConnectionResult(res));
                repaint_ctx.request_repaint();
            })
            .map_err(|e| format!("启动连接测试线程失败: {e}"))?;

        Ok(Self {
            event_rx,
            tool_reply_tx: None,
            cancel_flag,
        })
    }

    /// 启动多轮 Tool-Calling LLM 协同会话后台线程（可选附带多模态 `image_url` base64 图像）
    pub fn start_chat_session(
        config: &AiAgentConfig,
        system_prompt: String,
        user_prompt: String,
        image_data_urls: Vec<String>,
        repaint_ctx: egui::Context,
    ) -> Result<Self, String> {
        let endpoint = config.api_endpoint.trim().to_string();
        let model = config.api_model.trim().to_string();
        let api_key = config.effective_api_key();
        let max_rounds = config.max_tool_rounds.clamp(1, 16);
        let temperature = config.temperature.clamp(0.0, 1.0);
        let timeout_secs = config.request_timeout_secs.clamp(15, 300);
        if endpoint.is_empty() || model.is_empty() {
            return Err("请先在「设置」中填写接口地址与模型名称".to_string());
        }
        if !config.has_usable_credentials() {
            return Err(
                "未配置 API Key（也可设置环境变量 PV_AI_API_KEY / DEEPSEEK_API_KEY）".to_string(),
            );
        }

        let (event_tx, event_rx) = mpsc::channel();
        let (tool_reply_tx, tool_reply_rx) = mpsc::channel::<(String, String)>();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_clone = Arc::clone(&cancel_flag);

        std::thread::Builder::new()
            .name("pv-ai-agent-loop".to_string())
            .spawn(move || {
                let tools = openai_tool_definitions();
                let user_msg = if image_data_urls.is_empty() {
                    json!({ "role": "user", "content": user_prompt })
                } else {
                    let mut parts = vec![json!({ "type": "text", "text": user_prompt })];
                    for url in image_data_urls {
                        parts.push(json!({
                            "type": "image_url",
                            "image_url": { "url": url }
                        }));
                    }
                    json!({ "role": "user", "content": parts })
                };
                let mut messages = vec![
                    json!({ "role": "system", "content": system_prompt }),
                    user_msg,
                ];

                for round in 1..=max_rounds {
                    if cancel_clone.load(Ordering::Relaxed) {
                        let _ = event_tx.send(AgentEvent::Failed("用户已手动中止 AI 任务".to_string()));
                        repaint_ctx.request_repaint();
                        return;
                    }
                    let _ = event_tx.send(AgentEvent::Progress(format!(
                        "第 {round}/{max_rounds} 轮推理中（{model}）..."
                    )));
                    repaint_ctx.request_repaint();

                    let req = json!({
                        "model": model,
                        "messages": messages,
                        "tools": tools,
                        "tool_choice": "auto",
                        "temperature": temperature
                    });
                    let resp = match post_chat_completions_with_timeout(
                        &endpoint,
                        &api_key,
                        &req,
                        timeout_secs,
                    ) {
                        Ok(v) => v,
                        Err(err) => {
                            let _ = event_tx.send(AgentEvent::Failed(err));
                            repaint_ctx.request_repaint();
                            return;
                        }
                    };

                    let parsed = match parse_openai_choice(&resp) {
                        Ok(p) => p,
                        Err(err) => {
                            let _ = event_tx.send(AgentEvent::Failed(err));
                            repaint_ctx.request_repaint();
                            return;
                        }
                    };

                    if parsed.tool_calls.is_empty() {
                        let summary = if parsed.content.trim().is_empty() {
                            "AI 协同建模已完成，请在 3D 视口和模型树查看结果。".to_string()
                        } else {
                            parsed.content.trim().to_string()
                        };
                        let _ = event_tx.send(AgentEvent::Finished {
                            summary,
                            review_items: Vec::new(),
                        });
                        repaint_ctx.request_repaint();
                        return;
                    }

                    // 把 assistant 的 tool_calls 消息记入上下文
                    let assistant_msg = json!({
                        "role": "assistant",
                        "content": if parsed.content.is_empty() { Value::Null } else { Value::String(parsed.content) },
                        "tool_calls": parsed.raw_tool_calls,
                    });
                    messages.push(assistant_msg);

                    for tc in parsed.tool_calls {
                        if cancel_clone.load(Ordering::Relaxed) {
                            let _ = event_tx.send(AgentEvent::Failed("用户已手动中止 AI 任务".to_string()));
                            repaint_ctx.request_repaint();
                            return;
                        }
                        let _ = event_tx.send(AgentEvent::Progress(format!(
                            "正在调用工具 `{}` ...",
                            tc.name
                        )));
                        let _ = event_tx.send(AgentEvent::ExecuteTool {
                            call_id: tc.id.clone(),
                            tool_name: tc.name.clone(),
                            arguments: tc.arguments,
                        });
                        repaint_ctx.request_repaint();

                        match tool_reply_rx.recv_timeout(Duration::from_secs(60)) {
                            Ok((_cid, result_json_str)) => {
                                messages.push(json!({
                                    "role": "tool",
                                    "tool_call_id": tc.id,
                                    "content": result_json_str,
                                }));
                            }
                            Err(_) => {
                                let _ = event_tx.send(AgentEvent::Failed(format!(
                                    "等待主线程执行工具 `{}` 超时",
                                    tc.name
                                )));
                                repaint_ctx.request_repaint();
                                return;
                            }
                        }
                    }
                }

                let _ = event_tx.send(AgentEvent::Finished {
                    summary: format!("已达到最大工具协同轮次（{max_rounds} 轮），请检查模型状态并继续微调。"),
                    review_items: vec!["如需继续自动推理，可在「设置」中提高最大工具轮次后追问。".to_string()],
                });
                repaint_ctx.request_repaint();
            })
            .map_err(|e| format!("启动 AI 智能体线程失败: {e}"))?;

        Ok(Self {
            event_rx,
            tool_reply_tx: Some(tool_reply_tx),
            cancel_flag,
        })
    }
}

/// 构造给内置 LLM 的领域系统提示（含 SolidCraft 式自检闭环工作流与当前激活设备上下文）
#[must_use]
pub fn build_agent_system_prompt(engine: &PvEngine) -> String {
    let overview_json = skill_ref::skill_reference_text("overview");
    let overview = overview_json["overview"].as_str().unwrap_or("");
    let doc_summary = if let Some(tab) = engine.current() {
        let sel = tab
            .selected_node
            .and_then(|sid| {
                tab.doc
                    .find_main(sid)
                    .map(|m| format!("{} (#{sid})", m.name))
                    .or_else(|| {
                        tab.doc
                            .find_attachment(sid)
                            .map(|a| format!("{} (#{sid})", a.name))
                    })
            })
            .unwrap_or_else(|| "无（整机）".to_string());
        format!(
            "当前打开文档：「{}」位号={}，设计压力={:.2} MPa，温度={:.0} ℃，节点数={}，净重={:.1} kg，碰撞告警={} 处，当前选中={}。",
            tab.doc.title,
            tab.doc.meta.equipment_tag,
            tab.doc.meta.design_pressure_a_mpa,
            tab.doc.meta.design_temp_a_c,
            tab.doc.total_node_count(),
            tab.scene.summary.dry_weight_kg,
            tab.scene.clash_alerts.len(),
            sel
        )
    } else {
        "当前无激活文档，可先调用 `new_design` 或 `build_from_spec` 新建。".to_string()
    };

    format!(
        "你是 PVStudio 压力容器三维参数化与工艺设计 AI 工程师助手。\n\
         请始终使用简体中文简洁回复工程师，必须基于工具返回的真实数据作答，严禁编造尺寸/重量。\n\n\
         {overview}\n\n\
         {doc_summary}"
    )
}

/// 在桌面主线程为后台智能体执行单个工具并返回紧凑 JSON 字符串（供回传给模型；审图只读态强制拦截写工具）
pub fn run_tool_on_engine(
    engine: &mut PvEngine,
    tool_name: &str,
    args: &Value,
    ws_root: &Path,
    read_only_review: bool,
    allow_disk_io: bool,
) -> (String, Option<pv_model::NodeId>, String, bool) {
    if read_only_review && !crate::control_bridge::is_readonly_mcp_tool(tool_name) {
        let msg = format!(
            "当前处于审图批注只读模式，已拦截写模型工具「{tool_name}」（请先切换至 AI 试改预览）"
        );
        engine.status_message = msg.clone();
        let err_json = json!({ "ok": false, "error": msg }).to_string();
        return (err_json, None, msg, false);
    }
    let ctx = AiToolContext {
        workspace_root: Some(ws_root),
        allow_disk_io,
    };
    let mutated = matches!(
        tool_name,
        "execute"
            | "batch"
            | "build_from_spec"
            | "undo"
            | "redo"
            | "restore_checkpoint"
            | "new_design"
    );
    match dispatch_ai_tool(engine, tool_name, args, &ctx) {
        Ok(res) => {
            let mut txt = serde_json::to_string(&res.payload).unwrap_or_else(|_| "{}".to_string());
            if txt.len() > 24_000 {
                txt.truncate(24_000);
                txt.push_str("...(已截断)");
            }
            (txt, res.touched_node_id, res.summary_line, mutated)
        }
        Err((_code, err)) => {
            let err_json = json!({ "ok": false, "error": err }).to_string();
            (
                err_json,
                None,
                format!("工具 `{tool_name}` 报错: {err}"),
                false,
            )
        }
    }
}

#[derive(Debug)]
struct ParsedToolCall {
    id: String,
    name: String,
    arguments: Value,
}

#[derive(Debug)]
struct ParsedChoice {
    content: String,
    tool_calls: Vec<ParsedToolCall>,
    raw_tool_calls: Vec<Value>,
}

fn parse_openai_choice(resp: &Value) -> Result<ParsedChoice, String> {
    if let Some(err) = resp.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("远端模型返回错误");
        return Err(format!("模型接口报错：{msg}"));
    }
    let msg = resp
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("message"))
        .ok_or_else(|| format!("模型响应缺少 choices[0].message：{resp}"))?;

    let content = msg
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let raw_tool_calls = msg
        .get("tool_calls")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut tool_calls = Vec::new();
    for (idx, tc) in raw_tool_calls.iter().enumerate() {
        let id = tc
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("call_{idx}"));
        let func = tc.get("function").unwrap_or(&Value::Null);
        let name = func
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() {
            continue;
        }
        let arguments = match func.get("arguments") {
            Some(Value::String(raw_str)) => {
                serde_json::from_str::<Value>(raw_str).unwrap_or_else(|_| json!({}))
            }
            Some(v) if v.is_object() => v.clone(),
            _ => json!({}),
        };
        tool_calls.push(ParsedToolCall {
            id,
            name,
            arguments,
        });
    }

    Ok(ParsedChoice {
        content,
        tool_calls,
        raw_tool_calls,
    })
}

/// 发送 `/chat/completions` POST 请求（默认 90 秒超时）
pub fn post_chat_completions(
    endpoint: &str,
    api_key: &str,
    req_body: &Value,
) -> Result<Value, String> {
    post_chat_completions_with_timeout(endpoint, api_key, req_body, 90)
}

/// 发送带指定超时秒数的 `/chat/completions` POST 请求（`http://` 走标准库 `TcpStream`，`https://` 走安全 `curl -K` 配置文件）
pub fn post_chat_completions_with_timeout(
    endpoint: &str,
    api_key: &str,
    req_body: &Value,
    timeout_secs: u64,
) -> Result<Value, String> {
    let base = endpoint.trim().trim_end_matches('/');
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    };
    let payload_str = req_body.to_string();
    let timeout = timeout_secs.clamp(15, 300);

    if let Some(rest) = url.strip_prefix("http://") {
        return post_http_plain(rest, api_key, &payload_str, timeout);
    }
    if url.starts_with("https://") {
        return post_https_via_curl(&url, api_key, &payload_str, timeout);
    }
    Err(format!(
        "不支持的协议地址（仅支持 http:// 或 https://）：{url}"
    ))
}

fn post_http_plain(
    host_and_path: &str,
    api_key: &str,
    body: &str,
    timeout_secs: u64,
) -> Result<Value, String> {
    let (host_port, req_path) = match host_and_path.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (host_and_path, "/chat/completions".to_string()),
    };
    let connect_addr = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:80")
    };

    let mut stream = TcpStream::connect(&connect_addr)
        .map_err(|e| format!("连接本地接口 {connect_addr} 失败：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(timeout_secs)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let auth_header = if api_key.trim().is_empty() {
        String::new()
    } else {
        format!("Authorization: Bearer {}\r\n", api_key.trim())
    };
    let req = format!(
        "POST {req_path} HTTP/1.1\r\nHost: {host_port}\r\nContent-Type: application/json\r\n{auth_header}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("发送 HTTP 请求失败：{e}"))?;
    stream
        .flush()
        .map_err(|e| format!("刷新 HTTP 请求失败：{e}"))?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(|e| format!("读取 HTTP 状态行失败：{e}"))?;

    let mut content_len: Option<usize> = None;
    let mut is_chunked = false;
    loop {
        let mut hline = String::new();
        if reader.read_line(&mut hline).is_err() {
            break;
        }
        let t = hline.trim();
        if t.is_empty() {
            break;
        }
        if let Some((k, v)) = t.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().ok();
            } else if k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                is_chunked = true;
            }
        }
    }

    let raw_resp = if is_chunked {
        read_chunked_body(&mut reader)?
    } else if let Some(len) = content_len {
        let mut buf = vec![0u8; len.min(16 * 1024 * 1024)];
        reader
            .read_exact(&mut buf)
            .map_err(|e| format!("读取 HTTP 响应体失败：{e}"))?;
        buf
    } else {
        let mut buf = Vec::new();
        reader
            .read_to_end(&mut buf)
            .map_err(|e| format!("读取 HTTP 响应体失败：{e}"))?;
        buf
    };

    serde_json::from_slice::<Value>(&raw_resp).map_err(|e| {
        let preview = String::from_utf8_lossy(&raw_resp);
        format!("解析响应 JSON 失败 ({status_line}): {e}; 原始响应={preview}")
    })
}

fn read_chunked_body(reader: &mut BufReader<TcpStream>) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let mut size_line = String::new();
        reader
            .read_line(&mut size_line)
            .map_err(|e| format!("读取分块长度失败：{e}"))?;
        let hex_str = size_line.split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(hex_str, 16)
            .map_err(|e| format!("无效分块长度 `{hex_str}`: {e}"))?;
        if chunk_len == 0 {
            break;
        }
        let mut chunk = vec![0u8; chunk_len];
        reader
            .read_exact(&mut chunk)
            .map_err(|e| format!("读取分块内容失败：{e}"))?;
        out.extend_from_slice(&chunk);
        let mut crlf = String::new();
        let _ = reader.read_line(&mut crlf);
    }
    Ok(out)
}

fn post_https_via_curl(
    url: &str,
    api_key: &str,
    body: &str,
    timeout_secs: u64,
) -> Result<Value, String> {
    use std::process::{Command, Stdio};

    let timeout_str = timeout_secs.to_string();
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time",
        &timeout_str,
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
    ]);

    // API Key 通过临时配置文件 stdin/`-K` 传递，避免暴露于进程 `ps` 命令行
    let cfg_path = std::env::temp_dir().join(format!(
        "pv_ai_curl_{}_{}.cfg",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let mut cfg_created = false;
    if !api_key.trim().is_empty() {
        let escaped = api_key.trim().replace('\\', "\\\\").replace('"', "\\\"");
        let cfg_content = format!("header = \"Authorization: Bearer {escaped}\"\n");
        if std::fs::write(&cfg_path, cfg_content).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(&cfg_path, std::fs::Permissions::from_mode(0o600));
            }
            cfg_created = true;
            cmd.arg("-K").arg(&cfg_path);
        }
    }

    cmd.args(["--data-binary", "@-", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            if cfg_created {
                let _ = std::fs::remove_file(&cfg_path);
            }
            return Err(format!("启动 HTTPS 客户端 curl 失败：{e}"));
        }
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body.as_bytes());
    }
    let output = child.wait_with_output();
    if cfg_created {
        let _ = std::fs::remove_file(&cfg_path);
    }

    let out = output.map_err(|e| format!("等待 HTTPS 请求返回失败：{e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("请求模型接口失败：{err}"));
    }
    serde_json::from_slice::<Value>(&out.stdout).map_err(|e| {
        let preview = String::from_utf8_lossy(&out.stdout);
        format!("解析模型接口 JSON 失败：{e}; 响应={preview}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn parse_openai_choice_extracts_tool_calls_and_final_text() -> Result<(), String> {
        let tool_resp = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": {
                            "name": "inspect_design",
                            "arguments": "{\"bodies\":\"names\"}"
                        }
                    }]
                }
            }]
        });
        let p1 = parse_openai_choice(&tool_resp)?;
        assert_eq!(p1.tool_calls.len(), 1);
        assert_eq!(p1.tool_calls[0].id, "call_1");
        assert_eq!(p1.tool_calls[0].name, "inspect_design");
        assert_eq!(p1.tool_calls[0].arguments["bodies"], json!("names"));

        let text_resp = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "全部参数校验通过。"
                }
            }]
        });
        let p2 = parse_openai_choice(&text_resp)?;
        assert!(p2.tool_calls.is_empty());
        assert_eq!(p2.content, "全部参数校验通过。");
        Ok(())
    }

    #[test]
    fn post_chat_completions_works_against_loopback_http_server() -> Result<(), String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();

        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(match stream.try_clone() {
                    Ok(s) => s,
                    Err(_) => return,
                });
                let mut len = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() {
                        return;
                    }
                    let t = line.trim();
                    if t.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = t.split_once(':')
                        && k.trim().eq_ignore_ascii_case("content-length")
                    {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut buf = vec![0u8; len];
                let _ = reader.read_exact(&mut buf);
                let resp = json!({
                    "choices": [{
                        "message": { "role": "assistant", "content": "MOCK_OK" }
                    }]
                })
                .to_string();
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp}",
                    resp.len()
                );
                let _ = stream.write_all(http.as_bytes());
                let _ = stream.flush();
            }
        });

        let endpoint = format!("http://127.0.0.1:{port}/v1");
        let resp = post_chat_completions(
            &endpoint,
            "test-key",
            &json!({ "model": "demo", "messages": [] }),
        )?;
        assert_eq!(resp["choices"][0]["message"]["content"], json!("MOCK_OK"));
        let _ = server.join();
        Ok(())
    }
}
