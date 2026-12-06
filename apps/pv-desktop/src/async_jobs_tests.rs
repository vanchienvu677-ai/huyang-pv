//! 桌面端后台求值调度单元测试（第 2C-B 批返修）
//!
//! 覆盖按槽位独立代次的三元组校验：交叉派发 `QuoteRecalc` / `BomRecalc` /
//! `CappRecalc` 互不误杀；同槽后发新任务后先发旧代次回传一律判过期丢弃；
//! 旧 revision 晚到与标签页漂移的回传同样丢弃，严禁覆盖新数据。
//!
//! 注意：三类派发代次为进程级全局计数器，全部计数器相关断言必须收敛在
//! 单一测试函数内顺序执行，避免并行测试线程互相推进计数器产生竞态。

use crate::async_jobs::{latest_eval_epoch, next_eval_epoch, token_matches_active_tab};
use crate::background_tasks::TaskKind;
use pv_engine::{EvalRequestToken, PvEngine};

fn token_for(tab_uid: u64, doc_revision: u64, epoch: u64) -> EvalRequestToken {
    EvalRequestToken {
        tab_uid,
        doc_revision,
        epoch,
    }
}

#[test]
fn slot_epoch_validation_matrix() -> Result<(), String> {
    let engine = PvEngine::new();
    let tab = engine
        .current()
        .ok_or_else(|| "默认应存在激活标签页".to_string())?;

    // —— 交叉派发：先发 14 列报价（自定义单价表），未返回又先后发 BOM 与 CAPP ——
    let quote_before = latest_eval_epoch(TaskKind::QuoteRecalc);
    let capp_before = latest_eval_epoch(TaskKind::CappRecalc);
    let bom_before = latest_eval_epoch(TaskKind::BomRecalc);
    let quote_epoch = next_eval_epoch(TaskKind::QuoteRecalc);
    let bom_epoch = next_eval_epoch(TaskKind::BomRecalc);
    let capp_epoch = next_eval_epoch(TaskKind::CappRecalc);

    // 各槽位代次单调递增且互不推进
    assert!(quote_epoch > quote_before);
    assert!(bom_epoch > bom_before);
    assert!(capp_epoch > capp_before);

    // 三个在途任务按各自槽位的最新代次校验：全部放行，互不抢占
    let quote_token = token_for(tab.tab_uid, tab.scene.revision, quote_epoch);
    let bom_token = token_for(tab.tab_uid, tab.scene.revision, bom_epoch);
    let capp_token = token_for(tab.tab_uid, tab.scene.revision, capp_epoch);
    assert!(token_matches_active_tab(
        &quote_token,
        &engine,
        TaskKind::QuoteRecalc
    ));
    assert!(token_matches_active_tab(
        &bom_token,
        &engine,
        TaskKind::BomRecalc
    ));
    assert!(token_matches_active_tab(
        &capp_token,
        &engine,
        TaskKind::CappRecalc
    ));

    // 后发槽位再推进自己的代次，先发槽位的在途回传仍然放行
    let _ = next_eval_epoch(TaskKind::BomRecalc);
    let _ = next_eval_epoch(TaskKind::CappRecalc);
    assert!(
        token_matches_active_tab(&quote_token, &engine, TaskKind::QuoteRecalc),
        "BOM/CAPP 槽位推进不得误杀 QuoteRecalc 在途回传"
    );

    // —— 旧 revision 晚到与标签页漂移（任一槽位口径一致）——
    let stale_rev = token_for(tab.tab_uid, tab.scene.revision + 1, bom_epoch);
    assert!(!token_matches_active_tab(
        &stale_rev,
        &engine,
        TaskKind::BomRecalc
    ));
    let other_tab = token_for(tab.tab_uid + 1, tab.scene.revision, bom_epoch);
    assert!(!token_matches_active_tab(
        &other_tab,
        &engine,
        TaskKind::BomRecalc
    ));

    // —— 同槽重复派发（用户快速连点）：后发新代次令先发旧代次判过期丢弃 ——
    let first = next_eval_epoch(TaskKind::CappRecalc);
    let first_token = token_for(tab.tab_uid, tab.scene.revision, first);
    assert!(token_matches_active_tab(
        &first_token,
        &engine,
        TaskKind::CappRecalc
    ));
    let second = next_eval_epoch(TaskKind::CappRecalc);
    assert!(second > first, "同槽代次单调递增");
    assert!(
        !token_matches_active_tab(&first_token, &engine, TaskKind::CappRecalc),
        "同槽旧代次回传晚到必须判过期丢弃"
    );
    let second_token = token_for(tab.tab_uid, tab.scene.revision, second);
    assert!(token_matches_active_tab(
        &second_token,
        &engine,
        TaskKind::CappRecalc
    ));
    Ok(())
}
