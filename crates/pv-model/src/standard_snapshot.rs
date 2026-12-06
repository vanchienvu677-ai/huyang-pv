//! 老项目标准快照锁定（`StandardSnapshotLock`，第 2C-B 批）
//!
//! 新建/保存项目时记录当时程序内置标准目录版本指纹与核心计算公式代号；
//! 打开历史 `.pvdoc` 时由引擎层对比当前程序快照，存在差异仅生成只读提示，
//! **默认严格保持原项目标准参数与锁定标记不变（不擅自重算改数）**，
//! 老项目 BOM/管长/报价口径在升级程序后保持原样。
//!
//! 序列化兼容性：随 `.pvdoc` 持久化；旧版文件不带本字段时以 `Option::None`
//! 反序列化，100% 向后兼容（字段挂在 `PvDocument` 根元数据上）。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 当前程序内置标准目录发布代号（标准数据表升级签核后人工递增）
pub const STANDARDS_RELEASE_TAG: &str = "std-2026-12-06-r1";

/// 接管净长度计算公式版本代号（`Lnet = 法兰端面 − 内壁交点 − 法兰总高 + 伸出量` 口径）
pub const NOZZLE_NET_LENGTH_FORMULA_VER: &str = "net-len-v1";

/// 鞍座 Zick 强度校核公式版本代号（按 NB/T 47042 系数口径）
pub const ZICK_FORMULA_VER: &str = "zick-v1";

/// 核心计算公式代号 → 版本映射的当前值（快照捕获与差异对比共用）
#[must_use]
fn current_formula_versions() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert(
        "nozzle_net_length_formula_ver".to_string(),
        NOZZLE_NET_LENGTH_FORMULA_VER.to_string(),
    );
    map.insert("zick_formula_ver".to_string(), ZICK_FORMULA_VER.to_string());
    map
}

/// 公式代号 → 中文域名的展示映射（差异提示用）
const FORMULA_DOMAIN_LABELS: [(&str, &str); 2] = [
    ("nozzle_net_length_formula_ver", "接管净长公式"),
    ("zick_formula_ver", "鞍座强度校核公式"),
];

/// 老项目标准快照锁定记录（随 `.pvdoc` 持久化；缺失视为未记录历史快照）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StandardSnapshotLock {
    /// 保存时的标准目录版本指纹（对应 [`STANDARDS_RELEASE_TAG`]）
    pub catalog_fingerprint: String,
    /// 核心计算公式代号 → 保存时的版本（如接管净长、鞍座 Zick 校核）
    pub formula_versions: BTreeMap<String, String>,
    /// 是否已锁定冻结到项目版本（true = 打开时保持原口径不自动重算升级）
    pub locked_to_project_version: bool,
    /// 快照捕获时间戳（Unix 秒，仅供追溯展示；旧文件缺失时为 0）
    #[serde(default)]
    pub captured_at_unix_secs: u64,
}

impl StandardSnapshotLock {
    /// 捕获当前程序的标准快照指纹
    ///
    /// `locked_to_project_version` 传 `true` 表示该工程锁定冻结到本次捕获
    /// 版本：后续打开时即使程序标准已升级也保持原口径，仅温和提示可手动比对。
    #[must_use]
    pub fn capture_current(locked_to_project_version: bool) -> Self {
        let captured_at_unix_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            catalog_fingerprint: STANDARDS_RELEASE_TAG.to_string(),
            formula_versions: current_formula_versions(),
            locked_to_project_version,
            captured_at_unix_secs,
        }
    }

    /// 与当前程序快照对比，返回发生差异的域中文名列表（空 = 完全一致）
    ///
    /// 只读对比，绝不修改原文档任何数值。
    #[must_use]
    pub fn diff_domains_from_current(&self) -> Vec<String> {
        let mut domains = Vec::new();
        if self.catalog_fingerprint != STANDARDS_RELEASE_TAG {
            domains.push("标准件目录版本".to_string());
        }
        let current = current_formula_versions();
        for (key, label) in FORMULA_DOMAIN_LABELS {
            if self.formula_versions.get(key) != current.get(key) {
                domains.push(label.to_string());
            }
        }
        domains
    }
}
