//! 系统标准用户目录路由（架构解耦 Phase 1-2 解耦三第 1 条）
//!
//! 用户数据（配置 / 企业库 / 备份 / 导出 / 日志）彻底脱离安装目录与进程
//! cwd：macOS 下 `~/Library/Application Support/PVStudio` 与
//! `~/Library/Caches/PVStudio`，Windows 下 `%APPDATA%\PVStudio` 与
//! `%LOCALAPPDATA%\PVStudio`，Linux 下 XDG 基目录。零第三方依赖，仅 std。
//!
//! 升级红线：macOS `.app` 覆盖升级与 Windows `Program Files` 覆盖升级都
//! **不得触碰用户数据**——所有写路径必须经本模块解析（DoD：桌面端不再向
//! 相对路径写用户数据）。

use std::path::PathBuf;

fn home_dir() -> Option<PathBuf> {
    // 零依赖 HOME 解析：macOS/Linux 直读 HOME；Windows 用 USERPROFILE
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

fn app_support_root() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        home_dir().map(|h| {
            h.join("Library")
                .join("Application Support")
                .join("PVStudio")
        })
    } else if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("PVStudio"))
            .or_else(home_dir)
            .map(|p| p.join("PVStudio"))
    } else {
        // XDG 基目录（缺省 ~/.local/share）
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home_dir().map(|h| h.join(".local").join("share")))
            .map(|p| p.join("PVStudio"))
    }
}

fn cache_root() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        home_dir().map(|h| h.join("Library").join("Caches").join("PVStudio"))
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("PVStudio").join("cache"))
            .or_else(|| app_support_root().map(|p| p.join("cache")))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home_dir().map(|h| h.join(".cache")))
            .map(|p| p.join("PVStudio"))
    }
}

/// 系统标准用户目录集合（惰性解析，构造即定型；根不可得时各目录回退 cwd 下的
/// `.pvstudio-userdata` 并保留 `fell_back_to_cwd` 标记供调用方提示）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    /// 配置目录（视口方案 / 企业库等持久配置）
    pub config_dir: PathBuf,
    /// 数据目录（崩溃恢复快照等）
    pub data_dir: PathBuf,
    /// 文档自动备份目录
    pub backup_dir: PathBuf,
    /// 导出产物默认目录
    pub export_dir: PathBuf,
    /// 日志目录
    pub log_dir: PathBuf,
    /// 标准目录不可得、回退 cwd 的降级标记（调用方应状态栏提示）
    pub fell_back_to_cwd: bool,
}

impl AppPaths {
    /// 解析当前系统标准用户目录
    #[must_use]
    pub fn resolve() -> Self {
        let fallback_root = PathBuf::from(".pvstudio-userdata");
        let Some(support) = app_support_root() else {
            return Self {
                config_dir: fallback_root.join("config"),
                data_dir: fallback_root.join("data"),
                backup_dir: fallback_root.join("backups"),
                export_dir: fallback_root.join("output"),
                log_dir: fallback_root.join("logs"),
                fell_back_to_cwd: true,
            };
        };
        let cache = cache_root().unwrap_or_else(|| support.join("cache"));
        Self {
            config_dir: support.join("config"),
            data_dir: support.join("data"),
            backup_dir: support.join("backups"),
            export_dir: cache.join("output"),
            log_dir: support.join("logs"),
            fell_back_to_cwd: false,
        }
    }

    /// 就绪检查：标准目录齐全且未降级（cwd 降级时不视作就绪）
    #[must_use]
    pub fn is_standard(&self) -> bool {
        !self.fell_back_to_cwd
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 目录解析：全部为绝对路径、含 PVStudio 根、非空
    #[test]
    fn resolved_paths_are_absolute_and_namespaced() -> Result<(), String> {
        let p = AppPaths::resolve();
        for dir in [
            &p.config_dir,
            &p.data_dir,
            &p.backup_dir,
            &p.export_dir,
            &p.log_dir,
        ] {
            assert!(dir.is_absolute(), "目录必须绝对路径：{dir:?}");
            assert!(
                p.fell_back_to_cwd || dir.display().to_string().contains("PVStudio"),
                "目录应挂在 PVStudio 命名空间下：{dir:?}"
            );
        }
        Ok(())
    }

    /// 降级态：根不可得时回退 cwd 相对目录并置标记（不静默）
    #[test]
    fn fallback_keeps_cwd_marker() {
        // 构造一个显式降级实例（不依赖环境），验证不变式
        let f = PathBuf::from(".pvstudio-userdata");
        let p = AppPaths {
            config_dir: f.join("config"),
            data_dir: f.join("data"),
            backup_dir: f.join("backups"),
            export_dir: f.join("output"),
            log_dir: f.join("logs"),
            fell_back_to_cwd: true,
        };
        assert!(!p.is_standard());
        assert!(p.config_dir.starts_with(".pvstudio-userdata"));
    }
}
