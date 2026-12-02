//! HuyangPV 工作区工程守卫工具（借鉴 SolidCraft `cargo xtask layers` 模式）
//!
//! 用法：
//! - `cargo run -p xtask -- layers`：校验 L0 → L5 严格单向依赖与无头服务端纯净性
//! - `cargo xtask check-deps`：执行工作区依赖分层与无头纯净性检查

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// 定义严格分层级别（数值越小越底层）
fn crate_layer(name: &str) -> Option<u8> {
    match name {
        "pv-geom" | "pv-standards" | "pv-text" => Some(0),
        "pv-model" | "pv-lining" => Some(1),
        "pv-kernel" | "pv-calc" => Some(2),
        "pv-viewport" | "pv-storage" | "pv-fab-quote" | "pv-export" => Some(3),
        "pv-engine" => Some(4),
        "pv-ui-kit" | "pv-viewport-gpu" | "pv-viewport-egui" | "pv-desktop" | "pv-server"
        | "pv-cli" | "pv-ai" | "pv-ext" => Some(5),
        _ => None,
    }
}

/// 禁止 L0~L4 核心引擎与无头服务端依赖的桌面 GUI/GPU 外部库
const FORBIDDEN_HEADLESS_DEPS: &[&str] = &["egui", "eframe", "egui-wgpu", "wgpu", "winit", "rfd"];

/// 无头纯净关键 crate：L0~L4 全部核心引擎 + L5 中的无头服务端/CLI（pv-server、pv-cli）
/// —— 这些成员禁止依赖桌面 GUI/GPU 库（Linux 服务器无头编译与部署红线，审查中危2）
#[must_use]
fn is_headless_critical(name: &str, layer: u8) -> bool {
    layer <= 4 || name == "pv-server" || name == "pv-cli" || name == "pv-ai" || name == "pv-ext"
}

/// 解析某个 Cargo.toml 的 `[dependencies]` 键名
/// 是否为参与分层/无头校验的依赖段（普通 / dev / build / target cfg 四类）
fn is_dependency_section(section: &str) -> bool {
    section == "dependencies"
        || section == "dev-dependencies"
        || section == "build-dependencies"
        || (section.starts_with("target.")
            && (section.ends_with(".dependencies")
                || section.ends_with(".dev-dependencies")
                || section.ends_with(".build-dependencies")))
}

/// 从 `foo = { package = "bar", ... }` 值中提取真实依赖名；普通写法返回 None
fn extract_package_name(value: &str) -> Option<&str> {
    let re = value.find("package")?;
    let rest = &value[re + "package".len()..];
    let eq = rest.find('=')?;
    let after = rest[eq + 1..].trim_start();
    let quote = after.find('"')?;
    let tail = &after[quote + 1..];
    let end = tail.find('"')?;
    Some(&tail[..end])
}

fn parse_dependencies(manifest_path: &Path) -> Result<(String, Vec<String>), String> {
    let text = fs::read_to_string(manifest_path)
        .map_err(|e| format!("无法读取 {}: {e}", manifest_path.display()))?;
    let mut pkg_name = String::new();
    let mut deps = Vec::new();
    let mut section = String::new();

    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.trim_matches(&['[', ']'][..]).trim().to_string();
            continue;
        }
        if section == "package"
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == "name"
        {
            pkg_name = v.trim().trim_matches('"').to_string();
        }
        // 审查中危1：依赖段必须覆盖 [dependencies] / [dev-dependencies] / [target.*.dependencies]，
        // 并解析 foo = { package = "bar" } 改名写法，堵住三类绕过（CI 按 --all-targets 构建时均生效）
        if is_dependency_section(&section)
            && let Some((k, v)) = line.split_once('=')
        {
            let key = k.trim();
            if key.is_empty() || key.starts_with('#') {
                continue;
            }
            let real_name = extract_package_name(v).unwrap_or(key);
            deps.push(real_name.to_string());
        }
    }

    if pkg_name.is_empty() {
        return Err(format!(
            "清单缺少 package.name: {}",
            manifest_path.display()
        ));
    }
    Ok((pkg_name, deps))
}

/// 收集工作区所有 crate 清单
fn collect_manifests(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut result = Vec::new();
    for dir in ["crates", "apps"] {
        let base = root.join(dir);
        if !base.exists() {
            continue;
        }
        let entries =
            fs::read_dir(&base).map_err(|e| format!("无法读取目录 {}: {e}", base.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("遍历目录失败: {e}"))?;
            let cargo_toml = entry.path().join("Cargo.toml");
            if cargo_toml.is_file() {
                result.push(cargo_toml);
            }
        }
    }
    result.sort();
    Ok(result)
}

/// 执行 L0 → L5 架构分层与无头纯净性检查
fn run_layers_check(root: &Path) -> Result<(), Vec<String>> {
    let manifests = collect_manifests(root).map_err(|e| vec![e])?;
    let mut violations = Vec::new();
    let mut graph: BTreeMap<String, (u8, Vec<String>)> = BTreeMap::new();

    for path in manifests {
        let (name, deps) = match parse_dependencies(&path) {
            Ok(v) => v,
            Err(e) => {
                violations.push(e);
                continue;
            }
        };
        let Some(layer) = crate_layer(&name) else {
            violations.push(format!("未注册分层的 crate: {name} ({})", path.display()));
            continue;
        };

        for dep in &deps {
            // 规则 1：核心引擎与无头服务端（pv-server/pv-cli）严禁引入桌面 GUI / GPU 依赖，
            // 保障 Linux 服务器无头编译（此前注释声称覆盖无头服务端但实现只查 L<=4，注释与实现不符）
            if is_headless_critical(&name, layer) && FORBIDDEN_HEADLESS_DEPS.contains(&dep.as_str())
            {
                violations.push(format!(
                    "[无头纯净违反] L{layer} crate `{name}` 禁止依赖桌面/GPU 库 `{dep}`"
                ));
            }
            // 规则 2：pv-ui-kit 必须保持零业务引擎依赖（SolidCraft Shared UI Kit 原则）
            if name == "pv-ui-kit" && dep.starts_with("pv-") && dep != "pv-geom" {
                violations.push(format!(
                    "[共享UI隔离违反] `pv-ui-kit` 禁止依赖业务 crate `{dep}`"
                ));
            }
            // 规则 3：严格单向分层（L0→L5 逐层依赖，仅 L5 允许非共享 UI 的桌面/GPU crate 同层协作）
            if let Some(dep_layer) = crate_layer(dep) {
                let allowed_same_layer = layer == 5 && name != "pv-ui-kit";
                if dep_layer > layer || (dep_layer == layer && !allowed_same_layer) {
                    violations.push(format!(
                        "[跨层依赖违反] L{layer} `{name}` 不允许依赖 L{dep_layer} `{dep}`"
                    ));
                }
            }
        }
        graph.insert(name, (layer, deps));
    }

    // 面板接线门禁与分层同源执行：可见命令必须已接线，隐藏命令不得接线
    violations.extend(check_palette_wiring(root));
    // 反向门禁：桌面引用的命令 id 必须已入注册表（防 Ribbon 双名漂移）
    violations.extend(check_desktop_command_ids(root));
    if violations.is_empty() {
        println!(
            "✅ HuyangPV L0→L5 分层依赖与面板命令接线门禁全部通过（共检查 {} 个 crate）：",
            graph.len()
        );
        for (name, (layer, deps)) in &graph {
            let internal: Vec<&String> = deps.iter().filter(|d| d.starts_with("pv-")).collect();
            println!("   - L{layer} {name:<18} -> {:?}", internal);
        }
        Ok(())
    } else {
        Err(violations)
    }
}

/// 语义化升级类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum BumpLevel {
    None,
    Patch,
    Minor,
    Major,
}

/// 解析语义化版本字符串 (例如 "2.1.0")
fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let clean = s.trim().trim_start_matches('v');
    let mut parts = clean.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    Some((major, minor, patch))
}

/// 读取根目录 Cargo.toml 中的 workspace version
fn read_workspace_version(root: &Path) -> Result<String, String> {
    let toml_path = root.join("Cargo.toml");
    let content = fs::read_to_string(&toml_path)
        .map_err(|e| format!("无法读取 {}: {e}", toml_path.display()))?;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("version")
            && let Some((k, v)) = trimmed.split_once('=')
            && k.trim() == "version"
        {
            return Ok(v.trim().trim_matches('"').to_string());
        }
    }
    Err("根目录 Cargo.toml 中未找到 version 字段".to_string())
}

/// 将新版本写入根目录 Cargo.toml
fn write_workspace_version(root: &Path, new_version: &str) -> Result<(), String> {
    let toml_path = root.join("Cargo.toml");
    let content = fs::read_to_string(&toml_path)
        .map_err(|e| format!("无法读取 {}: {e}", toml_path.display()))?;
    let mut new_lines = Vec::new();
    let mut in_workspace_pkg = false;
    let mut replaced = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[workspace.package]" {
            in_workspace_pkg = true;
            new_lines.push(line.to_string());
            continue;
        }
        if in_workspace_pkg && trimmed.starts_with('[') {
            in_workspace_pkg = false;
        }
        if in_workspace_pkg && trimmed.starts_with("version") && !replaced {
            new_lines.push(format!("version = \"{new_version}\""));
            replaced = true;
            continue;
        }
        new_lines.push(line.to_string());
    }

    if !replaced {
        return Err("未成功替换 [workspace.package] 下的 version".to_string());
    }
    fs::write(&toml_path, new_lines.join("\n") + "\n")
        .map_err(|e| format!("写入 {}: {e}", toml_path.display()))?;
    Ok(())
}

/// 分析 Git 提交决定升版级别
fn analyze_git_commits() -> Result<(BumpLevel, Vec<String>), String> {
    let last_tag_output = std::process::Command::new("git")
        .args(["describe", "--tags", "--abbrev=0"])
        .output();
    let git_log_range = match last_tag_output {
        Ok(out) if out.status.success() => {
            let tag = String::from_utf8_lossy(&out.stdout).trim().to_string();
            format!("{tag}..HEAD")
        }
        _ => "HEAD".to_string(),
    };

    let log_args = if git_log_range == "HEAD" {
        vec!["log", "-n", "30", "--oneline"]
    } else {
        vec!["log", &git_log_range, "--oneline"]
    };

    let output = std::process::Command::new("git")
        .args(&log_args)
        .output()
        .map_err(|e| format!("执行 git log 失败: {e}"))?;

    let text = String::from_utf8_lossy(&output.stdout);
    let mut max_level = BumpLevel::None;
    let mut commit_summaries = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        commit_summaries.push(trimmed.to_string());
        let lower = trimmed.to_lowercase();
        if lower.contains("breaking change") || lower.contains("!:") {
            max_level = max_level.max(BumpLevel::Major);
        } else if lower.contains("feat(") || lower.contains("feat:") {
            max_level = max_level.max(BumpLevel::Minor);
        } else if lower.contains("fix(")
            || lower.contains("fix:")
            || lower.contains("perf(")
            || lower.contains("refactor(")
            || lower.contains("chore(")
        {
            max_level = max_level.max(BumpLevel::Patch);
        }
    }

    Ok((max_level, commit_summaries))
}

/// 自动升版执行逻辑
fn run_bump(root: &Path, args: &[String]) -> Result<(), String> {
    let cur_ver_str = read_workspace_version(root)?;
    let (major, minor, patch) =
        parse_semver(&cur_ver_str).ok_or_else(|| format!("无法解析当前版本号: {cur_ver_str}"))?;

    let dry_run = args.iter().any(|a| a == "--dry-run");
    let explicit_level = if args.iter().any(|a| a == "--major") {
        Some(BumpLevel::Major)
    } else if args.iter().any(|a| a == "--minor") {
        Some(BumpLevel::Minor)
    } else if args.iter().any(|a| a == "--patch") {
        Some(BumpLevel::Patch)
    } else {
        None
    };

    let (analyzed_level, commits) = analyze_git_commits()?;
    println!(
        "🔍 PVStudio 自动版本分析（已扫描近 {} 条提交）...",
        commits.len()
    );
    for c in commits.iter().take(5) {
        println!("   • {c}");
    }
    if commits.len() > 5 {
        println!("   • ... 及其余 {} 条提交", commits.len() - 5);
    }

    let final_level = explicit_level.unwrap_or(if analyzed_level == BumpLevel::None {
        BumpLevel::Patch
    } else {
        analyzed_level
    });

    let (new_major, new_minor, new_patch) = match final_level {
        BumpLevel::Major => (major + 1, 0, 0),
        BumpLevel::Minor => (major, minor + 1, 0),
        BumpLevel::Patch | BumpLevel::None => (major, minor, patch + 1),
    };

    let new_ver_str = format!("{new_major}.{new_minor}.{new_patch}");
    println!("\n📦 版本流转计算结果:");
    println!("   当前版本: v{cur_ver_str}");
    println!("   升级类型: {final_level:?}");
    println!("   目标版本: v{new_ver_str}");

    if dry_run {
        println!("\n[--dry-run 试运行模式] 未实际修改 Cargo.toml");
    } else {
        write_workspace_version(root, &new_ver_str)?;
        println!("\n✅ 已自动更新 Cargo.toml [workspace.package] version = \"{new_ver_str}\"");
        println!("💡 建议提交并创建标准发布标签：");
        println!("   git commit -am \"chore(release): 升级版本至 v{new_ver_str}\"");
        println!("   git tag -a v{new_ver_str} -m \"release: PVStudio v{new_ver_str} 商业版\"");
    }

    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or_else(|| Path::new("."));

    match cmd {
        "layers" | "check-deps" => match run_layers_check(root) {
            Ok(()) => ExitCode::SUCCESS,
            Err(errs) => {
                eprintln!("❌ 发现 {} 处架构分层违规：", errs.len());
                for err in errs {
                    eprintln!("   • {err}");
                }
                ExitCode::FAILURE
            }
        },
        "metrics" => match run_metrics(root) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("❌ 指标采集失败: {e}");
                ExitCode::FAILURE
            }
        },
        "bump" => match run_bump(root, &args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("❌ 自动升版失败: {e}");
                ExitCode::FAILURE
            }
        },
        "ci" => match run_ci(root, &args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("❌ CI 路径剪枝执行失败: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            println!("PVStudio 工作区工程工具 (xtask):");
            println!(
                "  cargo run -p xtask -- layers                     校验 L0→L5 分层、无头边界与面板命令接线双向一致"
            );
            println!(
                "  cargo xtask check-deps                           校验工作区依赖分层与无头边界"
            );
            println!(
                "  cargo run -p xtask -- ci [--base REF] [--dry-run] [--all] 按变更路径剪枝并执行受影响 crate 测试"
            );
            println!(
                "  cargo run -p xtask -- bump [--dry-run]           依据 Git Conventional Commits 自动计算升版"
            );
            println!(
                "  cargo run -p xtask -- metrics                    输出全部可机器采集指标（采集不到的标 manual）"
            );
            println!("  cargo run -p xtask -- bump --patch               显式升级补丁版本 (Z+1)");
            println!("  cargo run -p xtask -- bump --minor               显式升级次版本 (Y+1)");
            println!("  cargo run -p xtask -- bump --major               显式升级主版本 (X+1)");
            ExitCode::SUCCESS
        }
    }
}

/// 从 `pv-engine/src/lib.rs` 文本解析注册表条目（id, palette_visible）
#[must_use]
fn parse_registry_entries(lib_text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let Some(start) = lib_text.find("fn registered_commands()") else {
        return out;
    };
    let end = lib_text[start..]
        .find("\n        ]")
        .or_else(|| lib_text[start..].find("\n    ]"))
        .map(|i| start + i)
        .unwrap_or(lib_text.len());
    let mut rest = &lib_text[start..end];
    while let Some(pos) = rest.find("RegisteredCommand {") {
        let block = &rest[pos..];
        let block_end = block.find("},").unwrap_or(block.len());
        let block = &block[..block_end];
        let id = block
            .split("id: \"")
            .nth(1)
            .and_then(|seg| seg.split('"').next())
            .unwrap_or_default()
            .to_string();
        let visible = !block.contains("palette_visible: false");
        if !id.is_empty() {
            out.push((id, visible));
        }
        rest = &rest[pos + block_end..];
    }
    out
}

/// 判断桌面源码是否接线了命令 id：`"id" =>` 或 `"id" |`（多臂共享动作）
#[must_use]
fn id_wired_in(desktop_text: &str, id: &str) -> bool {
    let needle = format!("\"{id}\"");
    let bytes = desktop_text.as_bytes();
    let mut from = 0;
    while let Some(pos) = desktop_text[from..].find(&needle) {
        let after = from + pos + needle.len();
        let tail = bytes
            .get(after..)
            .map(|b| String::from_utf8_lossy(b).to_string());
        if let Some(t) = tail
            && t.trim_start()
                .chars()
                .next()
                .is_some_and(|c| c == '|' || c == '=')
        {
            return true;
        }
        from = after;
    }
    false
}

/// 面板接线门禁：palette_visible=true 的命令必须在 pv-desktop 接线（否则面板死条目）；
/// palette_visible=false 的命令不得接线（已接线就该转可见，两处口径必须一致）
#[must_use]
fn check_palette_wiring_from(lib_text: &str, desktop_text: &str) -> Vec<String> {
    let mut violations = Vec::new();
    for (id, visible) in parse_registry_entries(lib_text) {
        let wired = id_wired_in(desktop_text, &id);
        if visible && !wired {
            violations.push(format!(
                "[面板接线缺失] 命令 `{id}` 标记 palette_visible=true 但 pv-desktop 未接线——要么接线，要么改标 API-only"
            ));
        }
        if !visible && wired {
            violations.push(format!(
                "[面板口径矛盾] 命令 `{id}` 标记 palette_visible=false 但 pv-desktop 已接线——应转回可见"
            ));
        }
    }
    violations
}

/// 读取真实仓库文件执行面板接线门禁（优先读取拆出后的 `registry.rs`，兼容回退 `lib.rs`）
fn check_palette_wiring(root: &Path) -> Vec<String> {
    let Some((lib_text, desktop)) = read_registry_and_desktop(root) else {
        return vec!["[面板接线] 无法读取注册表或桌面源码".to_string()];
    };
    check_palette_wiring_from(&lib_text, &desktop)
}

/// 读取注册表（`registry.rs`，兼容回退 `lib.rs`）与桌面全部 `.rs` 源码文本
fn read_registry_and_desktop(root: &Path) -> Option<(String, String)> {
    let reg_path = root.join("crates/pv-engine/src/registry.rs");
    let lib_path = if reg_path.is_file() {
        reg_path
    } else {
        root.join("crates/pv-engine/src/lib.rs")
    };
    let lib_text = fs::read_to_string(&lib_path).ok()?;
    let mut desktop = String::new();
    {
        let mut sink = |p: &Path| {
            if let Ok(t) = fs::read_to_string(p) {
                desktop.push_str(&t);
                desktop.push('\n');
            }
        };
        for_each_rs_file(&root.join("apps/pv-desktop/src"), 0, &mut sink);
    }
    Some((lib_text, desktop))
}

/// 判断字符串是否形如命令 id：`域.动作` 两段全小写蛇形（无路径分隔符、大写或空白）
#[must_use]
fn is_command_id_shape(lit: &str) -> bool {
    let mut parts = lit.split('.');
    let (Some(head), Some(tail), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let ok_seg = |s: &str| {
        !s.is_empty()
            && s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    ok_seg(head) && ok_seg(tail)
}

/// 提取触发调用（`trigger_registered_command` / `TriggerRegisteredCommand`）的
/// 第一个字符串实参：调用名到首个引号之间只允许空白/标识符/常见标点，且不得
/// 出现语句分号或另一引号（否则字面量属于后续语句，如紧随的文件名实参）。
fn collect_trigger_call_ids(text: &str, needle: &str, out: &mut BTreeSet<String>) {
    let mut from = 0;
    while let Some(pos) = text[from..].find(needle) {
        let after = from + pos + needle.len();
        let tail = &text[after..];
        if let Some(rel) = tail.find('"') {
            let between = &tail[..rel];
            let benign_gap = !between.contains(';')
                && between.chars().all(|c| {
                    c.is_whitespace() || c.is_ascii_alphanumeric() || ".,()_&|:".contains(c)
                });
            if benign_gap && let Some(close) = tail[rel + 1..].find('"') {
                let lit = &tail[rel + 1..rel + 1 + close];
                if is_command_id_shape(lit) {
                    out.insert(lit.to_string());
                }
            }
        }
        from = after;
    }
}

/// 提取桌面源码中「已接线」的命令 id 字符串：
/// ① match 臂 `"id" =>` / `"id" |`（多臂共享动作）；② `trigger_registered_command`
/// / `TriggerRegisteredCommand` 调用的字符串实参。文件名字面量因不具备接线
/// 上下文（后随 `=>`/`|` 或紧跟触发调用名）而被天然排除。
#[must_use]
fn extract_wired_command_ids(desktop_text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for needle in ["trigger_registered_command", "TriggerRegisteredCommand"] {
        collect_trigger_call_ids(desktop_text, needle, &mut out);
    }
    let mut from = 0;
    while let Some(q) = desktop_text[from..].find('"') {
        let open = from + q;
        let Some(close_rel) = desktop_text[open + 1..].find('"') else {
            break;
        };
        let close = open + 1 + close_rel;
        let lit = &desktop_text[open + 1..close];
        if is_command_id_shape(lit) {
            let wired_match_arm = desktop_text[close + 1..]
                .trim_start()
                .chars()
                .next()
                .is_some_and(|c| c == '|' || c == '=');
            if wired_match_arm {
                out.insert(lit.to_string());
            }
        }
        from = close + 1;
    }
    out
}

/// 反向门禁：桌面引用（接线）的命令 id 必须已入注册表——Ribbon 触发了注册表
/// 没有的 id，面板/CLI/MCP 侧就搜不到、口径漂移（此前 `export.nozzle_csv`
/// 与桌面 `export.nozzle_data_csv` 双名并存即此缺陷）
#[must_use]
fn check_desktop_command_ids_from(lib_text: &str, desktop_text: &str) -> Vec<String> {
    let registered: BTreeSet<String> = parse_registry_entries(lib_text)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    extract_wired_command_ids(desktop_text)
        .into_iter()
        .filter(|id| !registered.contains(id))
        .map(|id| {
            format!("[命令未注册] 桌面引用的命令 `{id}` 未入 registered_commands()——补注册或改用已注册 id")
        })
        .collect()
}

/// 读取真实仓库文件执行「桌面引用命令 id 必须已注册」门禁
fn check_desktop_command_ids(root: &Path) -> Vec<String> {
    let Some((lib_text, desktop)) = read_registry_and_desktop(root) else {
        return vec!["[命令未注册] 无法读取注册表或桌面源码".to_string()];
    };
    check_desktop_command_ids_from(&lib_text, &desktop)
}

/// 递归收集 .rs 文件并逐个回调（供面板接线门禁拼接桌面源码）
fn for_each_rs_file<F: FnMut(&Path)>(dir: &Path, depth: usize, f: &mut F) {
    if depth > 6 {
        return;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name == "target" || name == ".git" {
                    continue;
                }
                for_each_rs_file(&p, depth + 1, f);
            } else if p.extension().is_some_and(|x| x == "rs") {
                f(&p);
            }
        }
    }
}

/// 采集全部可机器采集指标并输出（设计 §10：采集不到的如实标 manual）
fn run_metrics(root: &Path) -> Result<(), String> {
    let mut out = BTreeMap::<String, String>::new();

    // ① 源扫描类指标
    let walker = |p: &Path| -> Vec<PathBuf> {
        let mut files = Vec::new();
        collect_rs_files(p, &mut files, 0);
        files
    };
    let rs_files = walker(root);
    let mut csv_escape_defs = 0usize;
    for f in &rs_files {
        // 排除 xtask 自身（扫描器源码含该字符串，自引用会虚增计数）
        if f.to_string_lossy().contains("/xtask/") {
            continue;
        }
        if let Ok(text) = fs::read_to_string(f) {
            csv_escape_defs += text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .filter(|l| l.contains("fn csv_escape"))
                .count();
        }
    }
    out.insert("csv_escape_definitions".into(), csv_escape_defs.to_string());

    // ② 命令注册表覆盖率（扫描整个 crates/pv-engine/src/：enum 变体数 vs registry id 数）
    let engine_dir = root.join("crates/pv-engine/src");
    let mut engine_src = String::new();
    {
        let mut sink = |p: &Path| {
            if let Ok(t) = fs::read_to_string(p) {
                engine_src.push_str(&t);
                engine_src.push('\n');
            }
        };
        for_each_rs_file(&engine_dir, 0, &mut sink);
    }
    if !engine_src.is_empty() {
        let variants = count_engine_variants(&engine_src);
        let registry = engine_src
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .filter(|l| l.trim_start().starts_with("id: \""))
            .count();
        out.insert("engine_command_variants".into(), variants.to_string());
        out.insert("registry_entries".into(), registry.to_string());
    } else {
        out.insert("engine_command_variants".into(), "manual".into());
    }

    // ③ golden 用例数
    let golden_dir = root.join("crates/pv-calc/tests/golden");
    let golden_count = count_test_fns(&golden_dir);
    out.insert("golden_cases".into(), golden_count.to_string());

    // ④ ai-bench 用例数与最近成绩
    let cases_dir = root.join("ai-bench/cases");
    let bench_count = fs::read_dir(&cases_dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                .count()
        })
        .unwrap_or(0);
    out.insert("ai_bench_cases".into(), bench_count.to_string());
    for (key, file) in [
        ("ai_bench_baseline_field_accuracy", "last_run_baseline.json"),
        ("ai_bench_template_field_accuracy", "last_run_template.json"),
    ] {
        let p = root.join("ai-bench").join(file);
        match fs::read_to_string(&p) {
            Ok(text) => {
                if let Some(pos) = text.find("\"field_accuracy\"") {
                    let rest = &text[pos + 18..];
                    let num: String = rest
                        .trim_start_matches([' ', ':', ' '])
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect();
                    out.insert(key.into(), num);
                } else {
                    out.insert(key.into(), "manual".into());
                }
            }
            Err(_) => {
                out.insert(key.into(), "未跑".into());
            }
        }
    }

    // ⑤ 测试总数（跑 cargo test 计数——耗时项放最后）
    let test_total = run_test_count();
    out.insert("test_total".into(), test_total);

    println!("=== PVStudio 可机器采集指标 ===");
    for (k, v) in &out {
        println!("{k}: {v}");
    }
    println!("four_piece: manual（四件套需逐项实跑，本命令不代跑避免双重计时）");
    Ok(())
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name == "target" || name == ".git" {
                    continue;
                }
                collect_rs_files(&p, out, depth + 1);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
}

/// 数 EngineCommand 变体（顶层 4 空格缩进的大写标识符行）
#[must_use]
pub fn count_engine_variants(text: &str) -> usize {
    let in_enum = text
        .find("pub enum EngineCommand {")
        .map(|pos| &text[pos..]);
    let Some(body) = in_enum else { return 0 };
    let end = body.find("\n}").unwrap_or(body.len());
    let body = &body[..end];
    body.lines()
        .filter(|l| l.starts_with("    ") && !l.starts_with("        "))
        .filter_map(|l| l.trim().split('{').next().map(str::trim))
        .filter(|n| n.chars().next().is_some_and(char::is_uppercase))
        .count()
}

fn count_test_fns(dir: &Path) -> usize {
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "rs")
            && let Ok(text) = fs::read_to_string(&p)
        {
            n += text.matches("#[test]").count();
        }
    }
    n
}

fn run_test_count() -> String {
    let out = env::var("PVSTUDIO_METRICS_SKIP_TESTS")
        .map(|_| String::new())
        .unwrap_or_default();
    if !out.is_empty() {
        return "manual".into();
    }
    let Ok(output) =
        std::process::Command::new(env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .args(["test", "--workspace", "--", "--list"])
            .output()
    else {
        return "manual".into();
    };
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let n: usize = text.lines().filter(|l| l.contains(": test")).count();
    if n == 0 {
        "manual".into()
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(tag: &str, content: &str) -> Result<(String, Vec<String>), String> {
        let path =
            env::temp_dir().join(format!("xtask_manifest_test_{tag}_{}", std::process::id()));
        fs::write(&path, content).map_err(|e| format!("写夹具失败: {e}"))?;
        parse_dependencies(&path)
    }

    /// 审查中危1：三类绕过写法必须被解析进依赖图
    #[test]
    fn parser_catches_dev_target_and_rename_bypasses() -> Result<(), String> {
        let (name, deps) = manifest(
            "bypass",
            r#"
[package]
name = "sneaky-crate"

[dependencies]
serde = "1"
# 注释掉的 fake-dep = "1" 不算
bar = { package = "gui-secret", version = "0.1" }

[dev-dependencies]
pv-desktop = { path = "../apps/pv-desktop" }

[target.'cfg(target_os = "macos")'.dependencies]
pv-viewport-egui = "2"
"#,
        )?;
        assert_eq!(name, "sneaky-crate");
        for expect in ["serde", "gui-secret", "pv-desktop", "pv-viewport-egui"] {
            assert!(
                deps.iter().any(|d| d == expect),
                "依赖 {expect} 未被解析，实际: {deps:?}"
            );
        }
        assert!(
            !deps.iter().any(|d| d.contains("fake-dep")),
            "注释行不得计入依赖"
        );
        Ok(())
    }

    #[test]
    fn parser_keeps_plain_dependencies_behavior() -> Result<(), String> {
        let (name, deps) = manifest(
            "plain",
            r#"
[package]
name = "pv-plain"
version = "0.1.0"

[dependencies]
pv-geom = { workspace = true }
serde = { workspace = true }

[features]
sqlite = []
"#,
        )?;
        assert_eq!(name, "pv-plain");
        assert!(deps.contains(&"pv-geom".to_string()));
        assert!(deps.contains(&"serde".to_string()));
        assert!(
            !deps.contains(&"sqlite".to_string()),
            "features 段不得计入依赖"
        );
        Ok(())
    }
}

#[cfg(test)]
mod headless_tests {
    use super::is_headless_critical;

    /// 审查中危2：无头纯净禁令必须覆盖 pv-server / pv-cli（L5 无头成员）
    #[test]
    fn headless_critical_covers_l0_to_l4_and_headless_l5() {
        assert!(is_headless_critical("pv-geom", 0));
        assert!(is_headless_critical("pv-model", 1));
        assert!(is_headless_critical("pv-kernel", 2));
        assert!(is_headless_critical("pv-calc", 2));
        assert!(is_headless_critical("pv-viewport", 3));
        assert!(is_headless_critical("pv-engine", 4));
        assert!(is_headless_critical("pv-server", 5));
        assert!(is_headless_critical("pv-cli", 5));
        // 桌面/GUI 成员不受该禁令约束（本就允许 GUI 依赖）
        assert!(!is_headless_critical("pv-desktop", 5));
        assert!(!is_headless_critical("pv-viewport-egui", 5));
        assert!(!is_headless_critical("pv-ui-kit", 5));
    }
}

#[cfg(test)]
mod metrics_tests {
    use super::count_engine_variants;

    /// metrics 扫描口径：变体计数须与 exhaustive 注册表测试一致
    #[test]
    fn counts_variants_correctly() {
        let src = "pub enum EngineCommand {\n    NewEmptyDocument,\n    OpenPreset { key: String },\n    Undo,\n}\n";
        assert_eq!(count_engine_variants(src), 3);
        // 深缩进行不计
        let nested = "pub enum EngineCommand {\n    Undo,\n        Inner,\n}\n";
        assert_eq!(count_engine_variants(nested), 1);
    }
}

#[cfg(test)]
mod palette_wiring_tests {
    use super::{check_palette_wiring_from, parse_registry_entries};

    const LIB: &str = r#"
fn registered_commands() -> &'static [RegisteredCommand] {
    &[
        RegisteredCommand {
            id: "file.new",
            title: "新建",
            category: "文件",
            shortcut: "",
            description: "新建文档",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "calc.sw6_crosscheck",
            title: "核对",
            category: "计算",
            shortcut: "",
            description: "SW6 核对",
            palette_visible: false,
        },
    ]
        ]
    }
"#;

    #[test]
    fn wiring_gate_flags_missing_and_contradictions() {
        // file.new 已接线；隐藏命令未接线（API-only，正确）
        let desktop = "match id { \"file.new\" => run(), _ => {} }";
        let lib = LIB.replace("calc.sw6_crosscheck", "calc.hidden_x");
        let v = check_palette_wiring_from(&lib, desktop);
        assert!(v.is_empty(), "应全通过: {v:?}");

        // file.new 不接线 → 缺失
        let v = check_palette_wiring_from(&lib, "match id { _ => {} }");
        assert_eq!(v.len(), 1);
        assert!(v[0].contains("面板接线缺失"));

        // 隐藏命令却接线了 → 口径矛盾
        let v = check_palette_wiring_from(
            &lib,
            "match id { \"file.new\" => run(), \"calc.hidden_x\" | \"x\" => run(), _ => {} }",
        );
        assert_eq!(v.len(), 1);
        assert!(v[0].contains("面板口径矛盾"));
    }

    #[test]
    fn registry_parser_reads_visibility() {
        let e = parse_registry_entries(LIB);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0], ("file.new".to_string(), true));
        assert_eq!(e[1], ("calc.sw6_crosscheck".to_string(), false));
    }
}

#[cfg(test)]
mod desktop_command_ids_tests {
    use super::{check_desktop_command_ids_from, extract_wired_command_ids, is_command_id_shape};
    use std::collections::BTreeSet;

    /// id 形状判定：两段小写蛇形放行，路径分隔符/大写/多段拒绝；
    /// `recent_files.json` 等裸文件名形状合法，靠「接线上下文」排除（见提取测试）
    #[test]
    fn command_id_shape_rejects_paths_and_mixed_case() {
        assert!(is_command_id_shape("file.save_as"));
        assert!(is_command_id_shape("export.nozzle_data_csv"));
        assert!(is_command_id_shape("recent_files.json"));
        assert!(!is_command_id_shape("config/viewport_scheme.json"));
        assert!(!is_command_id_shape("Export.Step"));
        assert!(!is_command_id_shape("a.b.c"));
        assert!(!is_command_id_shape(".dot"));
        assert!(!is_command_id_shape("nodot"));
    }

    /// 接线提取：match 臂与触发调用入集，文件名与普通实参不入集
    #[test]
    fn wired_extraction_covers_match_arms_and_trigger_calls() {
        let src = r#"
            match id {
                "file.save_as" => run(),
                "view.a" | "view.b" => run(),
                _ => {}
            }
            app.trigger_registered_command(ui.ctx(), "export.visible_projection_dxf");
            actions.push(UiAction::TriggerRegisteredCommand(
                "model.wizard".to_string(),
            ));
            let p = Path::new("recent_files.json");
            read_to_string("config/recent_files.json");
        "#;
        let got = extract_wired_command_ids(src);
        let expect: BTreeSet<String> = [
            "file.save_as",
            "view.a",
            "view.b",
            "export.visible_projection_dxf",
            "model.wizard",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(got, expect, "接线 id 提取应精确（文件名/普通实参不入集）");
        // 反例：触发调用之后的文件名字面量不得被误吞（其间出现 `;` 即视为后续语句）
        let adjacent = r#"
            app.trigger_registered_command(ui.ctx(), "model.wizard");
            let path = std::path::Path::new("recent_files.json");
        "#;
        let got = extract_wired_command_ids(adjacent);
        assert_eq!(got.len(), 1, "只应提取触发调用实参: {got:?}");
        assert!(got.contains("model.wizard"));
        // 正例：多字节中文字符场景提取不受影响（collect_trigger_call_ids 只做
        // ASCII 定位与逐字符判定，无字节窗口切片）
        let cjk = format!(
            "{}app.trigger_registered_command(ctx, \"model.wizard\");",
            "中文注释。".repeat(40)
        );
        let got = extract_wired_command_ids(&cjk);
        assert!(got.contains("model.wizard"), "中文场景仍须提取: {got:?}");
    }

    /// 反向门禁：桌面接线了未注册 id 即报错；已注册则放行
    #[test]
    fn desktop_gate_flags_unregistered_wired_ids() {
        let lib = r#"
            fn registered_commands() -> &'static [RegisteredCommand] {
                &[
                RegisteredCommand {
                    id: "file.new",
                    title: "新建",
                    category: "文件",
                    shortcut: "",
                    description: "新建文档",
                    palette_visible: true,
                },
                ]
            }"#;
        let desktop = r#"match id { "file.new" => run(), "file.save_as" => run(), _ => {} }"#;
        let v = check_desktop_command_ids_from(lib, desktop);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(v[0].contains("file.save_as"));
        assert!(v[0].contains("命令未注册"));

        let v = check_desktop_command_ids_from(lib, r#"match id { "file.new" => run(), _ => {} }"#);
        assert!(v.is_empty(), "全部已注册应放行: {v:?}");
    }
}

/// 基于变更路径裁剪出的 CI 测试执行计划（对标 SolidCraft `xtask ci` 路径剪枝）
#[derive(Debug, Clone, PartialEq, Eq)]
enum CiPlan {
    /// 仅变更文档/脚本等非 Rust 源码，只需过 `xtask layers`
    SkipTests,
    /// 精准运行受影响 crate 及其下游传递依赖闭包
    Packages(BTreeSet<String>),
    /// 根配置/锁文件/xtask 变更，触发全工作区测试
    FullWorkspace,
}

/// 构建工作区内部 crate 的反向依赖邻接表（dep -> 直接依赖它的下游 crate 列表）
fn build_reverse_dep_graph(root: &Path) -> Result<BTreeMap<String, Vec<String>>, String> {
    let manifests = collect_manifests(root)?;
    let mut rev: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in manifests {
        let (pkg, deps) = parse_dependencies(&path)?;
        rev.entry(pkg.clone()).or_default();
        for dep in deps {
            if crate_layer(&dep).is_some() {
                rev.entry(dep).or_default().push(pkg.clone());
            }
        }
    }
    Ok(rev)
}

/// 从变更文件列表与反向依赖图推导最小完备 CI 测试范围
#[must_use]
fn plan_ci_packages(changed_paths: &[String], rev_deps: &BTreeMap<String, Vec<String>>) -> CiPlan {
    if changed_paths.is_empty() {
        return CiPlan::SkipTests;
    }
    let mut seeds: BTreeSet<String> = BTreeSet::new();
    let mut saw_non_doc = false;

    for raw in changed_paths {
        let norm = raw.trim().replace('\\', "/");
        if norm.is_empty() {
            continue;
        }
        // 文档与离线评测脚本不触发编译测试
        if norm.starts_with("docs/")
            || norm.starts_with("ai-bench/")
            || norm.starts_with("scripts/")
            || norm.ends_with(".md")
        {
            continue;
        }
        saw_non_doc = true;
        // 根工作区配置、锁文件或 xtask 自身变动 -> 全量工作区校验
        if norm == "Cargo.toml"
            || norm == "Cargo.lock"
            || norm == "rust-toolchain.toml"
            || norm.starts_with(".cargo/")
            || norm.starts_with("xtask/")
        {
            return CiPlan::FullWorkspace;
        }
        // 映射 crates/<pkg>/... 或 apps/<pkg>/...
        let mut segs = norm.split('/');
        if let (Some(top), Some(pkg)) = (segs.next(), segs.next())
            && (top == "crates" || top == "apps")
            && rev_deps.contains_key(pkg)
        {
            seeds.insert(pkg.to_string());
            continue;
        }
        // 未识别的顶层代码改动保守升级为全工作区
        return CiPlan::FullWorkspace;
    }

    if !saw_non_doc {
        return CiPlan::SkipTests;
    }
    if seeds.is_empty() {
        return CiPlan::FullWorkspace;
    }

    // BFS 计算反向依赖传递闭包
    let mut affected = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    for s in seeds {
        if affected.insert(s.clone()) {
            queue.push_back(s);
        }
    }
    while let Some(cur) = queue.pop_front() {
        if let Some(dependents) = rev_deps.get(&cur) {
            for dep in dependents {
                if affected.insert(dep.clone()) {
                    queue.push_back(dep.clone());
                }
            }
        }
    }
    CiPlan::Packages(affected)
}

/// 从单行 `git status --porcelain` 提取受影响路径（跨 crate 重命名 `old -> new` 同时纳入源与目标）
#[must_use]
fn extract_porcelain_paths(line: &str) -> Vec<String> {
    if line.len() <= 3 {
        return Vec::new();
    }
    let raw = line[3..].trim();
    if let Some((src, dst)) = raw.split_once(" -> ") {
        let mut out = Vec::with_capacity(2);
        for seg in [src, dst] {
            let cleaned = seg.trim().trim_matches('"');
            if !cleaned.is_empty() {
                out.push(cleaned.to_string());
            }
        }
        return out;
    }
    let cleaned = raw.trim_matches('"');
    if cleaned.is_empty() {
        Vec::new()
    } else {
        vec![cleaned.to_string()]
    }
}

/// 收集相对 `base_ref`（及当前未提交工作区）的全部变更文件路径
fn changed_files_since(root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, String> {
    let mut paths = BTreeSet::new();
    if let Some(base) = base_ref {
        let out = std::process::Command::new("git")
            .current_dir(root)
            .args(["diff", "--name-only", &format!("{base}...HEAD")])
            .output()
            .map_err(|e| format!("执行 git diff 失败: {e}"))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("git diff {base}...HEAD 失败: {stderr}"));
        }
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let t = line.trim();
            if !t.is_empty() {
                paths.insert(t.to_string());
            }
        }
    }
    // 叠加当前工作区未提交/未跟踪改动
    let status = std::process::Command::new("git")
        .current_dir(root)
        .args(["status", "--porcelain"])
        .output()
        .map_err(|e| format!("执行 git status 失败: {e}"))?;
    if status.status.success() {
        for line in String::from_utf8_lossy(&status.stdout).lines() {
            for p in extract_porcelain_paths(line) {
                paths.insert(p);
            }
        }
    }
    Ok(paths.into_iter().collect())
}

/// 执行路径剪枝 CI：先跑架构分层门禁，再按影响面闭包执行 `cargo test`
fn run_ci(root: &Path, args: &[String]) -> Result<(), String> {
    run_layers_check(root).map_err(|errs| format!("架构分层门禁失败: {}", errs.join("; ")))?;

    let dry_run = args.iter().any(|a| a == "--dry-run");
    let force_all = args.iter().any(|a| a == "--all");
    let base_ref = args
        .windows(2)
        .find(|w| w[0] == "--base")
        .map(|w| w[1].as_str());

    let plan = if force_all {
        CiPlan::FullWorkspace
    } else {
        let rev_deps = build_reverse_dep_graph(root)?;
        let changed = changed_files_since(root, base_ref)?;
        println!("🔍 检测到 {} 个变更路径", changed.len());
        plan_ci_packages(&changed, &rev_deps)
    };

    let cargo_args: Vec<String> = match &plan {
        CiPlan::SkipTests => {
            println!("✅ 仅涉及文档/非源码路径，已跳过 Rust 编译测试（分层门禁已通过）");
            return Ok(());
        }
        CiPlan::FullWorkspace => {
            println!("📦 触发全工作区 CI 测试");
            vec!["test".into(), "--workspace".into()]
        }
        CiPlan::Packages(pkgs) => {
            println!("🎯 路径剪枝命中 {} 个受影响 crate: {:?}", pkgs.len(), pkgs);
            let mut cmd = vec!["test".into()];
            for p in pkgs {
                cmd.push("-p".into());
                cmd.push(p.clone());
            }
            cmd
        }
    };

    if dry_run {
        println!("[--dry-run] 计划执行: cargo {}", cargo_args.join(" "));
        return Ok(());
    }

    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = std::process::Command::new(cargo)
        .current_dir(root)
        .args(&cargo_args)
        .status()
        .map_err(|e| format!("启动 cargo test 失败: {e}"))?;
    if !status.success() {
        return Err(format!("cargo test 退出码非零: {status}"));
    }
    Ok(())
}

#[cfg(test)]
mod ci_pruning_tests {
    use super::{CiPlan, extract_porcelain_paths, plan_ci_packages};
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use std::path::{Path, PathBuf};

    fn sample_rev_deps() -> BTreeMap<String, Vec<String>> {
        let mut m = BTreeMap::new();
        m.insert(
            "pv-geom".into(),
            vec!["pv-kernel".into(), "pv-viewport".into()],
        );
        m.insert("pv-storage".into(), vec!["pv-engine".into()]);
        m.insert("pv-kernel".into(), vec!["pv-engine".into()]);
        m.insert("pv-viewport".into(), vec!["pv-viewport-gpu".into()]);
        m.insert("pv-viewport-gpu".into(), vec!["pv-desktop".into()]);
        m.insert(
            "pv-engine".into(),
            vec!["pv-desktop".into(), "pv-cli".into()],
        );
        m.insert("pv-desktop".into(), vec![]);
        m.insert("pv-cli".into(), vec![]);
        m
    }

    #[test]
    fn ci_plan_skips_docs_only_changes() {
        let rev = sample_rev_deps();
        let changed = vec![
            "docs/AUDIT_REPORT.md".to_string(),
            "README.md".to_string(),
            "ai-bench/cases/01.json".to_string(),
        ];
        assert_eq!(plan_ci_packages(&changed, &rev), CiPlan::SkipTests);
    }

    #[test]
    fn ci_plan_computes_transitive_reverse_deps() {
        let rev = sample_rev_deps();
        let changed = vec!["crates/pv-storage/src/safe_zip.rs".to_string()];
        let expected: BTreeSet<String> = ["pv-storage", "pv-engine", "pv-desktop", "pv-cli"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(plan_ci_packages(&changed, &rev), CiPlan::Packages(expected));
    }

    #[test]
    fn ci_plan_triggers_full_workspace_on_root_manifest() {
        let rev = sample_rev_deps();
        let changed = vec![
            "crates/pv-storage/src/safe_zip.rs".to_string(),
            "Cargo.toml".to_string(),
        ];
        assert_eq!(plan_ci_packages(&changed, &rev), CiPlan::FullWorkspace);
    }

    #[test]
    fn porcelain_rename_collects_both_source_and_destination() {
        let paths =
            extract_porcelain_paths("R  crates/pv-storage/src/a.rs -> crates/pv-export/src/b.rs");
        assert_eq!(
            paths,
            vec![
                "crates/pv-storage/src/a.rs".to_string(),
                "crates/pv-export/src/b.rs".to_string(),
            ]
        );
    }

    /// 收集 apps/ 与 crates/ 下的全部 .rs 源文件（文案与接线门禁扫描用）
    fn collect_workspace_rs_sources(root: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for base in ["apps", "crates"] {
            let dir = root.join(base);
            let mut stack = vec![dir];
            while let Some(dir) = stack.pop() {
                let Ok(entries) = fs::read_dir(&dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path.extension().is_some_and(|e| e == "rs") {
                        out.push(path);
                    }
                }
            }
        }
        out.sort();
        out
    }

    /// 取源文件的「非测试正文」：截到第一个 `#[cfg(test)]` 之前
    /// （测试模块按仓库惯例置于文件末尾，门禁只扫用户可见实现区）
    fn non_test_source(text: &str) -> &str {
        match text.find("#[cfg(test)]") {
            Some(idx) => &text[..idx],
            None => text,
        }
    }

    /// 干涉检查入口统一门禁（票4 杂项）：Ribbon「干涉净距」按钮与 `inspect.clash`
    /// 命令两个入口必须共用 `open_clash_check_dialog`，报告弹窗只能由该统一入口构造
    #[test]
    fn clash_check_entries_must_share_single_implementation() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or("仓库根目录不存在")?;
        let tabs_text = fs::read_to_string(root.join("apps/pv-desktop/src/ribbon/tabs.rs"))
            .map_err(|e| format!("读取 ribbon/tabs.rs 失败: {e}"))?;
        let cmds_text = fs::read_to_string(root.join("apps/pv-desktop/src/app_commands.rs"))
            .map_err(|e| format!("读取 app_commands.rs 失败: {e}"))?;
        assert!(
            tabs_text.contains("open_clash_check_dialog"),
            "Ribbon「干涉净距」按钮必须调用统一入口 open_clash_check_dialog"
        );
        assert!(
            cmds_text.contains("open_clash_check_dialog"),
            "inspect.clash 命令必须调用统一入口 open_clash_check_dialog"
        );
        assert!(
            !non_test_source(&tabs_text).contains("ClashReport"),
            "Ribbon 不得直接构造干涉检查报告弹窗，必须走统一入口"
        );

        // 全仓（非测试区）报告弹窗构造点只允许出现一次：统一入口内部
        let mut constructors = 0usize;
        for path in collect_workspace_rs_sources(root) {
            let text = fs::read_to_string(&path).unwrap_or_default();
            constructors += non_test_source(&text)
                .matches("Some(ActiveDialog::ClashReport)")
                .count();
        }
        assert_eq!(
            constructors, 1,
            "干涉检查报告弹窗只能由 open_clash_check_dialog 统一构造，禁止新增旁路入口"
        );
        Ok(())
    }

    /// 交付包称谓统一门禁（票4 杂项 + AGENTS.md 第 14 条）：用户可见文案统一为
    /// 「交付包」主称谓，禁止残留「一键交付包」变体（注释行不计）
    #[test]
    fn delivery_bundle_naming_must_use_unified_term() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or("仓库根目录不存在")?;
        let banned = concat!("一键交付", "包");
        let mut violations = Vec::new();
        for path in collect_workspace_rs_sources(root) {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            for (idx, line) in text.lines().enumerate() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") {
                    continue;
                }
                if line.contains(banned) {
                    violations.push(format!("{}:{}", path.display(), idx + 1));
                }
            }
        }
        assert!(
            violations.is_empty(),
            "界面文案须统一为「交付包」主称谓，以下位置残留「一键交付包」：{violations:?}"
        );
        Ok(())
    }
}
