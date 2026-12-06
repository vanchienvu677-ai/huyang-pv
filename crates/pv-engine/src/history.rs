//! 建模步骤流水账与撤销/重做标签同步模块
//!
//! 与 [`DocumentTab::undo_stack`] / `redo_stack` 保持 1:1 严格对齐，记录每步建模操作的
//! 序号、名称、摘要、操作来源（`手工` / `AI`）与受影响构件 ID，供左侧「建模步骤」
//! 时间线抽屉、撤销按钮精确悬停提示以及 AI `inspect_design(history=true)` 消费。

use crate::commands::EngineCommand;
use crate::document_tab::DocumentTab;
use pv_model::{NodeId, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;

/// 建模操作流水记录条目（与 `undo_stack` / `redo_stack` 等长同步）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OperationHistoryEntry {
    /// 单文档内递增序号（1 开始）
    pub seq: u64,
    /// 短操作名称（如 `修改主件` / `新增接管` / `AI 批量操作`）
    pub label: String,
    /// 可读变更摘要
    pub summary: String,
    /// 操作来源：`手工` 或 `AI`
    pub source: String,
    /// 受影响的构件节点 ID（用于点击时间线定位高亮）
    pub touched_node: Option<NodeId>,
}

/// 顺序编辑事务的标签页快照（包含文档、场景缓存及撤销/重做历史）。
#[derive(Debug)]
pub struct UndoTransactionToken {
    tab_index: usize,
    before: Box<DocumentTab>,
}

/// 从引擎命令提取短操作名称、可读摘要及直接关联节点 ID
#[must_use]
pub(crate) fn command_history_meta(cmd: &EngineCommand) -> (&'static str, String, Option<NodeId>) {
    match cmd {
        EngineCommand::NewEmptyDocument => ("新建文档", "创建空白设备文档".to_string(), None),
        EngineCommand::OpenPreset { key } => ("打开模板", format!("加载模板 {key}"), None),
        EngineCommand::AddAssemblyPoint { .. } => {
            ("新增装配点", "新增设备装配点".to_string(), None)
        }
        EngineCommand::ToggleOrientation { assembly_index } => (
            "切换立卧姿态",
            format!("切换装配点 #{} 姿态", assembly_index + 1),
            None,
        ),
        EngineCommand::AppendMainComponent { name, .. } => {
            ("顺接主构件", format!("尾部新增主件 {name}"), None)
        }
        EngineCommand::InsertMainComponent {
            name, insert_index, ..
        } => (
            "插入主构件",
            format!("在 #{insert_index} 插入主件 {name}"),
            None,
        ),
        EngineCommand::UpdateMainComponent { node_id, name, .. } => (
            "修改主构件",
            format!("调整主件 {name} 参数"),
            Some(*node_id),
        ),
        EngineCommand::AttachToMain {
            parent_main_id,
            name,
            ..
        } => ("挂载附属件", format!("挂载 {name}"), Some(*parent_main_id)),
        EngineCommand::UpdateAttachment { node_id, name, .. } => {
            ("修改附属件", format!("更新附属件 {name}"), Some(*node_id))
        }
        EngineCommand::DeleteNode { node_id } => (
            "删除构件",
            format!("删除构件节点 #{node_id}"),
            Some(*node_id),
        ),
        EngineCommand::FlipEllipticalHead { node_id } => (
            "翻转封头",
            format!("翻转封头朝向 #{node_id}"),
            Some(*node_id),
        ),
        EngineCommand::MoveMainComponent { node_id, move_up } => (
            "调整主链顺序",
            format!(
                "{}主构件 #{node_id}",
                if *move_up { "上移" } else { "下移" }
            ),
            Some(*node_id),
        ),
        EngineCommand::DuplicateNode { node_id } => (
            "复制构件",
            format!("复制构件节点 #{node_id}"),
            Some(*node_id),
        ),
        EngineCommand::SetPartVisual { node_id, .. } => (
            "调整外观",
            format!("更新构件 #{node_id} 外观/显隐"),
            Some(*node_id),
        ),
        EngineCommand::SetMfgStage { node_id, stage } => (
            "更新工序阶段",
            format!("设置 #{node_id} 为 {:?}", stage),
            Some(*node_id),
        ),
        EngineCommand::UpdateMfgStatus { node_id, .. } => (
            "更新报工状态",
            format!("更新 #{node_id} 制造追溯信息"),
            Some(*node_id),
        ),
        EngineCommand::SetWorkMode { mode } => ("切换工作模式", format!("切换至 {:?}", mode), None),
        EngineCommand::UpdateLining { .. } => {
            ("修改内衬配方", "更新特种防腐内衬".to_string(), None)
        }
        EngineCommand::ToggleStressTubeBundle => {
            ("万管渲染自检", "在隔离副本上切换万管密度".to_string(), None)
        }
        EngineCommand::AddReviewNote { target_node, .. } => {
            ("添加批注", "新增审图批注".to_string(), *target_node)
        }
        EngineCommand::ToggleNoteResolved { note_id } => {
            ("切换批注状态", format!("更新批注 #{note_id}"), None)
        }
        EngineCommand::SetComponentStandard { node_id, standard } => (
            "修改执行标准",
            format!("设置 #{node_id} 标准 {standard}"),
            Some(*node_id),
        ),
        EngineCommand::AutoAssignColors => ("自动配色", "随机分配区分配色".to_string(), None),
        EngineCommand::BatchAddTowerPlatforms {
            parent_main_id,
            levels,
            ..
        } => (
            "批量生成塔平台",
            format!("生成 {levels} 层塔器平台"),
            Some(*parent_main_id),
        ),
        EngineCommand::UpdateAssemblyPoint {
            assembly_index,
            name,
            ..
        } => (
            "修改装配点",
            format!("更新装配点 #{} ({name})", assembly_index + 1),
            None,
        ),
        EngineCommand::DuplicateAssemblyPoint { assembly_index, .. } => (
            "复制装配点",
            format!("复制装配点 #{}", assembly_index + 1),
            None,
        ),
        EngineCommand::DeleteAssemblyPoint { assembly_index } => (
            "删除装配点",
            format!("删除装配点 #{}", assembly_index + 1),
            None,
        ),
        EngineCommand::BatchAttachNozzles {
            parent_main_id,
            nozzles,
        } => (
            "批量导入管口",
            format!("挂载 {} 个管口", nozzles.len()),
            Some(*parent_main_id),
        ),
        EngineCommand::ApplyNozzleSchedule { rows } => (
            "反驱管口表",
            format!("更新 {} 条管口规格", rows.len()),
            None,
        ),
        EngineCommand::UpdateProjectMeta { .. } => {
            ("修改工况参数", "更新技术特性表".to_string(), None)
        }
        EngineCommand::UpdateMaterialPreset { .. } => {
            ("修改主材预设", "更新设备主材预设".to_string(), None)
        }
        EngineCommand::SetNodeCladAndDesignCond { node_id, .. } => (
            "设置复层与条件",
            "更新复合板/单件设计条件".to_string(),
            (*node_id != 0).then_some(*node_id),
        ),
        EngineCommand::SetMainPartExtraMeta { node_id, .. } => (
            "修改工艺元数据",
            "更新封头/筒体工艺细部".to_string(),
            (*node_id != 0).then_some(*node_id),
        ),
        EngineCommand::SetMainPlacementOverride { node_id, .. } => (
            "调整三维定位",
            "更新偏心/轴向跳变定位".to_string(),
            (*node_id != 0).then_some(*node_id),
        ),
        EngineCommand::SetPlatformDetailSpec { node_id, .. } => (
            "修改平台细部",
            "更新托架角度与绝热细部".to_string(),
            (*node_id != 0).then_some(*node_id),
        ),
        EngineCommand::SetAttachmentExtraSpec { node_id, extra } => (
            "修改附属件细部",
            if extra.std_model_code.trim().is_empty() {
                "更新附属件国标与构造细节".to_string()
            } else {
                format!("设置标准代号与细部 ({})", extra.std_model_code.trim())
            },
            (*node_id != 0).then_some(*node_id),
        ),
        EngineCommand::BatchTransaction { label, commands } => {
            let clean = label.trim();
            let text = if clean.is_empty() {
                format!("原子执行 {} 项修改", commands.len())
            } else {
                format!("{clean} ({} 项)", commands.len())
            };
            ("批量建模", text, None)
        }
        EngineCommand::UpdateEnterpriseProfile { .. } => {
            ("更新企业模板", "修改图纸/BOM企业模板".to_string(), None)
        }
        EngineCommand::InsertReusableComponent {
            item,
            parent_main_id,
        } => (
            "插入企业元件",
            format!("插入元件 {}", item.name),
            *parent_main_id,
        ),
        EngineCommand::ApplyMaterialToNode {
            node_id, material, ..
        } => (
            "更换单件材料",
            format!("#{node_id} 换材 {material}"),
            Some(*node_id),
        ),
        EngineCommand::ApplyMaterialToAllShells { material, .. } => {
            ("全机换材", format!("所有壳体换材 {material}"), None)
        }
        _ => ("文档操作", "更新设备状态".to_string(), None),
    }
}

/// 当命令执行推进了 `undo_push_epoch` 时同步入队对应步骤标签；保持与 `undo_stack` 等长
pub(crate) fn sync_after_dispatch(
    tab: &mut DocumentTab,
    prev_push_epoch: u64,
    label: &str,
    summary: String,
    source: &str,
    touched_node: Option<NodeId>,
) {
    if tab.undo_push_epoch > prev_push_epoch {
        tab.push_history_entry(label, summary, source, touched_node);
    } else if tab.undo_coalesce.is_some()
        && let Some(last) = tab.undo_labels.back_mut()
    {
        // 滑动微调合并窗口内更新最新步摘要，不新增步骤条目
        last.summary = summary;
    }
    align_labels_with_stacks(tab);
}

/// 保证标签栈与撤销/重做文档快照栈严格等长
pub(crate) fn align_labels_with_stacks(tab: &mut DocumentTab) {
    while tab.undo_labels.len() > tab.undo_stack.len() {
        let _ = tab.undo_labels.pop_front();
    }
    while tab.undo_labels.len() < tab.undo_stack.len() {
        let seq = tab.next_history_seq();
        tab.undo_labels.push_front(OperationHistoryEntry {
            seq,
            label: "建模修改".to_string(),
            summary: "历史建模步骤".to_string(),
            source: "手工".to_string(),
            touched_node: None,
        });
    }
    while tab.redo_labels.len() > tab.redo_stack.len() {
        let _ = tab.redo_labels.pop_front();
    }
    while tab.redo_labels.len() < tab.redo_stack.len() {
        let seq = tab.next_history_seq();
        tab.redo_labels.push_front(OperationHistoryEntry {
            seq,
            label: "已撤销操作".to_string(),
            summary: "可重做操作".to_string(),
            source: "手工".to_string(),
            touched_node: None,
        });
    }
}

/// Undo 成功后同步将标签移至 redo 栈
pub(crate) fn sync_on_undo(tab: &mut DocumentTab) {
    if let Some(entry) = tab.undo_labels.pop_back() {
        tab.redo_labels.push_back(entry);
    } else {
        align_labels_with_stacks(tab);
    }
}

/// Redo 成功后同步将标签移回 undo 栈
pub(crate) fn sync_on_redo(tab: &mut DocumentTab) {
    if let Some(entry) = tab.redo_labels.pop_back() {
        tab.undo_labels.push_back(entry);
    } else {
        align_labels_with_stacks(tab);
    }
}

pub(crate) fn begin_tx_impl(
    tabs: &mut [DocumentTab],
    tab_index: usize,
) -> Option<UndoTransactionToken> {
    let tab = tabs.get_mut(tab_index)?;
    let before = Box::new(tab.clone());
    tab.undo_stack.clear();
    tab.undo_labels.clear();
    tab.clear_undo_coalescing();
    Some(UndoTransactionToken { tab_index, before })
}

pub(crate) fn commit_tx_impl(
    tabs: &mut [DocumentTab],
    token: UndoTransactionToken,
    mutated: bool,
    source: &str,
    summary: String,
) {
    let UndoTransactionToken { tab_index, before } = token;
    if let Some(tab) = tabs
        .get_mut(tab_index)
        .filter(|tab| tab.tab_uid == before.tab_uid)
    {
        tab.undo_stack = before.undo_stack;
        tab.undo_labels = before.undo_labels;
        if mutated && tab.doc != before.doc {
            if tab.undo_stack.len() >= 64 {
                let _ = tab.undo_stack.pop_front();
                let _ = tab.undo_labels.pop_front();
                tab.undo_cap_dropped = true;
            }
            tab.undo_stack.push_back(Arc::new(before.doc));
            let seq = tab.next_history_seq();
            tab.undo_labels.push_back(OperationHistoryEntry {
                seq,
                label: if source == "AI" {
                    "AI 批量建模".to_string()
                } else {
                    "批量建模".to_string()
                },
                summary,
                source: source.to_string(),
                touched_node: None,
            });
            tab.redo_stack.clear();
            tab.redo_labels.clear();
        } else {
            tab.redo_stack = before.redo_stack;
            tab.redo_labels = before.redo_labels;
            tab.undo_push_epoch = before.undo_push_epoch;
            tab.undo_coalesce = before.undo_coalesce;
            tab.undo_cap_dropped = before.undo_cap_dropped;
        }
        align_labels_with_stacks(tab);
    }
}

pub(crate) fn rollback_tx_impl(
    tabs: &mut [DocumentTab],
    token: UndoTransactionToken,
) -> Option<&'static str> {
    let UndoTransactionToken { tab_index, before } = token;
    let tab = tabs
        .get_mut(tab_index)
        .filter(|tab| tab.tab_uid == before.tab_uid)?;
    *tab = *before;
    Some("已回滚事务，模型已恢复至操作前状态")
}

pub(crate) struct SavedBatchCow {
    pub tab_uid: u64,
    pub pre_doc: Arc<PvDocument>,
    pub pre_scene: Arc<pv_kernel::EvaluatedScene>,
    pub pre_quote_cache: Option<Arc<pv_fab_quote::QuoteReport>>,
    pub pre_coalesce: Option<(String, Option<std::time::Instant>, u64)>,
    pub saved_undo: VecDeque<Arc<PvDocument>>,
    pub saved_redo: VecDeque<Arc<PvDocument>>,
    pub saved_undo_labels: VecDeque<OperationHistoryEntry>,
    pub saved_redo_labels: VecDeque<OperationHistoryEntry>,
}

pub(crate) fn begin_batch_cow(tab: &mut DocumentTab) -> SavedBatchCow {
    let saved = SavedBatchCow {
        tab_uid: tab.tab_uid,
        pre_doc: Arc::new(tab.doc.clone()),
        pre_scene: Arc::clone(&tab.scene),
        pre_quote_cache: tab.quote_cache.clone(),
        pre_coalesce: tab.undo_coalesce.clone(),
        saved_undo: std::mem::take(&mut tab.undo_stack),
        saved_redo: std::mem::take(&mut tab.redo_stack),
        saved_undo_labels: std::mem::take(&mut tab.undo_labels),
        saved_redo_labels: std::mem::take(&mut tab.redo_labels),
    };
    tab.suspend_rebuild();
    saved
}

pub(crate) fn restore_batch_cow(tab: &mut DocumentTab, saved: SavedBatchCow) {
    tab.doc = (*saved.pre_doc).clone();
    tab.scene = saved.pre_scene;
    tab.quote_cache = saved.pre_quote_cache;
    tab.undo_coalesce = saved.pre_coalesce;
    tab.undo_stack = saved.saved_undo;
    tab.redo_stack = saved.saved_redo;
    tab.undo_labels = saved.saved_undo_labels;
    tab.redo_labels = saved.saved_redo_labels;
}

pub(crate) fn commit_batch_cow(
    tab: &mut DocumentTab,
    mut saved: SavedBatchCow,
    label: &str,
    source: &str,
    step_count: usize,
) {
    if tab.doc == *saved.pre_doc {
        tab.undo_stack = saved.saved_undo;
        tab.redo_stack = saved.saved_redo;
        tab.undo_labels = saved.saved_undo_labels;
        tab.redo_labels = saved.saved_redo_labels;
        tab.undo_coalesce = saved.pre_coalesce;
        return;
    }
    if saved.saved_undo.len() >= 64 {
        let _ = saved.saved_undo.pop_front();
        let _ = saved.saved_undo_labels.pop_front();
        tab.undo_cap_dropped = true;
    }
    saved.saved_undo.push_back(saved.pre_doc);
    let seq = tab.next_history_seq();
    let lbl = if label.trim().is_empty() {
        "批量建模"
    } else {
        label.trim()
    };
    saved.saved_undo_labels.push_back(OperationHistoryEntry {
        seq,
        label: lbl.to_string(),
        summary: format!("批量事务({step_count} 项)"),
        source: source.to_string(),
        touched_node: None,
    });
    tab.undo_stack = saved.saved_undo;
    tab.undo_labels = saved.saved_undo_labels;
    tab.redo_stack.clear();
    tab.redo_labels.clear();
    tab.undo_coalesce = None;
    tab.rebuild_scene();
}

#[cfg(test)]
mod tests {
    use crate::{EngineCommand, PvEngine};

    #[test]
    fn operation_history_stays_aligned_across_dispatch_undo_redo_and_tx() -> Result<(), String> {
        let mut engine = PvEngine::new();
        let meta = engine
            .current()
            .ok_or_else(|| "应有初始文档".to_string())?
            .doc
            .meta
            .clone();

        engine.set_ai_history_scope(true);
        let _ = engine.try_dispatch(EngineCommand::UpdateProjectMeta { meta });
        engine.set_ai_history_scope(false);

        let tab = engine.current().ok_or_else(|| "doc missing".to_string())?;
        assert_eq!(tab.undo_depth(), 1);
        assert_eq!(tab.history_count(), 1);
        let last = tab
            .operation_history()
            .next_back()
            .ok_or_else(|| "history entry missing".to_string())?;
        assert_eq!(last.label, "修改工况参数");
        assert_eq!(last.source, "AI");
        assert_eq!(tab.last_undo_label(), Some("修改工况参数"));

        let _ = engine.try_dispatch(EngineCommand::Undo);
        let tab = engine.current().ok_or_else(|| "doc missing".to_string())?;
        assert_eq!(tab.undo_depth(), 0);
        assert_eq!(tab.history_count(), 0);
        assert_eq!(tab.redo_depth(), 1);
        assert_eq!(tab.last_redo_label(), Some("修改工况参数"));

        let _ = engine.try_dispatch(EngineCommand::Redo);
        let tab = engine.current().ok_or_else(|| "doc missing".to_string())?;
        assert_eq!(tab.undo_depth(), 1);
        assert_eq!(tab.history_count(), 1);

        // 事务回滚时，历史流水长度保持不动
        let tok = engine
            .begin_undo_transaction()
            .ok_or_else(|| "tx failed".to_string())?;
        let _ = engine.try_dispatch(EngineCommand::AutoAssignColors);
        assert!(engine.rollback_undo_transaction(tok));
        let tab = engine.current().ok_or_else(|| "doc missing".to_string())?;
        assert_eq!(tab.undo_depth(), 1);
        assert_eq!(tab.history_count(), 1);
        Ok(())
    }

    #[test]
    fn manufacturing_status_updates_branch_history_only_after_validation() -> Result<(), String> {
        use pv_model::{MfgStage, MfgStatus};
        let mut engine = PvEngine::new();
        let main = engine
            .current()
            .ok_or("missing tab")?
            .doc
            .assemblies
            .iter()
            .flat_map(|assembly| &assembly.main_chain)
            .find(|main| !main.attachments.is_empty())
            .ok_or("missing main with attachment")?;
        let attachment = main.attachments.first().ok_or("missing attachment")?;
        let nodes = [
            (main.id, main.mfg.clone()),
            (attachment.id, attachment.mfg.clone()),
        ];
        let node_status = |engine: &PvEngine, id| {
            let tab = engine.current()?;
            tab.doc
                .find_main(id)
                .map(|n| n.mfg.clone())
                .or_else(|| tab.doc.find_attachment(id).map(|n| n.mfg.clone()))
        };
        let dispatch =
            |engine: &mut PvEngine, cmd| engine.try_dispatch(cmd).map_err(|e| e.to_string());
        let mfg = MfgStatus {
            stage: MfgStage::Inspected,
            operator: "检验组".to_string(),
            heat_no: "H-2026".to_string(),
            remark: "检验记录已核对".to_string(),
        };
        dispatch(
            &mut engine,
            EngineCommand::SaveCheckpoint {
                label: "可重做快照".to_string(),
            },
        )?;
        dispatch(&mut engine, EngineCommand::Undo)?;
        for (node_id, before) in nodes {
            let tab = engine.current().ok_or("missing tab")?;
            let before_depth = tab.undo_depth();
            let redo_label = tab.last_redo_label().map(str::to_string);
            assert_eq!(tab.redo_depth(), 1);
            assert!(matches!(
                engine.try_dispatch(EngineCommand::UpdateMfgStatus {
                    node_id: u64::MAX,
                    mfg: mfg.clone()
                }),
                Err(crate::EngineError::NotFound { .. })
            ));
            let tab = engine.current().ok_or("missing tab")?;
            assert_eq!(tab.undo_depth(), before_depth);
            assert_eq!(tab.redo_depth(), 1);
            assert_eq!(tab.last_redo_label(), redo_label.as_deref());

            dispatch(
                &mut engine,
                EngineCommand::UpdateMfgStatus {
                    node_id,
                    mfg: mfg.clone(),
                },
            )?;
            let tab = engine.current().ok_or("missing tab")?;
            assert_eq!(tab.undo_depth(), before_depth + 1);
            assert_eq!(tab.redo_depth(), 0);
            assert!(tab.doc.dirty);
            assert_eq!(
                tab.operation_history()
                    .next_back()
                    .and_then(|entry| entry.touched_node),
                Some(node_id)
            );
            assert_eq!(node_status(&engine, node_id), Some(mfg.clone()));
            dispatch(&mut engine, EngineCommand::Undo)?;
            assert_eq!(node_status(&engine, node_id), Some(before));
            dispatch(&mut engine, EngineCommand::Redo)?;
            assert_eq!(node_status(&engine, node_id), Some(mfg.clone()));
            dispatch(&mut engine, EngineCommand::Undo)?;
        }
        Ok(())
    }
}
