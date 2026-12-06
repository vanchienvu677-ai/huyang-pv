//! PVStudio 工业流水线 CLI 与 MCP Server 入口（纯无头，零 GUI/GPU 依赖）

pub mod ai_bench;
mod perf_bench;

use std::path::PathBuf;

use pv_cli::mcp;

use pv_engine::{
    DwgExportOptions, DwgVersion, DxfExportOptions, DxfTextEncoding, EngineCommand, ExportCommand,
    FeaExportOptions, PdmsExportOptions, PvEngine, StepExportMode, StepExportOptions,
};
use pv_storage::is_ghpv_file;
use pv_viewport::save_headless_png;
use std::env;
use std::path::Path;
use std::process::ExitCode;

/// `inspect` 默认输出的导入告警明细条数（`--warnings <n>` 可调）
const INSPECT_WARNING_SAMPLE_DEFAULT: usize = 20;

fn print_usage() {
    println!("PVStudio CLI & MCP Server v{}", env!("CARGO_PKG_VERSION"));
    println!("用法:");
    println!("  pv-cli --version | -v       显示软件版本并退出");
    println!(
        "  pv-cli inspect [--preset 3e128|e205|aes|y101|v1101|tank|sphere|silo|wound | --file <a.pvdoc> | <path>] [--warnings <n>]"
    );
    println!("  pv-cli quote [--preset ...] [--profile <pricing.json>]");
    println!("  pv-cli capp [--out <capp.md>] [--preset ...]");
    println!(
        "  pv-cli export-step --out <out.stp> [--mode piping|instanced|expanded] [--preset ...]"
    );
    println!("  pv-cli export-dxf --out <out.dxf> [--preset ...]");
    println!("  pv-cli export-dwg --out <out.dwg> [--preset ...]");
    println!("  pv-cli export-part-drawings --out-dir <dir> [--no-dwg] [--preset ...]");
    println!("  pv-cli export-fea --out <out.inp> [--preset ...]");
    println!("  pv-cli export-pdms --out <out.mac> [--preset ...]");
    println!("  pv-cli screenshot --out <out.png> [--width 800] [--height 600] [--preset ...]");
    println!(
        "  pv-cli batch-build --input <list.xlsx|list.csv|dir> --out-dir <dir> [--export-dxf] [--export-dwg] [--export-step]"
    );
    println!("  pv-cli ai-failures [--file output/ai_failures.jsonl] [--out <summary.json>]");
    println!(
        "  pv-cli ai-bench run [--dir ai-bench/cases] [--mode template|spec-dir] [--out <result.json>]"
    );
    println!("  pv-cli ai-bench promote --correction <id>");
    println!("  pv-cli perf-bench [--samples <n>] [--warmup <n>] [--out <result.json>]");
    println!(
        "  pv-cli mcp [--connect <127.0.0.1:27888> | --headless] [--permission read_only|canvas_reversible|full_access] [--preset ...]   启动 JSON-RPC 2.0 stdio MCP Server"
    );
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let pos = args.iter().position(|a| a == flag)?;
    args.get(pos + 1).map(String::as_str)
}

/// 取子命令后的裸路径参数：跳过 `--flag value` 型参数及其取值，以及无值开关
fn bare_path_arg<'a>(args: &'a [String], from: usize, value_flags: &[&str]) -> Option<&'a str> {
    let mut i = from;
    while i < args.len() {
        let a = args[i].as_str();
        if value_flags.contains(&a) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        return Some(a);
    }
    None
}

fn load_engine_from_args(args: &[String]) -> Result<PvEngine, String> {
    load_engine_from_args_with_file(args, None)
}

/// `file_override`（如裸路径）优先于 `--file`；两者皆无时按 `--preset` 打开预设
fn load_engine_from_args_with_file(
    args: &[String],
    file_override: Option<&str>,
) -> Result<PvEngine, String> {
    let mut engine = PvEngine::new();
    if let Some(file) = file_override.or_else(|| flag_value(args, "--file")) {
        engine
            .try_dispatch_export(ExportCommand::LoadDocument {
                path: file.to_string(),
            })
            .map_err(|err| err.to_string())?;
    } else if let Some(preset) = flag_value(args, "--preset") {
        let _ = engine.try_dispatch(EngineCommand::OpenPreset {
            key: preset.to_string(),
        });
    }
    Ok(engine)
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return Ok(());
    };

    match cmd {
        "perf-bench" => perf_bench::run_cli(&args[1..]),
        "__perf-load-doc" => perf_bench::load_worker(args.get(1).map(String::as_str)),
        "batch-build" => run_batch_build_cli(&args[1..]),
        "ai-failures" => run_ai_failures_cli(&args[1..]),
        "ai-bench" => run_ai_bench(&args[1..]),
        "version" | "-v" | "--version" => {
            println!("{}", format_cli_version(option_env!("PVSTUDIO_BUILD_ID")));
            Ok(())
        }
        "help" | "-h" | "--help" => {
            print_usage();
            Ok(())
        }
        "mcp" => {
            let permission = match flag_value(args, "--permission") {
                Some(raw) => pv_ext::mcp::parse_permission_level(&serde_json::Value::String(
                    raw.to_string(),
                ))?,
                None => pv_ext::mcp::McpPermissionLevel::FullAccess,
            };
            let mut engine = load_engine_from_args(args)?;
            let headless = args.iter().any(|a| a == "--headless");
            let bridge_addr = if headless {
                None
            } else {
                Some(flag_value(args, "--connect").unwrap_or(mcp::DEFAULT_DESKTOP_CONTROL_ADDR))
            };
            mcp::run_stdio_mcp_with_options(&mut engine, bridge_addr, permission)
        }
        "inspect" => {
            // R5：兼容裸路径参数（`--file` 优先；`--preset/--file/--warnings` 的取值不计为路径）
            let file_arg = flag_value(args, "--file")
                .or_else(|| bare_path_arg(args, 1, &["--preset", "--file", "--warnings"]));
            let engine = load_engine_from_args_with_file(args, file_arg)?;
            let tab = engine.current().ok_or("当前无激活文档")?;
            let mut summary = serde_json::json!({
                "title": tab.doc.title,
                "equipment_tag": tab.doc.meta.equipment_tag,
                "equipment_name": tab.doc.meta.equipment_name,
                "node_count": tab.doc.total_node_count(),
                "dry_weight_kg": tab.scene.summary.dry_weight_kg,
                "operating_weight_kg": tab.scene.summary.operating_weight_kg,
                "hydro_test_weight_kg": tab.scene.summary.hydro_test_weight_kg,
                "instance_count": tab.scene.summary.instance_count,
                "tsg21_category": tab.scene.summary.tsg21_category,
                "clash_count": tab.scene.clash_alerts.len(),
            });
            // .ghpv：输出导入有损告警与统计（独立只读审计；引擎加载路径与既有字段不变）
            if let Some(file) = file_arg.filter(|f| is_ghpv_file(f)) {
                let sample_limit = flag_value(args, "--warnings")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(INSPECT_WARNING_SAMPLE_DEFAULT);
                summary["ghpv_import_audit"] = match pv_storage::load_ghpv_with_report(file) {
                    Ok((_, report)) => report.audit_json(sample_limit),
                    Err(e) => serde_json::json!({ "error": e.to_string() }),
                };
            }
            let text =
                serde_json::to_string_pretty(&summary).map_err(|e| format!("序列化失败: {e}"))?;
            println!("{text}");
            Ok(())
        }
        "quote" => {
            let mut engine = load_engine_from_args(args)?;
            let profile_override = if let Some(p) = flag_value(args, "--profile") {
                let raw = std::fs::read_to_string(p)
                    .map_err(|e| format!("读取单价配置表失败 {p}: {e}"))?;
                let parsed: pv_fab_quote::PricingProfile = serde_json::from_str(&raw)
                    .map_err(|e| format!("解析单价配置表 JSON 失败: {e}"))?;
                Some(parsed)
            } else {
                None
            };
            let _ = engine.try_dispatch(EngineCommand::ComputeQuote { profile_override });
            let tab = engine.current().ok_or("当前无激活文档")?;
            let report = tab
                .quote_cache
                .as_ref()
                .ok_or_else(|| engine.status_message.clone())?;
            let text = serde_json::to_string_pretty(report.as_ref())
                .map_err(|e| format!("序列化报价报告失败: {e}"))?;
            println!("{text}");
            Ok(())
        }
        "export-step" => {
            let out = flag_value(args, "--out").ok_or("缺少 --out <path.stp>")?;
            let mode = match flag_value(args, "--mode") {
                Some("piping") => StepExportMode::PipingSimplified,
                Some("expanded") => StepExportMode::FullExpanded,
                _ => StepExportMode::AssemblyInstanced,
            };
            let mut engine = load_engine_from_args(args)?;
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportStep {
                    path: out.to_string(),
                    options: StepExportOptions {
                        mode,
                        ..Default::default()
                    },
                })
                .map_err(|e| e.to_string())?;
            println!("{}", outcome.message);
            Ok(())
        }
        "export-dxf" => {
            let out = flag_value(args, "--out").ok_or("缺少 --out <path.dxf>")?;
            let mut engine = load_engine_from_args(args)?;
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportDxf {
                    path: out.to_string(),
                    options: DxfExportOptions::default(),
                })
                .map_err(|e| e.to_string())?;
            println!("{}", outcome.message);
            Ok(())
        }
        "export-dwg" => {
            let out = flag_value(args, "--out").ok_or("缺少 --out <path.dwg>")?;
            let mut engine = load_engine_from_args(args)?;
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportDwg {
                    path: out.to_string(),
                    options: DwgExportOptions::default(),
                })
                .map_err(|e| e.to_string())?;
            println!("{}", outcome.message);
            Ok(())
        }
        "export-part-drawings" => {
            let out_dir = flag_value(args, "--out-dir").ok_or("缺少 --out-dir <dir>")?;
            let also_export_dwg = !args.iter().any(|a| a == "--no-dwg");
            let mut engine = load_engine_from_args(args)?;
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportPartDrawings {
                    output_dir: out_dir.to_string(),
                    encoding: DxfTextEncoding::AutoCadUnicode,
                    also_export_dwg,
                    dwg_version: DwgVersion::R2018,
                    selected_part_nos: None,
                })
                .map_err(|e| e.to_string())?;
            println!("{}", outcome.message);
            Ok(())
        }
        "export-fea" => {
            let out = flag_value(args, "--out").ok_or("缺少 --out <path.inp>")?;
            let mut engine = load_engine_from_args(args)?;
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportFeaInp {
                    path: out.to_string(),
                    options: FeaExportOptions::default(),
                })
                .map_err(|e| e.to_string())?;
            println!("{}", outcome.message);
            Ok(())
        }
        "export-pdms" => {
            let out = flag_value(args, "--out").ok_or("缺少 --out <path.mac>")?;
            let mut engine = load_engine_from_args(args)?;
            let outcome = engine
                .try_dispatch_export(ExportCommand::ExportPdmsMacro {
                    path: out.to_string(),
                    options: PdmsExportOptions::default(),
                })
                .map_err(|e| e.to_string())?;
            println!("{}", outcome.message);
            Ok(())
        }
        "capp" => {
            let out = flag_value(args, "--out").map(str::to_string);
            let mut engine = load_engine_from_args(args)?;
            let outcome = engine
                .try_dispatch_export(ExportCommand::GenerateCappCard {
                    output_md_path: out,
                })
                .map_err(|e| e.to_string())?;
            println!("{}", outcome.message);
            Ok(())
        }
        "screenshot" => {
            let out = flag_value(args, "--out").ok_or("缺少 --out <path.png>")?;
            let w = flag_value(args, "--width")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(800);
            let h = flag_value(args, "--height")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(600);
            let engine = load_engine_from_args(args)?;
            let tab = engine.current().ok_or("当前无激活文档")?;
            save_headless_png(
                &tab.scene,
                &tab.viewport,
                tab.doc.work_mode,
                tab.selected_node,
                w,
                h,
                Path::new(out),
            )?;
            println!("已渲染无头 PNG 预览图至 {out} ({w}x{h})");
            Ok(())
        }
        other => Err(format!(
            "未知子命令: {other}（运行 `pv-cli help` 查看用法）"
        )),
    }
}

fn format_cli_version(build_id: Option<&str>) -> String {
    let version = format!("PVStudio CLI v{} (Edition 2024)", env!("CARGO_PKG_VERSION"));
    match build_id {
        Some(id) if !id.is_empty() => format!("{version} [build {id}]"),
        _ => version,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("错误: {err}");
            ExitCode::FAILURE
        }
    }
}

/// `pv-cli batch-build --input <list.xlsx|list.csv|dir> --out-dir <dir> [--export-dxf] [--export-step]`
fn run_batch_build_cli(rest: &[String]) -> Result<(), String> {
    let input = flag_value(rest, "--input")
        .or_else(|| bare_path_arg(rest, 0, &["--input", "--out-dir"]))
        .ok_or("缺少 --input <list.xlsx|list.csv|dir>")?;
    let out_dir = PathBuf::from(flag_value(rest, "--out-dir").unwrap_or("output/batch_build"));
    let export_dxf = rest.iter().any(|a| a == "--export-dxf");
    let export_dwg = rest.iter().any(|a| a == "--export-dwg");
    let export_step = rest.iter().any(|a| a == "--export-step");

    let input_path = Path::new(input);
    if !input_path.exists() {
        return Err(format!("输入路径不存在: {input}"));
    }
    let files = pv_ai::planner::batch_build::collect_batch_spec_files(input_path, 4);
    if files.is_empty() {
        return Err(format!(
            "未在 {input} 中找到支持的条件文件（.xlsx/.docx/.csv/.tsv/.json/.txt/.md）"
        ));
    }

    let mut all_entries = Vec::new();
    for f in &files {
        match pv_ai::planner::batch_build::load_batch_specs_from_path(f) {
            Ok(mut entries) => all_entries.append(&mut entries),
            Err(e) => eprintln!("警告：跳过 {}（{}）", f.display(), e),
        }
    }
    if all_entries.is_empty() {
        return Err("未能从输入中解析出任何有效设备规格".to_string());
    }

    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("创建输出目录 {} 失败: {e}", out_dir.display()))?;

    let mut engine = PvEngine::new();
    let report = pv_ai::planner::batch_build::run_batch_build(&mut engine, &all_entries);

    for item in &report.items {
        let Some(tab_idx) = item.tab_index else {
            continue;
        };
        engine.active_tab = tab_idx;
        let safe_tag: String = item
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
        let stem = if safe_tag.trim_matches('_').is_empty() {
            format!("vessel_{}", tab_idx + 1)
        } else {
            safe_tag
        };
        let pvdoc_path = out_dir.join(format!("{stem}.pvdoc"));
        engine
            .try_dispatch_export(ExportCommand::SaveDocument {
                path: pvdoc_path.to_string_lossy().into_owned(),
            })
            .map_err(|e| e.to_string())?;
        if export_dxf {
            let dxf_path = out_dir.join(format!("{stem}.dxf"));
            engine
                .try_dispatch_export(ExportCommand::ExportDxf {
                    path: dxf_path.to_string_lossy().into_owned(),
                    options: DxfExportOptions::default(),
                })
                .map_err(|e| e.to_string())?;
        }
        if export_dwg {
            let dwg_path = out_dir.join(format!("{stem}.dwg"));
            engine
                .try_dispatch_export(ExportCommand::ExportDwg {
                    path: dwg_path.to_string_lossy().into_owned(),
                    options: DwgExportOptions::default(),
                })
                .map_err(|e| e.to_string())?;
        }
        if export_step {
            let stp_path = out_dir.join(format!("{stem}.stp"));
            engine
                .try_dispatch_export(ExportCommand::ExportStep {
                    path: stp_path.to_string_lossy().into_owned(),
                    options: StepExportOptions::default(),
                })
                .map_err(|e| e.to_string())?;
        }
    }

    let csv_path = out_dir.join("batch_summary.csv");
    std::fs::write(&csv_path, report.to_csv().as_bytes())
        .map_err(|e| format!("写出汇总 CSV 失败: {e}"))?;
    let json_text =
        serde_json::to_string_pretty(&report).map_err(|e| format!("序列化批量报告失败: {e}"))?;
    let json_path = out_dir.join("batch_summary.json");
    std::fs::write(&json_path, json_text.as_bytes())
        .map_err(|e| format!("写出汇总 JSON 失败: {e}"))?;
    println!("{json_text}");
    Ok(())
}

/// `pv-cli ai-failures [--file output/ai_failures.jsonl] [--out <summary.json>]`
fn run_ai_failures_cli(rest: &[String]) -> Result<(), String> {
    let file_path = flag_value(rest, "--file")
        .or_else(|| bare_path_arg(rest, 0, &["--file", "--out"]))
        .unwrap_or("output/ai_failures.jsonl");
    let out = flag_value(rest, "--out").map(PathBuf::from);
    let p = Path::new(file_path);
    if !p.exists() {
        return Err(format!("偏差日志文件不存在: {file_path}"));
    }
    let raw =
        std::fs::read_to_string(p).map_err(|e| format!("读取偏差日志 {file_path} 失败: {e}"))?;
    let mut by_category: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut by_source: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut recent: Vec<serde_json::Value> = Vec::new();
    let mut total = 0_usize;
    let mut malformed = 0_usize;
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match serde_json::from_str::<serde_json::Value>(line) {
            Ok(v) => {
                total += 1;
                let cat = v
                    .get("category")
                    .and_then(|x| x.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                let src = v
                    .get("source")
                    .and_then(|x| x.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                *by_category.entry(cat).or_insert(0) += 1;
                *by_source.entry(src).or_insert(0) += 1;
                recent.push(v);
            }
            Err(_) => malformed += 1,
        }
    }
    let mut ranked_categories: Vec<serde_json::Value> = by_category
        .into_iter()
        .map(|(k, c)| serde_json::json!({ "category": k, "count": c }))
        .collect();
    ranked_categories.sort_by(|a, b| {
        let ca = a
            .get("count")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let cb = b
            .get("count")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        cb.cmp(&ca)
    });
    let recent_tail: Vec<serde_json::Value> = recent.into_iter().rev().take(10).collect();
    let summary = serde_json::json!({
        "file": file_path,
        "total_records": total,
        "malformed_lines": malformed,
        "by_category": ranked_categories,
        "by_source": by_source,
        "recent_samples": recent_tail,
    });
    let text =
        serde_json::to_string_pretty(&summary).map_err(|e| format!("序列化统计结果失败: {e}"))?;
    println!("{text}");
    if let Some(out_path) = out {
        std::fs::write(&out_path, text.as_bytes()).map_err(|e| format!("写出统计文件失败: {e}"))?;
    }
    Ok(())
}

/// `pv-cli ai-bench run [--dir ai-bench] [--mode template|spec-dir] [--spec-dir DIR] [--out FILE]`
fn run_ai_bench(rest: &[String]) -> Result<(), String> {
    let Some(sub) = rest.first().map(String::as_str) else {
        println!(
            "用法: pv-cli ai-bench run [--dir ai-bench] [--mode template|spec-dir] [--spec-dir DIR] [--out FILE]"
        );
        return Ok(());
    };
    if sub == "promote" {
        let cid = flag_value(rest, "--correction")
            .ok_or("promote 需要 --correction <id")?
            .parse::<u64>()
            .map_err(|e| format!("id 非法: {e}"))?;
        let root = env::current_dir().map_err(|e| e.to_string())?;
        let all =
            pv_storage::correction_store::load_corrections(&root).map_err(|e| e.to_string())?;
        let rec = all
            .iter()
            .find(|r| r.id == cid)
            .ok_or_else(|| format!("修正样本 {cid} 不存在"))?;
        let draft = pv_storage::template_store::promote_draft_json(&rec.field_path, &rec.confirmed);
        let out_dir = PathBuf::from("ai-bench");
        std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
        let out = out_dir.join(format!("pending_{cid}.json"));
        std::fs::write(&out, draft).map_err(|e| e.to_string())?;
        println!(
            "草稿已写入 {}（人工审定后改名移入 cases/ 才计分）",
            out.display()
        );
        return Ok(());
    }
    if sub != "run" {
        return Err(format!("未知子命令: {sub}（仅支持 run | promote）"));
    }
    let dir = flag_value(rest, "--dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ai-bench/cases"));
    let mode = flag_value(rest, "--mode")
        .map(str::to_string)
        .unwrap_or_else(|| "template".to_string());
    let out = flag_value(rest, "--out").map(PathBuf::from);
    let cases = ai_bench::load_cases(&dir)?;
    let bench_mode = match mode.as_str() {
        "template" => ai_bench::BenchMode::Template,
        "spec-dir" => {
            let sd = flag_value(rest, "--spec-dir")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("ai-bench/baseline"));
            ai_bench::BenchMode::SpecDir(sd)
        }
        other => return Err(format!("未知评分模式: {other}（template | spec-dir）")),
    };
    let summary = ai_bench::run_bench(&cases, &bench_mode);
    let label = match &bench_mode {
        ai_bench::BenchMode::Template => "template",
        ai_bench::BenchMode::SpecDir(_) => "spec-dir",
    };
    let js = ai_bench::summary_json(&summary, label);
    println!("{}", serde_json::to_string_pretty(&js).unwrap_or_default());
    if let Some(out_path) = out {
        std::fs::write(
            &out_path,
            serde_json::to_string_pretty(&js).unwrap_or_default(),
        )
        .map_err(|e| format!("写成绩文件失败: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cli_version_keeps_semver_and_adds_build_id_when_present() {
        let version = format_cli_version(Some("42"));
        assert!(version.starts_with("PVStudio CLI v"));
        assert!(version.ends_with("[build 42]"));
        assert!(!format_cli_version(None).contains("[build"));
    }

    #[test]
    fn bare_path_arg_skips_flag_values_and_switches() {
        let args: Vec<String> = [
            "inspect",
            "--preset",
            "v1101",
            "--warnings",
            "5",
            "--verbose",
            "/tmp/a.ghpv",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            bare_path_arg(&args, 1, &["--preset", "--file", "--warnings"]),
            Some("/tmp/a.ghpv")
        );
        let only_flag: Vec<String> = ["inspect", "--file", "/tmp/b.pvdoc"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            bare_path_arg(&only_flag, 1, &["--preset", "--file", "--warnings"]),
            None
        );
    }

    #[test]
    fn mcp_initialize_list_and_tool_calls_work_end_to_end() -> Result<(), String> {
        let mut engine = PvEngine::new();

        let init_resp = mcp::handle_mcp_request(
            &mut engine,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
        )
        .ok_or("initialize 必须返回响应")?;
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "pvstudio-mcp");

        let list_resp = mcp::handle_mcp_request(
            &mut engine,
            &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
        )
        .ok_or("tools/list 必须返回响应")?;
        let tools = list_resp["result"]["tools"]
            .as_array()
            .ok_or("tools 必须为数组")?;
        assert!(tools.len() >= 8);

        let inspect_resp = mcp::handle_mcp_request(
            &mut engine,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "inspect_tree", "arguments": {} }
            }),
        )
        .ok_or("inspect_tree 必须返回响应")?;
        assert!(inspect_resp.get("error").is_none());

        let quote_resp = mcp::handle_mcp_request(
            &mut engine,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": { "name": "compute_quote", "arguments": {} }
            }),
        )
        .ok_or("compute_quote 必须返回响应")?;
        assert!(quote_resp.get("error").is_none());
        Ok(())
    }
}
