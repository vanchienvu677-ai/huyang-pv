//! 桌面端后台求值调度单元测试（第 2C-B 批）
//!
//! 覆盖 `token_matches_active_tab` 三元组校验：旧 revision 晚到、标签页
//! 漂移、派发代次漂移的回传一律判过期丢弃，严禁覆盖新数据。

use crate::async_jobs::{latest_eval_epoch, token_matches_active_tab};
use pv_engine::{EvalRequestToken, PvEngine};

fn token_for(tab_uid: u64, doc_revision: u64, epoch: u64) -> EvalRequestToken {
    EvalRequestToken {
        tab_uid,
        doc_revision,
        epoch,
    }
}

#[test]
fn token_validation_discards_stale_results() -> Result<(), String> {
    let engine = PvEngine::new();
    let tab = engine
        .current()
        .ok_or_else(|| "默认应存在激活标签页".to_string())?;
    let epoch = latest_eval_epoch();

    // 与当前激活标签页三元组一致的回传：放行
    let fresh = token_for(tab.tab_uid, tab.scene.revision, epoch);
    assert!(token_matches_active_tab(&fresh, &engine));

    // 旧 revision 晚到（用户已改参数推进修订号）：直接丢弃
    let stale_rev = token_for(tab.tab_uid, tab.scene.revision + 1, epoch);
    assert!(!token_matches_active_tab(&stale_rev, &engine));

    // 标签页已切换（tab_uid 漂移）：丢弃
    let other_tab = token_for(tab.tab_uid + 1, tab.scene.revision, epoch);
    assert!(!token_matches_active_tab(&other_tab, &engine));

    // 新一轮派发后旧代次回传晚到：丢弃
    let stale_epoch = token_for(tab.tab_uid, tab.scene.revision, epoch.wrapping_add(1));
    assert!(!token_matches_active_tab(&stale_epoch, &engine));
    Ok(())
}

#[test]
fn eval_epoch_counter_is_monotonic() {
    let a = latest_eval_epoch();
    let b = latest_eval_epoch();
    assert!(b >= a, "派发代次只增不减");
}
