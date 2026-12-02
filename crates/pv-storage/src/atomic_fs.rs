//! 跨平台原子文件写（架构解耦 Phase 1-2 解耦三第 2 条）
//!
//! 临时文件名含 `{hostname_hash}_{pid}_{seq}`（同机多实例互不踩脚），写后
//! `sync_all()` 落盘再 `rename`；Windows 对覆盖式 `rename` 做退避重试
//! （目标被占用/杀软扫描锁是常见瞬时冲突）。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn hostname_hash() -> String {
    let host = std::env::var("HOSTNAME")
        .ok()
        .or_else(hostname_from_command)
        .unwrap_or_else(|| "unknown-host".to_owned());
    // FNV-1a 64 位短哈希（无第三方依赖；仅用于临时文件名区分，非安全用途）
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in host.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    format!("{hash:016x}")
}

#[cfg(unix)]
fn hostname_from_command() -> Option<String> {
    // 零进程派生：uname 需 libc；退化为机器标识组合（uid + boottime 非必需，稳态够用）
    std::env::var("HOST").ok()
}

#[cfg(not(unix))]
fn hostname_from_command() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

/// 同目录原子临时路径（调用方写完后 [`commit`] 提交）
#[must_use]
pub fn temp_sibling_path(target: &Path) -> PathBuf {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let host_tag = hostname_hash();
    let pid = std::process::id();
    target.with_file_name(format!(".{name}.{host_tag}_{pid}_{seq}.tmp"))
}

/// 原子写：临时文件写全量 + sync_all + 平台化 rename（Windows 退避重试）
pub fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建目录 {} 失败: {e}", parent.display()))?;
    }
    let tmp = temp_sibling_path(target);
    {
        let mut f = std::fs::File::create(&tmp)
            .map_err(|e| format!("创建临时文件 {} 失败: {e}", tmp.display()))?;
        f.write_all(bytes)
            .map_err(|e| format!("写入临时文件 {} 失败: {e}", tmp.display()))?;
        f.sync_all()
            .map_err(|e| format!("刷盘 {} 失败: {e}", tmp.display()))?;
    }
    commit_via_rename(&tmp, target)
}

fn commit_via_rename(tmp: &Path, target: &Path) -> Result<(), String> {
    // Windows：目标被占用（杀软扫描/索引器）是瞬时冲突，退避重试后清理临时文件
    let attempts: u32 = if cfg!(windows) { 6 } else { 1 };
    rename_with_retry(tmp, target, attempts, |tmp, target| {
        std::fs::rename(tmp, target)
    })
}

fn rename_with_retry(
    tmp: &Path,
    target: &Path,
    attempts: u32,
    mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    for round in 0..attempts {
        match rename(tmp, target) {
            Ok(()) => return Ok(()),
            Err(_) if round + 1 < attempts => {
                std::thread::sleep(std::time::Duration::from_millis(
                    50_u64.saturating_mul(1 << round),
                ));
            }
            Err(e) => {
                let message = format!(
                    "提交临时文件 {} 到 {} 失败: {e}",
                    tmp.display(),
                    target.display()
                );
                // 清理失败只作补充，不能覆盖调用方真正需要处理的 rename 错误。
                return match std::fs::remove_file(tmp) {
                    Ok(()) => Err(message),
                    Err(cleanup_error) => {
                        Err(format!("{message}；清理临时文件失败: {cleanup_error}"))
                    }
                };
            }
        }
    }
    Err(format!(
        "提交临时文件 {} 到 {} 失败：未执行 rename",
        tmp.display(),
        target.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 原子写往返：内容一致、临时文件零残留、父目录自动创建
    #[test]
    fn write_atomic_roundtrip_leaves_no_tmp() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pv_atomic_{}", std::process::id()));
        let target = dir.join("nested").join("db.pvedb");
        let _ = std::fs::remove_dir_all(&dir);
        write_atomic(&target, b"payload-v1")?;
        assert_eq!(
            std::fs::read(&target).map_err(|e| e.to_string())?,
            b"payload-v1"
        );
        write_atomic(&target, b"payload-v2")?;
        assert_eq!(
            std::fs::read(&target).map_err(|e| e.to_string())?,
            b"payload-v2"
        );
        // 临时文件零残留（写完即 rename 或清理）
        let leftovers: Vec<_> = std::fs::read_dir(dir.join("nested"))
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "临时文件不得残留：{leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    fn test_dir(label: &str) -> Result<PathBuf, String> {
        let dir = std::env::temp_dir().join(format!(
            "pv_atomic_{}_{}_{}",
            label,
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(dir)
    }

    /// 非空目录目标使 rename 稳定失败：必须返回 Err，且目录内容保持不变。
    #[test]
    fn write_atomic_rejects_nonempty_directory_target() -> Result<(), String> {
        let dir = test_dir("directory_target")?;
        let target = dir.join("target");
        let old_file = target.join("old.txt");
        std::fs::create_dir(&target).map_err(|e| e.to_string())?;
        std::fs::write(&old_file, b"old-content").map_err(|e| e.to_string())?;

        let error = write_atomic(&target, b"new-content")
            .err()
            .ok_or_else(|| "目标为非空目录时 write_atomic 不得返回成功".to_owned())?;
        assert!(error.contains("失败"), "错误缺少 rename 上下文: {error}");
        assert_eq!(
            std::fs::read(&old_file).map_err(|e| e.to_string())?,
            b"old-content"
        );
        assert!(!target.join("new-content").exists());
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "临时文件不得残留：{leftovers:?}");
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 注入最终 rename 失败：返回底层错误，旧内容保留，临时文件清理。
    #[test]
    fn simulated_rename_failure_preserves_old_content() -> Result<(), String> {
        let dir = test_dir("rename_failure")?;
        let target = dir.join("db.pvedb");
        let tmp = dir.join("db.pvedb.tmp");
        std::fs::write(&target, b"old-content").map_err(|e| e.to_string())?;
        std::fs::write(&tmp, b"new-content").map_err(|e| e.to_string())?;

        let error = rename_with_retry(&tmp, &target, 1, |_, _| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "simulated rename failure",
            ))
        })
        .err()
        .ok_or_else(|| "rename 失败时不得返回成功".to_owned())?;
        assert!(
            error.contains("simulated rename failure"),
            "底层错误丢失: {error}"
        );
        assert_eq!(
            std::fs::read(&target).map_err(|e| e.to_string())?,
            b"old-content"
        );
        assert!(!tmp.exists(), "失败后应清理临时文件");
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 清理也失败时，错误文本仍须保留原始 rename 错误。
    #[test]
    fn cleanup_failure_does_not_mask_rename_error() -> Result<(), String> {
        let dir = test_dir("cleanup_failure")?;
        let target = dir.join("db.pvedb");
        let tmp = dir.join("db.pvedb.tmp");
        std::fs::write(&target, b"old-content").map_err(|e| e.to_string())?;
        std::fs::write(&tmp, b"new-content").map_err(|e| e.to_string())?;

        let error = rename_with_retry(&tmp, &target, 1, |tmp, _| {
            std::fs::remove_file(tmp)?;
            Err(std::io::Error::other("original rename failure"))
        })
        .err()
        .ok_or_else(|| "rename 失败时不得返回成功".to_owned())?;
        assert!(
            error.contains("original rename failure"),
            "原始 rename 错误被清理错误覆盖: {error}"
        );
        assert!(
            error.contains("清理临时文件失败"),
            "缺少清理错误上下文: {error}"
        );
        assert_eq!(
            std::fs::read(&target).map_err(|e| e.to_string())?,
            b"old-content"
        );
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 临时路径唯一性：同目标连取不重名（多实例互不踩脚）
    #[test]
    fn temp_paths_are_unique() {
        let t = Path::new("/tmp/x.pvedb");
        let a = temp_sibling_path(t);
        let b = temp_sibling_path(t);
        assert_ne!(a, b);
        assert_eq!(
            a.file_name().map(|n| n.to_string_lossy().contains(".tmp")),
            Some(true),
            "临时路径应以 .tmp 结尾"
        );
    }
}
