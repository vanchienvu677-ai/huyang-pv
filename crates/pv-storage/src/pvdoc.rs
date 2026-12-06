//! `.pvdoc` 独立设备文档原子读写器（写临时文件后原子重命名，防掉电损坏）

use crate::error::StorageError;
use pv_model::PvDocument;
use std::fs;
use std::path::Path;

/// 当前支持的 `.pvdoc` 最大模式版本号
pub const MAX_SUPPORTED_SCHEMA_VERSION: u32 = 1;

/// 将 `PvDocument` 原子保存为 `.pvdoc` 或高惠 `.ghpv` 文件（按扩展名自动分发）
pub fn save_pvdoc(path: impl AsRef<Path>, doc: &PvDocument) -> Result<usize, StorageError> {
    let target = path.as_ref();
    if crate::ghpv::is_ghpv_file(target) {
        return crate::ghpv::save_ghpv(target, doc);
    }
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| StorageError::Io(format!("创建目录失败 {}: {e}", parent.display())))?;
    }

    let json = serde_json::to_string_pretty(doc)
        .map_err(|e| StorageError::Serialize(format!("序列化 PvDocument 失败: {e}")))?;
    let bytes = json.as_bytes();

    // 先写同目录临时文件再原子重命名
    let tmp_name = format!(
        "{}.pvdoc.tmp",
        target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("document")
    );
    let tmp_path = target.with_file_name(tmp_name);
    fs::write(&tmp_path, bytes)
        .map_err(|e| StorageError::Io(format!("写入临时文件失败 {}: {e}", tmp_path.display())))?;
    fs::rename(&tmp_path, target).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        StorageError::Io(format!("原子替换目标文件失败 {}: {e}", target.display()))
    })?;

    Ok(bytes.len())
}

/// 单个 `.pvdoc` / `.ghpv` 文档允许读取的最大体积（64 MiB，防误选超大文件导致 OOM）
pub const MAX_PVDOC_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// 从磁盘加载并校验 `.pvdoc` 或 `.ghpv` 设备文档（同时支持扩展名与内容魔数分发）
pub fn load_pvdoc(path: impl AsRef<Path>) -> Result<PvDocument, StorageError> {
    let target = path.as_ref();
    if !target.exists() {
        return Err(StorageError::NotFound(target.display().to_string()));
    }
    let meta = fs::metadata(target)
        .map_err(|e| StorageError::Io(format!("读取文件元数据失败 {}: {e}", target.display())))?;
    if meta.is_dir() {
        return Err(StorageError::Io(format!(
            "目标路径是目录而非模型文件: {}",
            target.display()
        )));
    }
    if meta.len() > MAX_PVDOC_FILE_BYTES {
        return Err(StorageError::Io(format!(
            "文件体积 {:.1} MiB 超出允许上限 ({} MiB): {}",
            meta.len() as f64 / (1024.0 * 1024.0),
            MAX_PVDOC_FILE_BYTES / (1024 * 1024),
            target.display()
        )));
    }

    if target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sc"))
    {
        return Err(StorageError::Ghpv(
            "该文件为 SolidCraft (.sc) 工程包，请通过支持 SolidCore B-Rep 的桌面端/引擎加载".into(),
        ));
    }

    // 窥探文件头 4 字节魔数：识别 ZIP 归档（PK\x03\x04）与旧版高惠 BINFILE，避免仅靠后缀误判
    let mut header = [0u8; 4];
    let has_zip_or_bin_magic = fs::File::open(target)
        .ok()
        .and_then(|mut f| {
            use std::io::Read as _;
            f.read_exact(&mut header).ok()
        })
        .is_some_and(|()| &header == b"PK\x03\x04" || &header == b"BINF");

    if crate::ghpv::is_ghpv_file(target) || has_zip_or_bin_magic {
        return crate::ghpv::load_ghpv(target);
    }
    let text = fs::read_to_string(target)
        .map_err(|e| StorageError::Io(format!("读取 .pvdoc 失败 {}: {e}", target.display())))?;
    let clean_text = text.trim_start_matches('\u{feff}');
    let mut doc: PvDocument = serde_json::from_str(clean_text)
        .map_err(|e| StorageError::Deserialize(format!("解析 .pvdoc 失败: {e}")))?;
    if doc.schema_version == 0 || doc.schema_version > MAX_SUPPORTED_SCHEMA_VERSION {
        return Err(StorageError::UnsupportedSchemaVersion(doc.schema_version));
    }
    doc.dirty = false;
    // 修复历史漏口：桌面端 `load_document_tab_from_path` 等直调本函数打开 `.pvdoc`，
    // 必须与 `load_document` 同样对旧 `NameplateAndGround` 组合节点做无损拆分迁移
    // （幂等：已迁移文档零变化；发生迁移时置 dirty 提示保存）
    pv_model::migrate_legacy_attachments(&mut doc);
    Ok(doc)
}

/// 通用设备文档加载器：支持 `.pvdoc` 与高惠 `.ghpv` 格式
///
/// 加载成功后统一执行旧档无损迁移：旧 `NameplateAndGround` 组合节点自动拆分为
/// 独立铭牌支架与独立静电接地板（迁移已下沉至 `load_pvdoc` 与全部 `ghpv`
/// 加载入口，此处幂等重放，已迁移文档零变化）。
pub fn load_document(path: impl AsRef<Path>) -> Result<PvDocument, StorageError> {
    let mut doc = load_pvdoc(path)?;
    pv_model::migrate_legacy_attachments(&mut doc);
    Ok(doc)
}

/// 通用设备文档保存器：支持 `.pvdoc` 与高惠 `.ghpv` 格式
pub fn save_document(path: impl AsRef<Path>, doc: &PvDocument) -> Result<usize, StorageError> {
    save_pvdoc(path, doc)
}
