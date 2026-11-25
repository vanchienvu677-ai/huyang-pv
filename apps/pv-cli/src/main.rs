//! PVStudio 工业流水线 CLI 与 MCP Server 入口（纯无头，零 GUI/GPU 依赖）

pub mod ai_bench;

use std::path::PathBuf;

use pv_cli::mcp;

use pv_engine::{
    DxfExportOptions, EngineCommand, FeaExportOptions, PdmsExportOptions, PvEngine,
    StepExportMode, StepExportOptions,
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
    println!("  pv-cli inspect [--preset 3e128|e205|aes|y101|v1101|tank|sphere|silo|wound | --file <a.pvdoc> | <path>] [--warnings <n>]");
    println!("  pv-cli quote [--preset ...] [--profile <pricing.json>]");
    println!("  pv-cli capp [--out <capp.md>] [--preset ...]");
    println!("  pv-cli export-step --out <out.stp> [--mode piping|instanced|expanded] [--preset ...]");
    println!("  pv-cli export-dxf --out <out.dxf> [--preset ...]");
    println!("  pv-cli export-fea --out <out.inp> [--preset ...]");
    println!("  pv-cli export-pdms --out <out.mac> [--preset ...]");
    println!("  pv-cli screenshot --out <out.png> [--width 800] [--height 600] [--preset ...]");
    println!("  pv-cli ai-bench run [--dir ai-bench/cases] [--mode template|spec-dir] [--out <result.json>]");
    println!("  pv-cli ai-bench promote --correction <id>");
    println!("  pv-cli mcp [--preset ...]   启动 JSON-RPC 2.0 stdio MCP Server");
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
        engine.dispatch(EngineCommand::LoadDocument {
            path: file.to_string(),
        });
        if engine.status_message.starts_with("加载文档失败") {
            return Err(engine.status_message);
        }
    } else if let Some(preset) = flag_value(args, "--preset") {
        engine.dispatch(EngineCommand::OpenPreset {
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
        "ai-bench" => run_ai_bench(&args[1..]),
        "version" | "-v" | "--version" => {
            println!("PVStudio CLI v{} (Edition 2024)", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "help" | "-h" | "--help" => {
            print_usage();
            Ok(())
        }
        "mcp" => {
            let mut engine = load_engine_from_args(args)?;
            mcp::run_stdio_mcp(&mut engine)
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
            let text = serde_json::to_string_pretty(&summary)
                .map_err(|e| format!("序列化失败: {e}"))?;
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
            engine.dispatch(EngineCommand::ComputeQuote { profile_override });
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
            engine.dispatch(EngineCommand::ExportStep {
                path: out.to_string(),
                options: StepExportOptions {
                    mode,
                    ..Default::default()
                },
            });
            println!("{}", engine.status_message);
            Ok(())
        }
        "export-dxf" => {
            let out = flag_value(args, "--out").ok_or("缺少 --out <path.dxf>")?;
            let mut engine = load_engine_from_args(args)?;
            engine.dispatch(EngineCommand::ExportDxf {
                path: out.to_string(),
                options: DxfExportOptions::default(),
            });
            println!("{}", engine.status_message);
            Ok(())
        }
        "export-fea" => {
            let out = flag_value(args, "--out").ok_or("缺少 --out <path.inp>")?;
            let mut engine = load_engine_from_args(args)?;
            engine.dispatch(EngineCommand::ExportFeaInp {
                path: out.to_string(),
                options: FeaExportOptions::default(),
            });
            println!("{}", engine.status_message);
            Ok(())
        }
        "export-pdms" => {
            let out = flag_value(args, "--out").ok_or("缺少 --out <path.mac>")?;
            let mut engine = load_engine_from_args(args)?;
            engine.dispatch(EngineCommand::ExportPdmsMacro {
                path: out.to_string(),
                options: PdmsExportOptions::default(),
            });
            println!("{}", engine.status_message);
            Ok(())
        }
        "capp" => {
            let out = flag_value(args, "--out").map(str::to_string);
            let mut engine = load_engine_from_args(args)?;
            engine.dispatch(EngineCommand::GenerateCappCard {
                output_md_path: out,
            });
            println!("{}", engine.status_message);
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
        other => Err(format!("未知子命令: {other}（运行 `pv-cli help` 查看用法）")),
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

/// `pv-cli ai-bench run [--dir ai-bench] [--mode template|spec-dir] [--spec-dir DIR] [--out FILE]`
fn run_ai_bench(rest: &[String]) -> Result<(), String> {
    let Some(sub) = rest.first().map(String::as_str) else {
        println!("用法: pv-cli ai-bench run [--dir ai-bench] [--mode template|spec-dir] [--spec-dir DIR] [--out FILE]");
        return Ok(());
    };
    if sub == "promote" {
        let cid = flag_value(rest, "--correction")
            .ok_or("promote 需要 --correction <id")?
            .parse::<u64>()
            .map_err(|e| format!("id 非法: {e}"))?;
        let root = env::current_dir().map_err(|e| e.to_string())?;
        let all = pv_storage::correction_store::load_corrections(&root)
            .map_err(|e| e.to_string())?;
        let rec = all.iter().find(|r| r.id == cid)
            .ok_or_else(|| format!("修正样本 {cid} 不存在"))?;
        let draft = pv_storage::template_store::promote_draft_json(&rec.field_path, &rec.confirmed);
        let out_dir = PathBuf::from("ai-bench");
        std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
        let out = out_dir.join(format!("pending_{cid}.json"));
        std::fs::write(&out, draft).map_err(|e| e.to_string())?;
        println!("草稿已写入 {}（人工审定后改名移入 cases/ 才计分）", out.display());
        return Ok(());
    }
    if sub != "run" {
        return Err(format!("未知子命令: {sub}（仅支持 run | promote）"));
    }
    let dir = flag_value(rest, "--dir").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("ai-bench/cases"));
    let mode = flag_value(rest, "--mode").map(str::to_string).unwrap_or_else(|| "template".to_string());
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
        std::fs::write(&out_path, serde_json::to_string_pretty(&js).unwrap_or_default())
            .map_err(|e| format!("写成绩文件失败: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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

