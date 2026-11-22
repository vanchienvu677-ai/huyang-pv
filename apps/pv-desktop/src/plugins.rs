//! PVStudio 双轨插件加载器（数据规则包 + 零 unsafe 子进程 JSON 命令插件）
//!
//! 扫描运行目录下的 `plugins/<插件目录>/plugin.json`：
//! 1. `pricing_profile` 数据插件：一键将厂内单价与定额 JSON 注入当前设备文档并重算 14 列报价；
//! 2. `command` 外部进程插件：通过 `stdin` 传入当前 `PvDocument` JSON，读取 `stdout` 返回的
//!    状态文案与标准 `EngineCommand` 列表并经由统一引擎事务执行（天然支持 Undo/Redo）。

use pv_engine::{EngineCommand, PricingProfile};
use pv_model::PvDocument;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// 插件类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    /// 外部子进程命令插件（Python / Rust / Node / Go 等任意语言）
    Command,
    /// 厂内单价与定额数据规则包（JSON）
    PricingProfile,
}

impl PluginKind {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Command => "[脚本]",
            Self::PricingProfile => "[数据包]",
        }
    }
}

/// `plugins/<name>/plugin.json` 清单定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    /// 插件唯一 ID
    pub id: String,
    /// 菜单显示名称
    pub name: String,
    /// 版本号
    #[serde(default = "default_version")]
    pub version: String,
    /// 悬停说明文案
    #[serde(default)]
    pub description: String,
    /// 插件类型
    pub kind: PluginKind,
    /// `kind == "command"` 时的可执行程序（如 `"python3"`）
    #[serde(default)]
    pub program: Option<String>,
    /// `kind == "command"` 时的参数列表（相对路径按插件目录解析）
    #[serde(default)]
    pub args: Vec<String>,
    /// `kind == "pricing_profile"` 时的 JSON 数据文件路径（相对插件目录）
    #[serde(default)]
    pub data_file: Option<String>,
}

fn default_version() -> String {
    "0.1.0".to_string()
}

/// 已发现的本地插件条目
#[derive(Debug, Clone)]
pub struct LoadedPlugin {
    pub manifest: PluginManifest,
    pub root_dir: PathBuf,
}

/// 发送给子进程插件 `stdin` 的标准 JSON 载荷
#[derive(Debug, Serialize)]
struct PluginInputPayload<'a> {
    schema_version: u32,
    output_dir: &'a str,
    doc: &'a PvDocument,
}

/// 子进程插件通过 `stdout` 返回的标准 JSON 响应
#[derive(Debug, Default, Deserialize)]
pub struct PluginOutputPayload {
    /// 展示在桌面端底部状态栏的提示文案
    #[serde(default)]
    pub status_message: Option<String>,
    /// 返回给主引擎顺序执行的标准 `EngineCommand`（自动进入 Undo/Redo）
    #[serde(default)]
    pub commands: Vec<EngineCommand>,
    /// 插件生成的外部文件路径列表（用于状态栏提示）
    #[serde(default)]
    pub exported_files: Vec<String>,
}

/// 本地插件注册表
#[derive(Debug, Clone, Default)]
pub struct PluginRegistry {
    pub plugins: Vec<LoadedPlugin>,
    pub load_warnings: Vec<String>,
}

impl PluginRegistry {
    /// 扫描默认 `plugins/` 目录发现所有有效插件
    #[must_use]
    pub fn discover_default() -> Self {
        Self::discover_in_dir(Path::new("plugins"))
    }

    /// 扫描指定目录下的 `<subdir>/plugin.json`
    #[must_use]
    pub fn discover_in_dir(base_dir: &Path) -> Self {
        let mut reg = Self::default();
        let Ok(entries) = std::fs::read_dir(base_dir) else {
            return reg;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let manifest_path = dir.join("plugin.json");
            if !manifest_path.is_file() {
                continue;
            }
            match std::fs::read_to_string(&manifest_path)
                .map_err(|e| format!("读取失败: {e}"))
                .and_then(|raw| {
                    serde_json::from_str::<PluginManifest>(&raw)
                        .map_err(|e| format!("JSON 解析失败: {e}"))
                }) {
                Ok(manifest) => reg.plugins.push(LoadedPlugin {
                    manifest,
                    root_dir: dir,
                }),
                Err(err) => reg.load_warnings.push(format!(
                    "{}: {err}",
                    manifest_path.display()
                )),
            }
        }
        reg.plugins
            .sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
        reg
    }
}

/// 加载 `pricing_profile` 数据插件中的厂内单价配置表
pub fn load_pricing_profile_plugin(plugin: &LoadedPlugin) -> Result<PricingProfile, String> {
    let rel = plugin
        .manifest
        .data_file
        .as_deref()
        .ok_or_else(|| format!("插件「{}」缺少 data_file 字段", plugin.manifest.name))?;
    let path = plugin.root_dir.join(rel);
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取单价包 {} 失败：{e}", path.display()))?;
    serde_json::from_str::<PricingProfile>(&raw)
        .map_err(|e| format!("解析单价包 {} 失败：{e}", path.display()))
}

/// 执行外部子进程 JSON 命令插件
pub fn run_command_plugin(
    plugin: &LoadedPlugin,
    doc: &PvDocument,
) -> Result<PluginOutputPayload, String> {
    let program = plugin
        .manifest
        .program
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("插件「{}」缺少 program 字段", plugin.manifest.name))?;

    let payload = PluginInputPayload {
        schema_version: 1,
        output_dir: "output",
        doc,
    };
    let input_json =
        serde_json::to_vec(&payload).map_err(|e| format!("序列化插件输入失败：{e}"))?;

    // 将相对参数路径中指向插件目录内存在的文件解析为绝对/完整路径
    let resolved_args: Vec<String> = plugin
        .manifest
        .args
        .iter()
        .map(|arg| {
            let candidate = plugin.root_dir.join(arg);
            if candidate.exists() {
                candidate.to_string_lossy().to_string()
            } else {
                arg.clone()
            }
        })
        .collect();

    let mut child = Command::new(program)
        .args(&resolved_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动插件进程 `{program}` 失败：{e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&input_json)
            .map_err(|e| format!("向插件写入模型 JSON 失败：{e}"))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("等待插件进程结束失败：{e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "插件「{}」执行失败（退出码 {:?}）：{}",
            plugin.manifest.name,
            output.status.code(),
            stderr.trim()
        ));
    }

    let stdout_str = String::from_utf8_lossy(&output.stdout);
    let trimmed = stdout_str.trim();
    if trimmed.is_empty() {
        return Ok(PluginOutputPayload {
            status_message: Some(format!("插件「{}」执行完成", plugin.manifest.name)),
            ..Default::default()
        });
    }

    serde_json::from_str::<PluginOutputPayload>(trimmed)
        .map_err(|e| format!("解析插件「{}」输出 JSON 失败：{e}", plugin.manifest.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_round_trip_parses_command_and_data_plugins() -> Result<(), serde_json::Error> {
        let cmd_json = r#"{
            "id": "demo.audit",
            "name": "示例 BOM 汇总导出",
            "version": "1.0.0",
            "description": "Python 示例插件",
            "kind": "command",
            "program": "python3",
            "args": ["run.py"]
        }"#;
        let m: PluginManifest = serde_json::from_str(cmd_json)?;
        assert_eq!(m.kind, PluginKind::Command);
        assert_eq!(m.program.as_deref(), Some("python3"));

        let data_json = r#"{
            "id": "demo.pricing",
            "name": "示例厂内单价包",
            "kind": "pricing_profile",
            "data_file": "pricing.json"
        }"#;
        let d: PluginManifest = serde_json::from_str(data_json)?;
        assert_eq!(d.kind, PluginKind::PricingProfile);
        assert_eq!(d.data_file.as_deref(), Some("pricing.json"));
        Ok(())
    }
}
