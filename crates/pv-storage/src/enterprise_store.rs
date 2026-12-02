//! 企业库 `.pvedb` 加固存储（架构解耦 Phase 1-2 解耦三第 3 条）
//!
//! 职责承接自 `pv-model::enterprise_db` 的三处 `std::fs` 包装并加固：
//! 1. **原子写**：[`atomic_fs::write_atomic`]（同机多实例互踩防护 + 落盘刷写）；
//! 2. **损坏保护**：解析失败时**先原样备份 `.corrupt-<时间戳>` 再回退种子库**，
//!    原文件只读锁定、禁止任何覆写（含种子库）——损坏现场必须可回溯取证；
//! 3. **旧版迁移注入**：`config/enterprise_profile.json` 旧配置的合并由调用方
//!    解析出具体路径后传入，pv-model 不再含任何相对路径 I/O。

use crate::atomic_fs;
use pv_model::EnterpriseDatabase;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// 单条加载结果（库 + 诊断）
#[derive(Debug, Clone)]
pub struct EnterpriseLoadOutcome {
    pub db: EnterpriseDatabase,
    /// 加载失败回退种子库时的可读原因（写状态栏）
    pub load_warning: Option<String>,
    /// 解析失败时原样备份的现场路径（取证用；`None` = 未发生损坏）
    pub corrupt_backup_path: Option<PathBuf>,
    /// 原文件损坏后的只读锁定态（调用方在用户确认前禁止 save 覆写）
    pub read_only_locked: bool,
}

/// 读入 `.pvedb`：不存在 → 种子库（无告警）；损坏 → 备份现场 + 种子库 + 只读锁
pub fn load(path: impl AsRef<Path>) -> EnterpriseLoadOutcome {
    load_at(path.as_ref())
}

fn load_at(p: &Path) -> EnterpriseLoadOutcome {
    match std::fs::read(p) {
        Ok(bytes) => {
            let parse_res = std::str::from_utf8(&bytes)
                .map_err(|e| format!("非 UTF-8 字节流或截断损坏: {e}"))
                .and_then(EnterpriseDatabase::from_pvedb_str);
            match parse_res {
                Ok(db) => EnterpriseLoadOutcome {
                    db,
                    load_warning: None,
                    corrupt_backup_path: None,
                    read_only_locked: false,
                },
                Err(parse_err) => {
                    let backup = backup_corrupt_bytes(p, &bytes);
                    let mut db = EnterpriseDatabase::default_seed();
                    db.load_warning = Some(format!(
                        "企业库 {} 解析失败（{parse_err}），现场已原样备份至 {}，\
                         已回退示例种子库并只读锁定（禁止覆写原文件），不作为正式制造准入依据",
                        p.display(),
                        backup
                            .as_ref()
                            .map(|b| b.display().to_string())
                            .unwrap_or_else(|| "<备份失败，请手动取证>".to_owned()),
                    ));
                    let warning = db.load_warning.clone();
                    EnterpriseLoadOutcome {
                        db,
                        load_warning: warning,
                        corrupt_backup_path: backup,
                        read_only_locked: true,
                    }
                }
            }
        }
        Err(io_err) if io_err.kind() == std::io::ErrorKind::NotFound => EnterpriseLoadOutcome {
            db: EnterpriseDatabase::default_seed(),
            load_warning: None,
            corrupt_backup_path: None,
            read_only_locked: false,
        },
        Err(io_err) => {
            let backup = backup_corrupt_original(p);
            let mut db = EnterpriseDatabase::default_seed();
            db.load_warning = Some(format!(
                "企业库 {} 读取失败（{io_err}），已尝试备份至 {}，\
                 已回退示例种子库并只读锁定（禁止覆写原文件），不作为正式制造准入依据",
                p.display(),
                backup
                    .as_ref()
                    .map(|b| b.display().to_string())
                    .unwrap_or_else(|| "<未备份>".to_owned()),
            ));
            let warning = db.load_warning.clone();
            EnterpriseLoadOutcome {
                db,
                load_warning: warning,
                corrupt_backup_path: backup,
                read_only_locked: true,
            }
        }
    }
}

/// 损坏现场原样备份（字节级拷贝；失败返回 `None` 且**绝不动原文件**）
fn backup_corrupt_original(p: &Path) -> Option<PathBuf> {
    let raw = std::fs::read(p).ok()?;
    backup_corrupt_bytes(p, &raw)
}

/// 损坏现场原始字节备份（单调唯一文件名，绝不覆盖历史备份或原文件）
fn backup_corrupt_bytes(p: &Path, raw: &[u8]) -> Option<PathBuf> {
    let ts = chrono_stamp();
    let backup = p.with_file_name(format!(
        "{}.corrupt-{ts}",
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("enterprise_db.pvedb")
    ));
    std::fs::write(&backup, raw).ok()?;
    Some(backup)
}

/// 保存 `.pvedb`（原子写；自动刷新 `updated_at`），返回写入字节数
pub fn save(path: impl AsRef<Path>, db: &EnterpriseDatabase) -> Result<usize, String> {
    let mut copy = db.clone();
    copy.updated_at = pv_model::current_ymd_string();
    let content = copy.to_pvedb_string()?;
    atomic_fs::write_atomic(path.as_ref(), content.as_bytes())?;
    Ok(content.len())
}

/// 加载或回退种子库；`legacy_profile_path` 提供旧版 JSON 配置时尝试合并（可读才并，失败静默保留种子）
pub fn load_or_default(
    path: impl AsRef<Path>,
    legacy_profile_path: Option<&Path>,
) -> EnterpriseLoadOutcome {
    let p = path.as_ref();
    let mut outcome = load_at(p);
    if std::fs::metadata(p).is_err()
        && let Some(legacy) = legacy_profile_path
        && let Ok(raw) = std::fs::read_to_string(legacy)
        && let Ok(old_profile) = serde_json::from_str::<pv_model::EnterpriseProfile>(&raw)
    {
        outcome.db.profile = old_profile;
    }
    outcome
}

fn chrono_stamp() -> String {
    static BACKUP_SEQ: AtomicU64 = AtomicU64::new(1);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = BACKUP_SEQ.fetch_add(1, Ordering::Relaxed);
    format!(
        "{}-{}-{millis}-{seq}",
        pv_model::current_ymd_string(),
        std::process::id()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_fixture() -> EnterpriseDatabase {
        EnterpriseDatabase::default_seed()
    }

    /// 往返：save → load 内容一致、无告警、无只读锁
    #[test]
    fn save_and_load_roundtrip() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pv_estore_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("enterprise_db.pvedb");
        let db = db_fixture();
        save(&path, &db)?;
        let out = load(&path);
        assert!(out.load_warning.is_none());
        assert!(!out.read_only_locked);
        assert_eq!(out.db.schema_version, db.schema_version);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    /// 损坏保护：坏文件原样备份 + 只读锁 + 原文件不被覆写
    #[test]
    fn corrupt_file_backs_up_and_locks_readonly() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pv_estore_bad_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("enterprise_db.pvedb");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(&path, "{ this is not json").map_err(|e| e.to_string())?;
        let before = std::fs::read(&path).map_err(|e| e.to_string())?;
        let out = load(&path);
        assert!(out.read_only_locked, "损坏必须只读锁定");
        let backup = out.corrupt_backup_path.ok_or("损坏现场必须备份")?;
        assert_eq!(std::fs::read(&backup).map_err(|e| e.to_string())?, before);
        assert!(backup.display().to_string().contains("corrupt"));
        // 原文件字节级未动（禁止覆写红线）
        assert_eq!(std::fs::read(&path).map_err(|e| e.to_string())?, before);
        // 告警可读且含取证指引
        let warn = out.db.load_warning.as_deref().ok_or("必须带告警")?;
        assert!(warn.contains("只读锁定") && warn.contains("备份"));
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    /// 缺失文件：种子库无告警；旧版 profile 注入合并生效
    #[test]
    fn missing_file_seeds_and_merges_legacy_profile() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pv_estore_leg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("sub").join("enterprise_db.pvedb");
        let legacy = dir.join("enterprise_profile.json");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(&legacy, r#"{"company_name":"湖阳测试厂"}"#).map_err(|e| e.to_string())?;
        let out = load_or_default(&path, Some(&legacy));
        assert!(
            out.load_warning.is_none(),
            "缺失文件不得告警：{:?}",
            out.load_warning
        );
        // 种子库已自动落盘到 nested 目录（save 路径由调用方决定，此处只验内存合并）
        assert_eq!(out.db.profile.company_name, "湖阳测试厂");
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    /// 非 UTF-8 截断/损坏字节流：严禁静默当空库放行，必须原样备份原始字节并只读锁定
    #[test]
    fn test_corrupt_non_utf8_pvedb_backed_up_and_locked() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pv_estore_nonutf8_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("enterprise_db.pvedb");
        let raw_corrupt: Vec<u8> = vec![0xFF, 0xFE, 0x7B, 0x22, 0x80, 0x99, 0x00, 0xC3];
        std::fs::write(&path, &raw_corrupt).map_err(|e| e.to_string())?;

        let out1 = load(&path);
        assert!(out1.read_only_locked, "非 UTF-8 损坏必须触发只读锁定");
        assert!(out1.load_warning.is_some(), "非 UTF-8 损坏必须产生告警");
        let backup1 = out1.corrupt_backup_path.ok_or("必须生成损坏备份文件")?;
        assert_eq!(
            std::fs::read(&backup1).map_err(|e| e.to_string())?,
            raw_corrupt
        );

        // 连续两次加载损坏文件应生成单调唯一的备份文件名，不覆盖第一次取证备份
        let out2 = load(&path);
        let backup2 = out2.corrupt_backup_path.ok_or("第二次也必须生成唯一备份")?;
        assert_ne!(backup1, backup2);
        assert_eq!(
            std::fs::read(&backup2).map_err(|e| e.to_string())?,
            raw_corrupt
        );

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
