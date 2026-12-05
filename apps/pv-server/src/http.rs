//! HTTP/1.1 报文解析、写回与恒定时间 Bearer Token 鉴权（与业务路由解耦，便于后续无缝切换 axum）

use serde_json::json;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// HTTP 请求头最大字节数（16 KiB）
pub(crate) const MAX_HEADER_BYTES: usize = 16 * 1024;
/// HTTP 请求体最大字节数（2 MiB）
pub(crate) const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// Socket 读超时（单次 read；防读阻塞）
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Socket 写超时
pub(crate) const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// 单条连接总时长上限（审核 B1：自 accept 起 60s 强制断开，防 Slowloris
/// 慢速连接以每 9s 一字节的节奏永久占满并发槽位——READ_TIMEOUT 只约束单次 read）
pub(crate) const CONNECTION_TOTAL_TIMEOUT: Duration = Duration::from_secs(60);

/// 轻量 HTTP 响应结构（便于纯内存单元测试与网络写回共用）
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status_code: u16,
    pub status_text: &'static str,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub(crate) fn json_ok(val: &serde_json::Value) -> Self {
        Self::json_with_status(200, "OK", val)
    }

    pub(crate) fn json_with_status(
        status_code: u16,
        status_text: &'static str,
        val: &serde_json::Value,
    ) -> Self {
        let bytes = serde_json::to_vec_pretty(val).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status_code,
            status_text,
            content_type: "application/json; charset=utf-8",
            body: bytes,
        }
    }

    pub(crate) fn error(code: u16, status_text: &'static str, msg: impl Into<String>) -> Self {
        let val = json!({ "error": msg.into() });
        let bytes = serde_json::to_vec(&val).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status_code: code,
            status_text,
            content_type: "application/json; charset=utf-8",
            body: bytes,
        }
    }

    /// 静态 HTML 页面响应（根路由服务介绍页等公开内容）
    pub(crate) fn html_ok(body: &'static str) -> Self {
        Self {
            status_code: 200,
            status_text: "OK",
            content_type: "text/html; charset=utf-8",
            body: body.as_bytes().to_vec(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct ParsedHttpRequest {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) authorization: Option<String>,
    pub(crate) body: Vec<u8>,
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
pub(crate) fn is_bearer_authorized(auth_header: Option<&str>, expected_token: &str) -> bool {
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

/// 从字节流解析完整 HTTP/1.1 请求头与 `Content-Length` 请求体（带大小上限与超时错误处理）
///
/// `deadline` 为连接总期限（审核 B1）：自 accept 起计时，读循环每次迭代前检查，
/// 超限即返回 408 断开——与单次 `read()` 的 `READ_TIMEOUT` 形成「距上次收到字节
/// 10s 或连接总时长 60s，先到者断」的双约束。`None` 用于纯内存测试。
pub(crate) fn read_http_request<R: Read>(
    reader: &mut R,
    deadline: Option<std::time::Instant>,
) -> Result<ParsedHttpRequest, HttpResponse> {
    let mut raw = Vec::with_capacity(4096);
    let mut chunk = [0_u8; 4096];
    let header_end = loop {
        if let Some(dl) = deadline
            && std::time::Instant::now() >= dl
        {
            return Err(HttpResponse::error(
                408,
                "Request Timeout",
                "连接总时长超限，已断开（防慢速连接占用）",
            ));
        }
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

    let mut content_length: Option<usize> = None;
    let mut authorization = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("content-length") {
                let parsed = val.parse::<usize>().map_err(|_| {
                    HttpResponse::error(400, "Bad Request", format!("无效的 Content-Length: {val}"))
                })?;
                // RFC 9112 §6.3：多个不一致的 Content-Length 头必须拒绝，防请求走私
                if let Some(prev) = content_length
                    && prev != parsed
                {
                    return Err(HttpResponse::error(
                        400,
                        "Bad Request",
                        "检测到冲突的多个 Content-Length 请求头",
                    ));
                }
                content_length = Some(parsed);
            } else if key.eq_ignore_ascii_case("authorization") {
                authorization = Some(val.to_string());
            } else if key.eq_ignore_ascii_case("transfer-encoding") {
                return Err(HttpResponse::error(
                    411,
                    "Length Required",
                    "暂不支持 Transfer-Encoding，请提供 Content-Length",
                ));
            }
        }
    }
    let content_length = content_length.unwrap_or(0);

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
        if let Some(dl) = deadline
            && std::time::Instant::now() >= dl
        {
            return Err(HttpResponse::error(
                408,
                "Request Timeout",
                "连接总时长超限，已断开（防慢速连接占用）",
            ));
        }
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

pub(crate) fn write_http_response(stream: &mut TcpStream, resp: &HttpResponse) {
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
