//! 传输层无关的 REST API 路由分发（基于 `ProjectRepository` 抽象，便于后续直挂 axum/SQLite）

use crate::http::{HttpResponse, is_bearer_authorized};
use image::ImageEncoder;
use pv_ai::planner::batch_build::{
    BatchBuildReport, BatchSpecEntry, parse_equipment_list_csv, run_batch_build,
};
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

/// P1-S2：服务端内部错误统一脱敏出口。
///
/// 客户端只收到一条通用错误消息 + 请求追踪 ID；错误链、存储层绝对路径（如
/// `pv-storage` 报工流水解析失败内嵌的文件全名）等内部细节仅写入服务端日志，
/// 供运维按请求 ID 对账排障，绝不随响应体泄露。
fn respond_internal_error(context: &str, detail: impl std::fmt::Display) -> HttpResponse {
    HttpResponse::error(
        500,
        "Internal Server Error",
        log_internal_error(context, detail),
    )
}

fn log_internal_error(context: &str, detail: impl std::fmt::Display) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let request_id = format!("req-{nanos:016x}");
    eprintln!("[pv-server] 内部错误 {request_id} ({context}): {detail}");
    format!("{context}失败，请联系管理员并提供请求追踪 ID {request_id}")
}

fn batch_build_response<R: ProjectRepository + ?Sized>(
    store: &R,
    engine: &PvEngine,
    report: &BatchBuildReport,
    save_to_repo: bool,
) -> HttpResponse {
    let mut saved_ids = Vec::new();
    let mut save_results = Vec::new();
    let mut has_save_failure = false;
    if save_to_repo {
        for item in &report.items {
            let (project_id, status, message) = if !item.ok {
                (None, "skipped", "建模未成功，未入库".to_string())
            } else if let Some((tab_index, tab)) = item
                .tab_index
                .and_then(|index| engine.tabs.get(index).map(|tab| (index, tab)))
            {
                let mut project_id: String = item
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
                if project_id.trim_matches('_').is_empty() {
                    project_id = format!("batch_{}", tab_index + 1);
                }
                match store.save_project(&project_id, &tab.doc) {
                    Ok(_) => {
                        saved_ids.push(project_id.clone());
                        (Some(project_id), "saved", "已入库".to_string())
                    }
                    Err(error) => {
                        has_save_failure = true;
                        let message = log_internal_error(
                            "项目入库",
                            format_args!("project_id={project_id}: {error}"),
                        );
                        (Some(project_id), "failed", message)
                    }
                }
            } else {
                has_save_failure = true;
                let message = log_internal_error(
                    "项目入库",
                    format_args!("source_label={}: 找不到对应的建模文档", item.source_label),
                );
                (None, "failed", message)
            };
            save_results.push(json!({
                "source_label": item.source_label,
                "equipment_tag": item.equipment_tag,
                "project_id": project_id,
                "status": status,
                "message": message,
            }));
        }
    }

    let (status_code, status_text) = if saved_ids.len() == save_results.len() {
        (200, "OK")
    } else if !saved_ids.is_empty() {
        (207, "Multi-Status")
    } else if has_save_failure {
        (500, "Internal Server Error")
    } else {
        (422, "Unprocessable Entity")
    };
    HttpResponse::json_with_status(
        status_code,
        status_text,
        &json!({
            "report": report,
            "saved_project_ids": saved_ids,
            "save_results": save_results,
        }),
    )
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

/// 根路由服务介绍页：公开访问的静态 HTML，浏览器直接打开站点即见
fn root_page_html() -> &'static str {
    concat!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>PVStudio Server — 压力容器数字孪生协同服务</title>
<style>
  body{font-family:-apple-system,"PingFang SC","Microsoft YaHei",sans-serif;margin:0;background:#f0f6fb;color:#1e2a36;line-height:1.6;}
  header{background:linear-gradient(135deg,#1c6fb8,#2f9bd8);color:#fff;padding:40px 28px 32px;}
  header h1{margin:0 0 8px;font-size:26px;letter-spacing:1px;}
  header p{margin:0;opacity:.9;font-size:14px;}
  main{max-width:860px;margin:28px auto;padding:0 20px;}
  section{background:#fff;border:1px solid #d7e3ee;border-radius:10px;padding:20px 24px;margin-bottom:20px;box-shadow:0 1px 3px rgba(30,60,90,.06);}
  h2{font-size:17px;margin:0 0 12px;color:#1c6fb8;border-left:4px solid #2f9bd8;padding-left:10px;}
  code{background:#eef4fa;border:1px solid #d7e3ee;border-radius:4px;padding:1px 6px;font-size:13px;white-space:nowrap;}
  table{border-collapse:collapse;width:100%;font-size:13.5px;}
  th,td{text-align:left;padding:7px 10px;border-bottom:1px solid #e8eff6;}
  th{color:#52687d;font-weight:600;background:#f6fafd;}
  td.m{font-family:ui-monospace,Menlo,monospace;font-size:12.5px;color:#0b6;}
  footer{text-align:center;color:#7d93a6;font-size:12.5px;padding:16px 0 30px;}
</style>
</head>
<body>
<header>
  <h1>PVStudio Server</h1>
  <p>压力容器三维参数化数字孪生 · 无头协同服务（L5 层）· v"#,
        env!("CARGO_PKG_VERSION"),
        r#"</p>
</header>
<main>
  <section>
    <h2>服务简介</h2>
    <p>本服务为 PVStudio 压力容器工程平台的无头 HTTP 协同端：承载项目文档存取、三维场景摘要、报价核算、
    车间报工流水、STEP / DXF / FEA / PDMS 出图导出、CAPP 工艺卡与 CPU 软光栅预览渲染。
    纯 Rust 实现，零 GUI / GPU 依赖，单二进制自包含，无外部数据库。</p>
  </section>
  <section>
    <h2>REST 端点</h2>
    <table>
      <tr><th>方法</th><th>路径</th><th>说明</th></tr>
      <tr><td class="m">GET</td><td><code>/health</code></td><td>健康检查（公开）</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/commands</code></td><td>引擎已注册命令清单</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/projects</code></td><td>项目列表与预置模板</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/projects/{id}/summary</code></td><td>三维场景摘要（净重/工况重/TSG21 划类/干涉数）</td></tr>
      <tr><td class="m">POST</td><td><code>/api/v1/projects/{id}/quote</code></td><td>14 列报价核算</td></tr>
      <tr><td class="m">POST</td><td><code>/api/v1/batch-build</code></td><td>批量建模（可选入库写端点）</td></tr>
      <tr><td class="m">POST</td><td><code>/api/v1/projects/{id}/workshop-log</code></td><td>车间报工追加（持久化写端点）</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/projects/{id}/workshop-logs</code></td><td>报工流水查询</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/projects/{id}/export/step</code></td><td>STEP AP214 导出（<code>?mode=piping</code> 管道简化）</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/projects/{id}/export/dxf</code></td><td>DXF R12 工程图导出</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/projects/{id}/export/fea</code></td><td>FEA 网格导出（Abaqus INP）</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/projects/{id}/export/pdms</code></td><td>PDMS PML 宏导出</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/projects/{id}/capp</code></td><td>CAPP 工艺卡</td></tr>
      <tr><td class="m">GET</td><td><code>/api/v1/projects/{id}/preview.png</code></td><td>CPU 软光栅三维预览图</td></tr>
    </table>
  </section>
  <section>
    <h2>预置示例项目</h2>
    <p><code>3e128</code>（釜式换热器）· <code>e205</code>（U 型管）· <code>aes</code>（AES 浮头）· <code>y101</code>（喷淋塔）·
    <code>v1101</code>（立式 PTFE 内衬罐）· <code>tank</code>（常压储罐）· <code>sphere</code>（球罐）·
    <code>silo</code>（工业料仓）· <code>wound</code>（螺旋缠绕换热器）</p>
  </section>
  <section>
    <h2>鉴权说明</h2>
    <p>配置 Bearer 令牌后，除本页与 <code>/health</code> 外的所有端点均需请求头
    <code>Authorization: Bearer &lt;token&gt;</code>；未配置令牌时 API 全开放（仅建议回环地址使用）。</p>
  </section>
</main>
<footer>PVStudio Server · 纯 Rust 自包含部署 · 本页为公开静态信息页</footer>
</body>
</html>
"#,
    )
}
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
    let path_only = raw_path
        .split('?')
        .next()
        .unwrap_or(raw_path)
        .trim_matches('/');
    let is_health = method == "GET" && path_only == "health";
    let is_root_page = method == "GET" && path_only.is_empty();
    if let Some(token) = expected_token
        && !is_health
        && !is_root_page
        && !is_bearer_authorized(auth_header, token)
    {
        return HttpResponse::error(401, "Unauthorized", "缺少或无效的 Bearer 认证令牌");
    }

    // 持久化写端点（报工流水追加与批量建机入库）统一纳入写锁保护
    let is_repo_write = method == "POST"
        && (path_only.ends_with("/workshop-log") || path_only == "api/v1/batch-build");
    if is_repo_write && let Some(lock) = write_lock {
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
    let segments: Vec<&str> = path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();

    match (method, segments.as_slice()) {
        ("GET", []) => HttpResponse::html_ok(root_page_html()),
        ("GET", ["health"]) => {
            // /health 轻量化（架构解耦 Phase 1-2）：目录计数替代全量文档反序列化
            let count = store.count_projects().unwrap_or(0);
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
                entries.extend(parse_equipment_list_csv(csv, "api_csv"));
            }
            for (idx, spec) in payload.specs.into_iter().enumerate() {
                entries.push(BatchSpecEntry {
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
            let report = run_batch_build(&mut engine, &entries);
            batch_build_response(store, &engine, &report, payload.save_to_repo)
        }
        ("GET", ["api", "v1", "commands"]) => {
            let val =
                serde_json::to_value(PvEngine::registered_commands()).unwrap_or_else(|_| json!([]));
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
            Err(e) => respond_internal_error("读取项目列表", e),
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
                // 审核 B3：存储错误消息可能内嵌服务器内部绝对路径（如报工流水文件全名），
                // 对外只给通用提示，详细原因写服务端日志。
                Err(e) => {
                    eprintln!("[pv-server] 报工追加失败 (project={id}): {e}");
                    HttpResponse::error(
                        400,
                        "Bad Request",
                        "报工数据未通过校验或存储异常，请联系管理员（详情见服务端日志）",
                    )
                }
            }
        }
        ("GET", ["api", "v1", "projects", id, "workshop-logs"]) => {
            match store.list_workshop_logs(id) {
                Ok(logs) => {
                    let val = serde_json::to_value(&logs).unwrap_or_else(|_| json!([]));
                    HttpResponse::json_ok(&val)
                }
                Err(e) => {
                    eprintln!("[pv-server] 报工流水读取失败 (project={id}): {e}");
                    HttpResponse::error(
                        400,
                        "Bad Request",
                        "报工流水读取失败，请联系管理员（详情见服务端日志）",
                    )
                }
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
                Err(e) => respond_internal_error("STEP 导出", e),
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
                Err(e) => respond_internal_error("DXF 导出", e),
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
                Err(e) => respond_internal_error("FEA 导出", e),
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
                Err(e) => respond_internal_error("PDMS 导出", e),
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
                Err(e) => respond_internal_error("CAPP 工艺卡生成", e),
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
                return respond_internal_error("预览图 PNG 编码", e);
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

#[cfg(test)]
mod tests {
    use super::*;
    use pv_storage::{
        StorageError, StoredPricingProfile, StoredProjectSummary, WorkshopProgressLog,
    };
    use std::path::PathBuf;

    struct FaultInjectingStore {
        fail_project_id: Option<String>,
        saved_project_ids: Mutex<Vec<String>>,
    }

    impl FaultInjectingStore {
        fn new(fail_project_id: Option<&str>) -> Self {
            Self {
                fail_project_id: fail_project_id.map(str::to_string),
                saved_project_ids: Mutex::new(Vec::new()),
            }
        }
    }

    impl ProjectRepository for FaultInjectingStore {
        fn save_project(
            &self,
            project_id: &str,
            _doc: &PvDocument,
        ) -> Result<PathBuf, StorageError> {
            if self.fail_project_id.as_deref() == Some(project_id) {
                return Err(StorageError::Io(format!(
                    "故障注入：保存 {project_id} 失败，路径 /internal/fixture/projects/{project_id}.pvdoc"
                )));
            }
            self.saved_project_ids
                .lock()
                .map_err(|_| StorageError::Io("故障注入仓库锁失败".to_string()))?
                .push(project_id.to_string());
            Ok(PathBuf::from(format!(
                "/internal/fixture/projects/{project_id}.pvdoc"
            )))
        }

        fn load_project(&self, _project_id: &str) -> Result<PvDocument, StorageError> {
            Err(StorageError::NotFound("故障注入仓库未实现读取".to_string()))
        }

        fn count_projects(&self) -> Result<usize, StorageError> {
            self.saved_project_ids
                .lock()
                .map(|ids| ids.len())
                .map_err(|_| StorageError::Io("故障注入仓库锁失败".to_string()))
        }

        fn list_projects(&self) -> Result<Vec<StoredProjectSummary>, StorageError> {
            Ok(Vec::new())
        }

        fn save_pricing_profile(
            &self,
            _id: &str,
            _name: &str,
            _profile_json: serde_json::Value,
        ) -> Result<StoredPricingProfile, StorageError> {
            Err(StorageError::Io("故障注入仓库未实现单价表写入".to_string()))
        }

        fn load_pricing_profile(&self, _id: &str) -> Result<StoredPricingProfile, StorageError> {
            Err(StorageError::NotFound(
                "故障注入仓库未实现单价表读取".to_string(),
            ))
        }

        fn list_pricing_profiles(&self) -> Result<Vec<StoredPricingProfile>, StorageError> {
            Ok(Vec::new())
        }

        fn append_workshop_log(
            &self,
            _equipment_tag: &str,
            _node_id: NodeId,
            _node_name: &str,
            _stage: MfgStage,
            _operator: &str,
            _heat_no: &str,
            _remark: &str,
        ) -> Result<WorkshopProgressLog, StorageError> {
            Err(StorageError::Io("故障注入仓库未实现报工写入".to_string()))
        }

        fn list_workshop_logs(
            &self,
            _equipment_tag: &str,
        ) -> Result<Vec<WorkshopProgressLog>, StorageError> {
            Ok(Vec::new())
        }
    }

    /// P1-S2：500 内部错误出口必须脱敏——错误链细节与内部绝对路径只进服务端日志，
    /// 响应体只含通用消息 + `req-` 请求追踪 ID。
    #[test]
    fn internal_error_response_masks_details_and_carries_request_id() {
        let leaky_detail = "报工流水 /Users/apple/secret/server_data/workshop_logs/TEST.json \
                            解析失败，已拒绝追加（备份: /Users/apple/secret/.bak）: \
                            expected value at line 1 column 1 (os error 13)";
        let resp = respond_internal_error("读取项目列表", leaky_detail);
        let body = String::from_utf8_lossy(&resp.body).to_string();

        assert_eq!(resp.status_code, 500);
        assert!(body.contains("请联系管理员"), "响应体应为通用提示: {body}");
        assert!(body.contains("req-"), "响应体应携带请求追踪 ID: {body}");
        // 内部细节（绝对路径 / 错误链 / os error）不得出现在响应体
        assert!(!body.contains("/Users"), "响应体泄露绝对路径: {body}");
        assert!(
            !body.contains("workshop_logs"),
            "响应体泄露存储子目录: {body}"
        );
        assert!(!body.contains("解析失败"), "响应体泄露错误链细节: {body}");
        assert!(!body.contains("os error"), "响应体泄露系统错误: {body}");
    }

    const BATCH_HEADER: &str =
        "设备位号,设备名称,型式,内径(mm),直段长(mm),壁厚(mm),设计压力(MPa),设计温度(℃),材料,介质";
    const VALID_ROW: &str = "V-101,原料缓冲罐,立式容器,1400,3200,12,1.6,80,Q345R,甲醇";

    fn batch_request(
        store: &FaultInjectingStore,
        rows: &str,
        save_to_repo: bool,
    ) -> Result<(HttpResponse, serde_json::Value), serde_json::Error> {
        let body = serde_json::to_vec(&json!({
            "csv": format!("{BATCH_HEADER}\n{rows}\n"),
            "save_to_repo": save_to_repo,
        }))?;
        let resp = handle_request(store, "POST", "/api/v1/batch-build", &body);
        let value = serde_json::from_slice(&resp.body)?;
        Ok((resp, value))
    }

    #[test]
    fn batch_build_reports_mixed_save_results_and_masks_store_errors()
    -> Result<(), Box<dyn std::error::Error>> {
        let rows = format!("V-102,产品储槽,卧式储罐,1800,5000,14,1.0,60,Q345R,液氨\n{VALID_ROW}");
        let store = FaultInjectingStore::new(Some("V-102"));
        let (resp, value) = batch_request(&store, &rows, true)?;

        assert_eq!(resp.status_code, 207);
        assert_eq!(store.count_projects()?, 1);
        assert_eq!(value["report"]["succeeded"], 2);
        assert_eq!(value["saved_project_ids"], json!(["V-101"]));
        assert_eq!(value["save_results"][0]["status"], "failed");
        assert_eq!(value["save_results"][0]["project_id"], "V-102");
        assert_eq!(value["save_results"][1]["status"], "saved");
        assert_eq!(value["save_results"][1]["project_id"], "V-101");
        assert_eq!(value["save_results"][1]["source_label"], "api_csv 第3行");
        let body = String::from_utf8_lossy(&resp.body);
        assert!(body.contains("请求追踪 ID req-"));
        assert!(!body.contains("/internal/fixture"));
        assert!(!body.contains("故障注入"));
        Ok(())
    }

    #[test]
    fn batch_build_all_save_failures_return_internal_error_without_paths()
    -> Result<(), Box<dyn std::error::Error>> {
        let store = FaultInjectingStore::new(Some("V-101"));
        let (resp, value) = batch_request(&store, VALID_ROW, true)?;

        assert_eq!(resp.status_code, 500);
        assert_eq!(store.count_projects()?, 0);
        assert_eq!(value["report"]["succeeded"], 1);
        assert_eq!(value["saved_project_ids"], json!([]));
        assert_eq!(value["save_results"][0]["status"], "failed");
        let body = String::from_utf8_lossy(&resp.body);
        assert!(body.contains("请求追踪 ID req-"));
        assert!(!body.contains("/internal/fixture"));
        assert!(!body.contains("故障注入"));
        Ok(())
    }

    #[test]
    fn batch_build_preserves_success_and_distinguishes_skipped_saves()
    -> Result<(), Box<dyn std::error::Error>> {
        let store = FaultInjectingStore::new(None);
        let (resp, value) = batch_request(&store, VALID_ROW, false)?;
        assert_eq!(resp.status_code, 200);
        assert_eq!(value["report"]["succeeded"], 1);
        assert_eq!(value["saved_project_ids"], json!([]));
        assert_eq!(value["save_results"], json!([]));
        assert_eq!(store.count_projects()?, 0);

        let invalid_row = "V-103,不合格试件,立式容器,1400,3200,3,1.6,80,Q345R,甲醇";
        let (resp, value) = batch_request(&store, invalid_row, true)?;
        assert_eq!(resp.status_code, 422);
        assert_eq!(value["report"]["failed"], 1);
        assert_eq!(value["saved_project_ids"], json!([]));
        assert_eq!(value["save_results"][0]["status"], "skipped");
        assert!(value["save_results"][0]["project_id"].is_null());
        assert_eq!(store.count_projects()?, 0);

        let (resp, value) = batch_request(&store, VALID_ROW, true)?;
        assert_eq!(resp.status_code, 200);
        assert_eq!(value["saved_project_ids"], json!(["V-101"]));
        assert_eq!(value["save_results"][0]["status"], "saved");
        assert_eq!(store.count_projects()?, 1);
        Ok(())
    }

    /// P1-S2：存储层读项目列表失败的真实 500 响应——响应体不得包含仓库内部
    /// 错误文本（如「遍历项目目录失败」）与 IO 系统错误细节，只含通用提示 + 请求 ID。
    #[test]
    fn list_projects_500_response_does_not_leak_repository_paths() -> Result<(), String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("pvstudio_srv_leak_{nanos}"));
        let store = pv_storage::WorkspaceStore::open(&dir).map_err(|e| e.to_string())?;

        // 破坏存储布局：把 projects 子目录换成同名普通文件，使 list_projects 必然失败
        let projects_dir = dir.join("projects");
        std::fs::remove_dir(&projects_dir).map_err(|e| e.to_string())?;
        std::fs::write(&projects_dir, b"not-a-directory").map_err(|e| e.to_string())?;

        let resp = handle_request(&store, "GET", "/api/v1/projects", &[]);
        let body = String::from_utf8_lossy(&resp.body).to_string();

        assert_eq!(resp.status_code, 500);
        assert!(body.contains("请联系管理员"), "应为通用错误提示: {body}");
        assert!(body.contains("req-"), "应携带请求追踪 ID: {body}");
        assert!(
            !body.contains(&dir.display().to_string()),
            "响应体泄露服务端存储绝对路径: {body}"
        );
        assert!(
            !body.contains("遍历项目目录"),
            "响应体泄露内部错误文本: {body}"
        );
        assert!(!body.contains("os error"), "响应体泄露系统错误细节: {body}");

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
