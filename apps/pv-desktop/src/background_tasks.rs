//! 多槽位可取消异步后台任务管线（`TaskKind` × `doc_revision` + `CancellationToken`）
//!
//! 票4 T4-C：在 Phase 2-1 单槽 `BackupFinished` 管线基础上升级为
//! `HashMap<TaskKind, ActiveJob>` 多槽位调度——每类重活（STEP/DXF/DWG/交付包导出、
//! 大文件/多文件加载、目录扫描、2D 预览重建、BOM/强度重算、文档备份）各占独立槽位，
//! 互不挤兑；每槽携带启动时的 `tab_uid + doc_revision`，文档推进或用户切页即触发
//! 协作式取消令牌并丢弃过期回传；进度百分比供状态栏非阻塞展示（不阻塞 UI 主线程）。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

/// 协作式取消令牌（跨线程安全，零锁开销）
#[derive(Debug, Clone, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    /// 创建未取消的新令牌
    #[must_use]
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    /// 发出取消信号
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    /// 判断是否已收到取消信号
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// 后台任务进度上报句柄（0~100 百分比，原子读写，UI 每帧非阻塞轮询）
#[derive(Clone, Debug, Default)]
pub struct JobProgress(Arc<AtomicU8>);

impl JobProgress {
    /// 上报进度百分比（超出 100 钳位）
    pub fn set_pct(&self, pct: u8) {
        self.0.store(pct.min(100), Ordering::Release);
    }

    /// 读取当前进度百分比
    #[must_use]
    pub fn pct(&self) -> u8 {
        self.0.load(Ordering::Acquire).min(100)
    }
}

/// 后台任务槽位类别（每类重活一个槽位，同类新任务顶替旧任务）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TaskKind {
    /// 文档自动/手动备份（Phase 2-1 原槽位）
    Backup,
    /// STEP 三维模型导出
    StepExport,
    /// DXF 二维工程图导出
    DxfExport,
    /// DWG 二维工程图导出
    DwgExport,
    /// 离线看图包 / 交付包导出
    PackageExport,
    /// 单个大文件加载（.pvdoc/.ghpv 等）
    BigFileLoad,
    /// 多文件批量加载（拖拽/批量导入）
    MultiFileLoad,
    /// 目录扫描（批量入库前预扫）
    DirScan,
    /// 2D 预览重建（弹窗图纸预览等）
    Preview2DRebuild,
    /// BOM 明细重算
    BomRecalc,
    /// 14 列报价重算（弹窗自定义单价表版本，独立槽位避免与 BOM 重算互顶）
    QuoteRecalc,
    /// CAPP 制造工艺过程卡与报价联合重算（第 2C-B 批新增槽位）
    CappRecalc,
    /// 强度/公式重算
    StrengthRecalc,
}

impl TaskKind {
    /// 状态栏展示用的任务类别短名（遵守 AGENTS.md 第 14 条行业通用用词）
    #[must_use]
    pub fn display_name(self) -> &'static str {
        match self {
            TaskKind::Backup => "文档备份",
            TaskKind::StepExport => "STEP 导出",
            TaskKind::DxfExport => "DXF 导出",
            TaskKind::DwgExport => "DWG 导出",
            TaskKind::PackageExport => "交付包导出",
            TaskKind::BigFileLoad => "文件加载",
            TaskKind::MultiFileLoad => "批量加载",
            TaskKind::DirScan => "目录扫描",
            TaskKind::Preview2DRebuild => "2D 预览重建",
            TaskKind::BomRecalc => "BOM 重算",
            TaskKind::QuoteRecalc => "报价重算",
            TaskKind::CappRecalc => "工艺卡核算",
            TaskKind::StrengthRecalc => "强度重算",
        }
    }
}

/// 后台任务版本签名（确保过期任务回传不污染新文档状态）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundTaskKey {
    pub tab_uid: u64,
    pub doc_revision: u64,
    pub generation: u64,
}

/// 后台管线完成事件（旧入口 `poll()` 消费的备份结构化回传）
#[derive(Debug)]
pub enum BackgroundJobResult {
    /// 后台文档自动/手动备份完成
    BackupFinished {
        key: BackgroundTaskKey,
        path: String,
        bytes: usize,
        manual: bool,
        result: Result<(), String>,
    },
}

/// 通用后台任务完成消息（槽位通道载荷）
enum JobMessage {
    /// 备份槽位的结构化回传（保持旧 `poll()` 消费契约不变）
    Backup(BackgroundJobResult),
    /// 通用任务回传：Ok(完成说明) / Err(失败或取消原因) + 可选类型安全扩展载荷
    Generic {
        outcome: Result<String, String>,
        cancelled: bool,
        payload: Option<Box<dyn std::any::Any + Send>>,
    },
}

/// 每帧非阻塞轮询得到的一条任务完成事件（供状态栏与结果落账消费）
pub struct JobFinishedEvent {
    pub kind: TaskKind,
    pub key: BackgroundTaskKey,
    pub label: String,
    /// Ok(完成说明) / Err(失败原因)
    pub outcome: Result<String, String>,
    /// 任务因取消令牌提前退出（而非自然完成）
    pub cancelled: bool,
    /// 备份槽位专用结构化回传（其余槽位为 `None`）
    pub backup: Option<BackgroundJobResult>,
    payload: Option<Box<dyn std::any::Any + Send>>,
}

impl std::fmt::Debug for JobFinishedEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobFinishedEvent")
            .field("kind", &self.kind)
            .field("key", &self.key)
            .field("label", &self.label)
            .field("outcome", &self.outcome)
            .field("cancelled", &self.cancelled)
            .field("has_payload", &self.payload.is_some())
            .finish()
    }
}

impl JobFinishedEvent {
    /// 按类型取出后台工作线程回传的结构化数据（消耗即释放，避免克隆）
    pub fn take_payload<T: 'static>(&mut self) -> Option<T> {
        let boxed = self.payload.take()?;
        boxed.downcast::<T>().ok().map(|v| *v)
    }
}

/// 状态栏展示用的进行中任务快照
#[derive(Debug, Clone)]
pub struct ActiveJobStatus {
    pub kind: TaskKind,
    pub label: String,
    pub tab_uid: u64,
    pub doc_revision: u64,
    /// 已运行秒数（向下取整）
    pub elapsed_secs: u64,
    /// 0~100 进度百分比（未上报时为 0）
    pub progress_pct: u8,
}

/// 后台任务执行体：轮询取消令牌 + 上报进度，返回完成说明或失败原因
pub type BackgroundJobFn =
    Box<dyn FnOnce(&CancellationToken, &JobProgress) -> Result<String, String> + Send>;

/// 附带类型擦除结果载荷的后台任务执行体（供大文件加载、2D 图纸重建、目录扫描、报价/强度重算回传）
pub type BackgroundPayloadJobFn = Box<
    dyn FnOnce(
            &CancellationToken,
            &JobProgress,
        ) -> Result<(String, Box<dyn std::any::Any + Send>), String>
        + Send,
>;

/// 异步单个工程文件加载完成载荷（`TaskKind::BigFileLoad`）
pub struct AsyncTabLoadedPayload {
    pub path: String,
    pub tab: Box<pv_engine::DocumentTab>,
    pub message: String,
}

/// 异步多文件批量加载完成载荷（`TaskKind::MultiFileLoad`）
pub struct AsyncMultiLoadedPayload {
    pub loaded: Vec<(String, pv_engine::DocumentTab, String)>,
    pub errors: Vec<String>,
}

/// 异步递归目录扫描结果载荷（`TaskKind::DirScan`）
pub struct AsyncDirScanPayload {
    pub dir_path: String,
    pub models: Vec<String>,
    pub ref_meshes: Vec<String>,
    pub ai_conds: Vec<String>,
    pub open_loaded_batch: bool,
}

/// 异步 14 列报价与 BOM 核算完成载荷（`TaskKind::BomRecalc`）
///
/// `token` 为派发时捕获的三元组令牌 `(tab_uid, doc_revision, epoch)`，
/// 消费方回写引擎报价缓存前必须校验令牌与当前状态一致，过期结果一律丢弃
pub struct AsyncQuotePayload {
    /// 派发时捕获的三元组令牌
    pub token: pv_engine::EvalRequestToken,
    /// 弹窗自定义单价表覆盖（Some 时结果回填 14 列报价弹窗独立缓存，不落引擎缓存）
    pub profile_override: Option<pv_engine::PricingProfile>,
    pub report: pv_engine::QuoteReport,
}

/// 异步 CAPP 制造工艺过程卡与 14 列报价联合核算完成载荷（`TaskKind::CappRecalc`）
///
/// `token` 语义同 [`AsyncQuotePayload`]：回写弹窗缓存前必须过三元组令牌校验
pub struct AsyncCappPayload {
    /// 派发时捕获的三元组令牌
    pub token: pv_engine::EvalRequestToken,
    /// 工艺过程卡
    pub card: Arc<pv_engine::CappProcessCard>,
    /// 14 列报价核算报告
    pub report: pv_engine::QuoteReport,
}

/// 异步 GB/T 150 整机强度计算完成载荷（`TaskKind::StrengthRecalc`）
pub struct AsyncStrengthPayload {
    pub tab_uid: u64,
    pub scene_revision: u64,
    pub hazard_group: pv_engine::MediumHazardGroup,
    pub check_full_vacuum: bool,
    pub report: Arc<pv_engine::StrengthCalcReport>,
}

/// 异步 2D 工程图纸预览重建载荷（`TaskKind::Preview2DRebuild`）
pub struct AsyncPreview2DPayload {
    pub cache: Box<crate::drawing_2d_preview::Drawing2DPreviewCache>,
    pub part_nos: Vec<String>,
}

/// 单个槽位的在途任务
struct ActiveJob {
    kind: TaskKind,
    key: BackgroundTaskKey,
    label: String,
    started_at: Instant,
    token: CancellationToken,
    progress: JobProgress,
    rx: Receiver<JobMessage>,
}

/// 槽位工作体：launch 组装好版本签名后传入；返回待发送的槽位消息
type WorkerFn =
    Box<dyn FnOnce(&CancellationToken, &JobProgress, BackgroundTaskKey) -> JobMessage + Send>;

/// 桌面端多槽位后台任务调度管线
#[derive(Default)]
pub struct BackgroundTaskPipeline {
    next_generation: u64,
    jobs: HashMap<TaskKind, ActiveJob>,
}

impl std::fmt::Debug for BackgroundTaskPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut kinds: Vec<TaskKind> = self.jobs.keys().copied().collect();
        kinds.sort_unstable();
        f.debug_struct("BackgroundTaskPipeline")
            .field("next_generation", &self.next_generation)
            .field("active_kinds", &kinds)
            .finish()
    }
}

impl BackgroundTaskPipeline {
    /// 当前是否有后台备份在跑（旧入口兼容：`main.rs` 用它驱动重绘节拍）
    #[must_use]
    pub fn has_active_backup(&self) -> bool {
        self.jobs.contains_key(&TaskKind::Backup)
    }

    /// 任一后台槽位是否仍在运行（主循环用于驱动状态栏计时与结果轮询）
    #[must_use]
    pub fn has_active_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// 查询指定槽位当前绑定的 `(tab_uid, doc_revision)`，用于避免同版本任务每帧重复派发
    #[must_use]
    pub fn active_job_revision(&self, kind: TaskKind) -> Option<(u64, u64)> {
        self.jobs
            .get(&kind)
            .map(|job| (job.key.tab_uid, job.key.doc_revision))
    }

    /// 当激活文档变化时取消过时的自动备份任务（旧入口兼容）
    pub fn cancel_stale_auto_backup(&mut self, tab_uid: u64, doc_revision: u64) {
        if let Some(job) = self.jobs.get(&TaskKind::Backup)
            && (job.key.tab_uid != tab_uid || job.key.doc_revision != doc_revision)
        {
            if let Some(job) = self.jobs.remove(&TaskKind::Backup) {
                job.token.cancel();
            }
        }
    }

    /// 文档切换或 revision 推进时取消全部过期槽位（携带 `tab_uid + doc_revision` 校验）
    pub fn cancel_stale(&mut self, tab_uid: u64, doc_revision: u64) {
        let stale: Vec<TaskKind> = self
            .jobs
            .values()
            .filter(|job| job.key.tab_uid != tab_uid || job.key.doc_revision != doc_revision)
            .map(|job| job.kind)
            .collect();
        for kind in stale {
            self.cancel_job(kind);
        }
    }

    /// 按当前打开的多标签页 `(tab_uid, doc_revision)` 集合清理已过期文档绑定任务：
    /// `tab_uid == 0` 视为跨标签页全局任务（如打开/扫描），不随切页取消；某标签关闭或其
    /// `doc_revision` 推进时，该标签名下的过期任务立即置取消令牌并移出管线。
    pub fn cancel_stale_for_open_tabs(&mut self, open_tabs: &[(u64, u64)]) {
        let stale: Vec<TaskKind> = self
            .jobs
            .values()
            .filter(|job| {
                job.key.tab_uid != 0
                    && !open_tabs
                        .iter()
                        .any(|&(uid, rev)| uid == job.key.tab_uid && rev == job.key.doc_revision)
            })
            .map(|job| job.kind)
            .collect();
        for kind in stale {
            self.cancel_job(kind);
        }
    }

    /// 取消并移除指定槽位（工作线程随后醒来检测令牌，不再回传）
    pub fn cancel_job(&mut self, kind: TaskKind) {
        if let Some(job) = self.jobs.remove(&kind) {
            job.token.cancel();
        }
    }

    /// 状态栏消费：当前全部进行中任务的快照（非阻塞，原子读进度）
    #[must_use]
    pub fn active_jobs(&self) -> Vec<ActiveJobStatus> {
        let mut out: Vec<ActiveJobStatus> = self
            .jobs
            .values()
            .map(|job| ActiveJobStatus {
                kind: job.kind,
                label: job.label.clone(),
                tab_uid: job.key.tab_uid,
                doc_revision: job.key.doc_revision,
                elapsed_secs: job.started_at.elapsed().as_secs(),
                progress_pct: job.progress.pct(),
            })
            .collect();
        out.sort_by_key(|s| s.kind);
        out
    }

    /// 通用后台任务入口：将 STEP/DXF/DWG/交付包导出等迁至后台工作线程；同类槽位已有任务时取消旧任务。
    pub fn spawn_job(
        &mut self,
        kind: TaskKind,
        tab_uid: u64,
        doc_revision: u64,
        label: String,
        job: BackgroundJobFn,
    ) {
        self.launch(
            kind,
            tab_uid,
            doc_revision,
            label,
            Box::new(move |token, progress, _key| {
                let outcome = job(token, progress);
                let cancelled = token.is_cancelled();
                JobMessage::Generic {
                    outcome,
                    cancelled,
                    payload: None,
                }
            }),
        );
    }

    /// 带结果载荷的后台任务入口（大文件/多文件加载、目录扫描、2D 预览重建、BOM/强度重算）
    pub fn spawn_job_with_payload(
        &mut self,
        kind: TaskKind,
        tab_uid: u64,
        doc_revision: u64,
        label: String,
        job: BackgroundPayloadJobFn,
    ) {
        self.launch(
            kind,
            tab_uid,
            doc_revision,
            label,
            Box::new(move |token, progress, _key| {
                let (outcome, payload) = match job(token, progress) {
                    Ok((msg, data)) => (Ok(msg), Some(data)),
                    Err(err) => (Err(err), None),
                };
                let cancelled = token.is_cancelled();
                JobMessage::Generic {
                    outcome,
                    cancelled,
                    payload,
                }
            }),
        );
    }

    /// 在后台线程中异步序列化并原子写盘备份，同时清理超过 10 份的历史备份（旧入口兼容）
    pub fn spawn_backup(
        &mut self,
        tab_uid: u64,
        doc_revision: u64,
        backup_dir: PathBuf,
        safe_tag: String,
        doc: pv_model::PvDocument,
        manual: bool,
    ) {
        self.launch(
            TaskKind::Backup,
            tab_uid,
            doc_revision,
            format!("文档备份 {safe_tag}"),
            Box::new(move |token, _progress, key| {
                let res = run_backup_task(token, &backup_dir, &safe_tag, &doc);
                let (path, bytes, status) = match res {
                    Ok((p, b)) => (p, b, Ok(())),
                    Err(err) => (String::new(), 0, Err(err)),
                };
                JobMessage::Backup(BackgroundJobResult::BackupFinished {
                    key,
                    path,
                    bytes,
                    manual,
                    result: status,
                })
            }),
        );
    }

    /// 槽位启动共用骨架：顶替旧任务 → 递增 generation → 起线程（失败回退错误回传，不静默丢）
    fn launch(
        &mut self,
        kind: TaskKind,
        tab_uid: u64,
        doc_revision: u64,
        label: String,
        worker: WorkerFn,
    ) {
        if let Some(prev) = self.jobs.remove(&kind) {
            prev.token.cancel();
        }
        self.next_generation = self.next_generation.saturating_add(1);
        let key = BackgroundTaskKey {
            tab_uid,
            doc_revision,
            generation: self.next_generation,
        };
        let token = CancellationToken::new();
        let progress = JobProgress::default();
        let worker_token = token.clone();
        let worker_progress = progress.clone();
        let (tx, rx) = mpsc::channel();

        let spawn_res = std::thread::Builder::new()
            .name(format!("pv-bg-{}", kind.display_name()))
            .spawn(move || {
                let msg = worker(&worker_token, &worker_progress, key);
                // 发送前复查取消令牌：取消的任务不得回传污染新一轮管线
                if worker_token.is_cancelled() {
                    return;
                }
                let _ = tx.send(msg);
            });

        let rx = match spawn_res {
            Ok(_) => rx,
            Err(err) => {
                // 线程创建受限时回退错误回传（与旧管线语义一致，不静默丢任务）
                let (fallback_tx, fallback_rx) = mpsc::channel();
                let _ = fallback_tx.send(JobMessage::Generic {
                    outcome: Err(format!("启动后台线程失败: {err}")),
                    cancelled: false,
                    payload: None,
                });
                fallback_rx
            }
        };
        self.jobs.insert(
            kind,
            ActiveJob {
                kind,
                key,
                label,
                started_at: Instant::now(),
                token,
                progress,
                rx,
            },
        );
    }

    /// 每帧非阻塞轮询已完成的后台任务，仅返回与当前 `generation` 匹配的有效备份结果（旧入口兼容）
    pub fn poll(&mut self) -> Vec<BackgroundJobResult> {
        let mut results = Vec::new();
        let Some(job) = self.jobs.get(&TaskKind::Backup) else {
            return results;
        };
        let expected_gen = job.key.generation;
        match job.rx.try_recv() {
            Ok(JobMessage::Backup(res)) => {
                self.jobs.remove(&TaskKind::Backup);
                let matches = match &res {
                    BackgroundJobResult::BackupFinished { key, .. } => {
                        key.generation == expected_gen
                    }
                };
                if matches {
                    results.push(res);
                }
            }
            Ok(JobMessage::Generic { .. }) => {
                // 备份槽位出现通用消息属异常回退路径，按槽位结束处理
                self.jobs.remove(&TaskKind::Backup);
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.jobs.remove(&TaskKind::Backup);
            }
        }
        results
    }

    /// 每帧非阻塞轮询全部槽位：已完成槽位结算并移除，generation 不匹配的回传直接丢弃
    pub fn poll_jobs(&mut self) -> Vec<JobFinishedEvent> {
        let mut done_kinds: Vec<TaskKind> = Vec::new();
        let mut events = Vec::new();
        for (kind, job) in &self.jobs {
            let msg = match job.rx.try_recv() {
                Ok(msg) => msg,
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    done_kinds.push(*kind);
                    events.push(JobFinishedEvent {
                        kind: *kind,
                        key: job.key,
                        label: job.label.clone(),
                        outcome: Err(format!("{} 后台工作线程意外中断", kind.display_name())),
                        cancelled: false,
                        backup: None,
                        payload: None,
                    });
                    continue;
                }
            };
            done_kinds.push(*kind);
            let expected_gen = job.key.generation;
            let event = match msg {
                JobMessage::Backup(res) => {
                    let outcome = match &res {
                        BackgroundJobResult::BackupFinished { result, .. } => match result {
                            Ok(()) => Ok("备份完成".to_string()),
                            Err(err) => Err(err.clone()),
                        },
                    };
                    let key = match &res {
                        BackgroundJobResult::BackupFinished { key, .. } => *key,
                    };
                    JobFinishedEvent {
                        kind: *kind,
                        key,
                        label: job.label.clone(),
                        outcome,
                        cancelled: false,
                        backup: Some(res),
                        payload: None,
                    }
                }
                JobMessage::Generic {
                    outcome,
                    cancelled,
                    payload,
                } => JobFinishedEvent {
                    kind: *kind,
                    key: job.key,
                    label: job.label.clone(),
                    outcome,
                    cancelled,
                    backup: None,
                    payload,
                },
            };
            // 过期结果自动丢弃（槽位顶替时旧通道随 ActiveJob 一起移除，此处再按 generation 复核）
            if event.key.generation == expected_gen {
                events.push(event);
            }
        }
        for kind in done_kinds {
            self.jobs.remove(&kind);
        }
        events
    }
}

fn run_backup_task(
    token: &CancellationToken,
    backup_dir: &PathBuf,
    safe_tag: &str,
    doc: &pv_model::PvDocument,
) -> Result<(String, usize), String> {
    if token.is_cancelled() {
        return Err("备份任务已取消".to_string());
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let target = backup_dir.join(format!("{safe_tag}_{ts}.pvdoc"));
    let json = serde_json::to_vec_pretty(doc).map_err(|e| format!("序列化备份失败: {e}"))?;
    if token.is_cancelled() {
        return Err("备份任务已取消".to_string());
    }
    let bytes = json.len();
    pv_storage::atomic_fs::write_atomic(&target, &json)
        .map_err(|e| format!("写入自动备份失败: {e}"))?;
    prune_old_backups(backup_dir, 10);
    Ok((target.display().to_string(), bytes))
}

fn prune_old_backups(backup_dir: &PathBuf, keep_count: usize) {
    let Ok(entries) = std::fs::read_dir(backup_dir) else {
        return;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("pvdoc") {
                return None;
            }
            let mtime = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            Some((mtime, p))
        })
        .collect();
    files.sort_by_key(|(mtime, _)| *mtime);
    if files.len() > keep_count {
        for (_, old) in &files[..files.len() - keep_count] {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// 在后台管线派发可取消导出作业（供 2D 部件图集、BOM Excel 等大产物导出共用，避免阻塞 60fps UI 帧）
pub(crate) fn spawn_cancellable_export_job(
    bg_pipeline: &mut BackgroundTaskPipeline,
    kind: TaskKind,
    tab_uid: u64,
    doc_revision: u64,
    title: String,
    work: Box<dyn FnOnce() -> Result<String, String> + Send>,
) {
    let label = title.clone();
    bg_pipeline.spawn_job(
        kind,
        tab_uid,
        doc_revision,
        title,
        Box::new(move |token, progress| {
            if token.is_cancelled() {
                return Err(format!("{label} 已取消"));
            }
            progress.set_pct(20);
            let res = work();
            if token.is_cancelled() {
                return Err(format!("{label} 已取消"));
            }
            progress.set_pct(100);
            res
        }),
    );
}

/// 启动后台 BOM Excel 导出作业并更新状态栏进度提示（避免在对话框渲染帧阻塞写盘）
pub(crate) fn start_async_bom_xlsx_export(
    app: &mut crate::PvStudioApp,
    path: String,
    work: Box<dyn FnOnce() -> Result<String, String> + Send>,
) {
    let (uid, rev) = app
        .engine
        .current()
        .map_or((0, 0), |t| (t.tab_uid, t.scene.revision));
    spawn_cancellable_export_job(
        &mut app.io.bg_pipeline,
        TaskKind::PackageExport,
        uid,
        rev,
        "BOM Excel 导出".to_string(),
        work,
    );
    app.engine.status_message = format!("⏳ 已在后台启动 BOM Excel 导出：{path}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 票4 T4-C 必过测试：多槽位后台任务在文档 `doc_revision` 推进后必须整槽取消，
    /// 且过期任务回传（含中途醒来的工作线程）不得污染新一轮管线状态。
    #[test]
    fn test_background_task_cancels_stale_revision() -> Result<(), String> {
        let mut pipe = BackgroundTaskPipeline::default();
        // 槽位 1：强度重算（长任务逐轮询取消令牌并上报进度）
        pipe.spawn_job(
            TaskKind::StrengthRecalc,
            1,
            5,
            "强度重算".to_string(),
            Box::new(|token, progress| {
                for i in 0..100_u32 {
                    if token.is_cancelled() {
                        return Err("任务已取消".to_string());
                    }
                    progress.set_pct(i.min(100) as u8);
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                Ok("强度重算完成".to_string())
            }),
        );
        // 槽位 2：BOM 重算（无取消检查点，验证槽位移除后回传即被丢弃）
        pipe.spawn_job(
            TaskKind::BomRecalc,
            1,
            5,
            "BOM 重算".to_string(),
            Box::new(|_, _| Ok("BOM 重算完成".to_string())),
        );
        // 槽位 3：文档备份（沿用旧 API，应与新槽位并存）
        let dir = std::env::temp_dir().join("pv_bg_stale_rev_test");
        let engine = pv_engine::PvEngine::new();
        let doc = engine
            .current()
            .map(|t| t.doc.clone())
            .ok_or_else(|| "missing default doc".to_string())?;
        pipe.spawn_backup(1, 5, dir.clone(), "stale_rev".to_string(), doc, false);

        assert_eq!(
            pipe.active_jobs().len(),
            3,
            "强度重算 / BOM 重算 / 文档备份三个槽位应并存"
        );
        // 文档 revision 推进 5 → 6：全部槽位按 (tab_uid, doc_revision) 判过期
        pipe.cancel_stale(1, 6);
        assert!(pipe.active_jobs().is_empty(), "过期槽位应被取消并立即清空");
        // 等待全部工作线程醒来：取消的槽位已被移除，其回传必须被丢弃
        std::thread::sleep(std::time::Duration::from_millis(200));
        let events = pipe.poll_jobs();
        assert!(
            events.is_empty(),
            "过期任务回传必须自动丢弃，实际 {events:?}"
        );
        assert!(pipe.poll().is_empty(), "旧备份槽位同样不得回传过期结果");
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn cancellation_token_stops_stale_job_publication() -> Result<(), String> {
        let mut pipe = BackgroundTaskPipeline::default();
        let dir = std::env::temp_dir().join("pv_bg_cancel_test");
        let engine = pv_engine::PvEngine::new();
        let doc = engine
            .current()
            .map(|t| t.doc.clone())
            .ok_or_else(|| "missing default doc".to_string())?;
        pipe.spawn_backup(1, 10, dir.clone(), "cancel_test".to_string(), doc, false);
        assert!(pipe.has_active_backup());
        pipe.cancel_stale_auto_backup(1, 11);
        assert!(!pipe.has_active_backup());
        assert!(pipe.poll().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn background_backup_writes_file_and_prunes_old_backups() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!(
            "pv_bg_backup_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for idx in 0..12 {
            let dummy = dir.join(format!("old_{idx:02}.pvdoc"));
            std::fs::write(&dummy, b"{}").map_err(|e| e.to_string())?;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let mut pipe = BackgroundTaskPipeline::default();
        let engine = pv_engine::PvEngine::new();
        let doc = engine
            .current()
            .map(|t| t.doc.clone())
            .ok_or_else(|| "missing default doc".to_string())?;
        pipe.spawn_backup(1, 2, dir.clone(), "V101".to_string(), doc, true);

        let mut finished = Vec::new();
        for _ in 0..50 {
            finished.extend(pipe.poll());
            if !finished.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(finished.len(), 1);
        match &finished[0] {
            BackgroundJobResult::BackupFinished {
                path,
                bytes,
                manual,
                result,
                ..
            } => {
                assert!(*manual);
                assert!(result.is_ok(), "backup failed: {result:?}");
                assert!(*bytes > 0);
                assert!(std::path::Path::new(path).exists());
            }
        }
        let remaining = std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("pvdoc"))
            .count();
        assert!(remaining <= 10, "应裁剪保留最多 10 份，实际 {remaining}");
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn open_tabs_stale_keeps_global_and_returns_typed_payload() -> Result<(), String> {
        let mut pipe = BackgroundTaskPipeline::default();
        pipe.spawn_job_with_payload(
            TaskKind::DirScan,
            0,
            0,
            "全局扫描".to_string(),
            Box::new(|_, progress| {
                progress.set_pct(100);
                Ok((
                    "扫描完成".to_string(),
                    Box::new(AsyncDirScanPayload {
                        dir_path: "/tmp".to_string(),
                        models: vec!["a.pvdoc".to_string()],
                        ref_meshes: Vec::new(),
                        ai_conds: Vec::new(),
                        open_loaded_batch: false,
                    }),
                ))
            }),
        );
        pipe.spawn_job(
            TaskKind::StepExport,
            10,
            3,
            "STEP 导出".to_string(),
            Box::new(|token, _| {
                std::thread::sleep(std::time::Duration::from_millis(20));
                if token.is_cancelled() {
                    return Err("已取消".to_string());
                }
                Ok("完成".to_string())
            }),
        );
        // tab 10 的版本从 3 变为 4，文档绑定任务 StepExport 应失效取消，而 tab_uid=0 的 DirScan 保留
        pipe.cancel_stale_for_open_tabs(&[(10, 4)]);
        assert!(pipe.active_job_revision(TaskKind::StepExport).is_none());
        assert_eq!(pipe.active_job_revision(TaskKind::DirScan), Some((0, 0)));

        let mut dir_ev = None;
        for _ in 0..50 {
            for ev in pipe.poll_jobs() {
                assert_ne!(ev.kind, TaskKind::StepExport);
                if ev.kind == TaskKind::DirScan {
                    dir_ev = Some(ev);
                }
            }
            if dir_ev.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let mut ev = dir_ev.ok_or_else(|| "应收到 DirScan 完成事件".to_string())?;
        let payload = ev
            .take_payload::<AsyncDirScanPayload>()
            .ok_or_else(|| "应能正确还原 AsyncDirScanPayload".to_string())?;
        assert_eq!(payload.models, vec!["a.pvdoc".to_string()]);
        Ok(())
    }

    #[test]
    fn cancellable_export_job_finishes_and_drops_when_cancelled() -> Result<(), String> {
        let mut pipe = BackgroundTaskPipeline::default();
        spawn_cancellable_export_job(
            &mut pipe,
            TaskKind::PackageExport,
            7,
            2,
            "BOM Excel 导出".to_string(),
            Box::new(|| Ok("已导出 test.xlsx".to_string())),
        );
        let mut got = None;
        for _ in 0..50 {
            if let Some(ev) = pipe.poll_jobs().into_iter().next() {
                got = Some(ev);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let ev = got.ok_or_else(|| "应收到异步导出完成事件".to_string())?;
        assert!(!ev.cancelled);
        assert_eq!(ev.outcome.as_deref(), Ok("已导出 test.xlsx"));

        // 启动后立即取消：不得把正常结果当作有效事件回传
        spawn_cancellable_export_job(
            &mut pipe,
            TaskKind::DwgExport,
            7,
            2,
            "部件图集导出".to_string(),
            Box::new(|| {
                std::thread::sleep(std::time::Duration::from_millis(25));
                Ok("应被取消拦截".to_string())
            }),
        );
        pipe.cancel_job(TaskKind::DwgExport);
        assert!(pipe.active_job_revision(TaskKind::DwgExport).is_none());
        for _ in 0..10 {
            assert!(pipe.poll_jobs().is_empty());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Ok(())
    }
}
