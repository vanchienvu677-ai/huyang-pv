//! 自检闭环（设计 §5）：构建 → 反提 → 差异 → DRC → 不变量 → 回灌。
//!
//! 规则：规格断言的字段必须与模型一致（diff_specs，期望未断言的字段不比对）；
//! DRC 走 `DocumentTab::validate_engineering_gates`；不变量按型式选取
//! （容器：净重/容积/节点数；换热器另加换热管实例数——instance_count 仅 TubeBundle 计数）。
//! 不一致时生成结构化差异报告供规划器 `refine` 回灌，最多 `MAX_REFINE_ROUNDS` 轮。

use crate::PvEngine;
use crate::spec_builder::{plan_spec, run_plan};
use pv_model::spec::{DesignSpec, SpecDiffItem, diff_specs, extract_spec};

/// 回灌轮数上限
pub const MAX_REFINE_ROUNDS: usize = 3;

/// 自检报告
#[derive(Debug, Clone, PartialEq)]
pub struct SelfcheckReport {
    /// 规格 vs 反提的字段差异（期望侧断言的路径）
    pub diffs: Vec<SpecDiffItem>,
    /// DRC/工程门禁问题（结构化，供规划器 `refine` 按位号/标题/建议值做规则修正）
    pub drc: Vec<pv_calc::validation::ValidationIssue>,
    /// 不变量失败项
    pub invariant_failures: Vec<String>,
    /// 是否全部通过
    pub converged: bool,
    /// 自检对象所在标签页索引
    pub tab_index: usize,
}

/// 构建并自检（不含回灌——回灌需要规划器，由调用方循环）
pub fn build_from_spec(
    engine: &mut PvEngine,
    spec: &DesignSpec,
) -> Result<SelfcheckReport, crate::spec_builder::BuildFailure> {
    build_from_spec_into(engine, spec, BuildTarget::NewTab)
}

/// 构建目标：新建标签页 或 原位替换当前激活标签页
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildTarget {
    /// 每次构建新开一个标签页（原有行为）
    NewTab,
    /// 原位替换当前激活标签页，保留其 `tab_uid`，避免重复文档堆积
    ReplaceActive,
}

/// 构建并自检，可指定构建目标。
///
/// `ReplaceActive` 语义：
/// 1. 记录原激活标签页索引与 `tab_uid`；
/// 2. 正常执行构建计划（会新建临时标签页）；
/// 3. 成功后把新建标签页内容替换进原标签页，保留原 `tab_uid`，删除临时标签页；
/// 4. 失败时 `run_plan` 已自动关闭临时标签页，原标签页不受影响（天然回滚）。
pub fn build_from_spec_into(
    engine: &mut PvEngine,
    spec: &DesignSpec,
    target: BuildTarget,
) -> Result<SelfcheckReport, crate::spec_builder::BuildFailure> {
    let plan = plan_spec(spec)?;
    match target {
        BuildTarget::NewTab => {
            let (tab_index, _receipts) = run_plan(engine, &plan, spec)?;
            Ok(run_selfcheck_on_tab(engine, spec, tab_index))
        }
        BuildTarget::ReplaceActive => {
            // 无激活文档时退化为新建
            if engine.tabs.is_empty() {
                let (tab_index, _receipts) = run_plan(engine, &plan, spec)?;
                return Ok(run_selfcheck_on_tab(engine, spec, tab_index));
            }
            let orig_idx = engine.active_tab.min(engine.tabs.len() - 1);
            let orig_uid = engine.tabs[orig_idx].tab_uid;
            // run_plan 失败会 close 掉临时标签页，原文档保持原样
            let (new_idx, _receipts) = run_plan(engine, &plan, spec)?;
            if new_idx != orig_idx && new_idx < engine.tabs.len() {
                let mut new_tab = engine.tabs.remove(new_idx);
                // 删除临时标签页后重映射原索引
                let dest_idx = if new_idx < orig_idx {
                    orig_idx - 1
                } else {
                    orig_idx
                };
                // 保留原 tab_uid：UI 视口缓存以 uid 为键，换文档必须保持 uid 稳定
                new_tab.tab_uid = orig_uid;
                if let Some(slot) = engine.tabs.get_mut(dest_idx) {
                    *slot = new_tab;
                }
                engine.active_tab = dest_idx;
            } else {
                engine.active_tab = new_idx;
            }
            Ok(run_selfcheck_on_tab(engine, spec, engine.active_tab))
        }
    }
}

/// 对已构建标签页执行自检
pub fn run_selfcheck_on_tab(
    engine: &mut PvEngine,
    spec: &DesignSpec,
    tab_index: usize,
) -> SelfcheckReport {
    let mut diffs = Vec::new();
    let mut drc = Vec::new();
    let mut invariant_failures = Vec::new();
    let mut blocking_drc = 0usize;
    if let Some(tab) = engine.tabs.get(tab_index) {
        match extract_spec(&tab.doc, Some(spec.kind)) {
            Ok(actual) => diffs = diff_specs(spec, &actual),
            Err(e) => invariant_failures.push(format!("反提失败: {e:?}")),
        }
        let issues = tab.validate_engineering_gates();
        blocking_drc = issues
            .iter()
            .filter(|i| matches!(i.severity, pv_calc::validation::IssueSeverity::Error))
            .count();
        drc = issues;
        let s = &tab.scene.summary;
        if !s.dry_weight_kg.is_finite() || s.dry_weight_kg <= 0.0 {
            invariant_failures.push(format!("净重非法: {} kg", s.dry_weight_kg));
        }
        if s.total_internal_vol_m3 <= 0.0 {
            invariant_failures.push(format!("容积非法: {} m³", s.total_internal_vol_m3));
        }
        if s.cg_world_mm.iter().any(|c| !c.is_finite()) {
            invariant_failures.push("重心坐标非法（NaN/Inf）".to_string());
        }
        if tab.doc.total_node_count() < 2 {
            invariant_failures.push("节点数不足（疑似空文档）".to_string());
        }
        let nozzle_count: usize = tab
            .doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .filter(|a| matches!(a.kind, pv_model::AttachmentKind::Nozzle { .. }))
            .count();
        if nozzle_count != spec.nozzles.len() {
            invariant_failures.push(format!(
                "管口数量不符: 期望 {} 实际 {}",
                spec.nozzles.len(),
                nozzle_count
            ));
        }
        let is_hx = matches!(
            spec.kind,
            pv_model::spec::EquipmentKind::FixedHeatExchanger
                | pv_model::spec::EquipmentKind::UTubeHeatExchanger
        );
        if is_hx && s.instance_count == 0 {
            invariant_failures.push("换热器未生成换热管实例".to_string());
        }
    } else {
        invariant_failures.push(format!("标签页 {tab_index} 不存在"));
    }
    // 收敛口径：规格差异零 + 不变量零 + DRC 无 Error 级（Warning 留观不阻断）
    let converged = diffs.is_empty() && invariant_failures.is_empty() && blocking_drc == 0;
    SelfcheckReport {
        diffs,
        drc,
        invariant_failures,
        converged,
        tab_index,
    }
}

impl SelfcheckReport {
    /// DRC 问题的人读摘要（`[级别] 位号: 说明`）
    #[must_use]
    pub fn drc_summaries(&self) -> Vec<String> {
        self.drc
            .iter()
            .map(|i| format!("[{:?}] {}: {}", i.severity, i.component_tag, i.message))
            .collect()
    }
}

/// 带回灌的完整闭环：`refine` 由调用方提供（确定性模板规划器或宿主 Agent 侧循环）。
/// 每轮重新计划-构建-自检；上一轮构建的标签页会被 `run_plan` 失败清理或复用覆盖。
pub fn build_with_refine(
    engine: &mut PvEngine,
    initial: &DesignSpec,
    refine: &dyn Fn(&DesignSpec, &SelfcheckReport) -> Option<DesignSpec>,
) -> Result<SelfcheckReport, crate::spec_builder::BuildFailure> {
    let mut spec = initial.clone();
    let rounds = MAX_REFINE_ROUNDS.max(1);
    for round in 0..rounds {
        let report = build_from_spec(engine, &spec)?;
        if report.converged || round + 1 == rounds {
            return Ok(report);
        }
        match refine(&spec, &report) {
            Some(next) => {
                // 关闭上一轮构建标签页，避免半成品累积
                engine.close_tab(report.tab_index);
                spec = next;
            }
            None => return Ok(report),
        }
    }
    build_from_spec(engine, &spec)
}
