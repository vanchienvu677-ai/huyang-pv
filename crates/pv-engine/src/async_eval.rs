//! 统一后台求值令牌与轻量快照（第 2C-B 批：解除 UI 主线程同步阻塞）
//!
//! 所有高耗时后台计算（首次 BOM/报价重算、CAPP 工艺卡、2D 工程图预览、
//! STEP/DXF/PDF 导出）统一使用 [`EvalRequestToken`] 三元组令牌
//! `(tab_uid, doc_revision, epoch)` 标识目标状态；结果回写 UI 前必须与
//! 当前激活标签页的三元组逐一比对，用户快速连点参数或切换标签页期间，
//! 过期旧结果一律丢弃，严禁覆盖新数据。
//!
//! 同时提供 [`DocumentTab::background_snapshot`]：导出与后台求值共用轻量
//! 不可变输入快照，重型网格容器（参考底模、导入 B-Rep）在 `DocumentTab`
//! 内部即以 `Arc` 共享，快照构造零深拷贝，不再在 UI 主线程整份克隆网格。

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::PvEngine;
use crate::document_tab::DocumentTab;

/// 统一后台求值任务令牌：标识一次后台计算请求的目标标签页与文档状态
///
/// - `tab_uid`：目标标签页全局唯一标识（防止同索引新标签页误收旧结果）
/// - `doc_revision`：派发时的场景修订号（文档编辑推进后旧结果作废）
/// - `epoch`：派发代次（同一标签页同一修订号下重复派发新任务时递增，
///   保证"晚到但更旧"的回传不会覆盖新一轮结果）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvalRequestToken {
    /// 目标标签页全局唯一标识
    pub tab_uid: u64,
    /// 派发时的场景修订号
    pub doc_revision: u64,
    /// 派发代次（单调递增）
    pub epoch: u64,
}

/// 求值上下文：回写结果时当前激活标签页应有的三元组状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvalRequestContext {
    /// 当前激活标签页全局唯一标识
    pub tab_uid: u64,
    /// 当前场景修订号
    pub doc_revision: u64,
    /// 当前派发代次
    pub epoch: u64,
}

impl EvalRequestContext {
    /// 以指定派发代次捕获引擎当前激活标签页的三元组上下文
    ///
    /// 引擎无激活标签页时返回 `None`（此时后台结果一律不得回写）。
    #[must_use]
    pub fn capture(engine: &PvEngine, epoch: u64) -> Option<Self> {
        engine.current().map(|tab| Self {
            tab_uid: tab.tab_uid,
            doc_revision: tab.scene.revision,
            epoch,
        })
    }
}

impl EvalRequestToken {
    /// 判断令牌是否与当前上下文完全一致（三元组逐一比对，任何一项漂移即过期）
    #[must_use]
    pub fn is_fresh_for(&self, ctx: &EvalRequestContext) -> bool {
        self.tab_uid == ctx.tab_uid
            && self.doc_revision == ctx.doc_revision
            && self.epoch == ctx.epoch
    }

    /// 判断令牌是否已过期（与 [`EvalRequestToken::is_fresh_for`] 互为反义）
    #[must_use]
    pub fn is_stale_for(&self, ctx: &EvalRequestContext) -> bool {
        !self.is_fresh_for(ctx)
    }
}

/// 进程级单调派发代次计数器（同一槽位重复派发新任务时递增）
///
/// 桌面端槽位管线自带 `generation` 时可直接复用该值；无代次来源的调用方
/// 用本计数器派生。
#[derive(Debug, Default)]
pub struct EpochCounter(AtomicU64);

impl EpochCounter {
    /// 创建从 0 起算的代次计数器
    #[must_use]
    pub fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    /// 取下一个派发代次（跨线程单调递增）
    pub fn next(&self) -> u64 {
        self.0.fetch_add(1, Ordering::Relaxed) + 1
    }
}

/// 后台求值结果回传载荷：令牌 + 计算结果（回写前必须过令牌校验）
#[derive(Debug)]
pub struct EvalOutcome<T> {
    /// 派发时捕获的令牌
    pub token: EvalRequestToken,
    /// 后台线程计算结果
    pub result: T,
}

impl<T> EvalOutcome<T> {
    /// 封装后台结果与令牌
    #[must_use]
    pub fn new(token: EvalRequestToken, result: T) -> Self {
        Self { token, result }
    }

    /// 结果回写前的唯一入口：令牌与当前上下文一致才交出结果，否则整体丢弃
    ///
    /// `ctx` 传 `None` 表示当前无激活标签页（如全部标签页已关闭），结果一律丢弃。
    #[must_use]
    pub fn apply_if_fresh(self, ctx: Option<&EvalRequestContext>) -> Option<T> {
        let ctx = ctx?;
        if self.token.is_fresh_for(ctx) {
            Some(self.result)
        } else {
            None
        }
    }
}

impl DocumentTab {
    /// 构造后台求值/导出专用轻量不可变快照
    ///
    /// 参考底模与导入 B-Rep 网格容器在 `DocumentTab` 内部以 `Arc` 共享，
    /// 本快照构造对重型网格零深拷贝；场景与报价缓存亦为 `Arc` 引用计数。
    /// UI 主线程派发后台任务时应使用本快照替代整份深拷贝。
    #[must_use]
    pub fn background_snapshot(&self) -> Self {
        self.clone()
    }

    /// 导出线程所需的只读共享场景引用（`Arc` 零拷贝）
    #[must_use]
    pub fn shared_scene(&self) -> Arc<pv_kernel::EvaluatedScene> {
        // 场景本身就是 Arc 共享，仅做引用计数提升
        Arc::clone(&self.scene)
    }
}
