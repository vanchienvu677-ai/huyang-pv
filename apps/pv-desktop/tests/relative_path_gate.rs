//! 相对路径写用户数据静态扫描门禁（v2.4.0 票4 X4）
//!
//! 背景：打包 `.app` 从启动器打开时进程 cwd=`/`，源码里任何相对
//! `config/…` / `output/…` / `projects/…` 的用户数据读写都会静默失败。
//! 修复后全部默认路径必须走 `AppPaths` 标准目录（`pv-storage::app_paths`）
//! 或 `export_file_path` 既有出口；本测试对 `apps/pv-desktop/src` 逐文件
//! 静态扫描，禁止新增相对路径用户数据字面量，豁免须走显式白名单并注明原因。
//!
//! 口径说明：
//! - 扫描两类危险模式——①含 `config/`、`output/`、`projects/` 前缀的字符串
//!   字面量（相对用户数据路径，读写都算，防止绕过标准目录）；②裸目录名
//!   直接传给 `std::fs::*` / `Path::new` / `PathBuf::from` 的写读写法；
//! - `cwd.join("config")` 形式的**旧版迁移读取**（`migrate_legacy_user_data`）
//!   不带斜杠且非 fs 直写，不在禁止之列；
//! - `#[cfg(test)]` 测试模块（仓库约定位于文件末尾）跳过，仅豁免测试夹具。

use std::path::{Path, PathBuf};

/// 白名单：(文件名后缀, 行内子串, 豁免原因)。新增豁免必须三要素齐全并走评审。
const ALLOWLIST: &[(&str, &str, &str)] = &[
    (
        "file_io.rs",
        "read_to_string(\"config/recent_files.json\")",
        "旧版 cwd 相对路径兼容读取（只读不写，主路径已是用户配置目录）",
    ),
    (
        "file_io.rs",
        "\"projects/vessel.pvdoc\"",
        "空路径兜底建议名：仅作为原生保存框预填默认值，经用户确认后落盘，非静默写",
    ),
    (
        "plugins.rs",
        "\"output/safe_sw6.json\"",
        "插件命令路径白名单测试夹具的相对样例输入（临时目录内校验逃逸拦截）",
    ),
];

/// 行内是否出现被禁止的相对用户数据路径字面量
fn line_forbidden(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") {
        return false;
    }
    // ① 带斜杠的相对用户数据路径字面量
    for prefix in ["\"config/", "\"output/", "\"projects/"] {
        if line.contains(prefix) {
            return true;
        }
    }
    // ② 裸目录名直接作 fs 直写 / Path 构造实参，或字段默认值回退相对目录
    for anchored in [
        "fs::create_dir_all(\"config\")",
        "fs::create_dir_all(\"output\")",
        "fs::write(\"config\"",
        "fs::write(\"output\"",
        "fs::read_to_string(\"config\"",
        "fs::read_to_string(\"output\"",
        "fs::remove_file(\"config\"",
        "fs::remove_file(\"output\"",
        "File::create(\"config\"",
        "File::create(\"output\"",
        "Path::new(\"config\")",
        "Path::new(\"output\")",
        "PathBuf::from(\"config\"",
        "PathBuf::from(\"output\"",
        "output_dir: \"output\"",
    ] {
        if line.contains(anchored) {
            return true;
        }
    }
    false
}

/// 该行是否落在文件末尾的测试模块内（仓库约定：`#[cfg(test)]` 位于文件最后）
fn line_in_test_region(
    line_no_zero_based: usize,
    first_test_line_zero_based: Option<usize>,
) -> bool {
    first_test_line_zero_based.is_some_and(|start| line_no_zero_based >= start)
}

/// 行是否命中白名单（文件名后缀 + 行内子串双匹配）
fn line_allowlisted(file_name: &str, line: &str) -> bool {
    ALLOWLIST
        .iter()
        .any(|(suffix, needle, _)| file_name.ends_with(suffix) && line.contains(needle))
}

/// 递归收集目录下全部 `.rs` 文件
fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

/// 扫描桌面源码，返回违规清单（文件:行 + 行内容 + 建议）
fn scan_desktop_sources(src_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_rs_files(src_dir, &mut files);
    files.sort();
    let mut violations = Vec::new();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else {
            violations.push(format!("无法读取 {}", file.display()));
            continue;
        };
        let file_name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        let first_test_line = lines.iter().rposition(|l| l.contains("#[cfg(test)]"));
        for (idx, line) in lines.iter().enumerate() {
            if line_in_test_region(idx, first_test_line) {
                continue;
            }
            if line_forbidden(line) && !line_allowlisted(&file_name, line) {
                violations.push(format!(
                    "{}:{} 相对路径用户数据字面量（改走 AppPaths 标准目录或 export_file_path，如需豁免请登记白名单）\n    {line}",
                    file.display(),
                    idx + 1
                ));
            }
        }
    }
    violations
}

/// 门禁：桌面源码不得新增相对路径写用户数据（打包 .app 下 cwd=`/` 会静默失败）
#[test]
fn no_relative_user_data_paths_in_desktop_sources() -> Result<(), String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("src");
    let violations = scan_desktop_sources(&src_dir);
    if violations.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "发现 {} 处相对路径用户数据残留：\n{}",
            violations.len(),
            violations.join("\n")
        ))
    }
}

/// 门禁自检：扫描器必须能抓住典型违规（防扫描器腐化成永真）
#[test]
fn gate_scanner_flags_known_bad_patterns() -> Result<(), String> {
    let bad_lines = [
        r#"std::fs::write("config/export_prefs.json", json.as_bytes())"#,
        r#"std::fs::read_to_string("config/export_prefs.json")"#,
        r#"csv_path: "output/换热管坐标.csv".to_string(),"#,
        r#"csv_path: format!("output/{}_换热管坐标.csv", att.name.trim()),"#,
        r#"attach_path_draft: "output/nozzles.csv".to_string(),"#,
        r#"let dir = Path::new("output");"#,
        r#"std::fs::create_dir_all("config").map_err(|e| e.to_string())?;"#,
        r#"std::fs::remove_file("config/recent_files.json");"#,
        r#"output_dir: "output".to_string(),"#,
    ];
    for line in bad_lines {
        assert!(line_forbidden(line), "扫描器必须命中典型违规行：{line}");
    }
    Ok(())
}

/// 门禁自检：合法写法（AppPaths / 迁移 join / 注释）不得误报
#[test]
fn gate_scanner_passes_legitimate_patterns() -> Result<(), String> {
    let ok_lines = [
        r#"pv_storage::app_paths::AppPaths::resolve().export_dir.join(filename)"#,
        r#".map(|c| c.join("config").join("viewport_scheme.json"))"#,
        "// 旧版 `output/ai_failures.jsonl` 已迁移至 AppPaths 日志目录",
        r#"let dir = pv_storage::app_paths::AppPaths::resolve().log_dir;"#,
        r#"crate::default_output_file_path("nozzles.csv")"#,
    ];
    for line in ok_lines {
        assert!(!line_forbidden(line), "合法写法不得误报：{line}");
    }
    // 白名单双匹配口径：文件名后缀不匹配时不豁免
    assert!(line_allowlisted(
        "file_io.rs",
        r#".or_else(|_| std::fs::read_to_string("config/recent_files.json"))"#
    ));
    assert!(!line_allowlisted(
        "main.rs",
        r#"std::fs::read_to_string("config/recent_files.json")"#
    ));
    // 测试区域判定
    assert!(line_in_test_region(10, Some(9)));
    assert!(!line_in_test_region(8, Some(9)));
    assert!(!line_in_test_region(0, None));
    Ok(())
}
