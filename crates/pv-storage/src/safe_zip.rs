//! 统一 ZIP 安全解压护栏（对标 SolidCraft `solidcraft_io::safe_zip`）
//!
//! 为 `.xlsx` / `.docx` / `.ghpv` 等基于 ZIP 的外部归档提供纵深防护：
//! - 限制归档总条目数（防条目洪水）
//! - 校验所有条目路径（拒绝绝对路径、Windows 盘符、`..` 穿越、NUL 字节与 Unix 符号链接）
//! - 限制单条目解压字节上限、整包累计解压预算与异常压缩比（防 ZIP 炸弹与伪造 Header）
//! - 严格遵循零 `unsafe` / `unwrap` / `expect` / `panic` 红线

use crate::error::StorageError;
use std::io::{Read, Seek};
use zip::ZipArchive;

/// 默认允许的单归档最大条目数
pub const MAX_ZIP_ENTRIES: usize = 512;
/// 默认单条目最大解压字节数（64 MiB）
pub const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
/// 默认整包累计最大解压字节数（128 MiB）
pub const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 128 * 1024 * 1024;
/// 压缩比异常阈值：单条目解压超过 1 MiB 且压缩比 > 100:1 时按 ZIP 炸弹拦截
pub const MAX_COMPRESSION_RATIO: u64 = 100;
const RATIO_CHECK_MIN_BYTES: u64 = 1024 * 1024;

/// ZIP 安全解压策略上限
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SafeZipLimits {
    pub max_entries: usize,
    pub max_entry_bytes: u64,
    pub max_total_bytes: u64,
    pub max_compression_ratio: u64,
}

impl Default for SafeZipLimits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ZIP_ENTRIES,
            max_entry_bytes: MAX_ENTRY_UNCOMPRESSED_BYTES,
            max_total_bytes: MAX_TOTAL_UNCOMPRESSED_BYTES,
            max_compression_ratio: MAX_COMPRESSION_RATIO,
        }
    }
}

/// 归档级累计解压预算跟踪器
#[derive(Debug, Clone, Copy)]
pub struct SafeZipBudget {
    limits: SafeZipLimits,
    total_read: u64,
}

impl SafeZipBudget {
    /// 使用指定上限初始化解压预算
    #[must_use]
    pub const fn new(limits: SafeZipLimits) -> Self {
        Self {
            limits,
            total_read: 0,
        }
    }

    /// 使用默认安全上限初始化解压预算
    #[must_use]
    pub fn with_default_limits() -> Self {
        Self::new(SafeZipLimits::default())
    }

    /// 校验归档总条目数与全部条目路径安全性（防 Zip Slip、符号链接与条目洪水）
    pub fn validate_archive<R: Read + Seek>(
        &self,
        archive: &mut ZipArchive<R>,
    ) -> Result<(), StorageError> {
        let len = archive.len();
        if len > self.limits.max_entries {
            return Err(StorageError::Io(format!(
                "ZIP 归档条目数超限：{len} > {}（已拒绝解压）",
                self.limits.max_entries
            )));
        }
        for idx in 0..len {
            let entry = archive
                .by_index(idx)
                .map_err(|e| StorageError::Io(format!("读取 ZIP 条目 #{idx} 元数据失败: {e}")))?;
            let entry_name = entry
                .name()
                .map_err(|e| StorageError::Io(format!("ZIP 条目 #{idx} 文件名编码无效: {e}")))?;
            validate_entry_name(&entry_name)?;
            if is_unix_symlink(entry.unix_mode()) {
                return Err(StorageError::Io(format!(
                    "ZIP 归档包含禁止的符号链接条目：{entry_name}"
                )));
            }
        }
        Ok(())
    }

    /// 以有界流式方式读取指定 ZIP 条目原始字节（防伪造 Header 与超额内存分配）
    pub fn read_entry_bytes<R: Read + Seek>(
        &mut self,
        archive: &mut ZipArchive<R>,
        name: &str,
        max_entry_override: Option<u64>,
    ) -> Result<Vec<u8>, StorageError> {
        validate_entry_name(name)?;
        let entry_cap = max_entry_override
            .unwrap_or(self.limits.max_entry_bytes)
            .min(self.limits.max_entry_bytes);
        let remaining = self.limits.max_total_bytes.saturating_sub(self.total_read);
        let allowed = entry_cap.min(remaining);

        let entry = archive
            .by_name(name)
            .map_err(|e| StorageError::Io(format!("ZIP 归档中未找到条目 {name}: {e}")))?;
        if is_unix_symlink(entry.unix_mode()) {
            return Err(StorageError::Io(format!(
                "ZIP 归档条目 {name} 为符号链接，已拒绝读取"
            )));
        }

        let declared_size = entry.size();
        let compressed_size = entry.compressed_size();
        if declared_size > allowed {
            return Err(StorageError::Io(format!(
                "ZIP 条目 {name} 解压大小超限（声明 {declared_size} B > 允许 {allowed} B）"
            )));
        }
        if declared_size >= RATIO_CHECK_MIN_BYTES
            && compressed_size > 0
            && declared_size / compressed_size > self.limits.max_compression_ratio
        {
            return Err(StorageError::Io(format!(
                "ZIP 条目 {name} 压缩比异常（{declared_size}/{compressed_size} > {}），疑似 ZIP 炸弹已拦截",
                self.limits.max_compression_ratio
            )));
        }

        let initial_cap = usize::try_from(declared_size.min(1024 * 1024)).unwrap_or(0);
        let mut buf = Vec::with_capacity(initial_cap);
        let mut limited = entry.take(allowed.saturating_add(1));
        limited
            .read_to_end(&mut buf)
            .map_err(|e| StorageError::Io(format!("读取 ZIP 条目 {name} 内容失败: {e}")))?;

        let actual_len = buf.len() as u64;
        if actual_len > allowed {
            return Err(StorageError::Io(format!(
                "ZIP 条目 {name} 实际解压字节超出安全上限（>{allowed} B），已终止读取"
            )));
        }
        if actual_len >= RATIO_CHECK_MIN_BYTES
            && compressed_size > 0
            && actual_len / compressed_size > self.limits.max_compression_ratio
        {
            return Err(StorageError::Io(format!(
                "ZIP 条目 {name} 实际压缩比异常（{actual_len}/{compressed_size} > {}），已拦截",
                self.limits.max_compression_ratio
            )));
        }

        self.total_read = self.total_read.saturating_add(actual_len);
        Ok(buf)
    }

    /// 以有界流式方式读取指定 ZIP 条目为 UTF-8 字符串
    pub fn read_entry_string<R: Read + Seek>(
        &mut self,
        archive: &mut ZipArchive<R>,
        name: &str,
        max_entry_override: Option<u64>,
    ) -> Result<String, StorageError> {
        let bytes = self.read_entry_bytes(archive, name, max_entry_override)?;
        String::from_utf8(bytes)
            .map_err(|e| StorageError::Io(format!("ZIP 条目 {name} 不是有效的 UTF-8 文本: {e}")))
    }
}

/// 校验 ZIP 条目路径合法性：禁止空路径、NUL、绝对路径、盘符前缀与 `..` 穿越
pub fn validate_entry_name(name: &str) -> Result<(), StorageError> {
    if name.is_empty() || name.contains('\0') {
        return Err(StorageError::InvalidId(
            "ZIP 条目路径为空或包含非法 NUL 字节".to_string(),
        ));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(StorageError::InvalidId(format!(
            "ZIP 条目禁止使用绝对路径：{name}"
        )));
    }
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(StorageError::InvalidId(format!(
            "ZIP 条目禁止包含盘符前缀：{name}"
        )));
    }
    for seg in name.split(['/', '\\']) {
        if seg == ".." {
            return Err(StorageError::InvalidId(format!(
                "ZIP 条目包含非法路径穿越段 `..`：{name}"
            )));
        }
    }
    Ok(())
}

const fn is_unix_symlink(unix_mode: Option<u32>) -> bool {
    match unix_mode {
        Some(mode) => ((mode >> 12) & 0o17) == 0o12,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn make_zip(entries: &[(&str, &[u8])]) -> Result<Vec<u8>, StorageError> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in entries {
                zip.start_file(*name, opts)
                    .map_err(|e| StorageError::Io(e.to_string()))?;
                zip.write_all(data)
                    .map_err(|e| StorageError::Io(e.to_string()))?;
            }
            zip.finish().map_err(|e| StorageError::Io(e.to_string()))?;
        }
        Ok(cursor.into_inner())
    }

    #[test]
    fn rejects_zip_slip_and_absolute_entry_names() {
        assert!(validate_entry_name("../evil.xml").is_err());
        assert!(validate_entry_name("xl/../../etc/passwd").is_err());
        assert!(validate_entry_name("/etc/passwd").is_err());
        assert!(validate_entry_name(r"\windows\system32").is_err());
        assert!(validate_entry_name("C:evil.txt").is_err());
        assert!(validate_entry_name("xl/worksheets/sheet1.xml").is_ok());
    }

    #[test]
    fn rejects_oversized_entry_and_cumulative_budget_overflow() -> Result<(), StorageError> {
        let raw = make_zip(&[("a.txt", &[b'A'; 64]), ("b.txt", &[b'B'; 64])])?;
        let mut archive =
            ZipArchive::new(Cursor::new(raw)).map_err(|e| StorageError::Io(e.to_string()))?;
        let mut budget = SafeZipBudget::new(SafeZipLimits {
            max_entries: 16,
            max_entry_bytes: 80,
            max_total_bytes: 100,
            max_compression_ratio: 100,
        });
        budget.validate_archive(&mut archive)?;
        let a = budget.read_entry_string(&mut archive, "a.txt", None)?;
        assert_eq!(a.len(), 64);
        assert!(
            budget
                .read_entry_string(&mut archive, "b.txt", None)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn rejects_high_compression_ratio_zip_bomb() -> Result<(), StorageError> {
        // 2 MiB 全零数据经 deflate 压缩比极高（> 500:1），应触发压缩比拦截
        let payload = vec![0u8; 2 * 1024 * 1024];
        let raw = make_zip(&[("bomb.xml", &payload)])?;
        let mut archive =
            ZipArchive::new(Cursor::new(raw)).map_err(|e| StorageError::Io(e.to_string()))?;
        let mut budget = SafeZipBudget::with_default_limits();
        budget.validate_archive(&mut archive)?;
        assert!(
            budget
                .read_entry_bytes(&mut archive, "bomb.xml", None)
                .is_err()
        );
        Ok(())
    }
}
