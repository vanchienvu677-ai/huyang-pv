//! 项目文档库、报价单价配置台账与车间报工流水存储引擎
//!
//! 遵守 L3 正交解耦红线：不依赖 `pv-fab-quote`，单价表以 `serde_json::Value` 泛型载体落盘，
//! 由 L4 `pv-engine` 完成与 `PricingProfile` 的强类型编解码。

use crate::error::StorageError;
use crate::pvdoc::{load_pvdoc, save_pvdoc};
use pv_model::{MfgStage, NodeId, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// 已持久化的厂内报价与焊材定额配置表条目
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StoredPricingProfile {
    /// 唯一配置 ID（仅允许字母/数字/`-`/`_`）
    pub id: String,
    /// 显示名称
    pub name: String,
    /// 最近更新时间戳（Unix 秒）
    pub updated_unix_secs: u64,
    /// 序列化后的 `PricingProfile` JSON 载荷
    pub profile_json: serde_json::Value,
}

/// 车间制造报工流水记录（对齐 GHPV View 工序追溯）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkshopProgressLog {
    /// 流水序号
    pub seq: u64,
    /// 设备位号（如 `3E-128`）
    pub equipment_tag: String,
    /// 构件节点 ID
    pub node_id: NodeId,
    /// 构件名称
    pub node_name: String,
    /// 报工目标工序
    pub stage: MfgStage,
    /// 班组/操作员
    pub operator: String,
    /// 炉批号/检验单号
    pub heat_no: String,
    /// 备注
    pub remark: String,
    /// 报工时间戳（Unix 秒）
    pub timestamp_unix_secs: u64,
}

/// 项目库索引条目
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StoredProjectSummary {
    /// 项目 ID（对应文件名）
    pub project_id: String,
    /// 设备位号
    pub equipment_tag: String,
    /// 文档标题
    pub title: String,
    /// 节点总数
    pub node_count: usize,
}

/// 目录式原子 JSON 持久化仓库（供桌面端本地库与 Linux 无头服务端共享）
#[derive(Debug, Clone)]
pub struct WorkspaceStore {
    root_dir: PathBuf,
}

impl WorkspaceStore {
    /// 打开或初始化指定根目录的持久化仓库
    pub fn open(root_dir: impl AsRef<Path>) -> Result<Self, StorageError> {
        let root = root_dir.as_ref().to_path_buf();
        for sub in ["projects", "pricing_profiles", "workshop_logs"] {
            fs::create_dir_all(root.join(sub))
                .map_err(|e| StorageError::Io(format!("初始化存储子目录失败: {e}")))?;
        }
        Ok(Self { root_dir: root })
    }

    /// 仓库根目录路径
    #[must_use]
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    /// 保存设备项目文档 `.pvdoc`
    pub fn save_project(
        &self,
        project_id: &str,
        doc: &PvDocument,
    ) -> Result<PathBuf, StorageError> {
        validate_safe_id(project_id)?;
        let path = self
            .root_dir
            .join("projects")
            .join(format!("{project_id}.pvdoc"));
        let _ = save_pvdoc(&path, doc)?;
        Ok(path)
    }

    /// 加载设备项目文档 `.pvdoc`
    pub fn load_project(&self, project_id: &str) -> Result<PvDocument, StorageError> {
        validate_safe_id(project_id)?;
        let path = self
            .root_dir
            .join("projects")
            .join(format!("{project_id}.pvdoc"));
        load_pvdoc(&path)
    }

    /// 列出项目库中所有已保存的 `.pvdoc` 项目摘要
    /// 轻量项目计数（`GET /health` 专用：只数目录条目，不做全量文档反序列化）
    pub fn count_projects(&self) -> Result<usize, StorageError> {
        let dir = self.root_dir.join("projects");
        let entries = fs::read_dir(&dir).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                StorageError::Io("项目目录尚未创建".to_string())
            } else {
                StorageError::Io(format!("遍历项目目录失败: {e}"))
            }
        })?;
        Ok(entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("pvdoc"))
            .count())
    }

    pub fn list_projects(&self) -> Result<Vec<StoredProjectSummary>, StorageError> {
        let dir = self.root_dir.join("projects");
        let entries =
            fs::read_dir(&dir).map_err(|e| StorageError::Io(format!("遍历项目目录失败: {e}")))?;
        let mut list = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| StorageError::Io(format!("读取目录项失败: {e}")))?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("pvdoc") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok(doc) = load_pvdoc(&path) {
                list.push(StoredProjectSummary {
                    project_id: stem.to_string(),
                    equipment_tag: doc.meta.equipment_tag.clone(),
                    title: doc.title.clone(),
                    node_count: doc.total_node_count(),
                });
            }
        }
        list.sort_by(|a, b| a.project_id.cmp(&b.project_id));
        Ok(list)
    }

    /// 保存或更新厂内报价单价表配置
    pub fn save_pricing_profile(
        &self,
        id: &str,
        name: &str,
        profile_json: serde_json::Value,
    ) -> Result<StoredPricingProfile, StorageError> {
        validate_safe_id(id)?;
        let record = StoredPricingProfile {
            id: id.to_string(),
            name: name.to_string(),
            updated_unix_secs: now_unix_secs(),
            profile_json,
        };
        let path = self
            .root_dir
            .join("pricing_profiles")
            .join(format!("{id}.json"));
        write_json_atomic(&path, &record)?;
        Ok(record)
    }

    /// 读取指定 ID 的报价单价表配置
    pub fn load_pricing_profile(&self, id: &str) -> Result<StoredPricingProfile, StorageError> {
        validate_safe_id(id)?;
        let path = self
            .root_dir
            .join("pricing_profiles")
            .join(format!("{id}.json"));
        if !path.exists() {
            return Err(StorageError::NotFound(id.to_string()));
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| StorageError::Io(format!("读取单价表失败: {e}")))?;
        serde_json::from_str(&text)
            .map_err(|e| StorageError::Deserialize(format!("解析单价表 JSON 失败: {e}")))
    }

    /// 列出全部已保存的报价单价表 ID 与名称
    pub fn list_pricing_profiles(&self) -> Result<Vec<StoredPricingProfile>, StorageError> {
        let dir = self.root_dir.join("pricing_profiles");
        let entries =
            fs::read_dir(&dir).map_err(|e| StorageError::Io(format!("遍历单价表目录失败: {e}")))?;
        let mut out = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| StorageError::Io(format!("读取目录项失败: {e}")))?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&path)
                && let Ok(rec) = serde_json::from_str::<StoredPricingProfile>(&text)
            {
                out.push(rec);
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    /// 追加一条车间制造报工流水记录
    #[allow(clippy::too_many_arguments)]
    pub fn append_workshop_log(
        &self,
        equipment_tag: &str,
        node_id: NodeId,
        node_name: &str,
        stage: MfgStage,
        operator: &str,
        heat_no: &str,
        remark: &str,
    ) -> Result<WorkshopProgressLog, StorageError> {
        let safe_tag = sanitize_tag_for_filename(equipment_tag)?;
        let path = self
            .root_dir
            .join("workshop_logs")
            .join(format!("{safe_tag}.json"));
        let mut logs = if path.exists() {
            let bytes =
                fs::read(&path).map_err(|e| StorageError::Io(format!("读取报工流水失败: {e}")))?;
            // 审核 P0-3：报工流水是制造追溯记录，解析失败（含非 UTF-8 字节）绝不能按空列表继续追加后原子覆盖
            // （否则整台设备的历史报工被静默清空）。先原样备份损坏文件（同内容去重），再拒绝本次写入。
            match std::str::from_utf8(&bytes)
                .map_err(|e| format!("非 UTF-8 字节: {e}"))
                .and_then(|text| {
                    serde_json::from_str::<Vec<WorkshopProgressLog>>(text)
                        .map_err(|e| e.to_string())
                }) {
                Ok(v) => v,
                Err(parse_err) => {
                    let backup_note = backup_corrupt_workshop_log(&path, &bytes);
                    return Err(StorageError::Deserialize(format!(
                        "报工流水 {} 解析失败，已拒绝追加以免覆盖历史记录（{backup_note}）: {parse_err}",
                        path.display()
                    )));
                }
            }
        } else {
            Vec::new()
        };

        let next_seq = logs.last().map(|l| l.seq + 1).unwrap_or(1);
        let entry = WorkshopProgressLog {
            seq: next_seq,
            equipment_tag: equipment_tag.to_string(),
            node_id,
            node_name: node_name.to_string(),
            stage,
            operator: operator.to_string(),
            heat_no: heat_no.to_string(),
            remark: remark.to_string(),
            timestamp_unix_secs: now_unix_secs(),
        };
        logs.push(entry.clone());
        write_json_atomic(&path, &logs)?;
        Ok(entry)
    }

    /// 查询指定设备的全部车间报工流水
    pub fn list_workshop_logs(
        &self,
        equipment_tag: &str,
    ) -> Result<Vec<WorkshopProgressLog>, StorageError> {
        let safe_tag = sanitize_tag_for_filename(equipment_tag)?;
        let path = self
            .root_dir
            .join("workshop_logs")
            .join(format!("{safe_tag}.json"));
        if !path.exists() {
            return Ok(Vec::new());
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| StorageError::Io(format!("读取报工流水失败: {e}")))?;
        serde_json::from_str(&text)
            .map_err(|e| StorageError::Deserialize(format!("解析报工流水 JSON 失败: {e}")))
    }
}

/// 项目与车间报工统一存储后端抽象（当前由 `WorkspaceStore` JSON 目录库实现，预留 `sqlite` 后端热插拔）
pub trait ProjectRepository: Send + Sync {
    /// 保存设备项目文档 `.pvdoc`
    fn save_project(&self, project_id: &str, doc: &PvDocument) -> Result<PathBuf, StorageError>;
    /// 加载设备项目文档 `.pvdoc`
    fn load_project(&self, project_id: &str) -> Result<PvDocument, StorageError>;
    /// 列出项目库中所有已保存项目摘要
    fn count_projects(&self) -> Result<usize, StorageError>;

    fn list_projects(&self) -> Result<Vec<StoredProjectSummary>, StorageError>;
    /// 保存或更新厂内报价单价表配置
    fn save_pricing_profile(
        &self,
        id: &str,
        name: &str,
        profile_json: serde_json::Value,
    ) -> Result<StoredPricingProfile, StorageError>;
    /// 加载报价单价表配置
    fn load_pricing_profile(&self, id: &str) -> Result<StoredPricingProfile, StorageError>;
    /// 列出全部已保存的报价单价表
    fn list_pricing_profiles(&self) -> Result<Vec<StoredPricingProfile>, StorageError>;
    /// 追加一条车间制造报工流水记录
    #[allow(clippy::too_many_arguments)]
    fn append_workshop_log(
        &self,
        equipment_tag: &str,
        node_id: NodeId,
        node_name: &str,
        stage: MfgStage,
        operator: &str,
        heat_no: &str,
        remark: &str,
    ) -> Result<WorkshopProgressLog, StorageError>;
    /// 查询指定设备的车间报工流水列表
    fn list_workshop_logs(
        &self,
        equipment_tag: &str,
    ) -> Result<Vec<WorkshopProgressLog>, StorageError>;
}

impl ProjectRepository for WorkspaceStore {
    fn save_project(&self, project_id: &str, doc: &PvDocument) -> Result<PathBuf, StorageError> {
        WorkspaceStore::save_project(self, project_id, doc)
    }
    fn load_project(&self, project_id: &str) -> Result<PvDocument, StorageError> {
        WorkspaceStore::load_project(self, project_id)
    }
    fn count_projects(&self) -> Result<usize, StorageError> {
        WorkspaceStore::count_projects(self)
    }

    fn list_projects(&self) -> Result<Vec<StoredProjectSummary>, StorageError> {
        WorkspaceStore::list_projects(self)
    }
    fn save_pricing_profile(
        &self,
        id: &str,
        name: &str,
        profile_json: serde_json::Value,
    ) -> Result<StoredPricingProfile, StorageError> {
        WorkspaceStore::save_pricing_profile(self, id, name, profile_json)
    }
    fn load_pricing_profile(&self, id: &str) -> Result<StoredPricingProfile, StorageError> {
        WorkspaceStore::load_pricing_profile(self, id)
    }
    fn list_pricing_profiles(&self) -> Result<Vec<StoredPricingProfile>, StorageError> {
        WorkspaceStore::list_pricing_profiles(self)
    }
    fn append_workshop_log(
        &self,
        equipment_tag: &str,
        node_id: NodeId,
        node_name: &str,
        stage: MfgStage,
        operator: &str,
        heat_no: &str,
        remark: &str,
    ) -> Result<WorkshopProgressLog, StorageError> {
        WorkspaceStore::append_workshop_log(
            self,
            equipment_tag,
            node_id,
            node_name,
            stage,
            operator,
            heat_no,
            remark,
        )
    }
    fn list_workshop_logs(
        &self,
        equipment_tag: &str,
    ) -> Result<Vec<WorkshopProgressLog>, StorageError> {
        WorkspaceStore::list_workshop_logs(self, equipment_tag)
    }
}

fn validate_safe_id(id: &str) -> Result<(), StorageError> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(StorageError::InvalidId(format!(
            "标识仅允许 1~64 位 ASCII 字母/数字/-/_: {id}"
        )));
    }
    Ok(())
}

fn sanitize_tag_for_filename(tag: &str) -> Result<String, StorageError> {
    let cleaned: String = tag
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        return Err(StorageError::InvalidId("设备位号为空".to_string()));
    }
    Ok(cleaned)
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), StorageError> {
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let json = serde_json::to_string_pretty(value)
        .map_err(|e| StorageError::Serialize(format!("JSON 序列化失败: {e}")))?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let stem = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let tmp = path.with_file_name(format!("{stem}.{}.{seq}.tmp", std::process::id()));
    fs::write(&tmp, json.as_bytes())
        .map_err(|e| StorageError::Io(format!("写入临时文件失败: {e}")))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        StorageError::Io(format!("原子替换文件失败: {e}"))
    })?;
    Ok(())
}

fn backup_corrupt_workshop_log(path: &Path, corrupt_bytes: &[u8]) -> String {
    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return "备份路径解析失败，原文件未改动".to_string();
    };
    let prefix = format!("{file_name}.corrupt-");
    if let Some(parent) = path.parent()
        && let Ok(entries) = fs::read_dir(parent)
    {
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with(&prefix)
                && let Ok(existing) = fs::read(entry.path())
                && existing == corrupt_bytes
            {
                return format!("原损坏文件已有同内容备份 {}", entry.path().display());
            }
        }
    }

    let base_name = format!("{prefix}{}", now_unix_secs());
    let mut backup = path.with_file_name(&base_name);
    if backup.exists() {
        for idx in 1..=1000_u32 {
            let candidate = path.with_file_name(format!("{base_name}-{idx}"));
            if !candidate.exists() {
                backup = candidate;
                break;
            }
        }
    }
    match fs::write(&backup, corrupt_bytes) {
        Ok(()) => format!("原文件已备份至 {}", backup.display()),
        Err(e) => format!("备份原文件失败（{e}），原文件未改动"),
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "pvstudio_repo_{tag}_{}_{nanos}",
            std::process::id()
        ))
    }

    fn io(e: std::io::Error) -> StorageError {
        StorageError::Io(e.to_string())
    }

    fn count_corrupt_backups(root: &Path) -> Result<usize, StorageError> {
        Ok(fs::read_dir(root.join("workshop_logs"))
            .map_err(io)?
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".json.corrupt-"))
            .count())
    }

    /// 正常追加：序号自增、可回读
    #[test]
    fn workshop_log_append_increments_seq() -> Result<(), StorageError> {
        let root = unique_dir("log_ok");
        let store = WorkspaceStore::open(&root)?;
        let a =
            store.append_workshop_log("E-101", 1, "筒体", MfgStage::Blanked, "张三", "H001", "")?;
        let b =
            store.append_workshop_log("E-101", 2, "封头", MfgStage::Welded, "李四", "H002", "")?;
        assert_eq!((a.seq, b.seq), (1, 2));
        assert_eq!(store.list_workshop_logs("E-101")?.len(), 2);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    /// 审核 P0-3 回归：损坏的报工流水必须报错、原文件原样保留并生成备份，绝不被空列表覆盖
    #[test]
    fn corrupt_workshop_log_is_preserved_not_overwritten() -> Result<(), StorageError> {
        let root = unique_dir("log_corrupt");
        let store = WorkspaceStore::open(&root)?;
        store.append_workshop_log("E-101", 1, "筒体", MfgStage::Blanked, "张三", "H001", "")?;

        let log_path = root.join("workshop_logs").join("E-101.json");
        let corrupt = "[{\"seq\":1, \"equipment_tag\": 半截写入";
        fs::write(&log_path, corrupt).map_err(io)?;

        let result =
            store.append_workshop_log("E-101", 2, "封头", MfgStage::Welded, "李四", "H002", "");
        assert!(
            matches!(result, Err(StorageError::Deserialize(_))),
            "损坏的报工流水必须拒绝追加: {result:?}"
        );

        let after = fs::read_to_string(&log_path).map_err(io)?;
        assert_eq!(after, corrupt, "原报工流水文件不得被改写");
        assert_eq!(count_corrupt_backups(&root)?, 1, "必须生成一份损坏文件备份");

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    /// 审核回归：相同损坏内容连续失败重试只保留 1 份备份，避免目录膨胀
    #[test]
    fn corrupt_workshop_log_reuses_identical_backup() -> Result<(), StorageError> {
        let root = unique_dir("log_corrupt_dedup");
        let store = WorkspaceStore::open(&root)?;
        let log_path = root.join("workshop_logs").join("E-101.json");
        fs::write(&log_path, "{bad json").map_err(io)?;

        for _ in 0..2 {
            let res = store.append_workshop_log(
                "E-101",
                1,
                "筒体",
                MfgStage::Blanked,
                "张三",
                "H001",
                "",
            );
            assert!(matches!(res, Err(StorageError::Deserialize(_))));
        }
        assert_eq!(
            count_corrupt_backups(&root)?,
            1,
            "同内容连续重试不得重复备份"
        );

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    /// 审核回归：非 UTF-8 损坏字节也必须原样备份并拒绝写入
    #[test]
    fn non_utf8_corrupt_workshop_log_is_backed_up_and_rejected() -> Result<(), StorageError> {
        let root = unique_dir("log_non_utf8");
        let store = WorkspaceStore::open(&root)?;
        let log_path = root.join("workshop_logs").join("E-101.json");
        let raw_bad: [u8; 3] = [0xff, 0xfe, 0x00];
        fs::write(&log_path, raw_bad).map_err(io)?;

        let res =
            store.append_workshop_log("E-101", 1, "筒体", MfgStage::Blanked, "张三", "H001", "");
        assert!(
            matches!(res, Err(StorageError::Deserialize(_))),
            "非 UTF-8 报工流水必须返回反序列化错误并拒绝追加: {res:?}"
        );
        assert_eq!(
            fs::read(&log_path).map_err(io)?,
            raw_bad,
            "原文件字节不得被改动"
        );
        assert_eq!(
            count_corrupt_backups(&root)?,
            1,
            "必须生成 1 份损坏文件备份"
        );

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
