//! ai-bench：AI 建模基准集的确定性评分器（设计 §8）。
//!
//! 用例协议（`ai-bench/cases/*.json`）：
//! ```json
//! { "id":"bench-001", "kind":"HorizontalVessel",
//!   "input":{"nl":"…","csv":null},
//!   "expected_spec":{"shell.di_mm":1600.0, "nozzles.{N1}.dn_mm":100.0, …},
//!   "invariants":{"nozzle_count":2,"dry_weight_kg_min":200.0},
//!   "tbd_expected":false }
//! ```
//! 评分：字段级准确率 = 命中期望点位数 / 期望点位总数；不变量通过率 = 通过例数 / 例数。
//! 两条通道独立复跑（`--mode template` 确定性规划器 / `--mode spec-dir` 外部智能体手写规格）交叉验证。

use pv_engine::planner::{Planner, PlannerInput, TemplatePlanner};
use pv_engine::selfcheck::build_from_spec;
use pv_model::spec::{self, DesignSpec, extract_spec};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 单条用例定义
#[derive(Debug, Clone)]
pub struct BenchCase {
    /// 用例 id
    pub id: String,
    /// 自然语言输入
    pub nl: Option<String>,
    /// CSV 输入
    pub csv: Option<String>,
    /// 期望点位（路径 → 值）
    pub expected_spec: BTreeMap<String, Value>,
    /// 不变量（键 → 阈值）
    pub invariants: BTreeMap<String, Value>,
    /// 是否期望产出待澄清（TBD 诱导用例）
    pub tbd_expected: bool,
}

/// 单例结果
#[derive(Debug, Clone)]
pub struct CaseResult {
    /// 用例 id
    pub id: String,
    /// 命中点位数
    pub field_hits: usize,
    /// 期望点位总数
    pub field_total: usize,
    /// 不变量通过数
    pub invariant_pass: usize,
    /// 不变量总数
    pub invariant_total: usize,
    /// 构建是否成功（TBD 用例恒 true）
    pub built: bool,
    /// 错误/备注
    pub note: String,
}

/// 汇总结果
pub struct BenchSummary {
    /// 例数
    pub cases: usize,
    /// 字段级准确率（0~1）
    pub field_accuracy: f64,
    /// 不变量通过率（0~1）
    pub invariant_rate: f64,
    /// 构建成功例数
    pub built_cases: usize,
    /// 逐例明细
    pub details: Vec<CaseResult>,
}

/// 加载用例目录
pub fn load_cases(dir: &Path) -> Result<Vec<BenchCase>, String> {
    let mut out = Vec::new();
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("读基准目录 {} 失败: {e}", dir.display()))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for f in files {
        let text = std::fs::read_to_string(&f)
            .map_err(|e| format!("读 {} 失败: {e}", f.display()))?;
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| format!("解析 {} 失败: {e}", f.display()))?;
        let expected = flatten_json_obj(v.get("expected_spec"));
        let invariants = flatten_json_obj(v.get("invariants"));
        out.push(BenchCase {
            id: v
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            nl: v
                .get("input")
                .and_then(|i| i.get("nl"))
                .and_then(Value::as_str)
                .map(str::to_string),
            csv: v
                .get("input")
                .and_then(|i| i.get("csv"))
                .and_then(Value::as_str)
                .map(str::to_string),
            expected_spec: expected,
            invariants,
            tbd_expected: v
                .get("tbd_expected")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    if out.is_empty() {
        return Err(format!("基准目录 {} 无用例", dir.display()));
    }
    Ok(out)
}

fn flatten_json_obj(v: Option<&Value>) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    if let Some(Value::Object(map)) = v {
        for (k, val) in map {
            out.insert(k.clone(), val.clone());
        }
    }
    out
}

/// 评分模式
pub enum BenchMode {
    /// 确定性模板规划器
    Template,
    /// 外部智能体手写规格目录（按用例 id 匹配 `<id>.json`）
    SpecDir(PathBuf),
}

/// 跑全套用例
pub fn run_bench(cases: &[BenchCase], mode: &BenchMode) -> BenchSummary {
    let mut details = Vec::new();
    for case in cases {
        details.push(run_case(case, mode));
    }
    let field_hits: usize = details.iter().map(|d| d.field_hits).sum();
    let field_total: usize = details.iter().map(|d| d.field_total).sum();
    let inv_pass: usize = details.iter().map(|d| d.invariant_pass).sum();
    let inv_total: usize = details.iter().map(|d| d.invariant_total).sum();
    BenchSummary {
        cases: cases.len(),
        field_accuracy: if field_total == 0 {
            1.0
        } else {
            field_hits as f64 / field_total as f64
        },
        invariant_rate: if inv_total == 0 {
            1.0
        } else {
            inv_pass as f64 / inv_total as f64
        },
        built_cases: details.iter().filter(|d| d.built).count(),
        details,
    }
}

fn run_case(case: &BenchCase, mode: &BenchMode) -> CaseResult {
    // ① 产出规格
    let spec: Result<DesignSpec, String> = match mode {
        BenchMode::Template => TemplatePlanner
            .plan(&PlannerInput {
                nl: case.nl.clone(),
                csv: case.csv.clone(),
                templates: Vec::new(),
            })
            .map_err(|e| format!("{e:?}")),
        BenchMode::SpecDir(dir) => std::fs::read_to_string(dir.join(format!("{}.json", case.id)))
            .map_err(|e| format!("读手写规格失败: {e}"))
            .and_then(|t| spec::parse_spec_json(&t)),
    };
    let Ok(spec) = spec else {
        return CaseResult {
            id: case.id.clone(),
            field_hits: 0,
            field_total: case.expected_spec.len(),
            invariant_pass: 0,
            invariant_total: case.invariants.len(),
            built: false,
            note: format!("规划失败: {}", spec.err().unwrap_or_default()),
        };
    };

    // ② TBD 用例：只评规划产物（待澄清非空即命中）
    if case.tbd_expected {
        let hit = !spec.open_questions.is_empty();
        return CaseResult {
            id: case.id.clone(),
            field_hits: usize::from(hit),
            field_total: 1,
            invariant_pass: usize::from(hit),
            invariant_total: 1,
            built: true,
            note: if hit {
                "TBD 诱导命中：open_questions 非空".to_string()
            } else {
                "TBD 诱导未命中：静默给了值".to_string()
            },
        };
    }

    // ③ 构建并自检
    let mut engine = pv_engine::PvEngine::new();
    let build = build_from_spec(&mut engine, &spec);
    let Ok(report) = build else {
        return CaseResult {
            id: case.id.clone(),
            field_hits: 0,
            field_total: case.expected_spec.len(),
            invariant_pass: 0,
            invariant_total: case.invariants.len(),
            built: false,
            note: format!("构建失败: {:?}", build.err()),
        };
    };

    // ④ 反提投影 → 逐点位比对
    let Some(tab) = engine.tabs.get(report.tab_index) else {
        return CaseResult {
            id: case.id.clone(),
            field_hits: 0,
            field_total: case.expected_spec.len(),
            invariant_pass: 0,
            invariant_total: case.invariants.len(),
            built: false,
            note: "构建标签页缺失".to_string(),
        };
    };
    let actual_spec = extract_spec(&tab.doc, Some(spec.kind));
    let score_map = actual_spec
        .map(|s| spec::spec_score_map(&s))
        .unwrap_or_default();
    let mut hits = 0usize;
    for (path, want) in &case.expected_spec {
        let ok = score_map
            .get(path)
            .is_some_and(|got| spec::value_matches(path, want, got));
        if ok {
            hits += 1;
        }
    }

    // ⑤ 不变量
    let mut inv_pass = 0usize;
    for (key, want) in &case.invariants {
        let got: Option<f64> = match key.as_str() {
            "nozzle_count" => tab
                .doc
                .assemblies
                .first()
                .map(|ap| {
                    ap.main_chain
                        .iter()
                        .flat_map(|mc| mc.attachments.iter())
                        .filter(|a| {
                            matches!(a.kind, pv_model::AttachmentKind::Nozzle { .. })
                        })
                        .count() as f64
                }),
            "node_count_min" => Some(tab.doc.total_node_count() as f64),
            "instance_count_min" => Some(tab.scene.summary.instance_count as f64),
            "dry_weight_kg_min" => Some(tab.scene.summary.dry_weight_kg),
            "dry_weight_kg_max" => Some(tab.scene.summary.dry_weight_kg),
            "volume_m3_min" => Some(tab.scene.summary.total_internal_vol_m3),
            _ => None,
        };
        let passed = match (key.as_str(), got) {
            ("nozzle_count", Some(g)) => Some((g - want.as_f64().unwrap_or(f64::MAX)).abs() < 0.5),
            ("node_count_min", Some(g)) => {
                Some(g >= want.as_f64().unwrap_or(0.0))
            }
            ("instance_count_min", Some(g)) => {
                Some(g >= want.as_f64().unwrap_or(0.0))
            }
            ("dry_weight_kg_min", Some(g)) => Some(g >= want.as_f64().unwrap_or(0.0)),
            ("dry_weight_kg_max", Some(g)) => Some(g <= want.as_f64().unwrap_or(f64::MAX)),
            ("volume_m3_min", Some(g)) => Some(g >= want.as_f64().unwrap_or(0.0)),
            _ => None,
        };
        if passed == Some(true) {
            inv_pass += 1;
        }
    }
    CaseResult {
        id: case.id.clone(),
        field_hits: hits,
        field_total: case.expected_spec.len(),
        invariant_pass: inv_pass,
        invariant_total: case.invariants.len(),
        built: true,
        note: format!(
            "diffs={} drc={} inv_fail={}",
            report.diffs.len(),
            report.drc_issues.len(),
            report.invariant_failures.len()
        ),
    }
}

/// 汇总为 JSON
pub fn summary_json(s: &BenchSummary, mode_label: &str) -> Value {
    json!({
        "mode": mode_label,
        "cases": s.cases,
        "built_cases": s.built_cases,
        "field_accuracy": (s.field_accuracy * 10000.0).round() / 10000.0,
        "invariant_rate": (s.invariant_rate * 10000.0).round() / 10000.0,
        "details": s.details.iter().map(|d| json!({
            "id": d.id, "field_hits": d.field_hits, "field_total": d.field_total,
            "invariant_pass": d.invariant_pass, "invariant_total": d.invariant_total,
            "built": d.built, "note": d.note,
        })).collect::<Vec<_>>(),
    })
}

/// 写规格到基准目录（promote 修正样本为用例草稿用）
pub fn write_case_draft(dir: &Path, case: &BenchCase, spec_json: &str) -> Result<PathBuf, String> {
    let path = dir.join(format!("pending_{}.json", case.id));
    std::fs::write(&path, spec_json).map_err(|e| format!("写草稿失败: {e}"))?;
    Ok(path)
}
