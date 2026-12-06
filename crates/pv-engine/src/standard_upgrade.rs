//! 老项目标准快照升级提示与显式应用（第 2C-B 批）
//!
//! 打开工程时由桌面端顶部轻量提示条消费本模块的只读对比结果：
//! 默认**严格保持原工程标准口径，绝不擅自重算改数**；仅当用户显式确认
//! 「应用最新标准」时才更新快照锁定指纹（模型数值不受影响，仅记录口径）。

use crate::PvEngine;
use pv_model::standard_snapshot::StandardSnapshotLock;

/// 打开工程时的只读标准快照对比提示
///
/// 由 [`PvEngine::current_standard_upgrade_notice`] 生成；`has_diff` 为真时
/// 桌面端提示条展示差异域，用户可显式调用
/// [`PvEngine::apply_latest_standards_snapshot`] 锁定当前程序标准。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardUpgradeNotice {
    /// 当前程序标准与工程锁定快照是否存在差异
    /// （工程未记录快照的历史文件一律视为存在差异，但只提示不重算）
    pub has_diff: bool,
    /// 发生差异的标准域中文名列表（如「标准件目录版本」「接管净长公式」）
    pub changed_domains: Vec<String>,
    /// 工程是否已锁定冻结到其记录版本（true = 后续打开保持原口径不自动重算）
    pub locked: bool,
}

impl PvEngine {
    /// 对当前激活工程生成只读标准快照对比提示（不修改文档任何数值）
    ///
    /// - 工程带快照：与当前程序快照逐域对比，差异域以中文名返回；
    /// - 工程无快照（历史 `.pvdoc`）：视为存在差异，提示可显式比对后应用
    ///   最新标准，但**保持原口径不变**。
    #[must_use]
    pub fn current_standard_upgrade_notice(&self) -> Option<StandardUpgradeNotice> {
        let tab = self.current()?;
        Some(match tab.doc.standard_snapshot.as_ref() {
            None => StandardUpgradeNotice {
                has_diff: true,
                changed_domains: vec![
                    "工程未记录标准快照（历史工程）：可显式比对后应用最新标准，当前保持原口径"
                        .to_string(),
                ],
                locked: false,
            },
            Some(snap) => {
                let changed_domains = snap.diff_domains_from_current();
                StandardUpgradeNotice {
                    has_diff: !changed_domains.is_empty(),
                    changed_domains,
                    locked: snap.locked_to_project_version,
                }
            }
        })
    }

    /// 显式应用当前程序最新标准快照到激活工程
    ///
    /// 仅更新标准目录与公式的锁定指纹（`locked_to_project_version = true`），
    /// 不改动任何模型数值与几何参数；置脏以确保下次保存时快照随 `.pvdoc`
    /// 持久化，供后续打开时做精确的只读对比。
    pub fn apply_latest_standards_snapshot(&mut self) {
        let Some(tab) = self.current_mut() else {
            return;
        };
        tab.doc.standard_snapshot = Some(StandardSnapshotLock::capture_current(true));
        tab.doc.dirty = true;
        self.status_message =
            "已显式应用最新标准快照：本工程已锁定当前标准口径，模型数值保持不变".to_string();
    }
}
