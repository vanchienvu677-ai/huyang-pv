//! 工作区发版升版工具（支持显式版本与 Git 提交推断，同步更新 Cargo.toml / Cargo.lock / CHANGELOG.md / 打包校验）

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// 语义化升级类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum BumpLevel {
    None,
    Patch,
    Minor,
    Major,
}

/// 解析语义化版本字符串（例如 "2.5.0" 或 "v2.5.0"）
fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let clean = s.trim().trim_start_matches('v');
    let mut parts = clean.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 读取根目录 Cargo.toml 中的 `[workspace.package]` version
fn read_workspace_version(root: &Path) -> Result<String, String> {
    let toml_path = root.join("Cargo.toml");
    let content = fs::read_to_string(&toml_path)
        .map_err(|e| format!("无法读取 {}: {e}", toml_path.display()))?;
    let mut in_workspace_pkg = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[workspace.package]" {
            in_workspace_pkg = true;
            continue;
        }
        if in_workspace_pkg && trimmed.starts_with('[') {
            in_workspace_pkg = false;
        }
        if in_workspace_pkg
            && trimmed.starts_with("version")
            && let Some((k, v)) = trimmed.split_once('=')
            && k.trim() == "version"
        {
            return Ok(v.trim().trim_matches('"').to_string());
        }
    }
    Err("根目录 Cargo.toml [workspace.package] 中未找到 version 字段".to_string())
}

/// 将新版本写入根目录 Cargo.toml `[workspace.package]`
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
        if in_workspace_pkg
            && trimmed.starts_with("version")
            && !replaced
            && let Some((k, _)) = trimmed.split_once('=')
            && k.trim() == "version"
        {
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
        .map_err(|e| format!("写入 {}: {e}", toml_path.display()))
}

/// 同步刷新 Cargo.lock 中所有工作区成员的版本号（零网络 `--offline`）
fn sync_cargo_lock(root: &Path) -> Result<(), String> {
    let status = Command::new("cargo")
        .args(["update", "--workspace", "--offline"])
        .current_dir(root)
        .status()
        .map_err(|e| format!("执行 cargo update --workspace --offline 失败: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cargo update --workspace --offline 退出码非零: {:?}",
            status.code()
        ));
    }
    Ok(())
}

/// 纯算格里高利历当天 UTC 日期 `YYYY-MM-DD`（跨平台零外部依赖）
fn today_utc_ymd() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // 按东八区 (+8h) 对齐项目本地日期
    let z = (secs + 8 * 3600).div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// 更新 CHANGELOG.md：消除任何重复的 `## [Unreleased]` 标题，并在尚无目标版本标题时
/// 于首个 `## [Unreleased]` 下插入 `## [<new_ver>] - <date>`。
fn update_changelog_text(text: &str, new_version: &str, date_str: &str) -> Result<String, String> {
    let mut lines: Vec<String> = Vec::new();
    let mut seen_unreleased = false;
    let mut skip_blank_after_dup = false;

    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed == "## [Unreleased]" {
            if seen_unreleased {
                skip_blank_after_dup = true;
                continue;
            }
            seen_unreleased = true;
        } else if skip_blank_after_dup {
            if trimmed.is_empty() {
                continue;
            }
            skip_blank_after_dup = false;
        }
        lines.push(raw.to_string());
    }

    let ver_prefix = format!("## [{new_version}]");
    let already_has_version = lines.iter().any(|l| l.trim().starts_with(&ver_prefix));
    if !already_has_version {
        let heading = format!("## [{new_version}] - {date_str}");
        if let Some(pos) = lines.iter().position(|l| l.trim() == "## [Unreleased]") {
            lines.insert(pos + 1, String::new());
            lines.insert(pos + 2, heading);
        } else {
            lines.insert(0, "## [Unreleased]".to_string());
            lines.insert(1, String::new());
            lines.insert(2, heading);
            lines.insert(3, String::new());
        }
    }

    Ok(lines.join("\n") + "\n")
}

/// 核验双平台打包清单模板仍保持动态版本占位（零硬编码正式版本）
fn verify_packaging_templates(root: &Path) -> Result<(), String> {
    let plist_path = root.join("packaging/macos/Info.plist");
    if plist_path.is_file() {
        let plist = fs::read_to_string(&plist_path)
            .map_err(|e| format!("无法读取 {}: {e}", plist_path.display()))?;
        if !plist.contains("<string>0.0.0</string>") {
            return Err(format!(
                "{} 须保留 0.0.0 版本占位，禁止硬编码发版版本号",
                plist_path.display()
            ));
        }
    }
    let iss_path = root.join("packaging/windows/PVStudio.iss");
    if iss_path.is_file() {
        let iss = fs::read_to_string(&iss_path)
            .map_err(|e| format!("无法读取 {}: {e}", iss_path.display()))?;
        if !iss.contains("#ifndef AppVersion") {
            return Err(format!(
                "{} 须通过 /DAppVersion=x.y.z 传入版本，禁止硬编码",
                iss_path.display()
            ));
        }
    }
    Ok(())
}

/// 分析 Git 提交决定升版级别
fn analyze_git_commits() -> Result<(BumpLevel, Vec<String>), String> {
    let last_tag_output = Command::new("git")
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

    let output = Command::new("git")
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

/// 自动或显式升版执行逻辑（`xtask bump [<X.Y.Z> | --major | --minor | --patch] [--dry-run]`）
pub(crate) fn run_bump(root: &Path, args: &[String]) -> Result<(), String> {
    let cur_ver_str = read_workspace_version(root)?;
    let (major, minor, patch) =
        parse_semver(&cur_ver_str).ok_or_else(|| format!("无法解析当前版本号: {cur_ver_str}"))?;

    let dry_run = args.iter().any(|a| a == "--dry-run");
    let explicit_semver = args
        .iter()
        .skip(1)
        .find(|a| !a.starts_with('-'))
        .and_then(|s| parse_semver(s).map(|v| (s.trim().trim_start_matches('v').to_string(), v)));

    let (new_ver_str, mode_label) = if let Some((ver_str, _)) = explicit_semver {
        (ver_str, "ExplicitSemver".to_string())
    } else {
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
        (
            format!("{new_major}.{new_minor}.{new_patch}"),
            format!("{final_level:?}"),
        )
    };

    println!("\n📦 版本流转计算结果:");
    println!("   当前版本: v{cur_ver_str}");
    println!("   升级模式: {mode_label}");
    println!("   目标版本: v{new_ver_str}");

    verify_packaging_templates(root)?;

    if dry_run {
        println!("\n[--dry-run 试运行模式] 未实际修改 Cargo.toml / Cargo.lock / CHANGELOG.md");
    } else {
        write_workspace_version(root, &new_ver_str)?;
        sync_cargo_lock(root)?;
        let changelog_path = root.join("CHANGELOG.md");
        if changelog_path.is_file() {
            let text = fs::read_to_string(&changelog_path)
                .map_err(|e| format!("无法读取 CHANGELOG.md: {e}"))?;
            let updated = update_changelog_text(&text, &new_ver_str, &today_utc_ymd())?;
            fs::write(&changelog_path, updated)
                .map_err(|e| format!("写入 CHANGELOG.md 失败: {e}"))?;
        }
        println!("\n✅ 已同步更新：");
        println!("   • Cargo.toml [workspace.package] version = \"{new_ver_str}\"");
        println!("   • Cargo.lock 工作区成员版本已锁定对齐");
        println!("   • CHANGELOG.md 已消重 [Unreleased] 并确保包含 [{new_ver_str}] 节");
        println!("   • packaging/macos/Info.plist 与 packaging/windows/PVStudio.iss 占位校验通过");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse_semver, update_changelog_text};

    #[test]
    fn explicit_semver_rejects_malformed_strings() {
        assert_eq!(parse_semver("2.5.0"), Some((2, 5, 0)));
        assert_eq!(parse_semver("v2.5.0"), Some((2, 5, 0)));
        assert_eq!(parse_semver("2.5"), None);
        assert_eq!(parse_semver("2.5.0.1"), None);
    }

    #[test]
    fn changelog_deduplicates_unreleased_and_avoids_duplicate_version() -> Result<(), String> {
        let messy = "\
# 变更日志

## [Unreleased]

## [Unreleased]

- 修复某问题

## [2.4.0] - 2026-12-02
";
        let once = update_changelog_text(messy, "2.5.0", "2026-12-03")?;
        assert_eq!(once.matches("## [Unreleased]").count(), 1);
        assert_eq!(once.matches("## [2.5.0]").count(), 1);
        assert!(once.contains("## [2.5.0] - 2026-12-03"));

        let twice = update_changelog_text(&once, "2.5.0", "2026-12-03")?;
        assert_eq!(twice.matches("## [2.5.0]").count(), 1);
        Ok(())
    }
}
