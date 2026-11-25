//! HuyangPV L5 Linux 无头协同服务器
//!
//! - 零 GUI / GPU 依赖，可在无显卡 Linux 容器直接编译运行
//! - 提供 `.pvdoc` 项目管理、车间报工流水同步、湖阳 14 列报价、STEP AP214 / AC1009 DXF 在线导出与 CPU 无头 PNG 预览图
//! - 采用有界并发连接调度（默认上限 32）、Socket 读写超时、完整 `Content-Length` 请求体解析、报工写锁串行化与可选 Bearer Token 鉴权

use image::ImageEncoder;
use pv_engine::PvEngine;
use pv_export::{
    DxfExportOptions, FeaExportOptions, PdmsExportOptions, StepExportMode, StepExportOptions,
    export_dxf_to_string, export_fea_inp_to_string, export_pdms_macro_to_string,
    export_step_to_string,
};
use pv_fab_quote::{CappEngine, PricingProfile, QuoteEngine};
use pv_kernel::evaluate_document;
use pv_model::{MfgStage, NodeId, PvDocument, WorkMode, presets};
use pv_storage::WorkspaceStore;
use pv_viewport::{ViewportState, render_headless_image};
use serde::Deserialize;
use serde_json::json;
use std::env;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// 默认最大并发连接数（防重计算/慢连接耗尽线程与内存）
const DEFAULT_MAX_CONCURRENT_CONNECTIONS: usize = 32;
/// HTTP 请求头最大字节数（16 KiB）
const MAX_HEADER_BYTES: usize = 16 * 1024;
/// HTTP 请求体最大字节数（2 MiB）
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// Socket 读超时（防 Slowloris 慢连接占用工作线程）
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Socket 写超时
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// 轻量 HTTP 响应结构（便于纯内存单元测试与网络写回共用）
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status_code: u16,
    pub status_text: &'static str,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl HttpResponse {
    fn json_ok(val: &serde_json::Value) -> Self {
        let bytes = serde_json::to_vec_pretty(val).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status_code: 200,
            status_text: "OK",
            content_type: "application/json; charset=utf-8",
            body: bytes,
        }
    }

    fn error(code: u16, status_text: &'static str, msg: impl Into<String>) -> Self {
        let val = json!({ "error": msg.into() });
        let bytes = serde_json::to_vec(&val).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status_code: code,
            status_text,
            content_type: "application/json; charset=utf-8",
            body: bytes,
        }
    }
}

#[derive(Debug, Deserialize)]
struct WorkshopLogPayload {
    node_id: NodeId,
    node_name: String,
    stage: MfgStage,
    #[serde(default)]
    operator: String,
    #[serde(default)]
    heat_no: String,
    #[serde(default)]
    remark: String,
}

#[derive(Debug)]
struct ParsedHttpRequest {
    method: String,
    path: String,
    authorization: Option<String>,
    body: Vec<u8>,
}

struct ServerState {
    store: WorkspaceStore,
    write_lock: Mutex<()>,
    auth_token: Option<String>,
    active_conns: AtomicUsize,
    max_conns: usize,
}

struct ConnectionGuard {
    state: Arc<ServerState>,
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.state.active_conns.fetch_sub(1, Ordering::AcqRel);
    }
}

fn try_acquire_connection(state: &Arc<ServerState>) -> Option<ConnectionGuard> {
    let mut cur = state.active_conns.load(Ordering::Acquire);
    while cur < state.max_conns {
        match state.active_conns.compare_exchange_weak(
            cur,
            cur + 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => {
                return Some(ConnectionGuard {
                    state: Arc::clone(state),
                });
            }
            Err(next) => cur = next,
        }
    }
    None
}

/// 恒定时间字节比较（避免 Bearer Token 校验暴露时序侧信道）
#[must_use]
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[must_use]
fn is_bearer_authorized(auth_header: Option<&str>, expected_token: &str) -> bool {
    let Some(header) = auth_header else {
        return false;
    };
    let trimmed = header.trim();
    let Some((scheme, token)) = trimmed.split_once(' ') else {
        return false;
    };
    scheme.eq_ignore_ascii_case("bearer")
        && constant_time_eq(token.trim().as_bytes(), expected_token.as_bytes())
}

#[must_use]
fn is_loopback_bind(addr: &str) -> bool {
    let host = addr
        .rsplit_once(':')
        .map(|(h, _)| h.trim_matches(['[', ']']))
        .unwrap_or(addr);
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn load_doc_or_preset(store: &WorkspaceStore, id: &str) -> Result<PvDocument, String> {
    if let Ok(doc) = store.load_project(id) {
        return Ok(doc);
    }
    match id {
        "3e128" => Ok(presets::preset_3e_128_kettle_exchanger()),
        "e205" => Ok(presets::preset_u_tube_exchanger()),
        "aes" | "floating" => Ok(presets::preset_aes_floating_head_exchanger()),
        "y101" | "spray_tower" => Ok(presets::preset_y101_spray_tower()),
        "v1101" => Ok(presets::preset_v1101_vertical_ptfe_tank()),
        "tank" => Ok(presets::preset_t301_atmospheric_storage_tank()),
        "sphere" => Ok(presets::preset_spherical_tank()),
        "silo" => Ok(presets::preset_s401_industrial_silo()),
        "wound" => Ok(presets::preset_e301_spiral_wound_exchanger()),
        _ => Err(format!("未找到项目或预置模板: {id}")),
    }
}

/// 带可选 Bearer 鉴权与写锁保护的 HTTP 请求入口（供并发工作线程与单元测试复用）
#[must_use]
pub fn handle_authorized_request(
    store: &WorkspaceStore,
    method: &str,
    raw_path: &str,
    auth_header: Option<&str>,
    expected_token: Option<&str>,
    body: &[u8],
    write_lock: Option<&Mutex<()>>,
) -> HttpResponse {
    let path_only = raw_path.split('?').next().unwrap_or(raw_path).trim_matches('/');
    let is_health = method == "GET" && path_only == "health";
    if let Some(token) = expected_token
        && !is_health
        && !is_bearer_authorized(auth_header, token)
    {
        return HttpResponse::error(401, "Unauthorized", "缺少或无效的 Bearer 认证令牌");
    }

    let is_workshop_write = method == "POST" && path_only.ends_with("/workshop-log");
    if is_workshop_write
        && let Some(lock) = write_lock
    {
        let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        return handle_request(store, method, raw_path, body);
    }
    handle_request(store, method, raw_path, body)
}

/// 纯函数 HTTP API 路由分发（可独立单元测试，零端口依赖）
#[must_use]
pub fn handle_request(
    store: &WorkspaceStore,
    method: &str,
    raw_path: &str,
    body: &[u8],
) -> HttpResponse {
    let path = raw_path.split('?').next().unwrap_or(raw_path);
    let segments: Vec<&str> = path.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect();

    match (method, segments.as_slice()) {
        ("GET", ["health"]) => {
            let count = store.list_projects().map(|v| v.len()).unwrap_or(0);
            HttpResponse::json_ok(&json!({
                "status": "ok",
                "service": "pvstudio-server",
                "version": env!("CARGO_PKG_VERSION"),
                "stored_projects": count,
            }))
        }
        ("GET", ["api", "v1", "commands"]) => {
            let val = serde_json::to_value(PvEngine::registered_commands())
                .unwrap_or_else(|_| json!([]));
            HttpResponse::json_ok(&val)
        }
        ("GET", ["api", "v1", "projects"]) => match store.list_projects() {
            Ok(list) => {
                let val = serde_json::to_value(&list).unwrap_or_else(|_| json!([]));
                HttpResponse::json_ok(&json!({
                    "presets": ["3e128", "e205", "aes", "y101", "v1101", "tank", "sphere", "silo", "wound"],
                    "stored": val,
                }))
            }
            Err(e) => HttpResponse::error(500, "Internal Server Error", e.to_string()),
        },
        ("GET", ["api", "v1", "projects", id, "summary"]) => match load_doc_or_preset(store, id) {
            Ok(doc) => {
                let scene = evaluate_document(&doc);
                let (done, total) = doc.workshop_progress();
                HttpResponse::json_ok(&json!({
                    "project_id": id,
                    "title": doc.title,
                    "equipment_tag": doc.meta.equipment_tag,
                    "equipment_name": doc.meta.equipment_name,
                    "dry_weight_kg": scene.summary.dry_weight_kg,
                    "operating_weight_kg": scene.summary.operating_weight_kg,
                    "hydro_test_weight_kg": scene.summary.hydro_test_weight_kg,
                    "cg_world_mm": scene.summary.cg_world_mm,
                    "instance_count": scene.summary.instance_count,
                    "tsg21_category": scene.summary.tsg21_category,
                    "clash_count": scene.clash_alerts.len(),
                    "workshop_done": done,
                    "workshop_total": total,
                }))
            }
            Err(e) => HttpResponse::error(404, "Not Found", e),
        },
        ("POST", ["api", "v1", "projects", id, "quote"]) => {
            let doc = match load_doc_or_preset(store, id) {
                Ok(d) => d,
                Err(e) => return HttpResponse::error(404, "Not Found", e),
            };
            let profile: PricingProfile = if body.is_empty() {
                PricingProfile::default()
            } else {
                match serde_json::from_slice(body) {
                    Ok(p) => p,
                    Err(e) => {
                        return HttpResponse::error(
                            400,
                            "Bad Request",
                            format!("PricingProfile JSON 解析失败: {e}"),
                        );
                    }
                }
            };
            let scene = evaluate_document(&doc);
            match QuoteEngine::evaluate(&doc, &scene, &profile) {
                Ok(report) => {
                    let val = serde_json::to_value(&report).unwrap_or_else(|_| json!({}));
                    HttpResponse::json_ok(&val)
                }
                Err(e) => HttpResponse::error(422, "Unprocessable Entity", e.to_string()),
            }
        }
        ("POST", ["api", "v1", "projects", id, "workshop-log"]) => {
            let payload: WorkshopLogPayload = match serde_json::from_slice(body) {
                Ok(p) => p,
                Err(e) => {
                    return HttpResponse::error(
                        400,
                        "Bad Request",
                        format!("报工 JSON 解析失败: {e}"),
                    );
                }
            };
            match store.append_workshop_log(
                id,
                payload.node_id,
                &payload.node_name,
                payload.stage,
                &payload.operator,
                &payload.heat_no,
                &payload.remark,
            ) {
                Ok(entry) => {
                    let val = serde_json::to_value(&entry).unwrap_or_else(|_| json!({}));
                    HttpResponse::json_ok(&val)
                }
                Err(e) => HttpResponse::error(400, "Bad Request", e.to_string()),
            }
        }
        ("GET", ["api", "v1", "projects", id, "workshop-logs"]) => {
            match store.list_workshop_logs(id) {
                Ok(logs) => {
                    let val = serde_json::to_value(&logs).unwrap_or_else(|_| json!([]));
                    HttpResponse::json_ok(&val)
                }
                Err(e) => HttpResponse::error(400, "Bad Request", e.to_string()),
            }
        }
        ("GET", ["api", "v1", "projects", id, "export", "step"]) => {
            let doc = match load_doc_or_preset(store, id) {
                Ok(d) => d,
                Err(e) => return HttpResponse::error(404, "Not Found", e),
            };
            let scene = evaluate_document(&doc);
            let mode = if raw_path.contains("mode=piping") {
                StepExportMode::PipingSimplified
            } else {
                StepExportMode::AssemblyInstanced
            };
            let opts = StepExportOptions {
                mode,
                ..Default::default()
            };
            match export_step_to_string(&doc, &scene, None, &opts) {
                Ok((step_text, _)) => HttpResponse {
                    status_code: 200,
                    status_text: "OK",
                    content_type: "application/step; charset=utf-8",
                    body: step_text.into_bytes(),
                },
                Err(e) => HttpResponse::error(500, "Internal Server Error", e.to_string()),
            }
        }
        ("GET", ["api", "v1", "projects", id, "export", "dxf"]) => {
            let doc = match load_doc_or_preset(store, id) {
                Ok(d) => d,
                Err(e) => return HttpResponse::error(404, "Not Found", e),
            };
            let scene = evaluate_document(&doc);
            match export_dxf_to_string(&doc, &scene, None, None, &DxfExportOptions::default()) {
                Ok((dxf_text, _)) => HttpResponse {
                    status_code: 200,
                    status_text: "OK",
                    content_type: "application/dxf; charset=utf-8",
                    body: dxf_text.into_bytes(),
                },
                Err(e) => HttpResponse::error(500, "Internal Server Error", e.to_string()),
            }
        }
        ("GET", ["api", "v1", "projects", id, "export", "fea"]) => {
            let doc = match load_doc_or_preset(store, id) {
                Ok(d) => d,
                Err(e) => return HttpResponse::error(404, "Not Found", e),
            };
            match export_fea_inp_to_string(&doc, &FeaExportOptions::default()) {
                Ok((inp_text, _)) => HttpResponse {
                    status_code: 200,
                    status_text: "OK",
                    content_type: "text/plain; charset=utf-8",
                    body: inp_text.into_bytes(),
                },
                Err(e) => HttpResponse::error(500, "Internal Server Error", e.to_string()),
            }
        }
        ("GET", ["api", "v1", "projects", id, "export", "pdms"]) => {
            let doc = match load_doc_or_preset(store, id) {
                Ok(d) => d,
                Err(e) => return HttpResponse::error(404, "Not Found", e),
            };
            match export_pdms_macro_to_string(&doc, &PdmsExportOptions::default()) {
                Ok((mac_text, _)) => HttpResponse {
                    status_code: 200,
                    status_text: "OK",
                    content_type: "text/plain; charset=utf-8",
                    body: mac_text.into_bytes(),
                },
                Err(e) => HttpResponse::error(500, "Internal Server Error", e.to_string()),
            }
        }
        ("GET", ["api", "v1", "projects", id, "capp"]) => {
            let doc = match load_doc_or_preset(store, id) {
                Ok(d) => d,
                Err(e) => return HttpResponse::error(404, "Not Found", e),
            };
            let scene = evaluate_document(&doc);
            match CappEngine::generate(&doc, &scene, &PricingProfile::default()) {
                Ok(card) => {
                    let val = serde_json::to_value(&card).unwrap_or_else(|_| json!({}));
                    HttpResponse::json_ok(&val)
                }
                Err(e) => HttpResponse::error(500, "Internal Server Error", e.to_string()),
            }
        }
        ("GET", ["api", "v1", "projects", id, "preview.png"]) => {
            let doc = match load_doc_or_preset(store, id) {
                Ok(d) => d,
                Err(e) => return HttpResponse::error(404, "Not Found", e),
            };
            let scene = evaluate_document(&doc);
            let mut vp = ViewportState::default();
            vp.camera.fit_aabb(&scene.total_aabb);
            let img = render_headless_image(&scene, &vp, WorkMode::Design, None, 320, 240);
            let mut png_bytes = Vec::new();
            let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
            if let Err(e) = encoder.write_image(
                img.as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            ) {
                return HttpResponse::error(
                    500,
                    "Internal Server Error",
                    format!("PNG 编码失败: {e}"),
                );
            }
            HttpResponse {
                status_code: 200,
                status_text: "OK",
                content_type: "image/png",
                body: png_bytes,
            }
        }
        _ => HttpResponse::error(404, "Not Found", format!("未匹配路由: {method} {path}")),
    }
}

/// 从字节流解析完整 HTTP/1.1 请求头与 `Content-Length` 请求体（带大小上限与超时错误处理）
fn read_http_request<R: Read>(reader: &mut R) -> Result<ParsedHttpRequest, HttpResponse> {
    let mut raw = Vec::with_capacity(4096);
    let mut chunk = [0_u8; 4096];
    let header_end = loop {
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if raw.len() >= MAX_HEADER_BYTES {
            return Err(HttpResponse::error(
                431,
                "Request Header Fields Too Large",
                format!("HTTP 请求头超过上限 {MAX_HEADER_BYTES} 字节"),
            ));
        }
        match reader.read(&mut chunk) {
            Ok(0) => {
                return Err(HttpResponse::error(
                    400,
                    "Bad Request",
                    "连接在请求头结束前关闭",
                ));
            }
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                return Err(HttpResponse::error(
                    408,
                    "Request Timeout",
                    "读取 HTTP 请求头超时",
                ));
            }
            Err(e) => {
                return Err(HttpResponse::error(
                    400,
                    "Bad Request",
                    format!("读取 HTTP 请求头失败: {e}"),
                ));
            }
        }
    };

    let header_str = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = header_str.lines();
    let request_line = lines.next().unwrap_or("");
    let mut first_parts = request_line.split_whitespace();
    let Some(method) = first_parts.next() else {
        return Err(HttpResponse::error(400, "Bad Request", "缺少 HTTP 方法"));
    };
    let Some(path) = first_parts.next() else {
        return Err(HttpResponse::error(400, "Bad Request", "缺少 HTTP 路径"));
    };

    let mut content_length = 0_usize;
    let mut authorization = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("content-length") {
                content_length = val.parse::<usize>().map_err(|_| {
                    HttpResponse::error(400, "Bad Request", format!("无效的 Content-Length: {val}"))
                })?;
            } else if key.eq_ignore_ascii_case("authorization") {
                authorization = Some(val.to_string());
            } else if key.eq_ignore_ascii_case("transfer-encoding")
                && val.to_ascii_lowercase().contains("chunked")
            {
                return Err(HttpResponse::error(
                    411,
                    "Length Required",
                    "暂不支持 chunked 传输编码，请提供 Content-Length",
                ));
            }
        }
    }

    if content_length > MAX_BODY_BYTES {
        return Err(HttpResponse::error(
            413,
            "Payload Too Large",
            format!("请求体 {content_length} 字节超过上限 {MAX_BODY_BYTES} 字节"),
        ));
    }

    let mut body = raw[header_end..].to_vec();
    if body.len() > content_length {
        body.truncate(content_length);
    }
    while body.len() < content_length {
        let remaining = content_length - body.len();
        let to_read = remaining.min(chunk.len());
        match reader.read(&mut chunk[..to_read]) {
            Ok(0) => {
                return Err(HttpResponse::error(
                    400,
                    "Bad Request",
                    "请求体未按 Content-Length 完整发送",
                ));
            }
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                return Err(HttpResponse::error(
                    408,
                    "Request Timeout",
                    "读取 HTTP 请求体超时",
                ));
            }
            Err(e) => {
                return Err(HttpResponse::error(
                    400,
                    "Bad Request",
                    format!("读取 HTTP 请求体失败: {e}"),
                ));
            }
        }
    }

    Ok(ParsedHttpRequest {
        method: method.to_string(),
        path: path.to_string(),
        authorization,
        body,
    })
}

fn write_http_response(stream: &mut TcpStream, resp: &HttpResponse) {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        resp.status_code,
        resp.status_text,
        resp.content_type,
        resp.body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&resp.body);
    let _ = stream.flush();
}

fn serve_connection(mut stream: TcpStream, state: &ServerState) {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));

    let resp = match read_http_request(&mut stream) {
        Ok(req) => handle_authorized_request(
            &state.store,
            &req.method,
            &req.path,
            req.authorization.as_deref(),
            state.auth_token.as_deref(),
            &req.body,
            Some(&state.write_lock),
        ),
        Err(err_resp) => err_resp,
    };
    write_http_response(&mut stream, &resp);
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let pos = args.iter().position(|a| a == flag)?;
    args.get(pos + 1).map(String::as_str)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let bind_addr = flag_value(&args, "--bind").unwrap_or("127.0.0.1:8080");
    let data_dir = flag_value(&args, "--data-dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("output/server_data"));
    let max_conns = flag_value(&args, "--max-conns")
        .and_then(|v| v.parse::<usize>().ok())
        .map(|v| v.clamp(1, 256))
        .unwrap_or(DEFAULT_MAX_CONCURRENT_CONNECTIONS);
    let auth_token = flag_value(&args, "--auth-token")
        .map(str::to_string)
        .or_else(|| env::var("PVSTUDIO_SERVER_TOKEN").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let store = match WorkspaceStore::open(&data_dir) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("初始化服务端存储目录失败: {e}");
            return ExitCode::FAILURE;
        }
    };

    let listener = match TcpListener::bind(bind_addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("绑定端口 {bind_addr} 失败: {e}");
            return ExitCode::FAILURE;
        }
    };

    if auth_token.is_none() && !is_loopback_bind(bind_addr) {
        eprintln!(
            "⚠️ 安全警告：正在非回环地址 {bind_addr} 监听且未配置 Bearer 令牌，建议通过 --auth-token 或 PVSTUDIO_SERVER_TOKEN 启用鉴权"
        );
    }

    let state = Arc::new(ServerState {
        store,
        write_lock: Mutex::new(()),
        auth_token,
        active_conns: AtomicUsize::new(0),
        max_conns,
    });

    println!(
        "PVStudio Linux 无头协同服务器已启动: http://{bind_addr} (数据目录: {}, 最大并发: {max_conns}, 鉴权: {})",
        data_dir.display(),
        if state.auth_token.is_some() {
            "Bearer Token 已启用"
        } else {
            "未启用（仅建议本地调试）"
        }
    );

    for mut stream in listener.incoming().flatten() {
        let Some(guard) = try_acquire_connection(&state) else {
            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
            let busy = HttpResponse::error(
                503,
                "Service Unavailable",
                format!("服务端并发连接已达上限 ({max_conns})，请稍后重试"),
            );
            write_http_response(&mut stream, &busy);
            continue;
        };
        let state_ref = Arc::clone(&state);
        if let Err(e) = thread::Builder::new()
            .name("pv-server-worker".to_string())
            .spawn(move || {
                let _guard = guard;
                serve_connection(stream, &state_ref);
            })
        {
            eprintln!("创建工作线程失败: {e}");
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn server_routes_cover_health_summary_quote_step_dxf_and_png() -> Result<(), String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = env::temp_dir().join(format!("pvstudio_srv_routes_{nanos}"));
        let store = WorkspaceStore::open(&dir).map_err(|e| e.to_string())?;

        let h = handle_request(&store, "GET", "/health", &[]);
        assert_eq!(h.status_code, 200);

        let sum = handle_request(&store, "GET", "/api/v1/projects/3e128/summary", &[]);
        assert_eq!(sum.status_code, 200);

        let quote = handle_request(&store, "POST", "/api/v1/projects/3e128/quote", &[]);
        assert_eq!(quote.status_code, 200);

        let step = handle_request(
            &store,
            "GET",
            "/api/v1/projects/3e128/export/step?mode=piping",
            &[],
        );
        assert_eq!(step.status_code, 200);
        assert!(step.body.starts_with(b"ISO-10303-21;"));

        let dxf = handle_request(&store, "GET", "/api/v1/projects/v1101/export/dxf", &[]);
        assert_eq!(dxf.status_code, 200);
        let dxf_str = String::from_utf8_lossy(&dxf.body);
        assert!(dxf_str.contains("AC1009"));

        let png = handle_request(&store, "GET", "/api/v1/projects/v1101/preview.png", &[]);
        assert_eq!(png.status_code, 200);
        assert!(png.body.starts_with(&[0x89, b'P', b'N', b'G']));

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn bearer_auth_protects_api_while_exempting_health() -> Result<(), String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = env::temp_dir().join(format!("pvstudio_srv_auth_{nanos}"));
        let store = WorkspaceStore::open(&dir).map_err(|e| e.to_string())?;
        let token = Some("secret-token-2026");

        let health = handle_authorized_request(&store, "GET", "/health", None, token, &[], None);
        assert_eq!(health.status_code, 200);

        let unauth = handle_authorized_request(
            &store,
            "GET",
            "/api/v1/projects/3e128/summary",
            None,
            token,
            &[],
            None,
        );
        assert_eq!(unauth.status_code, 401);

        let wrong = handle_authorized_request(
            &store,
            "GET",
            "/api/v1/projects/3e128/summary",
            Some("Bearer wrong-token"),
            token,
            &[],
            None,
        );
        assert_eq!(wrong.status_code, 401);

        let ok = handle_authorized_request(
            &store,
            "GET",
            "/api/v1/projects/3e128/summary",
            Some("Bearer secret-token-2026"),
            token,
            &[],
            None,
        );
        assert_eq!(ok.status_code, 200);

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn http_parser_enforces_content_length_and_body_limit() {
        let payload = b"{\"ok\":true}";
        let req = format!(
            "POST /api/v1/projects/3e128/quote HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer abc\r\nContent-Length: {}\r\n\r\n{}",
            payload.len(),
            String::from_utf8_lossy(payload)
        );
        let mut cursor = Cursor::new(req.into_bytes());
        let parsed = read_http_request(&mut cursor);
        assert!(parsed.is_ok());
        if let Ok(p) = parsed {
            assert_eq!(p.method, "POST");
            assert_eq!(p.authorization.as_deref(), Some("Bearer abc"));
            assert_eq!(p.body, payload);
        }

        let too_large = format!(
            "POST /api/v1/projects/3e128/quote HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            MAX_BODY_BYTES + 1
        );
        let mut big_cursor = Cursor::new(too_large.into_bytes());
        let res = read_http_request(&mut big_cursor);
        assert!(res.is_err());
        if let Err(resp) = res {
            assert_eq!(resp.status_code, 413);
        }
    }
}
