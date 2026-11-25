//! 传输层无关的 REST API 路由分发（基于 `ProjectRepository` 抽象，便于后续直挂 axum/SQLite）

use crate::http::{HttpResponse, is_bearer_authorized};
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
use pv_storage::ProjectRepository;
use pv_viewport::{ViewportState, render_headless_image};
use serde::Deserialize;
use serde_json::json;
use std::sync::Mutex;

#[derive(Debug, Deserialize)]
struct BatchBuildPayload {
    /// 可选：设备一览表 CSV / TSV 文本
    #[serde(default)]
    csv: Option<String>,
    /// 可选：结构化 DesignSpec 数组
    #[serde(default)]
    specs: Vec<pv_model::spec::DesignSpec>,
    /// 是否将批量建机结果同步保存至服务端项目库
    #[serde(default)]
    save_to_repo: bool,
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


/// 从原始路径提取指定 query 参数值（精确按键名匹配，避免子串误判）
fn query_param<'a>(raw_path: &'a str, key: &str) -> Option<&'a str> {
    let (_, query) = raw_path.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
        {
            return Some(v);
        }
    }
    None
}

fn load_doc_or_preset<R: ProjectRepository + ?Sized>(
    store: &R,
    id: &str,
) -> Result<PvDocument, String> {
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
pub fn handle_authorized_request<R: ProjectRepository + ?Sized>(
    store: &R,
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

    // 持久化写端点（报工流水追加与批量建机入库）统一纳入写锁保护
    let is_repo_write = method == "POST"
        && (path_only.ends_with("/workshop-log") || path_only == "api/v1/batch-build");
    if is_repo_write
        && let Some(lock) = write_lock
    {
        let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        return handle_request(store, method, raw_path, body);
    }
    handle_request(store, method, raw_path, body)
}

/// 纯函数 HTTP API 路由分发（可独立单元测试，零端口依赖）
#[must_use]
pub fn handle_request<R: ProjectRepository + ?Sized>(
    store: &R,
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
        ("POST", ["api", "v1", "batch-build"]) => {
            let payload: BatchBuildPayload = match serde_json::from_slice(body) {
                Ok(p) => p,
                Err(e) => {
                    return HttpResponse::error(
                        400,
                        "Bad Request",
                        format!("批量建模请求 JSON 解析失败: {e}"),
                    );
                }
            };
            let mut entries = Vec::new();
            if let Some(csv) = payload.csv.as_deref().filter(|s| !s.trim().is_empty()) {
                entries.extend(pv_engine::batch_build::parse_equipment_list_csv(
                    csv,
                    "api_csv",
                ));
            }
            for (idx, spec) in payload.specs.into_iter().enumerate() {
                entries.push(pv_engine::batch_build::BatchSpecEntry {
                    source_label: format!("api_spec#{}", idx + 1),
                    spec,
                });
            }
            if entries.is_empty() {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "未解析到有效设备规格（请提供设备一览表 csv 或 specs 数组）",
                );
            }
            if entries.len() > 100 {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "单次 API 批量建模上限为 100 台设备",
                );
            }
            let mut engine = PvEngine::new();
            let report = pv_engine::batch_build::run_batch_build(&mut engine, &entries);
            let mut saved_ids = Vec::new();
            if payload.save_to_repo {
                for item in &report.items {
                    if let Some(tidx) = item.tab_index
                        && let Some(tab) = engine.tabs.get(tidx)
                    {
                        let safe_id: String = item
                            .equipment_tag
                            .chars()
                            .map(|c| {
                                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                                    c
                                } else {
                                    '_'
                                }
                            })
                            .collect();
                        let pid = if safe_id.trim_matches('_').is_empty() {
                            format!("batch_{}", tidx + 1)
                        } else {
                            safe_id
                        };
                        if store.save_project(&pid, &tab.doc).is_ok() {
                            saved_ids.push(pid);
                        }
                    }
                }
            }
            let report_val = serde_json::to_value(&report).unwrap_or_else(|_| json!({}));
            HttpResponse::json_ok(&json!({
                "report": report_val,
                "saved_project_ids": saved_ids,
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
            let mode = if query_param(raw_path, "mode") == Some("piping") {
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

