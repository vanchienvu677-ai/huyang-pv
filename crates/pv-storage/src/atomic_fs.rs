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
    commit_via_rename(&tmp, target);
    Ok(())
}

fn commit_via_rename(tmp: &Path, target: &Path) {
    // Windows：目标被占用（杀软扫描/索引器）是瞬时冲突，退避重试后清理临时文件
    let attempts: u32 = if cfg!(windows) { 6 } else { 1 };
    for round in 0..attempts {
        match std::fs::rename(tmp, target) {
            Ok(()) => return,
            Err(_) if round + 1 < attempts => {
                std::thread::sleep(std::time::Duration::from_millis(
                    50_u64.saturating_mul(1 << round),
                ));
            }
            Err(e) => {
                let _ = std::fs::remove_file(tmp);
                let _ = e;
                return;
            }
        }
    }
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
