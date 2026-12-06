//! 后台求值令牌防过期覆盖单元测试（第 2C-B 批）
//!
//! 核心语义：`(tab_uid, doc_revision, epoch)` 三元组任何一项漂移即视为过期
//! 结果，`EvalOutcome::apply_if_fresh` 必须整体丢弃，严禁覆盖新数据。

use pv_engine::{EpochCounter, EvalOutcome, EvalRequestContext, EvalRequestToken};

#[test]
fn stale_revision_one_token_is_discarded_after_revision_two() {
    // 模拟：派发时文档 revision=1，随后用户快速改参数推进到 revision=2，
    // 旧任务回传携带 revision=1 的令牌——必须判过期且不交出结果
    let token_rev1 = EvalRequestToken {
        tab_uid: 7,
        doc_revision: 1,
        epoch: 3,
    };
    let ctx_rev2 = EvalRequestContext {
        tab_uid: 7,
        doc_revision: 2,
        epoch: 3,
    };
    assert!(token_rev1.is_stale_for(&ctx_rev2));
    let outcome: EvalOutcome<&'static str> = EvalOutcome::new(token_rev1, "旧报价结果");
    assert_eq!(outcome.apply_if_fresh(Some(&ctx_rev2)), None);
}

#[test]
fn stale_epoch_and_switched_tab_tokens_are_discarded() {
    let ctx = EvalRequestContext {
        tab_uid: 9,
        doc_revision: 42,
        epoch: 10,
    };
    // 同标签同修订但派发代次已推进（新一轮派发后旧回传晚到）
    let old_epoch = EvalRequestToken {
        tab_uid: 9,
        doc_revision: 42,
        epoch: 9,
    };
    assert!(old_epoch.is_stale_for(&ctx));
    // 标签页切换后（tab_uid 漂移）旧结果同样不得回写
    let other_tab = EvalRequestToken {
        tab_uid: 8,
        doc_revision: 42,
        epoch: 10,
    };
    assert!(other_tab.is_stale_for(&ctx));
    // 无激活标签页（全部关闭）时一律丢弃
    let matching = EvalRequestToken {
        tab_uid: 9,
        doc_revision: 42,
        epoch: 10,
    };
    assert_eq!(
        EvalOutcome::new(matching, "结果").apply_if_fresh(None),
        None::<&str>
    );
}

#[test]
fn fresh_token_and_epoch_counter_semantics() -> Result<(), String> {
    let ctx = EvalRequestContext {
        tab_uid: 1,
        doc_revision: 5,
        epoch: 2,
    };
    let fresh = EvalRequestToken {
        tab_uid: 1,
        doc_revision: 5,
        epoch: 2,
    };
    assert!(fresh.is_fresh_for(&ctx));
    assert!(!fresh.is_stale_for(&ctx));
    let outcome: EvalOutcome<u32> = EvalOutcome::new(fresh, 7);
    assert_eq!(outcome.apply_if_fresh(Some(&ctx)), Some(7));

    // 代次计数器单调递增，且上下文捕获与激活标签页一致
    let counter = EpochCounter::new();
    let e1 = counter.next();
    let e2 = counter.next();
    assert!(e2 > e1);
    let engine = pv_engine::PvEngine::new();
    let tab = engine
        .current()
        .ok_or_else(|| "默认工程应存在激活标签页".to_string())?;
    let captured = EvalRequestContext::capture(&engine, e2)
        .ok_or_else(|| "存在激活标签页时应可捕获上下文".to_string())?;
    assert_eq!(captured.tab_uid, tab.tab_uid);
    assert_eq!(captured.doc_revision, tab.scene.revision);
    Ok(())
}
