//! PVStudio L5 Linux 无头协同服务器
//!
//! - 零 GUI / GPU 依赖，可在无显卡 Linux 容器直接编译运行
//! - 传输层（`main.rs`）、HTTP/1.1 编解码与鉴权（`http.rs`）、业务路由（`routes.rs`）三层解耦
//! - 采用有界并发连接调度（默认上限 32）、Socket 读写超时、完整 `Content-Length` 请求体解析与报工写锁串行化

mod http;
mod routes;

pub use http::HttpResponse;
pub use routes::{handle_authorized_request, handle_request};

use http::{
    CONNECTION_TOTAL_TIMEOUT, READ_TIMEOUT, WRITE_TIMEOUT, read_http_request, write_http_response,
};
use pv_storage::{ProjectRepository, WorkspaceStore};
use std::env;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// 默认最大并发连接数（防重计算/慢连接耗尽线程与内存）
const DEFAULT_MAX_CONCURRENT_CONNECTIONS: usize = 32;

struct ServerState {
    store: Arc<dyn ProjectRepository>,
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


#[must_use]
fn is_loopback_bind(addr: &str) -> bool {
    let host = addr
        .rsplit_once(':')
        .map(|(h, _)| h.trim_matches(['[', ']']))
        .unwrap_or(addr);
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}


fn serve_connection(mut stream: TcpStream, state: &ServerState) {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));

    // 审核 B1：连接总期限自线程入口（accept 后）起计，60s 后无论请求是否读完均断开，
    // 与单次 read 的 READ_TIMEOUT 构成「距上次收到字节 10s 或总时长 60s，先到者断」。
    let deadline = std::time::Instant::now() + CONNECTION_TOTAL_TIMEOUT;

    let resp = match read_http_request(&mut stream, Some(deadline)) {
        Ok(req) => handle_authorized_request(
            state.store.as_ref(),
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

    // 审核 B2：非回环监听 + 未配置令牌 = 公网完全无鉴权暴露（含报工写端点），
    // 必须在初始化存储目录与绑定监听端口之前即拒绝启动；回环地址无令牌放行（本地开发场景）。
    if auth_token.is_none() && !is_loopback_bind(bind_addr) {
        eprintln!(
            "❌ 拒绝启动：正在非回环地址 {bind_addr} 监听且未配置 Bearer 令牌。\n\
             该配置会将全部 API（含报工写端点）无鉴权暴露到公网。\n\
             请通过 --auth-token 或环境变量 PVSTUDIO_SERVER_TOKEN 配置鉴权后重试；\n\
             本地调试请改用回环地址（如 127.0.0.1:8080）。"
        );
        return ExitCode::FAILURE;
    }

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

    let state = Arc::new(ServerState {
        store: Arc::new(store),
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

        let step_non_piping = handle_request(
            &store,
            "GET",
            "/api/v1/projects/3e128/export/step?xmode=piping",
            &[],
        );
        assert_eq!(step_non_piping.status_code, 200);
        assert!(step_non_piping.body.len() > step.body.len());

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

        let root = handle_authorized_request(&store, "GET", "/", None, token, &[], None);
        assert_eq!(root.status_code, 200);
        assert_eq!(root.content_type, "text/html; charset=utf-8");
        assert!(String::from_utf8_lossy(&root.body).contains("PVStudio Server"));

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
        let parsed = read_http_request(&mut cursor, None);
        assert!(parsed.is_ok());
        if let Ok(p) = parsed {
            assert_eq!(p.method, "POST");
            assert_eq!(p.authorization.as_deref(), Some("Bearer abc"));
            assert_eq!(p.body, payload);
        }

        let too_large = format!(
            "POST /api/v1/projects/3e128/quote HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            http::MAX_BODY_BYTES + 1
        );
        let mut big_cursor = Cursor::new(too_large.into_bytes());
        let res = read_http_request(&mut big_cursor, None);
        assert!(res.is_err());
        if let Err(resp) = res {
            assert_eq!(resp.status_code, 413);
        }
    }

    /// 审核 B1：连接总期限到点后，即使请求头已完整可用也返回 408 断开。
    /// （真·慢速流依赖真实 socket 时序，纯内存测试以「期限已过 + 数据就在缓冲区」
    /// 覆盖判定分支本身；线程侧 60s 计时由 serve_connection 的 Instant 起点保证。）
    #[test]
    fn http_parser_enforces_connection_deadline() {
        let req = b"GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let mut cursor = Cursor::new(req.to_vec());
        // Duration 经 use super::* 继承自模块顶部导入
        let expired = std::time::Instant::now() - Duration::from_secs(1);
        let res = read_http_request(&mut cursor, Some(expired));
        assert!(res.is_err());
        if let Err(resp) = res {
            assert_eq!(resp.status_code, 408);
        }

        // 期限未到时同样请求应正常解析（对照组）
        let mut cursor_ok = Cursor::new(req.to_vec());
        let future = std::time::Instant::now() + Duration::from_secs(60);
        let ok = read_http_request(&mut cursor_ok, Some(future));
        assert!(ok.is_ok());
        if let Ok(p) = ok {
            assert_eq!(p.path, "/health");
        }
    }

    /// 审核 B2：非回环绑定 + 无令牌必须拒绝启动（is_loopback_bind 判定回归）。
    #[test]
    fn loopback_detection_rejects_public_bind_without_token() {
        assert!(is_loopback_bind("127.0.0.1:8080"));
        assert!(is_loopback_bind("localhost:3000"));
        assert!(is_loopback_bind("[::1]:8080"));
        // 非回环：0.0.0.0、具体网卡地址、IPv6 全零
        assert!(!is_loopback_bind("0.0.0.0:3000"));
        assert!(!is_loopback_bind("192.168.1.10:8080"));
        assert!(!is_loopback_bind("[::]:3000"));
    }
}
