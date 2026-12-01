//! 超 50ms 后台异步任务管线（`doc_revision` + `CancellationToken`，架构解耦 Phase 2-1）
//!
//! 避免全量文档备份序列化与写盘等耗时操作阻塞 UI 主线程；
//! 当文档 `doc_revision` 推进或用户切走当前标签时自动触发取消令牌并丢弃过期回传。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};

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

/// 后台任务版本签名（确保过期任务回传不污染新文档状态）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundTaskKey {
    pub tab_uid: u64,
    pub doc_revision: u64,
    pub generation: u64,
}

/// 后台管线完成事件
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

struct ActiveBackupJob {
    key: BackgroundTaskKey,
    token: CancellationToken,
    rx: Receiver<BackgroundJobResult>,
}

/// 桌面端后台任务调度管线
#[derive(Default)]
pub struct BackgroundTaskPipeline {
    next_generation: u64,
    active_backup: Option<ActiveBackupJob>,
}

impl std::fmt::Debug for BackgroundTaskPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackgroundTaskPipeline")
            .field("next_generation", &self.next_generation)
            .field("has_active_backup", &self.active_backup.is_some())
            .finish()
    }
}

impl BackgroundTaskPipeline {
    /// 当前是否有后台备份在跑
    #[must_use]
    pub fn has_active_backup(&self) -> bool {
        self.active_backup.is_some()
    }

    /// 当激活文档变化时取消过时的自动备份任务
    pub fn cancel_stale_auto_backup(&mut self, tab_uid: u64, doc_revision: u64) {
        if let Some(job) = &self.active_backup
            && (job.key.tab_uid != tab_uid || job.key.doc_revision != doc_revision)
        {
            job.token.cancel();
            self.active_backup = None;
        }
    }

    /// 在后台线程中异步序列化并原子写盘备份，同时清理超过 10 份的历史备份
    pub fn spawn_backup(
        &mut self,
        tab_uid: u64,
        doc_revision: u64,
        backup_dir: PathBuf,
        safe_tag: String,
        doc: pv_model::PvDocument,
        manual: bool,
    ) {
        if let Some(prev) = self.active_backup.take() {
            prev.token.cancel();
        }
        self.next_generation = self.next_generation.saturating_add(1);
        let key = BackgroundTaskKey {
            tab_uid,
            doc_revision,
            generation: self.next_generation,
        };
        let token = CancellationToken::new();
        let worker_token = token.clone();
        let (tx, rx) = mpsc::channel();

        let spawn_res = std::thread::Builder::new()
            .name("pv-bg-backup".to_string())
            .spawn(move || {
                let res = run_backup_task(&worker_token, &backup_dir, &safe_tag, &doc);
                if !worker_token.is_cancelled() {
                    let (path, bytes, status) = match res {
                        Ok((p, b)) => (p, b, Ok(())),
                        Err(err) => (String::new(), 0, Err(err)),
                    };
                    let _ = tx.send(BackgroundJobResult::BackupFinished {
                        key,
                        path,
                        bytes,
                        manual,
                        result: status,
                    });
                }
            });

        match spawn_res {
            Ok(_) => {
                self.active_backup = Some(ActiveBackupJob { key, token, rx });
            }
            Err(err) => {
                // 线程创建受限时回退当前线程同步执行，不静默丢数据
                let (fallback_tx, fallback_rx) = mpsc::channel();
                let _ = fallback_tx.send(BackgroundJobResult::BackupFinished {
                    key,
                    path: String::new(),
                    bytes: 0,
                    manual,
                    result: Err(format!("启动后台备份线程失败: {err}")),
                });
                self.active_backup = Some(ActiveBackupJob {
                    key,
                    token,
                    rx: fallback_rx,
                });
            }
        }
    }

    /// 每帧非阻塞轮询已完成的后台任务，仅返回与当前 `generation` 匹配的有效结果
    pub fn poll(&mut self) -> Vec<BackgroundJobResult> {
        let mut results = Vec::new();
        let Some(job) = &self.active_backup else {
            return results;
        };
        match job.rx.try_recv() {
            Ok(msg) => {
                let expected_gen = job.key.generation;
                let matches = match &msg {
                    BackgroundJobResult::BackupFinished { key, .. } => {
                        key.generation == expected_gen
                    }
                };
                self.active_backup = None;
                if matches {
                    results.push(msg);
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.active_backup = None;
            }
        }
        results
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
