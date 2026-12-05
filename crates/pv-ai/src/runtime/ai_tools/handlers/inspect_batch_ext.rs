//! `inspect_design` 与 `batch` 的扩展增强逻辑（步骤流水/紧凑摘要/乐观锁/无痕预演回滚）

use pv_engine::{DocumentTab, PvEngine, UndoTransactionToken};
use serde_json::{Value, json};

/// 构造当前文档最近操作流水 JSON（供 `inspect_design(history=true)` 返回）
#[must_use]
pub(super) fn build_operation_history_json(tab: &DocumentTab) -> Value {
    let entries: Vec<Value> = tab
        .operation_history()
        .rev()
        .take(20)
        .map(|e| {
            json!({
                "seq": e.seq,
                "label": e.label,
                "summary": e.summary,
                "source": e.source,
                "touched_node": e.touched_node,
            })
        })
        .collect();
    json!({
        "undo_depth": tab.undo_depth(),
        "redo_depth": tab.redo_depth(),
        "last_undo_label": tab.last_undo_label(),
        "last_redo_label": tab.last_redo_label(),
        "entries": entries,
    })
}

/// 构造整机紧凑拓扑摘要（用于长容器 / 多接管场景压缩上下文体积）
#[must_use]
pub(super) fn build_compact_layout_summary(tab: &DocumentTab) -> Value {
    let mut main_parts = Vec::new();
    let mut attachments = Vec::new();
    for ap in &tab.doc.assemblies {
        for mc in &ap.main_chain {
            main_parts.push(json!({
                "id": mc.id,
                "name": mc.name,
                "type": mc.kind.type_label(),
                "spec": mc.kind.spec_description(),
                "material": mc.material,
            }));
            for att in &mc.attachments {
                let cx_mm = tab.scene.props_by_id.get(&att.id).map(|p| p.cg_world_mm[0]);
                attachments.push(json!({
                    "id": att.id,
                    "parent": mc.id,
                    "name": att.name,
                    "type": att.kind.type_label(),
                    "spec": att.kind.spec_description(),
                    "x_mm": cx_mm,
                }));
            }
        }
    }
    json!({
        "selected_node": tab.selected_node,
        "assembly_count": tab.doc.assemblies.len(),
        "main_parts": main_parts,
        "attachments": attachments,
        "dry_weight_kg": tab.scene.summary.dry_weight_kg,
    })
}

/// 乐观锁校验：核对激活文档 `expected_tab_uid` 与 `expected_revision`，防并发/切页串台
pub(super) fn verify_optimistic_lock(engine: &PvEngine, args: &Value) -> Result<(), (i32, String)> {
    let exp_tab = args.get("expected_tab_uid").and_then(Value::as_u64);
    let exp_rev = args.get("expected_revision").and_then(Value::as_u64);
    if exp_tab.is_none() && exp_rev.is_none() {
        return Ok(());
    }
    let Some(tab) = engine.current() else {
        return Err((-32000, "当前无激活文档，乐观锁校验失败".to_string()));
    };
    if let Some(uid) = exp_tab
        && tab.tab_uid != uid
    {
        return Err((
            -32000,
            format!(
                "文档标签已切换（预期 tab_uid={uid}，当前={}），已拒绝执行以防错改其他图纸",
                tab.tab_uid
            ),
        ));
    }
    if let Some(rev) = exp_rev
        && tab.scene.revision != rev
    {
        return Err((
            -32000,
            format!(
                "模型版本已变更（预期 revision={rev}，当前={}），请先重新 inspect_design 后再提交",
                tab.scene.revision
            ),
        ));
    }
    Ok(())
}

/// 事务仅支持当前文档的建模与检查，跨标签页、独立历史和外部写入须单独执行。
pub(super) fn parse_transaction_steps(
    steps: &[Value],
) -> Result<Vec<(String, Value)>, (i32, String)> {
    steps
        .iter()
        .enumerate()
        .map(|(idx, step)| {
            let (name, params) = super::parse_batch_step(step)
                .map_err(|(code, msg)| (code, format!("第 {idx} 步输入无效：{msg}")))?;
            let invalid = |msg| (-32602, format!("第 {idx} 步（{name}）：{msg}"));
            match name.as_str() {
                "execute" => {
                    let cmd = params
                        .get("command")
                        .ok_or_else(|| invalid("缺少 command 参数"))?;
                    let cmd: pv_engine::EngineCommand = serde_json::from_value(cmd.clone())
                        .map_err(|err| (-32602, format!("第 {idx} 步建模命令无效：{err}")))?;
                    if matches!(
                        cmd,
                        pv_engine::EngineCommand::NewEmptyDocument
                            | pv_engine::EngineCommand::OpenPreset { .. }
                            | pv_engine::EngineCommand::GenerateFromWizard { .. }
                            | pv_engine::EngineCommand::Undo
                            | pv_engine::EngineCommand::Redo
                            | pv_engine::EngineCommand::BatchTransaction { .. }
                    ) {
                        return Err(invalid("不支持跨文档或独立历史命令"));
                    }
                }
                "skill_reference"
                | "list_commands"
                | "describe_command"
                | "inspect_design"
                | "inspect_tree"
                | "measure"
                | "check_clash"
                | "compute_quote"
                | "extract_spec"
                | "selfcheck"
                | "export_designspec_schema"
                | super::SAVE_SNAPSHOT_TOOL
                | super::RESTORE_SNAPSHOT_TOOL
                | "documents" => {}
                _ => return Err(invalid("该操作须在事务外单独执行")),
            }
            Ok((name, params))
        })
        .collect()
}

pub(super) fn run_transaction_step(
    engine: &mut PvEngine,
    name: &str,
    params: &Value,
    ctx: &super::AiToolContext<'_>,
) -> Result<super::AiToolResult, (i32, String)> {
    let result = super::dispatch_inner(engine, name, params, ctx)?;
    if result.payload["ok"].as_bool() == Some(false) {
        let message = result.payload["status"]
            .as_str()
            .unwrap_or("命令执行返回 ok=false");
        return Err((-32000, message.to_string()));
    }
    Ok(result)
}

/// `batch` 单步报错后的上下文
pub(super) struct BatchFailureCtx<'a> {
    pub rollback_on_err: bool,
    pub mutated: bool,
    pub idx: usize,
    pub step_cmd_name: &'a str,
    pub code: i32,
    pub msg: String,
    pub results: &'a [Value],
    pub total_steps: usize,
}

/// `batch` 单步报错后的回滚/提交收尾并格式化结构化 JSON 错误
pub(super) fn finish_batch_step_failure(
    engine: &mut PvEngine,
    tx_token: UndoTransactionToken,
    failure: BatchFailureCtx<'_>,
) -> (i32, String) {
    let rolled_back = if failure.rollback_on_err {
        engine.rollback_undo_transaction(tx_token)
    } else {
        engine.commit_undo_transaction(tx_token, failure.mutated);
        false
    };
    let err_detail = json!({
        "failed_step": failure.idx,
        "command": failure.step_cmd_name,
        "error": failure.msg,
        "rolled_back": rolled_back,
        "applied": failure.results.len(),
        "not_run": failure.total_steps.saturating_sub(failure.idx + 1),
        "results": failure.results,
    });
    (
        failure.code,
        serde_json::to_string_pretty(&err_detail).unwrap_or(failure.msg),
    )
}

/// 评估 `batch` 请求中的 `expect` 测量期望（重量/节点/碰撞/包络），返回 `(报告 JSON, 偏差列表)`
pub(super) fn evaluate_batch_expectation(
    engine: &PvEngine,
    exp: Option<&Value>,
) -> (Option<Value>, Vec<String>) {
    let mut expect_mismatch: Vec<String> = Vec::new();
    let Some(exp) = exp.filter(|v| v.is_object()) else {
        return (None, expect_mismatch);
    };
    let Some(tab) = engine.current() else {
        return (None, expect_mismatch);
    };
    let tol = exp
        .get("tol")
        .and_then(Value::as_f64)
        .unwrap_or(0.02)
        .clamp(1e-5, 0.5);
    let measured_wt = tab.scene.summary.dry_weight_kg;
    let measured_nodes = tab.doc.total_node_count();
    let measured_clashes = tab.scene.clash_alerts.len();
    let measured_bbox = &tab.scene.total_aabb;

    if let Some(exp_wt) = exp.get("dry_weight_kg").and_then(Value::as_f64) {
        let rel_err = (measured_wt - exp_wt).abs() / exp_wt.abs().max(1e-6);
        if rel_err > tol {
            expect_mismatch.push(format!(
                "dry_weight_kg: 实测 {measured_wt:.2} kg, 预期 {exp_wt:.2} kg (偏差 {:.2}%)",
                rel_err * 100.0
            ));
        }
    }
    if let Some(exp_nodes) = exp.get("node_count").and_then(Value::as_u64)
        && measured_nodes != exp_nodes as usize
    {
        expect_mismatch.push(format!(
            "node_count: 实测 {measured_nodes}, 预期 {exp_nodes}"
        ));
    }
    if let Some(max_c) = exp.get("max_clashes").and_then(Value::as_u64)
        && measured_clashes > max_c as usize
    {
        expect_mismatch.push(format!(
            "clashes: 实测 {measured_clashes} 处, 允许上限 {max_c}"
        ));
    }
    if let Some(exp_bb) = exp.get("bbox").and_then(Value::as_object) {
        for (axis_name, key, actual_arr) in [
            ("bbox.min", "min", measured_bbox.min),
            ("bbox.max", "max", measured_bbox.max),
        ] {
            if let Some(arr) = exp_bb.get(key).and_then(Value::as_array) {
                for (k, v) in arr.iter().take(3).enumerate() {
                    if let Some(ev) = v.as_f64()
                        && (f64::from(actual_arr[k]) - ev).abs() > 1.0
                    {
                        expect_mismatch.push(format!(
                            "{axis_name}[{k}]: 实测 {:.2}, 预期 {ev:.2}",
                            actual_arr[k]
                        ));
                    }
                }
            }
        }
    }
    let bbox_json = json!({
        "min": measured_bbox.min,
        "max": measured_bbox.max,
        "size": [
            measured_bbox.max[0] - measured_bbox.min[0],
            measured_bbox.max[1] - measured_bbox.min[1],
            measured_bbox.max[2] - measured_bbox.min[2],
        ],
    });
    let report = json!({
        "ok": expect_mismatch.is_empty(),
        "measured": {
            "dry_weight_kg": measured_wt,
            "node_count": measured_nodes,
            "clash_count": measured_clashes,
            "bbox": bbox_json,
        },
        "expected": exp,
        "mismatch": expect_mismatch,
    });
    (Some(report), expect_mismatch)
}
