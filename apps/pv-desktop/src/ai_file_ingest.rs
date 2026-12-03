//! AI 工艺建模多源工程文件摄入器（零新增外部依赖，支持 Excel .xlsx/.xls、Word .docx/.doc、PDF、图片 OCR、CSV/TSV、DesignSpec/SW6 JSON、DXF 文本表、.pvdoc/.ghpv 底模与 TXT/MD 工艺条件）

use crate::PvStudioApp;
use crate::ai_modeling_panel::AiChatMessage;
use pv_ai::planner::{Planner as _, PlannerInput, TemplatePlanner};
use pv_engine::{EngineCommand, ExportCommand};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// 后台异步文件读取 / OCR 作业结果
#[derive(Debug)]
struct AsyncFileIngestOutcome {
    path: String,
    format_label: String,
    empty_hint: String,
    result: Result<String, String>,
}

/// 异步文档解析/OCR 句柄（避免 PDF/图片识别阻塞 UI 主线程）
#[derive(Debug)]
pub struct AsyncFileIngestJob {
    pub label: String,
    rx: Receiver<AsyncFileIngestOutcome>,
}

/// 统一入口：根据扩展名自动分派工程文件解析与 AI 建模闭环
pub(crate) fn ingest_file_into_ai_chat(app: &mut PvStudioApp, raw_path: &str) {
    let path = raw_path.trim().trim_matches('"').trim_matches('\'');
    if path.is_empty() {
        return;
    }
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: true,
        summary: format!("+ 添加文件：{path}"),
        executed_steps: Vec::new(),
        review_items: Vec::new(),
    });

    let ext = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    match ext.as_str() {
        "pvdoc" | "ghpv" => ingest_model_as_reference(app, path),
        "json" => ingest_json_file(app, path),
        "dxf" => ingest_dxf_text_file(app, path),
        "docx" => ingest_docx_condition_file(app, path),
        "xlsx" => ingest_excel_condition_file(app, path, false),
        "xls" => ingest_excel_condition_file(app, path, true),
        "doc" => start_async_text_extract(
            app,
            path,
            "Word 旧版文档 (.doc)",
            "请确认文档包含可编辑文字（加密或纯扫图请转 PDF/图片）",
            |p| pv_engine::extract_doc_plain_text(p).map_err(|e| e.to_string()),
        ),
        "pdf" => start_async_text_extract(
            app,
            path,
            "PDF 工程文件 (.pdf)",
            "未识别出有效文字（若为加密 PDF，请先解除打开密码）",
            |p| pv_engine::extract_pdf_plain_text(p).map_err(|e| e.to_string()),
        ),
        other if pv_engine::is_supported_image_ext(other) => {
            if let Some(data_url) = crate::ai_micro_form::image_file_to_data_url(Path::new(path)) {
                app.agent.ai_modeling.pending_vision_images.truncate(2);
                app.agent.ai_modeling.pending_vision_images.push(data_url);
            }
            start_async_text_extract(
                app,
                path,
                "图片 OCR 识别",
                "请确保图片文字清晰；非 macOS 平台需本机安装 tesseract OCR",
                |p| pv_engine::extract_image_plain_text(p).map_err(|e| e.to_string()),
            );
        }
        "txt" | "md" => ingest_text_condition_file(app, path),
        _ => ingest_csv_or_spec_csv(app, path),
    }
}

/// 在后台线程执行耗时较长的 PDF / 图片 OCR / `.doc` 转换，避免阻塞主渲染线程
fn start_async_text_extract<F>(
    app: &mut PvStudioApp,
    path: &str,
    format_label: &str,
    empty_hint: &str,
    extractor: F,
) where
    F: FnOnce(&Path) -> Result<String, String> + Send + 'static,
{
    let file_name = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .to_string();
    let owned_path = path.to_string();
    let owned_label = format_label.to_string();
    let owned_hint = empty_hint.to_string();
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("pv-ai-file-ocr".to_string())
        .spawn(move || {
            let result = extractor(Path::new(&owned_path));
            let _ = tx.send(AsyncFileIngestOutcome {
                path: owned_path,
                format_label: owned_label,
                empty_hint: owned_hint,
                result,
            });
        })
        .ok();
    app.agent.ai_modeling.pending_file_ingest = Some(AsyncFileIngestJob {
        label: format!("{format_label} · {file_name}"),
        rx,
    });
}

/// 轮询后台文档抽取/OCR 任务并结算进 AI 建模流
pub(crate) fn poll_async_file_ingest(app: &mut PvStudioApp, ctx: &egui::Context) {
    let outcome = {
        let Some(job) = &app.agent.ai_modeling.pending_file_ingest else {
            return;
        };
        match job.rx.try_recv() {
            Ok(out) => Some(out),
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
                return;
            }
            Err(TryRecvError::Disconnected) => None,
        }
    };
    app.agent.ai_modeling.pending_file_ingest = None;
    let Some(out) = outcome else {
        push_read_error(app, "后台文档读取", "读取线程意外中断");
        return;
    };
    match out.result {
        Ok(text) => ingest_extracted_text_document(
            app,
            &out.path,
            &text,
            &out.format_label,
            &out.empty_hint,
        ),
        Err(err) => push_read_error(app, &out.format_label, &err),
    }
    ctx.request_repaint();
}

/// 1. 既有工程文件（`.pvdoc` / `.ghpv`）：加载并反提 `DesignSpec` 作为参考底模（以旧改新）
fn ingest_model_as_reference(app: &mut PvStudioApp, path: &str) {
    let outcome = match app.engine.try_dispatch_export(ExportCommand::LoadDocument {
        path: path.to_string(),
    }) {
        Ok(outcome) => outcome,
        Err(err) => pv_engine::CommandOutcome {
            ok: false,
            message: err.to_string(),
            active_tab: app.engine.active_tab,
            scene_revision: 0,
        },
    };
    if !outcome.ok {
        app.agent.ai_modeling.messages.push(AiChatMessage {
            is_user: false,
            summary: format!("加载参考模型失败：{}", outcome.message),
            executed_steps: Vec::new(),
            review_items: vec!["请确认文件存在且为有效的 .pvdoc / .ghpv 工程文件".to_string()],
        });
        return;
    }

    let mut steps = vec![format!("已打开参考模型标签页：{}", outcome.message)];
    let mut review = Vec::new();
    if let Some(tab) = app.engine.current() {
        match pv_model::spec::extract_spec(&tab.doc, None) {
            Ok(spec) => {
                steps.push(format!(
                    "已反提基准规格：{:?} | Di={:.0}mm × L={:.0}mm × δ={:.1}mm | 主材 {} | 管口 {} 个",
                    spec.kind,
                    spec.shell.di_mm.value,
                    spec.shell.straight_length_mm.value,
                    spec.shell.thickness_mm.value,
                    spec.shell.material.value,
                    spec.nozzles.len()
                ));
                review.push(
                    "可直接输入差量修改指令（如：把筒体壁厚改为 18；N1 方位角改为 90）".to_string(),
                );
            }
            Err(e) => {
                review.push(format!(
                    "该设备暂不支持完整规格反提（{e:?}），仍可直接执行局部修改指令"
                ));
            }
        }
    }
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: false,
        summary: "已导入参考设备，可基于当前模型执行增量改型。".to_string(),
        executed_steps: steps,
        review_items: review,
    });
}

/// 2. JSON 文件：自动识别 `DesignSpec` 规格书（构建+自检）或 SW6 强度校核互导文件
fn ingest_json_file(app: &mut PvStudioApp, path: &str) {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            push_read_error(app, "JSON 文件", &e.to_string());
            return;
        }
    };
    if let Ok(specs) = serde_json::from_str::<Vec<pv_model::spec::DesignSpec>>(&raw)
        && specs.len() >= 2
    {
        let entries: Vec<pv_ai::planner::batch_build::BatchSpecEntry> = specs
            .into_iter()
            .enumerate()
            .map(|(i, spec)| pv_ai::planner::batch_build::BatchSpecEntry {
                source_label: format!("JSON#{}", i + 1),
                spec,
            })
            .collect();
        run_batch_build_and_report(app, &entries, "DesignSpec JSON 批量清单");
        return;
    }
    if let Ok(spec) = pv_model::spec::parse_spec_json(&raw) {
        run_spec_build_and_report(app, &spec, "DesignSpec JSON");
        return;
    }
    let outcome = match app.try_dispatch_core_command(EngineCommand::CrossCheckSw6 {
        sw6_json_path: path.to_string(),
    }) {
        Ok(outcome) => outcome,
        Err(err) => pv_engine::CommandOutcome {
            ok: false,
            message: err.to_string(),
            active_tab: app.engine.active_tab,
            scene_revision: 0,
        },
    };
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: false,
        summary: if outcome.ok {
            "已按 SW6 强度校核文件完成双向核对。".to_string()
        } else {
            format!(
                "JSON 未匹配 DesignSpec，尝试 SW6 核对返回：{}",
                outcome.message
            )
        },
        executed_steps: vec![outcome.message],
        review_items: vec![
            "如需从零构建整机，请传入符合 export_designspec_schema 的 DesignSpec JSON".to_string(),
        ],
    });
}

/// 3. CSV / TSV：自动区分「两区设计数据表（键=值 + 管口表）」与「纯管口条件表」
fn ingest_csv_or_spec_csv(app: &mut PvStudioApp, path: &str) {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            push_read_error(app, "CSV/TSV 条件表", &e.to_string());
            return;
        }
    };

    let list_entries =
        pv_ai::planner::batch_build::parse_equipment_list_csv(&raw, "设备一览表 CSV");
    if list_entries.len() >= 2 {
        run_batch_build_and_report(app, &list_entries, "设备一览表 CSV");
        return;
    }
    if list_entries.len() == 1 {
        run_spec_build_and_report(app, &list_entries[0].spec, "设备一览表 CSV (单台)");
        return;
    }

    if is_two_section_design_csv(&raw) {
        let input = PlannerInput {
            nl: None,
            csv: Some(raw),
            templates: Vec::new(),
        };
        match TemplatePlanner.plan(&input) {
            Ok(spec) => {
                run_spec_build_and_report(app, &spec, "两区设计数据表 CSV");
                return;
            }
            Err(e) => {
                app.agent.ai_modeling.messages.push(AiChatMessage {
                    is_user: false,
                    summary: format!("两区设计数据表解析失败：{e:?}"),
                    executed_steps: Vec::new(),
                    review_items: vec!["请确认头部区包含「型式=卧式/立式/塔器/固定管板/U形管」与「内径=」「长度=」等键值".to_string()],
                });
                return;
            }
        }
    }

    let default_mat =
        crate::dialog_helpers::primary_shell_material(app).unwrap_or_else(|| "Q345R".to_string());
    let default_proj = app.suggested_diameter_mm() * 0.5
        + pv_engine::recommend_nozzle_projection_mm(100.0, 1.6, 0.0);
    let specs = pv_engine::parse_nozzle_csv_text(&raw, &default_mat, default_proj);
    if specs.is_empty() {
        app.agent.ai_modeling.messages.push(AiChatMessage {
            is_user: false,
            summary: "未从文件中解析出有效管口行。".to_string(),
            executed_steps: Vec::new(),
            review_items: vec![
                "请至少提供「位号, DN」两列（或提供含「型式=」「内径=」的两区设计数据表）"
                    .to_string(),
            ],
        });
        return;
    }
    let count = specs.len();
    let Some(pid) = crate::dialogs::resolve_target_main_id(app) else {
        app.agent.ai_modeling.messages.push(AiChatMessage {
            is_user: false,
            summary: "当前文档无主构件，请先建立筒体或封头后再导入纯管口表。".to_string(),
            executed_steps: Vec::new(),
            review_items: Vec::new(),
        });
        return;
    };
    app.dispatch_core_command(EngineCommand::BatchAttachNozzles {
        parent_main_id: pid,
        nozzles: specs,
    });
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: false,
        summary: format!("已从条件表批量挂载 {count} 个管口至当前主壳体。"),
        executed_steps: vec![format!(
            "BatchAttachNozzles × {count}（支持 Ctrl+Z 整批撤销）"
        )],
        review_items: vec!["建议执行「全机门禁自检」核对管口与环焊缝/盘管净距".to_string()],
    });
}

/// 4. 2D DXF 工程图纸：纯 Rust 提取 `TEXT` / `MTEXT` 实体，综合解析设备条件与管口
fn ingest_dxf_text_file(app: &mut PvStudioApp, path: &str) {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            push_read_error(app, "DXF 图纸", &e.to_string());
            return;
        }
    };
    let texts = extract_dxf_text_entities(&raw);
    if texts.is_empty() {
        app.agent.ai_modeling.messages.push(AiChatMessage {
            is_user: false,
            summary: "未从 DXF 文件中提取到有效 TEXT/MTEXT 文本实体。".to_string(),
            executed_steps: Vec::new(),
            review_items: vec![
                "请确认文件为 ASCII 编码 DXF 且包含设计特性表/管口表文字".to_string(),
            ],
        });
        return;
    }
    let merged = texts.join("，");
    let input = PlannerInput {
        nl: Some(merged),
        csv: None,
        templates: Vec::new(),
    };
    match TemplatePlanner.plan(&input) {
        Ok(spec) => {
            run_spec_build_and_report(
                app,
                &spec,
                &format!("DXF 图纸文字提取（{} 条实体）", texts.len()),
            );
        }
        Err(_) => {
            let preview: Vec<String> = texts.into_iter().take(8).collect();
            app.agent.ai_modeling.messages.push(AiChatMessage {
                is_user: false,
                summary: "已提取 DXF 文字片段，但未识别出完整设备型式，请补充说明后建模。"
                    .to_string(),
                executed_steps: vec![format!("提取文本示例：{}", preview.join(" | "))],
                review_items: vec![
                    "请在对话框指明设备型式（如：立式容器 / 卧式储罐 / 固定管板换热器）与主尺寸"
                        .to_string(),
                ],
            });
        }
    }
}

/// 4b. Word / PDF / 图片 OCR 文本提取统一规划与管口回退闭环
fn ingest_docx_condition_file(app: &mut PvStudioApp, path: &str) {
    let text = match pv_engine::extract_docx_plain_text(Path::new(path)) {
        Ok(s) => s,
        Err(e) => {
            push_read_error(app, "Word 条件书 (.docx)", &e.to_string());
            return;
        }
    };
    ingest_extracted_text_document(
        app,
        path,
        &text,
        "Word 工艺条件书 (.docx)",
        "请确认文档内为可编辑文本/表格（纯图片扫描件请转为 PDF 或截图后直接导入 OCR）",
    );
}

fn ingest_extracted_text_document(
    app: &mut PvStudioApp,
    path: &str,
    text: &str,
    format_label: &str,
    empty_hint: &str,
) {
    if text.trim().is_empty() {
        app.agent.ai_modeling.messages.push(AiChatMessage {
            is_user: false,
            summary: format!("未从「{format_label}」中提取到有效文字内容。"),
            executed_steps: Vec::new(),
            review_items: vec![empty_hint.to_string()],
        });
        return;
    }

    let list_entries = pv_ai::planner::batch_build::parse_equipment_list_csv(text, format_label);
    if list_entries.len() >= 2 {
        run_batch_build_and_report(app, &list_entries, format_label);
        return;
    }

    let input = PlannerInput {
        nl: Some(text.to_string()),
        csv: None,
        templates: Vec::new(),
    };
    match TemplatePlanner.plan(&input) {
        Ok(spec) => run_spec_build_and_report(app, &spec, format_label),
        Err(e) => {
            if try_attach_nozzles_from_text(app, text, format_label) {
                return;
            }
            let preview: Vec<String> = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .take(16)
                .map(|l| format!("识别文本：{l}"))
                .collect();
            let _ = append_ai_failure_log("doc_plan_failed", path, &format!("{e:?}"));
            app.agent.ai_modeling.messages.push(AiChatMessage {
                is_user: false,
                summary: format!(
                    "已识别「{format_label}」文字内容，但未能自动匹配完整设备型式（可复制下方识别文本追问 AI 建模）。"
                ),
                executed_steps: preview,
                review_items: vec![
                    "请在对话框补充设备型式（如：立式容器 / 卧式储罐 / 固定管板换热器）与内径/直段长".to_string(),
                ],
            });
        }
    }
}

fn try_attach_nozzles_from_text(app: &mut PvStudioApp, text: &str, source_label: &str) -> bool {
    let default_mat =
        crate::dialog_helpers::primary_shell_material(app).unwrap_or_else(|| "Q345R".to_string());
    let default_proj = app.suggested_diameter_mm() * 0.5
        + pv_engine::recommend_nozzle_projection_mm(100.0, 1.6, 0.0);
    let specs = pv_engine::parse_nozzle_csv_text(text, &default_mat, default_proj);
    if specs.is_empty() {
        return false;
    }
    let count = specs.len();
    let Some(pid) = crate::dialogs::resolve_target_main_id(app) else {
        app.agent.ai_modeling.messages.push(AiChatMessage {
            is_user: false,
            summary: format!("已从「{source_label}」解析出 {count} 个管口，但当前文档尚无主构件。"),
            executed_steps: Vec::new(),
            review_items: vec!["请先建立筒体或封头后再导入纯管口表".to_string()],
        });
        return true;
    };
    app.dispatch_core_command(EngineCommand::BatchAttachNozzles {
        parent_main_id: pid,
        nozzles: specs,
    });
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: false,
        summary: format!("已从「{source_label}」批量挂载 {count} 个管口至当前主壳体。"),
        executed_steps: vec![format!(
            "BatchAttachNozzles × {count}（支持 Ctrl+Z 整批撤销）"
        )],
        review_items: vec!["建议执行「全机门禁自检」核对管口与环焊缝/盘管净距".to_string()],
    });
    true
}

/// 4c. Excel 工艺条件表与管口表（`.xlsx` / `.xls` 共用链路）
fn ingest_excel_condition_file(app: &mut PvStudioApp, path: &str, is_legacy_xls: bool) {
    let (ext_label, sheets) = if is_legacy_xls {
        match pv_engine::extract_xls_sheets(Path::new(path)) {
            Ok(s) => ("Excel 条件表 (.xls)", s),
            Err(e) => {
                push_read_error(app, "Excel 条件表 (.xls)", &e.to_string());
                return;
            }
        }
    } else {
        match pv_engine::extract_xlsx_sheets(Path::new(path)) {
            Ok(s) => ("Excel 条件表 (.xlsx)", s),
            Err(e) => {
                push_read_error(app, "Excel 条件表 (.xlsx)", &e.to_string());
                return;
            }
        }
    };

    if let Ok(batch_entries) =
        pv_ai::planner::batch_build::parse_sheets_batch_specs(&sheets, ext_label)
        && batch_entries.len() >= 2
    {
        run_batch_build_and_report(app, &batch_entries, ext_label);
        return;
    }

    let flat_text = pv_engine::format_xlsx_sheets_as_text(&sheets);
    if flat_text.trim().is_empty() {
        app.agent.ai_modeling.messages.push(AiChatMessage {
            is_user: false,
            summary: format!("未从「{ext_label}」工作表中提取到有效单元格文本。"),
            executed_steps: Vec::new(),
            review_items: vec!["请确认工作表中包含非空工艺参数或管口表数据".to_string()],
        });
        return;
    }

    let sheet_cnt = sheets.len();
    let input = PlannerInput {
        nl: Some(flat_text.clone()),
        csv: None,
        templates: Vec::new(),
    };
    match TemplatePlanner.plan(&input) {
        Ok(spec) => {
            run_spec_build_and_report(app, &spec, &format!("{ext_label} ({sheet_cnt} 个工作表)"))
        }
        Err(e) => {
            if try_attach_nozzles_from_text(app, &flat_text, ext_label) {
                return;
            }
            let preview: Vec<&str> = flat_text.lines().take(6).collect();
            let _ = append_ai_failure_log("excel_plan_failed", path, &format!("{e:?}"));
            app.agent.ai_modeling.messages.push(AiChatMessage {
                is_user: false,
                summary: format!(
                    "已提取 {ext_label} ({sheet_cnt} 个工作表) 文本，但未识别出完整设备规格或管口表：{e:?}"
                ),
                executed_steps: vec![format!("提取片段：{}", preview.join(" | "))],
                review_items: vec![
                    "请在对话框补充设备型式与内径/直段长，或确认管口表包含「位号、DN」列".to_string(),
                ],
            });
        }
    }
}

/// 5. TXT / MD 工艺条件文本：尝试整机规划建模，否则提示具体缺项
fn ingest_text_condition_file(app: &mut PvStudioApp, path: &str) {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            push_read_error(app, "工艺条件文本", &e.to_string());
            return;
        }
    };
    let input = PlannerInput {
        nl: Some(raw),
        csv: None,
        templates: Vec::new(),
    };
    match TemplatePlanner.plan(&input) {
        Ok(spec) => run_spec_build_and_report(app, &spec, "工艺条件文本"),
        Err(e) => {
            app.agent.ai_modeling.messages.push(AiChatMessage {
                is_user: false,
                summary: format!("未从文本中解析出完整设备规格：{e:?}"),
                executed_steps: Vec::new(),
                review_items: vec![
                    "请在文本中至少指明设备型式（立式/卧式/塔器/换热器）与内径、直段长".to_string(),
                ],
            });
        }
    }
}

/// 经 `build_from_spec` 构建新标签页并把自检结果与 `open_questions` 反馈至 AI 聊天栏
fn run_spec_build_and_report(
    app: &mut PvStudioApp,
    spec: &pv_model::spec::DesignSpec,
    source_label: &str,
) {
    match pv_engine::selfcheck::build_from_spec(&mut app.engine, spec) {
        Ok(report) => {
            let mut steps = vec![
                format!(
                    "来源：{source_label} → 已新建设备标签页 #{}",
                    report.tab_index + 1
                ),
                format!(
                    "自检收敛：{} | 差异 {} 项 | DRC 提示 {} 项 | 不变量失败 {} 项",
                    if report.converged {
                        "通过"
                    } else {
                        "待修正"
                    },
                    report.diffs.len(),
                    report.drc.len(),
                    report.invariant_failures.len()
                ),
            ];
            for d in report.diffs.iter().take(4) {
                steps.push(format!(
                    "差异 {}：期望 {} / 实际 {}",
                    d.field_path, d.expected, d.actual
                ));
            }
            let mut review = spec.open_questions.clone();
            for drc in report.drc_summaries().into_iter().take(5) {
                review.push(format!("DRC：{drc}"));
            }
            if !report.converged || !report.invariant_failures.is_empty() {
                let detail = format!(
                    "converged={} diffs={} drc={} inv_fail={}",
                    report.converged,
                    report.diffs.len(),
                    report.drc.len(),
                    report.invariant_failures.len()
                );
                let _ = append_ai_failure_log("selfcheck_unconverged", source_label, &detail);
            }
            app.agent.ai_modeling.messages.push(AiChatMessage {
                is_user: false,
                summary: format!("已根据「{source_label}」完成三维建模与自检。"),
                executed_steps: steps,
                review_items: review,
            });
        }
        Err(e) => {
            let err_str = format!("{e:?}");
            let _ = append_ai_failure_log("build_from_spec_failed", source_label, &err_str);
            let mut review = spec.open_questions.clone();
            review.push(format!("构建拦截原因：{err_str}"));
            app.agent.ai_modeling.messages.push(AiChatMessage {
                is_user: false,
                summary: format!("已解析「{source_label}」为 DesignSpec，但构建前校验未通过。"),
                executed_steps: vec![format!(
                    "提取摘要：{:?} | Di={:.0}mm × L={:.0}mm × δ={:.1}mm",
                    spec.kind,
                    spec.shell.di_mm.value,
                    spec.shell.straight_length_mm.value,
                    spec.shell.thickness_mm.value
                )],
                review_items: review,
            });
        }
    }
}

/// 执行多台设备批量建机并输出汇总卡片与 `batch_summary.csv`
pub(crate) fn run_batch_build_and_report(
    app: &mut PvStudioApp,
    entries: &[pv_ai::planner::batch_build::BatchSpecEntry],
    source_label: &str,
) {
    let report = pv_ai::planner::batch_build::run_batch_build(&mut app.engine, entries);
    let summary_csv_path = app.export_file_path("batch_summary.csv");
    app.request_export_text_file(
        "批量建机汇总台账 (CSV)",
        summary_csv_path.clone(),
        report.to_csv(),
    );
    let mut steps = Vec::new();
    for item in report.items.iter().take(12) {
        if item.ok {
            steps.push(format!(
                "✓ {} ({}) | 净重 {:.0}kg | {} | {}",
                item.equipment_tag,
                item.kind_label,
                item.dry_weight_kg,
                item.tsg21_category,
                if item.converged {
                    "自检通过"
                } else {
                    "待复核"
                }
            ));
        } else {
            steps.push(format!(
                "✗ {} ({})：{}",
                item.equipment_tag, item.source_label, item.message
            ));
        }
    }
    if report.items.len() > 12 {
        steps.push(format!("… 其余 {} 台详见汇总台账", report.items.len() - 12));
    }
    steps.push(format!("批量建机汇总台账待确认导出：{summary_csv_path}"));
    let mut review = Vec::new();
    if report.failed > 0 {
        review.push(format!(
            "有 {} 台设备未通过前置校验，请检查对应行的内径/直段长/型式",
            report.failed
        ));
    }
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: false,
        summary: format!(
            "批量建模完成（{source_label}）：共 {} 台，成功 {} 台，失败 {} 台。",
            report.total, report.succeeded, report.failed
        ),
        executed_steps: steps,
        review_items: review,
    });
    app.engine.status_message = format!(
        "批量建模完成：成功 {}/{} 台（已导出汇总表至 {summary_csv_path}）",
        report.succeeded, report.total
    );
}

/// 批量摄入多个条件文件（如拖入条件文件夹时自动汇总建机）
pub(crate) fn ingest_batch_files_into_ai_chat(app: &mut PvStudioApp, paths: &[String]) {
    if paths.len() == 1 {
        ingest_file_into_ai_chat(app, &paths[0]);
        return;
    }
    let mut all_entries = Vec::new();
    let mut parse_errors = Vec::new();
    for p in paths.iter().take(24) {
        match pv_ai::planner::batch_build::load_batch_specs_from_path(Path::new(p)) {
            Ok(mut entries) if !entries.is_empty() => all_entries.append(&mut entries),
            Ok(_) => parse_errors.push(format!("{p}：未提取到有效设备规格")),
            Err(e) => parse_errors.push(format!("{p}：{e}")),
        }
    }
    if !all_entries.is_empty() {
        run_batch_build_and_report(
            app,
            &all_entries,
            &format!("多文件批量导入（{} 份条件文件）", paths.len()),
        );
    }
    if !parse_errors.is_empty() {
        app.agent.ai_modeling.messages.push(AiChatMessage {
            is_user: false,
            summary: format!("另有 {} 份条件文件未能自动规划：", parse_errors.len()),
            executed_steps: Vec::new(),
            review_items: parse_errors.into_iter().take(6).collect(),
        });
    }
}

/// 判断路径扩展名是否属于 AI 工艺条件文件（支持直接拖入主窗口触发 AI 建模摄入）
#[must_use]
pub(crate) fn is_ai_condition_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "xlsx" | "xls" | "docx" | "doc" | "pdf" | "csv" | "tsv" | "json" | "dxf" | "txt" | "md"
    ) || pv_engine::is_supported_image_ext(&ext)
}

/// 追加脱敏 AI 建模失败/偏差轨迹至 AppPaths 标准日志目录 `ai_failures.jsonl`
/// （供后续复盘与转正 `ai-bench`；不再写 cwd 相对 `output/`，打包 .app 下 cwd=`/` 会静默失败）
pub(crate) fn append_ai_failure_log(
    category: &str,
    source: &str,
    detail: &str,
) -> Result<String, String> {
    use std::io::Write as _;
    let dir = pv_storage::app_paths::AppPaths::resolve().log_dir;
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建日志目录失败：{e}"))?;
    let log_path = dir.join("ai_failures.jsonl");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = serde_json::json!({
        "ts": ts,
        "category": category,
        "source": source,
        "detail": detail,
    })
    .to_string();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| format!("打开 ai_failures.jsonl 失败：{e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("写入 ai_failures.jsonl 失败：{e}"))?;
    Ok(log_path.display().to_string())
}

fn push_read_error(app: &mut PvStudioApp, kind_label: &str, err: &str) {
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: false,
        summary: format!("读取{kind_label}失败：{err}"),
        executed_steps: Vec::new(),
        review_items: vec!["请确认文件路径存在、具备读权限且为 UTF-8 文本格式".to_string()],
    });
}

/// 判断 CSV 是否为「两区设计数据表」（头部含 `键=值` 声明）
pub(crate) fn is_two_section_design_csv(raw: &str) -> bool {
    raw.lines().take(24).any(|line| {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            return false;
        }
        let Some((k, _)) = l.split_once('=') else {
            return false;
        };
        let key = k.trim().to_ascii_lowercase();
        matches!(
            key.as_str(),
            "型式" | "kind" | "type" | "内径" | "di" | "位号" | "tag" | "设计压力" | "压力"
        )
    })
}

/// 纯 Rust ASCII DXF 文本提取器：抓取 `TEXT` (code 1) 与 `MTEXT` (code 1/3) 并清理格式控制码
pub(crate) fn extract_dxf_text_entities(raw: &str) -> Vec<String> {
    let lines: Vec<&str> = raw.lines().collect();
    let mut out = Vec::new();
    let mut in_text_entity = false;
    let mut current_buf = String::new();
    let mut i = 0usize;

    while i + 1 < lines.len() {
        let code = lines[i].trim();
        let val = lines[i + 1].trim();
        i += 2;

        if code == "0" {
            if in_text_entity && !current_buf.is_empty() {
                let cleaned = clean_dxf_mtext(&current_buf);
                if !cleaned.is_empty() {
                    out.push(cleaned);
                }
                current_buf.clear();
            }
            in_text_entity = matches!(val, "TEXT" | "MTEXT" | "ATTRIB");
        } else if in_text_entity && (code == "1" || code == "3") {
            current_buf.push_str(val);
        }
    }
    if in_text_entity && !current_buf.is_empty() {
        let cleaned = clean_dxf_mtext(&current_buf);
        if !cleaned.is_empty() {
            out.push(cleaned);
        }
    }
    out
}

/// 清理 DXF MTEXT 常见格式标记（如 `\P` 换行、`{\fSimSun;...}` 字体前缀、`%%c` 直径符）
fn clean_dxf_mtext(raw: &str) -> String {
    let s = raw
        .replace("\\P", " ")
        .replace("%%c", "Φ")
        .replace("%%C", "Φ")
        .replace("%%d", "°")
        .replace("%%D", "°");
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut idx = 0usize;
    while idx < chars.len() {
        if chars[idx] == '\\' && idx + 1 < chars.len() {
            let next = chars[idx + 1];
            if matches!(next, 'f' | 'F' | 'H' | 'W' | 'C' | 'Q' | 'T' | 'A' | 'p') {
                // 跳过至分号结束的 MTEXT 格式段
                idx += 2;
                while idx < chars.len() && chars[idx] != ';' {
                    idx += 1;
                }
                if idx < chars.len() {
                    idx += 1;
                }
                continue;
            }
        }
        if !matches!(chars[idx], '{' | '}') {
            out.push(chars[idx]);
        }
        idx += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_two_section_design_csv_vs_plain_nozzle_csv() {
        let two_sec = "# 设计数据表\n型式=卧式储罐\n内径=1600\n长度=4000\nN1,150,950,8,500,0\n";
        let plain = "位号,DN,外伸H,壁厚,轴向距,方位角\nN1,150,950,8,500,0\n";
        assert!(is_two_section_design_csv(two_sec));
        assert!(!is_two_section_design_csv(plain));
    }

    #[test]
    fn extracts_and_cleans_dxf_text_and_mtext_entities() {
        let dxf = "\
0
SECTION
2
ENTITIES
0
TEXT
8
TEXT_LAYER
1
设计压力 1.6 MPa
0
MTEXT
8
NOTE
3
{\\fSimSun;卧式容器 %%c1600\\P
1
直段长 4000 壁厚 14 Q345R}
0
LINE
10
0.0
0
ENDSEC
0
EOF
";
        let texts = extract_dxf_text_entities(dxf);
        assert_eq!(texts.len(), 2);
        assert_eq!(texts[0], "设计压力 1.6 MPa");
        assert_eq!(texts[1], "卧式容器 Φ1600 直段长 4000 壁厚 14 Q345R");
    }

    #[test]
    fn recognizes_pdf_images_and_legacy_office_condition_files() {
        for ext in [
            "pdf", "png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "xls", "doc", "xlsx", "docx",
        ] {
            assert!(
                is_ai_condition_file(Path::new(&format!("spec.{ext}"))),
                "应识别 .{ext} 为可导入工程文件"
            );
        }
        assert!(!is_ai_condition_file(Path::new("model.stl")));
    }
}
