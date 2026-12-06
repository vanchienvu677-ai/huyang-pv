//! 无头、可重复的 PVStudio 性能基准入口。
//!
//! 运行方式：`cargo run --release -p pv-cli -- perf-bench --samples 10 --out <report.json>`。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pv_engine::DocumentTab;
use pv_export::{StepExportMode, StepExportOptions, export_step_ap214};
use pv_fab_quote::{PricingProfile, Quote14Engine};
use pv_kernel::heat_exchanger::{TubeBundleSpec, solve_tube_layout};
use pv_kernel::{GeometryCache, evaluate_document, evaluate_document_cached};
use pv_model::presets::{preset_3e_128_kettle_exchanger, preset_y101_spray_tower};
use pv_model::{
    Attachment, AttachmentKind, MainComponentKind, MfgStatus, NozzleFlangeSpec, PvDocument,
    TubeBundleKind,
};
use serde_json::{Value, json};

const DEFAULT_SAMPLES: usize = 10;
const DEFAULT_WARMUP: usize = 1;
const NOZZLE_COUNT: usize = 96;
const EDIT_COUNT: usize = 200;
const TUBE_INSTANCE_COUNT: usize = 10_000;

struct TimedSample {
    elapsed_ms: f64,
    details: Value,
    operation_ms: Vec<f64>,
}

struct TemporaryStepFile(PathBuf);

impl Drop for TemporaryStepFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

struct RssMonitor {
    stop: Arc<AtomicBool>,
    peak_kib: Arc<AtomicUsize>,
    handle: Option<JoinHandle<()>>,
}

impl RssMonitor {
    fn start(pid: u32) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let peak_kib = Arc::new(AtomicUsize::new(0));
        if let Some(rss_kib) = read_process_rss_kib(pid) {
            peak_kib.store(rss_kib, Ordering::Relaxed);
        }

        let thread_stop = Arc::clone(&stop);
        let thread_peak = Arc::clone(&peak_kib);
        let handle = thread::Builder::new()
            .name("pvstudio-rss-sampler".to_string())
            .spawn(move || {
                while !thread_stop.load(Ordering::Relaxed) {
                    if let Some(rss_kib) = read_process_rss_kib(pid) {
                        thread_peak.fetch_max(rss_kib, Ordering::Relaxed);
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            })
            .ok();

        Self {
            stop,
            peak_kib,
            handle,
        }
    }

    fn finish(self) -> Option<usize> {
        self.stop.store(true, Ordering::Relaxed);
        let joined = self
            .handle
            .map(|handle| handle.join().is_ok())
            .unwrap_or(true);
        let peak = self.peak_kib.load(Ordering::Relaxed);
        (joined && peak > 0).then_some(peak)
    }
}

fn read_process_rss_kib(pid: u32) -> Option<usize> {
    let pid_text = pid.to_string();
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", pid_text.as_str()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()?
        .trim()
        .parse::<usize>()
        .ok()
}

pub(super) fn run_cli(args: &[String]) -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err(
            "性能基准需使用 release 构建，例如 cargo run --release -p pv-cli -- perf-bench"
                .to_string(),
        );
    }

    let (samples, warmup, out_path) = parse_args(args)?;
    let repo_root = repository_root()?;
    let target_dir = target_directory(&repo_root);
    let fixture_path = target_dir.join("perf-bench/y101-96-nozzles.pvdoc");
    fs::create_dir_all(
        fixture_path
            .parent()
            .ok_or_else(|| "无法确定基准夹具目录".to_string())?,
    )
    .map_err(|error| format!("创建基准夹具目录失败：{error}"))?;

    let mut fixture_doc = heavy_tower_document()?;
    pv_storage::save_pvdoc(&fixture_path, &fixture_doc)
        .map_err(|error| format!("写入固定塔器基准工程失败：{error}"))?;
    let fixture_bytes = fs::metadata(&fixture_path)
        .map_err(|error| format!("读取基准工程元数据失败：{error}"))?
        .len();

    let loaded_doc = pv_storage::load_pvdoc(&fixture_path)
        .map_err(|error| format!("读取基准工程失败：{error}"))?;
    let loaded_tab = DocumentTab::from_document(loaded_doc);
    fixture_doc = loaded_tab.doc.clone();
    let fixture_scene = Arc::clone(&loaded_tab.scene);

    let scenario_1 = benchmark_cold_load(&fixture_path, fixture_bytes, samples, warmup)?;
    let scenario_2 = benchmark_parameter_edit(&fixture_doc, samples, warmup)?;

    let tube_doc = ten_thousand_tube_document()?;
    let scenario_3 = benchmark_tube_scene_and_batch_prep(&tube_doc, samples, warmup)?;
    let scenario_4 = benchmark_quote(&fixture_doc, &fixture_scene, samples, warmup)?;
    let scenario_5 = benchmark_step_export(&fixture_doc, &fixture_scene, samples, warmup)?;

    let report = json!({
        "schema_version": 1,
        "generated_at_utc": command_text("date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"]),
        "git_sha": git_sha(&repo_root)?,
        "build_profile": "release",
        "sampling": {
            "warmup_rounds": warmup,
            "measured_rounds": samples,
            "percentile_method": "nearest_rank",
            "rss_method": "ps RSS sampled every 100 ms, KiB",
        },
        "hardware": hardware_summary(),
        "scenarios": [scenario_1, scenario_2, scenario_3, scenario_4, scenario_5],
    });

    let output = serde_json::to_string_pretty(&report)
        .map_err(|error| format!("序列化性能基准报告失败：{error}"))?;
    if let Some(path) = out_path {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)
                .map_err(|error| format!("创建报告目录失败 {}：{error}", parent.display()))?;
        }
        fs::write(&path, output.as_bytes())
            .map_err(|error| format!("写入性能基准报告失败 {}：{error}", path.display()))?;
        println!("性能基准报告已写入 {}", path.display());
    } else {
        println!("{output}");
    }
    Ok(())
}

pub(super) fn load_worker(path: Option<&str>) -> Result<(), String> {
    let path = path.ok_or("内部加载基准缺少工程路径")?;
    let load_started = Instant::now();
    let doc =
        pv_storage::load_pvdoc(path).map_err(|error| format!("冷加载基准读取工程失败：{error}"))?;
    let file_decode_ms = elapsed_ms(load_started);

    let scene_started = Instant::now();
    let tab = DocumentTab::from_document(doc);
    let scene_build_ms = elapsed_ms(scene_started);
    let scene = &tab.scene;
    let aabb = if scene.total_aabb.is_valid() {
        json!({"min_mm": scene.total_aabb.min, "max_mm": scene.total_aabb.max})
    } else {
        Value::Null
    };
    let summary = json!({
        "node_count": tab.doc.total_node_count(),
        "warning_count": scene.modeling_warnings.len(),
        "clash_count": scene.clash_alerts.len(),
        "aabb": aabb,
        "triangle_count": scene.summary.triangle_count,
        "instance_count": scene.summary.instance_count,
        "render_batch_count": scene.instanced_batches.len(),
    });
    let response = json!({
        "load_file_decode_ms": file_decode_ms,
        "scene_build_ms": scene_build_ms,
        "correctness": summary,
    });
    let output = serde_json::to_string(&response)
        .map_err(|error| format!("序列化冷加载结果失败：{error}"))?;
    println!("{output}");
    Ok(())
}

fn parse_args(args: &[String]) -> Result<(usize, usize, Option<PathBuf>), String> {
    let mut samples = DEFAULT_SAMPLES;
    let mut warmup = DEFAULT_WARMUP;
    let mut out_path = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--samples" => {
                let raw = args.get(index + 1).ok_or("--samples 需要整数参数")?;
                samples = raw
                    .parse::<usize>()
                    .map_err(|_| "--samples 必须是 1 到 100 的整数".to_string())?;
                index += 2;
            }
            "--warmup" => {
                let raw = args.get(index + 1).ok_or("--warmup 需要整数参数")?;
                warmup = raw
                    .parse::<usize>()
                    .map_err(|_| "--warmup 必须是 0 到 10 的整数".to_string())?;
                index += 2;
            }
            "--out" => {
                let raw = args.get(index + 1).ok_or("--out 需要文件路径")?;
                out_path = Some(PathBuf::from(raw));
                index += 2;
            }
            other => return Err(format!("未知 perf-bench 参数：{other}")),
        }
    }
    if !(1..=100).contains(&samples) || warmup > 10 {
        return Err("采样范围要求 --samples 1..=100、--warmup 0..=10".to_string());
    }
    Ok((samples, warmup, out_path))
}

fn benchmark_cold_load(
    fixture_path: &Path,
    fixture_bytes: u64,
    samples: usize,
    warmup: usize,
) -> Result<Value, String> {
    let executable =
        env::current_exe().map_err(|error| format!("定位 pv-cli 二进制失败：{error}"))?;
    let mut correctness = None;
    let mut load_ms = Vec::with_capacity(samples);
    let mut decode_ms = Vec::with_capacity(samples);
    let mut scene_ms = Vec::with_capacity(samples);
    let mut peak_rss_kib = None;

    for _ in 0..warmup {
        let sample = cold_load_sample(&executable, fixture_path)?;
        update_peak(&mut peak_rss_kib, sample.details["peak_rss_kib"].as_u64());
        verify_consistency(&mut correctness, &sample.details["correctness"])?;
    }
    for _ in 0..samples {
        let sample = cold_load_sample(&executable, fixture_path)?;
        load_ms.push(sample.elapsed_ms);
        push_json_number(&mut decode_ms, &sample.details["load_file_decode_ms"])?;
        push_json_number(&mut scene_ms, &sample.details["scene_build_ms"])?;
        update_peak(&mut peak_rss_kib, sample.details["peak_rss_kib"].as_u64());
        verify_consistency(&mut correctness, &sample.details["correctness"])?;
    }

    Ok(json!({
        "name": "tower_pvdoc_fresh_process_load",
        "parameters": {
            "fixture": "Y101 spray tower with 96 fixed nozzles",
            "fixture_bytes": fixture_bytes,
            "process_restarted_each_round": true,
            "os_file_cache_cleared": false,
        },
        "latency_ms": distribution(&load_ms)?,
        "file_read_decode_ms": distribution(&decode_ms)?,
        "initial_scene_build_ms": distribution(&scene_ms)?,
        "peak_rss_kib": peak_rss_kib,
        "correctness": correctness.unwrap_or(Value::Null),
    }))
}

fn cold_load_sample(executable: &Path, fixture_path: &Path) -> Result<TimedSample, String> {
    let started = Instant::now();
    let child = Command::new(executable)
        .arg("__perf-load-doc")
        .arg(fixture_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("启动冷加载子进程失败：{error}"))?;
    let rss_monitor = RssMonitor::start(child.id());
    let output = child
        .wait_with_output()
        .map_err(|error| format!("等待冷加载子进程失败：{error}"))?;
    let elapsed_ms = elapsed_ms(started);
    let peak_rss_kib = rss_monitor.finish();
    if !output.status.success() {
        return Err(format!(
            "冷加载子进程失败：{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stdout = String::from_utf8(output.stdout)
        .map_err(|error| format!("冷加载子进程输出不是 UTF-8：{error}"))?;
    let mut details: Value = serde_json::from_str(&stdout)
        .map_err(|error| format!("解析冷加载子进程 JSON 失败：{error}，输出：{stdout}"))?;
    details["peak_rss_kib"] = peak_rss_kib.map_or(Value::Null, |rss| json!(rss));
    Ok(TimedSample {
        elapsed_ms,
        details,
        operation_ms: Vec::new(),
    })
}

fn benchmark_parameter_edit(
    source_doc: &PvDocument,
    samples: usize,
    warmup: usize,
) -> Result<Value, String> {
    let mut correctness = None;
    let mut total_ms = Vec::with_capacity(samples);
    let mut operation_ms = Vec::with_capacity(samples * EDIT_COUNT);
    let rss_monitor = RssMonitor::start(std::process::id());

    for round in 0..(samples + warmup) {
        let sample = parameter_edit_sample(source_doc)?;
        if round >= warmup {
            total_ms.push(sample.elapsed_ms);
            operation_ms.extend(sample.operation_ms.iter().copied());
        }
        verify_consistency(&mut correctness, &sample.details)?;
    }
    let peak_rss_kib = rss_monitor.finish();

    Ok(json!({
        "name": "single_nozzle_parameter_edit_rebuild",
        "parameters": {
            "model": "Y101 spray tower with 96 fixed nozzles",
            "updates_per_round": EDIT_COUNT,
            "repeated_rounds": samples,
            "measured_updates": samples * EDIT_COUNT,
            "geometry_cache_enabled": true,
        },
        "total_per_200_updates_ms": distribution(&total_ms)?,
        "single_update_rebuild_ms": distribution(&operation_ms)?,
        "peak_rss_kib": peak_rss_kib,
        "correctness": correctness.unwrap_or(Value::Null),
    }))
}

fn parameter_edit_sample(source_doc: &PvDocument) -> Result<TimedSample, String> {
    let mut doc = source_doc.clone();
    let (assembly_index, main_index, attachment_index, base_projection) =
        first_nozzle_location(&doc).ok_or("基准塔器缺少可编辑接管")?;
    let mut cache = GeometryCache::default();
    let _ = evaluate_document_cached(&doc, &mut cache);
    let mut main_hits = 0_usize;
    let mut main_misses = 0_usize;
    let mut attachment_hits = 0_usize;
    let mut attachment_misses = 0_usize;
    let mut operation_ms = Vec::with_capacity(EDIT_COUNT);
    let started = Instant::now();
    let mut scene = evaluate_document_cached(&doc, &mut cache);

    for update_index in 0..EDIT_COUNT {
        let edit_started = Instant::now();
        let projection = base_projection + ((update_index % 17) as f64 + 1.0) * 0.25;
        let attachment = doc
            .assemblies
            .get_mut(assembly_index)
            .and_then(|assembly| assembly.main_chain.get_mut(main_index))
            .and_then(|main| main.attachments.get_mut(attachment_index))
            .ok_or("更新接管时节点索引失效")?;
        if let AttachmentKind::Nozzle { projection_mm, .. } = &mut attachment.kind {
            *projection_mm = projection;
        } else {
            return Err("接管基准节点类型在测量中发生变化".to_string());
        }
        scene = evaluate_document_cached(&doc, &mut cache);
        let stats = cache.last_stats();
        main_hits = main_hits.saturating_add(stats.main_hits);
        main_misses = main_misses.saturating_add(stats.main_misses);
        attachment_hits = attachment_hits.saturating_add(stats.attachment_hits);
        attachment_misses = attachment_misses.saturating_add(stats.attachment_misses);
        operation_ms.push(elapsed_ms(edit_started));
    }

    let correctness = json!({
        "node_count": doc.total_node_count(),
        "triangle_count": scene.summary.triangle_count,
        "aabb": aabb_json(scene.total_aabb.min, scene.total_aabb.max, scene.total_aabb.is_valid()),
        "final_projection_mm": match doc.assemblies.get(assembly_index)
            .and_then(|assembly| assembly.main_chain.get(main_index))
            .and_then(|main| main.attachments.get(attachment_index))
            .map(|attachment| &attachment.kind) {
                Some(AttachmentKind::Nozzle { projection_mm, .. }) => *projection_mm,
                _ => 0.0,
            },
        "cache": {
            "main_hits": main_hits,
            "main_misses": main_misses,
            "attachment_hits": attachment_hits,
            "attachment_misses": attachment_misses,
        },
    });
    Ok(TimedSample {
        elapsed_ms: elapsed_ms(started),
        details: correctness,
        operation_ms,
    })
}

fn benchmark_tube_scene_and_batch_prep(
    doc: &PvDocument,
    samples: usize,
    warmup: usize,
) -> Result<Value, String> {
    let rss_monitor = RssMonitor::start(std::process::id());
    let mut correctness = None;
    let mut total_ms = Vec::with_capacity(samples);
    let mut scene_ms = Vec::with_capacity(samples);
    let mut prep_ms = Vec::with_capacity(samples);
    for round in 0..(samples + warmup) {
        let sample = tube_scene_sample(doc)?;
        if round >= warmup {
            total_ms.push(sample.elapsed_ms);
            push_json_number(&mut scene_ms, &sample.details["scene_build_ms"])?;
            push_json_number(&mut prep_ms, &sample.details["batch_prep_ms"])?;
        }
        verify_consistency(&mut correctness, &sample.details["correctness"])?;
    }
    let peak_rss_kib = rss_monitor.finish();

    Ok(json!({
        "name": "ten_thousand_tube_scene_and_render_batch_prepare",
        "parameters": {
            "tube_instances": TUBE_INSTANCE_COUNT,
            "render_mode": "headless shared-instance world-AABB batch preparation",
            "gpu_frames_sampled": 0,
        },
        "scene_build_ms": distribution(&scene_ms)?,
        "render_batch_prepare_ms": distribution(&prep_ms)?,
        "scene_plus_batch_prepare_ms": distribution(&total_ms)?,
        "peak_rss_kib": peak_rss_kib,
        "correctness": correctness.unwrap_or(Value::Null),
    }))
}

fn tube_scene_sample(doc: &PvDocument) -> Result<TimedSample, String> {
    let sample_started = Instant::now();
    let scene_started = Instant::now();
    let scene = evaluate_document(doc);
    let scene_build_ms = elapsed_ms(scene_started);
    let tube_instances = scene
        .instanced_batches
        .iter()
        .map(|batch| batch.instances.len())
        .sum::<usize>();
    if tube_instances != TUBE_INSTANCE_COUNT {
        return Err(format!(
            "万管管束批次实例数不匹配：期望 {TUBE_INSTANCE_COUNT}，实际 {tube_instances}"
        ));
    }

    let prep_started = Instant::now();
    let mut prepared_aabbs = 0;
    let mut prepared_instances = 0;
    let mut draw_calls = 0;
    for batch in &scene.instanced_batches {
        let unit_aabb = batch.unit_mesh.cached_aabb();
        let world_aabbs = batch.instances.world_aabbs(&unit_aabb);
        prepared_aabbs += world_aabbs.len();
        prepared_instances += batch.instances.len();
        if batch.visible {
            draw_calls += 1;
        }
    }
    let batch_prep_ms = elapsed_ms(prep_started);
    let correctness = json!({
        "node_count": doc.total_node_count(),
        "tube_instance_count": tube_instances,
        "scene_total_instance_count": scene.summary.instance_count,
        "batch_count": scene.instanced_batches.len(),
        "visible_instanced_draw_calls": draw_calls,
        "prepared_instance_count": prepared_instances,
        "prepared_world_aabb_count": prepared_aabbs,
        "triangle_count": scene.summary.triangle_count,
        "aabb": aabb_json(scene.total_aabb.min, scene.total_aabb.max, scene.total_aabb.is_valid()),
    });
    Ok(TimedSample {
        elapsed_ms: elapsed_ms(sample_started),
        details: json!({
            "scene_build_ms": scene_build_ms,
            "batch_prep_ms": batch_prep_ms,
            "correctness": correctness,
        }),
        operation_ms: Vec::new(),
    })
}

fn benchmark_quote(
    doc: &PvDocument,
    scene: &pv_kernel::EvaluatedScene,
    samples: usize,
    warmup: usize,
) -> Result<Value, String> {
    let rss_monitor = RssMonitor::start(std::process::id());
    let mut correctness = None;
    let mut times_ms = Vec::with_capacity(samples);
    for round in 0..(samples + warmup) {
        let started = Instant::now();
        let report = Quote14Engine::evaluate(doc, scene, &PricingProfile::default())
            .map_err(|error| format!("BOM/14 列报价基准计算失败：{error}"))?;
        let elapsed = elapsed_ms(started);
        let summary = json!({
            "bom_row_count": report.bom.items.len(),
            "bom_total_weight_kg": report.bom.total_net_weight_kg,
            "bom_warning_count": report.bom.warnings.len(),
            "quote_warning_count": report.warnings.len(),
            "tbd_field_count": report.missing_tbd_fields.len(),
            "weld_seam_count": report.welds.seams.len(),
            "weld_length_m": report.welds.total_weld_length_m,
            "amount_cny": report.columns.col14_tax_inclusive_total,
            "columns": report.columns,
            "column_invariants_ok": report.columns.audit_invariants_ok(),
        });
        verify_consistency(&mut correctness, &summary)?;
        if round >= warmup {
            times_ms.push(elapsed);
        }
    }
    let peak_rss_kib = rss_monitor.finish();

    Ok(json!({
        "name": "full_bom_14_column_quote_and_weld_recalculation",
        "parameters": {
            "model": "Y101 spray tower with 96 fixed nozzles",
            "pricing_profile": "默认定价配置",
            "quote_cache_reused": false,
            "weld_extraction_included": true,
        },
        "latency_ms": distribution(&times_ms)?,
        "peak_rss_kib": peak_rss_kib,
        "correctness": correctness.unwrap_or(Value::Null),
    }))
}

fn benchmark_step_export(
    doc: &PvDocument,
    scene: &pv_kernel::EvaluatedScene,
    samples: usize,
    warmup: usize,
) -> Result<Value, String> {
    let rss_monitor = RssMonitor::start(std::process::id());
    let mut correctness = None;
    let mut times_ms = Vec::with_capacity(samples);
    let mut export_stats = Value::Null;
    for round in 0..(samples + warmup) {
        let (elapsed, details) = step_export_sample(doc, scene)?;
        verify_consistency(&mut correctness, &details["correctness"])?;
        export_stats = details["export_stats"].clone();
        if round >= warmup {
            times_ms.push(elapsed);
        }
    }
    let peak_rss_kib = rss_monitor.finish();

    Ok(json!({
        "name": "step_mesh_cleanup_generation_and_disk_write",
        "parameters": {
            "model": "Y101 spray tower with 96 fixed nozzles",
            "mode": "AssemblyInstanced",
            "mesh_weld_tolerance_mm": 0.0001,
            "fresh_temp_file_each_round": true,
        },
        "latency_ms": distribution(&times_ms)?,
        "peak_rss_kib": peak_rss_kib,
        "export_stats": export_stats,
        "correctness": correctness.unwrap_or(Value::Null),
    }))
}

fn step_export_sample(
    doc: &PvDocument,
    scene: &pv_kernel::EvaluatedScene,
) -> Result<(f64, Value), String> {
    let temporary_file = TemporaryStepFile(temporary_step_path()?);
    let path = &temporary_file.0;
    let started = Instant::now();
    let export_result = export_step_ap214(
        path,
        doc,
        scene,
        None,
        &StepExportOptions {
            mode: StepExportMode::AssemblyInstanced,
            ..StepExportOptions::default()
        },
    );
    let elapsed = elapsed_ms(started);
    let export_result = match export_result {
        Ok(report) => report,
        Err(error) => {
            return Err(format!("STEP 基准导出失败：{error}"));
        }
    };
    let content =
        fs::read_to_string(path).map_err(|error| format!("读取临时 STEP 文件失败：{error}"))?;
    let file_bytes = fs::metadata(path)
        .map_err(|error| format!("读取临时 STEP 文件大小失败：{error}"))?
        .len();
    let step_markers_valid = content.starts_with("ISO-10303-21;")
        && content.contains("HEADER;")
        && content.contains("DATA;")
        && content.contains("ENDSEC;")
        && content.trim_end().ends_with("END-ISO-10303-21;");
    if !step_markers_valid {
        return Err("STEP 文件结构标记校验失败".to_string());
    }
    let stats = serde_json::to_value(&export_result.stats)
        .map_err(|error| format!("序列化 STEP 统计信息失败：{error}"))?;
    Ok((
        elapsed,
        json!({
            "export_stats": stats,
            "correctness": {
                "step_structure_markers_valid": step_markers_valid,
                "file_bytes": file_bytes,
                "entity_count": export_result.stats.entity_count,
                "instanced_tube_count": export_result.stats.instanced_tube_count,
                "warnings": export_result.warnings.len(),
            },
        }),
    ))
}

fn heavy_tower_document() -> Result<PvDocument, String> {
    let mut doc = preset_y101_spray_tower();
    let mut parent = None;
    for (assembly_index, assembly) in doc.assemblies.iter().enumerate() {
        for (main_index, main) in assembly.main_chain.iter().enumerate() {
            if let MainComponentKind::Cylinder { length_mm, .. } = &main.kind {
                parent = Some((assembly_index, main_index, main.id, *length_mm));
                break;
            }
        }
        if parent.is_some() {
            break;
        }
    }
    let (assembly_index, main_index, parent_id, parent_length) =
        parent.ok_or("Y101 固定基准中没有筒体主构件")?;
    if parent_length <= 0.0 {
        return Err("Y101 基准筒体长度必须为正数".to_string());
    }

    for index in 0..NOZZLE_COUNT {
        let id = doc.alloc_id();
        let fraction = (index + 1) as f64 / (NOZZLE_COUNT + 1) as f64;
        let nozzle = Attachment {
            id,
            name: format!("N{:03}", index + 1),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 50.0,
                projection_mm: 180.0,
                wall_thickness_mm: 4.0,
                axial_offset_mm: parent_length * fraction,
                angle_deg: (index as f64 * 137.5) % 360.0,
                has_repad: index % 3 == 0,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec::default(),
            },
            visual: Default::default(),
            mfg: MfgStatus::default(),
        };
        let main = doc
            .assemblies
            .get_mut(assembly_index)
            .and_then(|assembly| assembly.main_chain.get_mut(main_index))
            .filter(|main| main.id == parent_id)
            .ok_or("构建塔器基准时筒体节点失效")?;
        main.attachments.push(nozzle);
    }
    Ok(doc)
}

fn first_nozzle_location(doc: &PvDocument) -> Option<(usize, usize, usize, f64)> {
    for (assembly_index, assembly) in doc.assemblies.iter().enumerate() {
        for (main_index, main) in assembly.main_chain.iter().enumerate() {
            for (attachment_index, attachment) in main.attachments.iter().enumerate() {
                if let AttachmentKind::Nozzle { projection_mm, .. } = &attachment.kind {
                    return Some((assembly_index, main_index, attachment_index, *projection_mm));
                }
            }
        }
    }
    None
}

fn ten_thousand_tube_document() -> Result<PvDocument, String> {
    let mut doc = preset_3e_128_kettle_exchanger();
    let location = first_tube_bundle_location(&doc).ok_or("3E-128 固定基准缺少管束")?;
    let (assembly_index, main_index, attachment_index) = location;
    let attachment = doc
        .assemblies
        .get_mut(assembly_index)
        .and_then(|assembly| assembly.main_chain.get_mut(main_index))
        .and_then(|main| main.attachments.get_mut(attachment_index))
        .ok_or("读取 3E-128 管束节点失败")?;
    let AttachmentKind::TubeBundle {
        bundle_kind,
        layout_pattern,
        tube_od_mm,
        tube_wall_thickness_mm,
        pitch_mm,
        length_mm,
        outer_limit_dia_mm,
        baffle_count,
        baffle_cut_ratio,
        tie_rod_count,
        tie_rod_dia_mm,
        pass_partition_lanes,
        u_bend_min_radius_mm,
        axial_start_mm,
        disabled_tube_indices,
        ..
    } = &mut attachment.kind
    else {
        return Err("3E-128 管束节点类型不匹配".to_string());
    };

    *bundle_kind = TubeBundleKind::FixedTubesheet;
    let mut layout_count = 0;
    let mut diameter = (*outer_limit_dia_mm).max(1200.0);
    for _ in 0..12 {
        *outer_limit_dia_mm = diameter;
        let spec = TubeBundleSpec {
            bundle_kind: *bundle_kind,
            layout_pattern: *layout_pattern,
            tube_od_mm: *tube_od_mm,
            tube_wall_thickness_mm: *tube_wall_thickness_mm,
            pitch_mm: *pitch_mm,
            length_mm: *length_mm,
            outer_limit_dia_mm: *outer_limit_dia_mm,
            baffle_count: *baffle_count,
            baffle_cut_ratio: *baffle_cut_ratio,
            tie_rod_count: *tie_rod_count,
            tie_rod_dia_mm: *tie_rod_dia_mm,
            pass_partition_lanes: *pass_partition_lanes,
            u_bend_min_radius_mm: *u_bend_min_radius_mm,
            axial_start_mm: *axial_start_mm,
        };
        layout_count = solve_tube_layout(&spec).straight_tubes.len();
        if layout_count >= TUBE_INSTANCE_COUNT {
            break;
        }
        diameter *= 1.2;
    }
    if layout_count < TUBE_INSTANCE_COUNT {
        return Err(format!(
            "管束布局仅生成 {layout_count} 根管，未达到目标数量"
        ));
    }
    *disabled_tube_indices = (TUBE_INSTANCE_COUNT..layout_count).collect();
    Ok(doc)
}

fn first_tube_bundle_location(doc: &PvDocument) -> Option<(usize, usize, usize)> {
    for (assembly_index, assembly) in doc.assemblies.iter().enumerate() {
        for (main_index, main) in assembly.main_chain.iter().enumerate() {
            for (attachment_index, attachment) in main.attachments.iter().enumerate() {
                if matches!(&attachment.kind, AttachmentKind::TubeBundle { .. }) {
                    return Some((assembly_index, main_index, attachment_index));
                }
            }
        }
    }
    None
}

fn verify_consistency(expected: &mut Option<Value>, observed: &Value) -> Result<(), String> {
    match expected {
        Some(value) if value != observed => {
            Err("相同固定输入的正确性摘要在采样间发生变化".to_string())
        }
        Some(_) => Ok(()),
        None => {
            *expected = Some(observed.clone());
            Ok(())
        }
    }
}

fn update_peak(peak: &mut Option<usize>, observed: Option<u64>) {
    if let Some(observed) = observed.and_then(|value| usize::try_from(value).ok()) {
        *peak = Some(peak.map_or(observed, |current| current.max(observed)));
    }
}

fn push_json_number(output: &mut Vec<f64>, value: &Value) -> Result<(), String> {
    let number = value.as_f64().ok_or("基准采样缺少数值阶段耗时")?;
    output.push(number);
    Ok(())
}

fn distribution(values: &[f64]) -> Result<Value, String> {
    let p50 = percentile(values, 0.50).ok_or("没有可用于统计的基准采样")?;
    let p95 = percentile(values, 0.95).ok_or("没有可用于统计的基准采样")?;
    Ok(json!({"samples": values.len(), "p50_ms": p50, "p95_ms": p95}))
}

fn percentile(values: &[f64], quantile: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((quantile * sorted.len() as f64).ceil() as usize)
        .max(1)
        .min(sorted.len());
    sorted.get(rank - 1).copied()
}

fn aabb_json(min: [f32; 3], max: [f32; 3], valid: bool) -> Value {
    if valid {
        json!({"min_mm": min, "max_mm": max})
    } else {
        Value::Null
    }
}

fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn temporary_step_path() -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("读取系统时间失败：{error}"))?
        .as_nanos();
    Ok(env::temp_dir().join(format!("pvstudio-perf-{}-{nanos}.stp", std::process::id())))
}

fn repository_root() -> Result<PathBuf, String> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .map_err(|error| format!("定位仓库根目录失败：{error}"))
}

fn target_directory(repo_root: &Path) -> PathBuf {
    env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .map(|path| {
            if path.is_absolute() {
                path
            } else {
                env::current_dir()
                    .map(|current| current.join(&path))
                    .unwrap_or(path)
            }
        })
        .unwrap_or_else(|| repo_root.join("target"))
}

fn git_sha(repo_root: &Path) -> Result<String, String> {
    command_text_in("git", &["rev-parse", "HEAD"], repo_root).ok_or("获取 Git SHA 失败".to_string())
}

fn hardware_summary() -> Value {
    let os = command_text("uname", &["-s"]);
    let kernel = command_text("uname", &["-r"]);
    let architecture = command_text("uname", &["-m"]);
    let cpu = command_text("sysctl", &["-n", "machdep.cpu.brand_string"]).or_else(linux_cpu_model);
    let memory_bytes = command_text("sysctl", &["-n", "hw.memsize"])
        .and_then(|value| value.parse::<u64>().ok())
        .or_else(linux_memory_bytes);
    json!({
        "os": os,
        "kernel": kernel,
        "architecture": architecture,
        "cpu": cpu,
        "logical_cores": thread::available_parallelism().map(|value| value.get()).ok(),
        "memory_bytes": memory_bytes,
    })
}

fn linux_cpu_model() -> Option<String> {
    let text = fs::read_to_string("/proc/cpuinfo").ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("model name\t: ").map(str::to_string))
}

fn linux_memory_bytes() -> Option<u64> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find(|line| line.starts_with("MemTotal:"))?;
    let kib = line.split_whitespace().nth(1)?.parse::<u64>().ok()?;
    kib.checked_mul(1024)
}

fn command_text(program: &str, args: &[&str]) -> Option<String> {
    command_text_in(program, args, Path::new(".")).filter(|value| !value.is_empty())
}

fn command_text_in(program: &str, args: &[&str], directory: &Path) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(directory)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|text| text.trim().to_string())
}
