//! PVStudio L5 Linux 无头协同服务器
//!
//! - 零 GUI / GPU 依赖，可在无显卡 Linux 容器直接编译运行
//! - 传输层（`main.rs`）、HTTP/1.1 编解码与鉴权（`http.rs`）、业务路由（`routes.rs`）三层解耦
//! - 采用有界并发连接调度（默认上限 32）、Socket 读写超时、完整 `Content-Length` 请求体解析与报工写锁串行化

mod http;
mod routes;

pub use http::HttpResponse;
pub use routes::{handle_authorized_request, handle_request};

use http::{READ_TIMEOUT, WRITE_TIMEOUT, read_http_request, write_http_response};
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

    let resp = match read_http_request(&mut stream) {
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
        let parsed = read_http_request(&mut cursor);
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
        let res = read_http_request(&mut big_cursor);
        assert!(res.is_err());
        if let Err(resp) = res {
            assert_eq!(resp.status_code, 413);
        }
    }
}
