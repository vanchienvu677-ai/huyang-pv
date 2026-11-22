//! HuyangPV L5 Linux 无头协同服务器
//!
//! - 零 GUI / GPU 依赖，可在无显卡 Linux 容器直接编译运行
//! - 提供 `.pvdoc` 项目管理、车间报工流水同步、湖阳 14 列报价、STEP AP214 / AC1009 DXF 在线导出与 CPU 无头 PNG 预览图
//! - TODO: 生产高并发场景可基于现有纯路由函数 `handle_request` 平滑切换至 `axum + tokio` 异步运行时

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
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::ExitCode;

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
                "service": "huyang-pv-server",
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

fn serve_connection(mut stream: TcpStream, store: &WorkspaceStore) {
    let mut buf = vec![0_u8; 64 * 1024];
    let Ok(n) = stream.read(&mut buf) else {
        return;
    };
    if n == 0 {
        return;
    }
    let req_bytes = &buf[..n];
    let header_end = req_bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| p + 4)
        .unwrap_or(n);
    let header_str = String::from_utf8_lossy(&req_bytes[..header_end]);
    let mut first_line_parts = header_str
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace();
    let method = first_line_parts.next().unwrap_or("GET");
    let path = first_line_parts.next().unwrap_or("/");
    let body = &req_bytes[header_end..];

    let resp = handle_request(store, method, path, body);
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
    println!(
        "HuyangPV Linux 无头协同服务器已启动: http://{bind_addr} (数据目录: {})",
        data_dir.display()
    );

    for stream in listener.incoming().flatten() {
        serve_connection(stream, &store);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn server_routes_cover_health_summary_quote_step_dxf_and_png() -> Result<(), String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = env::temp_dir().join(format!("huyang_pv_srv_routes_{nanos}"));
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
}
