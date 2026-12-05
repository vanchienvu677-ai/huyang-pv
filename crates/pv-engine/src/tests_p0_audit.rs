//! P0 复核修复回归测试（独立文件，避免生产模块 `tests.rs` 行数棘轮回升）。
//!
//! 覆盖：保存方案快照必须归为文档变更、置脏且可撤销。

use crate::{EngineCommand, PvEngine};

/// 保存方案快照必须置脏且可撤销；撤销后快照消失
#[test]
fn save_checkpoint_marks_dirty_and_is_undoable() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let tab = engine.current().ok_or("expected tab")?;
    assert!(!tab.doc.dirty, "初始文档应为干净");
    let depth_before = tab.undo_depth();
    assert_eq!(tab.doc.checkpoints.len(), 0);

    engine
        .try_dispatch(EngineCommand::SaveCheckpoint {
            label: "审图快照".to_string(),
        })
        .map_err(|e| e.to_string())?;

    let tab = engine.current().ok_or("expected tab")?;
    assert!(tab.doc.dirty, "保存方案快照后必须置脏，否则关闭不提示保存");
    assert_eq!(tab.doc.checkpoints.len(), 1);
    assert_eq!(
        tab.undo_depth(),
        depth_before + 1,
        "保存方案快照必须进入撤销栈"
    );

    engine
        .try_dispatch(EngineCommand::Undo)
        .map_err(|e| e.to_string())?;
    let tab = engine.current().ok_or("expected tab")?;
    assert_eq!(tab.doc.checkpoints.len(), 0, "一次撤销应移除刚保存的快照");
    Ok(())
}

/// 保存方案快照会改写文档，必须被判定为文档变更（只读权限据此拦截）
#[test]
fn save_checkpoint_is_classified_as_document_mutation() {
    assert!(
        EngineCommand::SaveCheckpoint {
            label: "x".to_string()
        }
        .is_document_mutating(),
        "保存方案快照必须被判定为文档变更命令"
    );
}
