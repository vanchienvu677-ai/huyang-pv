//! 零 `unsafe` 外部进程插件启动参数封装（无头纯函数，零 I/O）
//!
//! 方案解耦五第 3 条：外部进程插件坚持环境净化 + 平台沙箱参数；本模块只
//! **构造启动参数与环境键集合**（[`PluginLaunchPlan`]），真实进程派生由调用方
//! 以标准库 `std::process::Command` 落地（`env_clear()` 后按白名单回填）——
//! 派生逻辑留在消费侧（pv-cli / 桌面），本 crate 保持零进程零 I/O。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 插件启动计划（环境净化白名单 + 平台沙箱参数 + 程序与实参）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLaunchPlan {
    /// 插件名（诊断/日志用，稳定英文代号）
    pub name: String,
    /// 可执行程序路径或命令名
    pub program: String,
    /// 实参序列
    pub args: Vec<String>,
    /// 环境净化后允许回填的键值白名单（默认仅 `PATH`/`LANG`/`TMPDIR`）
    pub env_allowlist: BTreeMap<String, String>,
    /// 平台沙箱参数（追加到实参尾部；macOS = sandbox-exec profile，Windows = Job Object 由派生方处理）
    pub sandbox_args: Vec<String>,
}

/// 构造环境净化白名单：固定三键（PATH/LANG/TMPDIR），仅回填宿主进程存在的键。
///
/// 返回的键集合即派生方 `env_clear()` 后应回填的全部内容——白名单之外的任何
/// 环境变量（含密钥类）一律不得进入插件进程。
pub fn build_env_allowlist(host_env: &dyn Fn(&str) -> Option<String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for key in ["PATH", "LANG", "TMPDIR"] {
        if let Some(v) = host_env(key) {
            out.insert(key.to_owned(), v);
        }
    }
    out
}

/// 构造 macOS `sandbox-exec` 参数（read-only 执行配置；非 macOS 返回空——
/// Windows 侧由派生方以 Job Object 强杀进程树兜底，见方案解耦五注记）
#[must_use]
pub fn sandbox_args_for_host_os(profile_name: &str) -> Vec<String> {
    if cfg!(target_os = "macos") {
        vec![
            "-p".to_string(),
            "(version 1)(allow default)(deny file-write*)(deny network*)".to_string(),
            format!(";{profile_name}"),
        ]
    } else {
        Vec::new()
    }
}

/// 装配完整启动计划（程序 + 实参 + 净化环境 + 平台沙箱）
#[must_use]
pub fn plan_launch(
    name: &str,
    program: &str,
    args: &[&str],
    host_env: &dyn Fn(&str) -> Option<String>,
) -> PluginLaunchPlan {
    PluginLaunchPlan {
        name: name.to_owned(),
        program: program.to_owned(),
        args: args.iter().map(|s| (*s).to_owned()).collect(),
        env_allowlist: build_env_allowlist(host_env),
        sandbox_args: sandbox_args_for_host_os(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_env(key: &str) -> Option<String> {
        match key {
            "PATH" => Some("/usr/bin:/bin".to_string()),
            "PVSTUDIO_SECRET" => Some("leak".to_string()),
            _ => None,
        }
    }

    /// 环境净化：白名单仅 PATH/LANG/TMPDIR，密钥类键绝不进入
    #[test]
    fn env_allowlist_blocks_non_whitelisted_keys() {
        let allow = build_env_allowlist(&fake_env);
        assert_eq!(allow.get("PATH").map(String::as_str), Some("/usr/bin:/bin"));
        assert!(!allow.contains_key("PVSTUDIO_SECRET"), "密钥键必须被净化");
        assert!(allow.len() <= 3);
    }

    /// macOS 沙箱参数含 deny file-write/network；装配计划带净化环境
    #[test]
    fn launch_plan_carries_sandbox_and_clean_env() {
        let plan = plan_launch("demo-plugin", "/opt/demo/bin/demo", &["--serve"], &fake_env);
        assert_eq!(plan.program, "/opt/demo/bin/demo");
        assert_eq!(plan.args, vec!["--serve"]);
        assert!(!plan.env_allowlist.contains_key("PVSTUDIO_SECRET"));
        if cfg!(target_os = "macos") {
            assert!(
                plan.sandbox_args
                    .iter()
                    .any(|a| a.contains("deny file-write")),
                "macOS 沙箱参数应含写拒绝：{:?}",
                plan.sandbox_args
            );
        }
    }
}
