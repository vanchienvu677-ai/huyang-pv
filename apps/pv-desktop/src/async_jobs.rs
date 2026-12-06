//! 桌面端后台求值统一调度（第 2C-B 批：解除 UI 主线程同步阻塞）
//!
//! 高耗时计算（首次 14 列报价/BOM 重算、CAPP 工艺过程卡核算）统一由本模块
//! 派发到多槽位后台管线执行：主线程派发前捕获
//! [`pv_engine::EvalRequestToken`] 三元组令牌 `(tab_uid, doc_revision, epoch)`，
//! 结果回传后必须过令牌校验（[`pv_engine::EvalOutcome::apply_if_fresh`]）
//! 才允许落账；用户快速连点参数或切换标签页期间，过期旧结果一律丢弃，
//! 严禁覆盖新数据。文档快照经 `DocumentTab::background_snapshot` 构造，
//! 重型网格容器 Arc 共享零深拷贝。
//!
//! 第 2C-B 批返修：派发代次按槽位独立计数——`BomRecalc`（工程单价表）、
//! `QuoteRecalc`（14 列自定义单价表）与 `CappRecalc`（CAPP 工艺卡）三类槽位
//! 各自递增互不推进，交叉派发时先发任务的回传不再被其余槽位的新派发误杀；
//! 失败/取消回传须先确认仍归属当前激活文档，才允许写状态栏，过期取消的
//! 报错严禁覆盖新任务的「正在后台核算」提示。

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::PvStudioApp;
use crate::background_tasks::{AsyncCappPayload, AsyncQuotePayload, JobFinishedEvent, TaskKind};
use crate::project_dialogs::ProjectDialog;

/// BOM/报价核算槽位（`BomRecalc`，工程单价表版本）的派发代次计数器
static BOM_EPOCH: AtomicU64 = AtomicU64::new(0);
/// 14 列报价弹窗自定义单价表槽位（`QuoteRecalc`）的派发代次计数器
static QUOTE14_EPOCH: AtomicU64 = AtomicU64::new(0);
/// CAPP 工艺卡槽位（`CappRecalc`）的派发代次计数器
static CAPP_EPOCH: AtomicU64 = AtomicU64::new(0);

/// 求值槽位对应的派发代次计数器：按 `TaskKind` 隔离，任何一类槽位派发新
/// 任务只推进自己的代次，其余槽位的在途任务不受影响（互不挤兑）
fn slot_epoch_counter(kind: TaskKind) -> &'static AtomicU64 {
    match kind {
        TaskKind::QuoteRecalc => &QUOTE14_EPOCH,
        TaskKind::CappRecalc => &CAPP_EPOCH,
        // 工程单价表版本的 BOM/报价核算（含其他求值类槽位兜底）归 BOM 代次
        _ => &BOM_EPOCH,
    }
}

/// 取指定槽位的下一个派发代次（派发后台求值任务时调用）
pub(crate) fn next_eval_epoch(kind: TaskKind) -> u64 {
    slot_epoch_counter(kind).fetch_add(1, Ordering::Relaxed) + 1
}

/// 指定槽位当前最新派发代次（回写结果时构造校验上下文用）
#[must_use]
pub fn latest_eval_epoch(kind: TaskKind) -> u64 {
    slot_epoch_counter(kind).load(Ordering::Acquire)
}

/// 后台派发 14 列报价与 BOM 核算（BOM 明细弹窗与报价页共用的工程单价表版本）
///
/// 主线程仅做轻量状态捕获（文档克隆为参数级数据 + `Arc` 共享场景），
/// 重活全部在工作线程执行；完成回传带三元组令牌，由消费方校验后落账。
pub(crate) fn spawn_async_quote_compute(app: &mut PvStudioApp) {
    spawn_async_quote_compute_for(app, None);
}

/// 带单价表覆盖的后台报价核算派发
///
/// `profile_override` 为 `Some` 时按 14 列报价弹窗内自定义单价表核算，
/// 结果经令牌校验后只回填弹窗独立缓存，不落引擎报价缓存（避免污染按
/// 工程单价表计算的其他面板）；此类任务走独立 `QuoteRecalc` 槽位，
/// 与工程单价表版本的 `BomRecalc` 槽位互不挤兑。
pub(crate) fn spawn_async_quote_compute_for(
    app: &mut PvStudioApp,
    profile_override: Option<pv_engine::PricingProfile>,
) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let kind = if profile_override.is_some() {
        TaskKind::QuoteRecalc
    } else {
        TaskKind::BomRecalc
    };
    // 派发代次按槽位独立递增：QuoteRecalc / BomRecalc 互不推进对方代次
    let epoch = next_eval_epoch(kind);
    let token = pv_engine::EvalRequestToken {
        tab_uid: tab.tab_uid,
        doc_revision: tab.scene.revision,
        epoch,
    };
    let doc = tab.doc.clone();
    let scene = Arc::clone(&tab.scene);
    let profile = match &profile_override {
        Some(custom) => custom.clone(),
        None => tab.pricing_profile.clone(),
    };
    app.io.bg_pipeline.spawn_job_with_payload(
        kind,
        token.tab_uid,
        token.doc_revision,
        "14 列报价核算".to_string(),
        Box::new(move |cancel, progress| {
            if cancel.is_cancelled() {
                return Err("报价核算已取消".to_string());
            }
            progress.set_pct(30);
            let report = pv_engine::QuoteEngine::evaluate(&doc, &scene, &profile)
                .map_err(|e| format!("报价核算失败：{e}"))?;
            if cancel.is_cancelled() {
                return Err("报价核算已取消".to_string());
            }
            progress.set_pct(100);
            Ok((
                "后台 14 列报价与 BOM 核算完成".to_string(),
                Box::new(AsyncQuotePayload {
                    token,
                    profile_override,
                    report,
                }) as Box<dyn std::any::Any + Send>,
            ))
        }),
    );
    app.engine.status_message = "⏳ 正在后台核算 14 列报价与 BOM 明细…".to_string();
}

/// 后台派发 CAPP 制造工艺过程卡与报价联合核算（CAPP 弹窗首次打开时）
///
/// 原实现于弹窗绘制回调内同步执行 `CappEngine::generate` + `QuoteEngine::evaluate`，
/// 重型工程首开明显卡顿；现迁至后台线程，主线程仅展示「计算中…」轻量状态。
pub(crate) fn spawn_capp_process_job(app: &mut PvStudioApp) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let epoch = next_eval_epoch(TaskKind::CappRecalc);
    let token = pv_engine::EvalRequestToken {
        tab_uid: tab.tab_uid,
        doc_revision: tab.scene.revision,
        epoch,
    };
    let doc = tab.doc.clone();
    let scene = Arc::clone(&tab.scene);
    let profile = tab.pricing_profile.clone();
    app.io.bg_pipeline.spawn_job_with_payload(
        TaskKind::CappRecalc,
        token.tab_uid,
        token.doc_revision,
        "CAPP 工艺卡核算".to_string(),
        Box::new(move |cancel, progress| {
            if cancel.is_cancelled() {
                return Err("CAPP 工艺卡核算已取消".to_string());
            }
            progress.set_pct(30);
            let card = pv_engine::CappEngine::generate(&doc, &scene, &profile)
                .map_err(|e| format!("CAPP 工艺卡生成失败：{e}"))?;
            let report = pv_engine::QuoteEngine::evaluate(&doc, &scene, &profile)
                .map_err(|e| format!("报价核算失败：{e}"))?;
            if cancel.is_cancelled() {
                return Err("CAPP 工艺卡核算已取消".to_string());
            }
            progress.set_pct(100);
            Ok((
                "后台 CAPP 工艺卡与报价核算完成".to_string(),
                Box::new(AsyncCappPayload {
                    token,
                    card: Arc::new(card),
                    report,
                }) as Box<dyn std::any::Any + Send>,
            ))
        }),
    );
    app.engine.status_message = "⏳ 正在后台生成 CAPP 制造工艺过程卡…".to_string();
}

/// 结果回写前的三元组令牌校验：与当前激活标签页 `(tab_uid, doc_revision)`、
/// 所属槽位最新派发代次 `epoch` 逐一比对，任何一项漂移即视为过期结果直接
/// 丢弃（引擎无激活标签页时一律视为过期）。代次按 `kind` 槽位独立取值，
/// 交叉派发其他槽位不会令本校验误杀在途回传。
#[must_use]
pub fn token_matches_active_tab(
    token: &pv_engine::EvalRequestToken,
    engine: &pv_engine::PvEngine,
    kind: TaskKind,
) -> bool {
    match pv_engine::EvalRequestContext::capture(engine, latest_eval_epoch(kind)) {
        Some(ctx) => token.is_fresh_for(&ctx),
        None => false,
    }
}

/// 失败/取消回传是否仍归属当前激活文档：仅当非主动取消、且事件的
/// `(tab_uid, doc_revision)` 与当前激活标签页一致时才允许写状态栏；
/// 过期任务（修订推进 / 切页 / 被新任务顶替）的报错一律静默丢弃，
/// 严禁覆盖新任务写入的「正在后台核算」提示
fn failure_event_is_current(app: &PvStudioApp, ev: &JobFinishedEvent) -> bool {
    !ev.cancelled
        && app.engine.current().is_some_and(|tab| {
            tab.tab_uid == ev.key.tab_uid && tab.scene.revision == ev.key.doc_revision
        })
}

/// 报价 / BOM 后台核算回传消费（`BomRecalc` 与 `QuoteRecalc` 槽位共用）
///
/// 回写前严格校验三元组令牌：旧 revision 晚到或非最新派发代次的回传一律
/// 丢弃，严禁覆盖新数据。带自定义单价表覆盖（`profile_override`）的回传只
/// 回填 14 列报价弹窗独立缓存，不落引擎报价缓存；工程单价表版本则经引擎
/// `apply_async_quote_if_matching` 双重校验后落账。
pub(crate) fn consume_quote_result(
    app: &mut PvStudioApp,
    ev: JobFinishedEvent,
    mut payload: Option<AsyncQuotePayload>,
) {
    if let (Ok(_), Some(p)) = (&ev.outcome, payload.as_mut())
        && token_matches_active_tab(&p.token, &app.engine, ev.kind)
    {
        if let Some(p14) = p.profile_override.take() {
            // 14 列报价弹窗自定义单价表版本：只回填弹窗独立缓存
            if let Some(ProjectDialog::Quote14 { profile, cache, .. }) =
                &mut app.dialogs.project_dialog
                && *profile == p14
                && let Some(c) = cache.as_mut()
                && c.tab_uid == ev.key.tab_uid
                && c.scene_revision == ev.key.doc_revision
            {
                c.report = Some(Arc::new(p.report.clone()));
                app.engine.status_message = "14 列报价（弹窗自定义单价表）核算完成".to_string();
            }
        } else {
            let _ = app.engine.apply_async_quote_if_matching(
                ev.key.tab_uid,
                ev.key.doc_revision,
                p.report.clone(),
            );
        }
    } else if let Err(err) = &ev.outcome {
        // 失败回传先确认归属：主动取消或过期任务（修订推进/切页/被顶替）的
        // 报错不得覆盖新任务写入的「正在后台核算」提示
        if failure_event_is_current(app, &ev) {
            app.engine.status_message = err.clone();
        }
    }
}

/// CAPP 工艺卡后台核算回传消费（三元组令牌校验，过期回传直接丢弃）
pub(crate) fn consume_capp_result(
    app: &mut PvStudioApp,
    ev: JobFinishedEvent,
    payload: Option<AsyncCappPayload>,
) {
    if let (Ok(_), Some(p)) = (&ev.outcome, payload)
        && token_matches_active_tab(&p.token, &app.engine, ev.kind)
    {
        let AsyncCappPayload {
            token,
            card,
            report,
        } = p;
        if let Some(ProjectDialog::CappAndWelds { cache }) = &mut app.dialogs.project_dialog
            && let Some(c) = cache.as_mut()
            && c.tab_uid == token.tab_uid
            && c.scene_revision == token.doc_revision
        {
            c.data = Some((card, Arc::new(report)));
            if app
                .engine
                .current()
                .is_some_and(|t| t.tab_uid == token.tab_uid)
            {
                app.engine.status_message = "CAPP 制造工艺过程卡已就绪".to_string();
            }
        }
    } else if let Err(err) = &ev.outcome {
        // 失败回传先确认归属：主动取消或过期任务的报错不得覆盖新任务的
        // 「正在后台生成 CAPP…」提示
        if failure_event_is_current(app, &ev) {
            app.engine.status_message = err.clone();
        }
    }
}
