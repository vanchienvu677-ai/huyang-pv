//! PVStudio 双轨插件加载器（数据规则包 + 零 unsafe 后台子进程 JSON 命令插件）
//!
//! 扫描运行目录下的 `plugins/<插件目录>/plugin.json`：
//! 1. `pricing_profile` 数据插件：一键将厂内单价与定额 JSON 注入当前设备文档并重算 14 列报价；
//! 2. `command` 外部进程插件：在后台线程中以超时/输出上限受控方式运行，通过 `stdin` 传入当前
//!    `PvDocument` JSON，读取 `stdout` 返回的状态文案与标准 `EngineCommand` 列表，经由工作区路径
//!    白名单复核后再派发至统一引擎事务（天然支持单步 Undo/Redo，绝不阻塞桌面 GUI 主线程）。

use pv_engine::{EngineCommand, PricingProfile};
use pv_model::PvDocument;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

/// 子进程命令插件默认执行超时（秒）
pub const PLUGIN_TIMEOUT_SECS: u64 = 30;
/// 子进程命令插件单路输出（stdout/stderr）最大字节数（4 MiB）
pub const MAX_PLUGIN_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;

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

/// 后台运行中的子进程插件任务句柄（供桌面端每帧非阻塞轮询）
pub struct PendingPluginJob {
    pub plugin_name: String,
    /// 发起时的目标标签与场景版本；后台结果仅可回写到仍未变更的原文档。
    pub origin: Option<(u64, u64)>,
    started_at: Instant,
    rx: Receiver<Result<PluginOutputPayload, String>>,
}

pub(crate) fn plugin_origin_matches(
    origin: Option<(u64, u64)>,
    current: Option<(u64, u64)>,
) -> bool {
    origin.is_some() && origin == current
}

impl PendingPluginJob {
    /// 非阻塞轮询结果：`None` 表示仍在运行，`Some(res)` 表示已完成或失败
    #[must_use]
    pub fn try_poll(&self) -> Option<Result<PluginOutputPayload, String>> {
        match self.rx.try_recv() {
            Ok(res) => Some(res),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err(format!("插件「{}」后台线程意外中止", self.plugin_name)))
            }
        }
    }

    /// 已运行秒数
    #[must_use]
    pub fn elapsed_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }
}

/// 本地插件注册表
#[derive(Debug, Clone, Default)]
pub struct PluginRegistry {
    pub plugins: Vec<LoadedPlugin>,
    pub load_warnings: Vec<String>,
}

impl PluginRegistry {
    /// 扫描用户数据目录 `plugins/` 发现所有有效插件（统一收口至 `AppPaths::resolve()`）
    #[must_use]
    pub fn discover_default() -> Self {
        let dir = pv_storage::app_paths::AppPaths::resolve()
            .data_dir
            .join("plugins");
        Self::discover_in_dir(&dir)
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
                Err(err) => reg
                    .load_warnings
                    .push(format!("{}: {err}", manifest_path.display())),
            }
        }
        reg.plugins
            .sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
        reg
    }
}

/// 工作区白名单根：优先 `PVSTUDIO_WORKSPACE`，否则当前工作目录
fn workspace_root() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("PVSTUDIO_WORKSPACE")
        && !p.trim().is_empty()
    {
        return Ok(PathBuf::from(p));
    }
    std::env::current_dir().map_err(|e| format!("无法确定工作区根目录: {e}"))
}

/// 最深的已存在祖先（不跟随符号链接）及后续未创建段
fn split_deepest_existing(p: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    let mut ancestor = p.to_path_buf();
    let mut rest = Vec::new();
    while std::fs::symlink_metadata(&ancestor).is_err() {
        let (Some(name), Some(parent)) = (ancestor.file_name(), ancestor.parent()) else {
            break;
        };
        rest.push(name.to_os_string());
        ancestor = parent.to_path_buf();
    }
    rest.reverse();
    (ancestor, rest)
}

/// 校验插件返回命令中的路径是否落在工作区白名单根内（防空路径、`..`、根外绝对路径与符号链接逃逸）
fn resolve_workspace_path_in(root: &Path, raw: &str) -> Result<PathBuf, String> {
    if raw.trim().is_empty() {
        return Err("插件路径不能为空".to_string());
    }
    let root_c = root
        .canonicalize()
        .map_err(|_| format!("工作区根 {} 不存在或不可访问", root.display()))?;
    let given = Path::new(raw);
    let joined = if given.is_absolute() {
        given.to_path_buf()
    } else {
        root_c.join(given)
    };

    let mut parts: Vec<Component> = Vec::new();
    for comp in joined.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !parts
                    .last()
                    .is_some_and(|c| matches!(c, Component::Normal(_)))
                {
                    return Err(format!("插件路径 {raw} 逃逸工作区根 {}", root_c.display()));
                }
                parts.pop();
            }
            c => parts.push(c),
        }
    }

    let mut norm = PathBuf::new();
    let mut it = parts.iter().peekable();
    if let Some(Component::Prefix(p)) = it.next() {
        norm = PathBuf::from(format!(
            "{}{}",
            p.as_os_str().to_string_lossy(),
            std::path::MAIN_SEPARATOR_STR
        ));
    } else if it.peek().is_some() {
        norm = PathBuf::from(std::path::MAIN_SEPARATOR_STR);
    }
    for comp in it {
        if let Component::Normal(n) = comp {
            norm.push(n);
        }
    }

    let (ancestor, rest) = split_deepest_existing(&norm);
    let real = std::fs::canonicalize(&ancestor)
        .map_err(|_| format!("插件路径 {raw} 经失效符号链接或不可访问，已拒绝"))?;
    let mut resolved = real;
    for seg in rest {
        resolved.push(seg);
    }
    if !resolved.starts_with(&root_c) {
        return Err(format!(
            "插件路径 {raw} 超出工作区白名单 {}（含符号链接逃逸）",
            root_c.display()
        ));
    }
    Ok(resolved)
}

/// 批量校验插件返回的全部 `EngineCommand` 路径字段均在工作区白名单内
pub fn validate_plugin_commands_in(root: &Path, commands: &[EngineCommand]) -> Result<(), String> {
    for cmd in commands {
        for raw_path in pv_engine::command_path_fields(cmd) {
            let _ = resolve_workspace_path_in(root, raw_path)?;
        }
    }
    Ok(())
}

/// 加载 `pricing_profile` 数据插件中的厂内单价配置表（路径须落在插件目录白名单内，防 `..`/绝对路径逃逸）
pub fn load_pricing_profile_plugin(plugin: &LoadedPlugin) -> Result<PricingProfile, String> {
    let rel = plugin
        .manifest
        .data_file
        .as_deref()
        .ok_or_else(|| format!("插件「{}」缺少 data_file 字段", plugin.manifest.name))?;
    let path = resolve_workspace_path_in(&plugin.root_dir, rel)
        .map_err(|e| format!("插件「{}」data_file 路径越界：{e}", plugin.manifest.name))?;
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取单价包 {} 失败：{e}", path.display()))?;
    serde_json::from_str::<PricingProfile>(&raw)
        .map_err(|e| format!("解析单价包 {} 失败：{e}", path.display()))
}

/// 在后台线程中异步启动子进程命令插件（不阻塞桌面端 UI 帧循环）
#[must_use]
pub fn start_command_plugin(
    plugin: LoadedPlugin,
    doc: PvDocument,
    origin: Option<(u64, u64)>,
) -> PendingPluginJob {
    let plugin_name = plugin.manifest.name.clone();
    let (tx, rx) = mpsc::channel();
    let started_at = Instant::now();
    let spawn_res = thread::Builder::new()
        .name("pv-plugin-runner".to_string())
        .spawn(move || {
            let res = run_command_plugin(&plugin, &doc);
            let _ = tx.send(res);
        });
    if let Err(e) = spawn_res {
        let (err_tx, err_rx) = mpsc::channel();
        let _ = err_tx.send(Err(format!("创建插件后台线程失败：{e}")));
        return PendingPluginJob {
            plugin_name,
            origin,
            started_at,
            rx: err_rx,
        };
    }
    PendingPluginJob {
        plugin_name,
        origin,
        started_at,
        rx,
    }
}

fn read_bounded<R: Read>(reader: R, max_bytes: u64) -> Result<(Vec<u8>, bool), String> {
    let mut buf = Vec::new();
    let mut limited = reader.take(max_bytes.saturating_add(1));
    limited
        .read_to_end(&mut buf)
        .map_err(|e| format!("读取插件输出失败：{e}"))?;
    let exceeded = (buf.len() as u64) > max_bytes;
    if exceeded {
        buf.truncate(max_bytes as usize);
    }
    Ok((buf, exceeded))
}

/// 执行外部子进程 JSON 命令插件（带超时强杀、输出上限与工作区路径白名单复核）
pub fn run_command_plugin(
    plugin: &LoadedPlugin,
    doc: &PvDocument,
) -> Result<PluginOutputPayload, String> {
    run_command_plugin_with_timeout(plugin, doc, Duration::from_secs(PLUGIN_TIMEOUT_SECS))
}

fn run_command_plugin_with_timeout(
    plugin: &LoadedPlugin,
    doc: &PvDocument,
    timeout: Duration,
) -> Result<PluginOutputPayload, String> {
    let program = plugin
        .manifest
        .program
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("插件「{}」缺少 program 字段", plugin.manifest.name))?;

    // 插件产出目录下发给 AppPaths 标准导出目录的绝对路径
    // （相对 `output` 在打包 .app 从启动器打开时 cwd=`/`，插件写盘会静默失败）
    let output_dir = crate::default_output_file_path("");
    let payload = PluginInputPayload {
        schema_version: 1,
        output_dir: &output_dir,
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

    // 先接管 stdout/stderr 并发读取，避免子进程输出写满管道导致双向死锁
    let stdout_handle = child
        .stdout
        .take()
        .map(|out| thread::spawn(move || read_bounded(out, MAX_PLUGIN_OUTPUT_BYTES)));
    let stderr_handle = child
        .stderr
        .take()
        .map(|err| thread::spawn(move || read_bounded(err, MAX_PLUGIN_OUTPUT_BYTES)));

    if let Some(mut stdin) = child.stdin.take()
        && let Err(e) = stdin.write_all(&input_json)
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("向插件写入模型 JSON 失败：{e}"));
    }

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "插件「{}」执行超过 {} 秒超时限制，已强制终止",
                        plugin.manifest.name,
                        timeout.as_secs()
                    ));
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("轮询插件进程状态失败：{e}"));
            }
        }
    };

    let (stdout_bytes, stdout_exceeded) = match stdout_handle {
        Some(h) => h
            .join()
            .map_err(|_| "读取插件 stdout 线程异常".to_string())??,
        None => (Vec::new(), false),
    };
    let (stderr_bytes, _) = match stderr_handle {
        Some(h) => h
            .join()
            .map_err(|_| "读取插件 stderr 线程异常".to_string())??,
        None => (Vec::new(), false),
    };

    if stdout_exceeded {
        return Err(format!(
            "插件「{}」stdout 输出超过上限 {} MiB，已拒绝解析",
            plugin.manifest.name,
            MAX_PLUGIN_OUTPUT_BYTES / (1024 * 1024)
        ));
    }

    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        return Err(format!(
            "插件「{}」执行失败（退出码 {:?}）：{}",
            plugin.manifest.name,
            status.code(),
            stderr.trim()
        ));
    }

    let stdout_str = String::from_utf8_lossy(&stdout_bytes);
    let trimmed = stdout_str.trim();
    if trimmed.is_empty() {
        return Ok(PluginOutputPayload {
            status_message: Some(format!("插件「{}」执行完成", plugin.manifest.name)),
            ..Default::default()
        });
    }

    let parsed = serde_json::from_str::<PluginOutputPayload>(trimmed)
        .map_err(|e| format!("解析插件「{}」输出 JSON 失败：{e}", plugin.manifest.name))?;

    let ws_root = workspace_root()?;
    validate_plugin_commands_in(&ws_root, &parsed.commands)?;

    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_result_requires_unchanged_origin_tag_and_revision() {
        assert!(plugin_origin_matches(Some((7, 3)), Some((7, 3))));
        assert!(!plugin_origin_matches(Some((7, 3)), Some((8, 3))));
        assert!(!plugin_origin_matches(Some((7, 3)), Some((7, 4))));
        assert!(!plugin_origin_matches(None, Some((7, 3))));
        assert!(!plugin_origin_matches(Some((7, 3)), None));
    }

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

    #[test]
    fn plugin_command_path_whitelist_blocks_escapes() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("pv_plugin_ws_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("output")).map_err(|e| e.to_string())?;

        // 插件命令域现为纯文档原语（EngineCommand），含路径字段仅剩
        // 参考底模读取与 SW6 计算书读取两处输入 I/O
        let ok_cmds = vec![EngineCommand::CrossCheckSw6 {
            sw6_json_path: "output/safe_sw6.json".to_string(),
        }];
        assert!(validate_plugin_commands_in(&root, &ok_cmds).is_ok());

        let escape_cmds = vec![EngineCommand::CrossCheckSw6 {
            sw6_json_path: "../outside_sw6.json".to_string(),
        }];
        assert!(validate_plugin_commands_in(&root, &escape_cmds).is_err());

        let abs_escape = vec![EngineCommand::LoadReferenceMesh {
            path: "/tmp/evil_outside.stl".to_string(),
            scale: 1.0,
        }];
        assert!(validate_plugin_commands_in(&root, &abs_escape).is_err());

        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
