//! 四道硬核棘轮门禁（`cargo run -q -p xtask -- audit-gates`，接入 pre-commit 与 CI static-gate）
//!
//! 1. UI/导出禁用词黑名单扫描（`AGENTS.md` 第 14 条词表）；
//! 2. 单文件行数棘轮（新文件硬上限 1500 行，存量超限文件基线只降不升）；
//! 3. `#[allow(clippy::too_many_arguments)]` 总数棘轮（只降不升）；
//! 4. 零测试成员 crate 拦截 + 桌面端硬编码相对路径拦截。

use std::fs;
use std::path::{Path, PathBuf};

/// `AGENTS.md` 第 14 条禁用词黑名单（小写版，匹配按不区分大小写子串）：
/// 外部开发参考词 `VCAD` / `SolidCraft` / `Checkpoint`，内部类名与表名代号
/// `Dlg_Config` / `CalculateView` / `PricingProfile` / `SEC-21` / `mainmt` /
/// `View交付包`，同义词禁用「检查点 / 存快照 / 参考网格 / 单独显示 / 仅显示」
const AUDIT_BANNED_TERMS_LOWER: &[&str] = &[
    "vcad",
    "dlg_config",
    "calculateview",
    "pricingprofile",
    "sec-21",
    "solidcraft",
    "checkpoint",
    "mainmt",
    "view交付包",
    "检查点",
    "存快照",
    "参考网格",
    "单独显示",
    "仅显示",
];

/// 新文件行数硬上限
pub(crate) const FILE_LEN_HARD_LIMIT: usize = 1500;

/// `clippy::too_many_arguments` 放行声明全仓非注释行基线（含 crate 级 `#![allow(...)]` 与复合属性，实测 160，只降不升）
const TOO_MANY_ARGS_BASELINE: usize = 160;

/// 桌面端硬编码相对路径基线（apps/pv-desktop/src，剔除 `#[cfg(test)]` 语法项与 tests/，只降不升）
const HARDCODED_PATH_BASELINE: &[(&str, usize)] = &[("project_dialogs/file_io.rs", 2)];

/// 禁用词命中行数基线（rs 源码，路径相对仓库根）：64 个文件共 346 行，只降不升
const AUDIT_RS_BASELINE: &[(&str, usize)] = &[
    ("apps/pv-desktop/src/dialogs/lug_standard_tables.rs", 37),
    ("crates/pv-kernel/src/brep/solidcraft.rs", 27),
    ("crates/pv-ai/src/runtime/ai_tools/handlers.rs", 15),
    ("crates/pv-engine/tests/spec_registry.rs", 13),
    ("crates/pv-engine/src/document_tab.rs", 13),
    ("crates/pv-storage/src/repository.rs", 12),
    ("crates/pv-engine/src/lib.rs", 12),
    ("apps/pv-desktop/src/main.rs", 12),
    ("apps/pv-desktop/src/ai_modeling_panel.rs", 12),
    ("crates/pv-ai/src/runtime/ai_tools/mod.rs", 10),
    ("apps/pv-desktop/src/dialogs/attachments_nozzle.rs", 10),
    ("crates/pv-engine/src/commands.rs", 9),
    ("crates/pv-fab-quote/src/capp.rs", 9),
    ("apps/pv-desktop/src/inspector_panel/tabs.rs", 8),
    ("crates/pv-storage/src/ghpv/tests.rs", 7),
    ("crates/pv-kernel/src/tests/mod.rs", 7),
    ("crates/pv-engine/src/dispatch_export.rs", 7),
    ("apps/pv-desktop/src/review_mode.rs", 7),
    ("crates/pv-ui-kit/src/icons.rs", 6),
    ("crates/pv-fab-quote/src/quote14.rs", 6),
    ("crates/pv-kernel/src/tests/openings_and_clash.rs", 6),
    ("apps/pv-desktop/src/plugins.rs", 6),
    ("apps/pv-desktop/src/dialog_helpers/skirt_and_parts.rs", 6),
    ("crates/pv-storage/src/ghpv/mod.rs", 5),
    ("apps/pv-desktop/src/inspector_panel/mod.rs", 5),
    ("apps/pv-server/src/routes.rs", 5),
    ("crates/pv-calc/src/validation/tests.rs", 4),
    ("crates/pv-engine/src/registry.rs", 4),
    ("apps/pv-desktop/src/project_dialogs/mod.rs", 4),
    ("crates/pv-fab-quote/src/lib.rs", 3),
    ("crates/pv-fab-quote/src/consumable.rs", 3),
    ("crates/pv-fab-quote/src/pricing.rs", 3),
    ("crates/pv-engine/src/export_commands.rs", 3),
    ("crates/pv-model/src/presets/tanks_and_silos.rs", 3),
    ("crates/pv-model/src/presets/vessels_and_towers.rs", 3),
    ("apps/pv-desktop/src/app_commands.rs", 3),
    ("apps/pv-desktop/src/project_dialogs/tech_quote_bom.rs", 3),
    ("apps/pv-cli/src/mcp.rs", 3),
    ("crates/pv-storage/src/lib.rs", 2),
    ("crates/pv-fab-quote/src/ndt_pwht.rs", 2),
    ("crates/pv-model/src/document.rs", 2),
    ("crates/pv-model/src/presets/heat_exchangers_ext.rs", 2),
    ("crates/pv-model/src/presets/heat_exchangers.rs", 2),
    ("crates/pv-export/src/dxf/part_drawings/mod.rs", 2),
    ("apps/pv-desktop/src/app_state.rs", 2),
    ("apps/pv-desktop/src/ribbon/tabs.rs", 2),
    ("apps/pv-desktop/src/dialogs/attachments_process.rs", 2),
    ("crates/pv-storage/src/pvdoc.rs", 1),
    ("crates/pv-storage/src/ghpv/import.rs", 1),
    ("crates/pv-standards/tests/catalog_tests.rs", 1),
    ("crates/pv-fab-quote/src/weld_extractor.rs", 1),
    ("crates/pv-calc/src/lifting_lug.rs", 1),
    ("crates/pv-kernel/src/lib.rs", 1),
    ("crates/pv-kernel/src/brep/mod.rs", 1),
    ("crates/pv-engine/src/wizard.rs", 1),
    ("crates/pv-model/src/lib.rs", 1),
    ("crates/pv-model/src/presets/mod.rs", 1),
    ("apps/pv-desktop/src/app_overlays.rs", 1),
    ("apps/pv-desktop/src/ai_agent.rs", 1),
    ("apps/pv-desktop/src/inspector_panel/properties.rs", 1),
    (
        "apps/pv-desktop/src/dialog_helpers/supports_and_access.rs",
        1,
    ),
    ("apps/pv-desktop/src/ribbon/menu_bar.rs", 1),
    ("apps/pv-desktop/src/dialogs/roundtrip_tests.rs", 1),
    ("apps/pv-cli/src/main.rs", 1),
];

/// 禁用词命中行数基线（md 文档）：16 个文件 66 行，只降不升；
/// 扫描范围 = `docs/**/*.md` + `README.md` + `AGENTS.md` + `CHANGELOG.md`
const AUDIT_MD_BASELINE: &[(&str, usize)] = &[
    (
        "docs/archive/SOLIDCRAFT_BENCHMARK_AND_SOLIDCORE_EVAL.md",
        14,
    ),
    ("docs/archive/VCAD_2D_RESEARCH_MATRIX.md", 12),
    ("docs/CAD_UX_AND_MENU_OPTIMIZATION.md", 10),
    ("docs/archive/M1.4_FAB_QUOTE_AND_EXPORT_DESIGN.md", 9),
    ("docs/GAOHUI_PV_RESEARCH_MATRIX.md", 5),
    ("docs/API_AND_MCP.md", 3),
    ("docs/TASK_BOARD.md", 2),
    ("docs/archive/gaohui_dialogs/GAOHUI_DIALOG_SPEC.md", 2),
    ("docs/evolution/LEDGER.md", 2),
    ("docs/AI_MODELING_AND_SELF_IMPROVEMENT_DESIGN.md", 1),
    ("docs/README.md", 1),
    ("docs/ARCHITECTURE_DECOUPLING_PLAN_2026-11-27.md", 1),
    ("docs/AUDIT_REPORT_2026-11-27.md", 1),
    ("docs/archive/GAOHUI_PV_RESEARCH_MATRIX.md", 1),
    ("AGENTS.md", 1),
    ("CHANGELOG.md", 1),
];

/// 单文件行数棘轮基线（v2.5.0 全泳道合入后 54 个存量 >1500 行文件，只降不升；
/// `xtask` 本身已拆分至 <1500 行模块，无豁免需求）
const FILE_LEN_BASELINE: &[(&str, usize)] = &[
    ("apps/pv-desktop/src/inspector_panel/properties.rs", 3951),
    ("crates/pv-export/src/dxf/part_drawings/mod.rs", 3845),
    ("apps/pv-desktop/src/dialogs/roundtrip_tests.rs", 3681),
    ("crates/pv-standards/src/component_tables.rs", 3130),
    ("crates/pv-standards/src/huyang_enterprise.rs", 3129),
    ("apps/pv-desktop/src/ai_modeling_panel.rs", 3102),
    ("crates/pv-kernel/src/tests/mod.rs", 2973),
    ("crates/pv-standards/src/accessories.rs", 2935),
    (
        "apps/pv-desktop/src/project_dialogs/tech_quote_bom.rs",
        2925,
    ),
    ("apps/pv-desktop/src/main.rs", 2755),
    ("crates/pv-standards/src/vessel_flange/tables.rs", 2751),
    ("crates/pv-viewport-egui/src/lib.rs", 2732),
    ("crates/pv-standards/src/huyang_flange_weights.rs", 2667),
    ("apps/pv-desktop/src/dialogs/attachments_special.rs", 2649),
    ("apps/pv-desktop/src/dialogs/tools/mod.rs", 2644),
    ("crates/pv-storage/src/ghpv/tests.rs", 2622),
    ("crates/pv-export/src/dxf/layout/mod.rs", 2600),
    ("apps/pv-desktop/src/dialogs/mod.rs", 2417),
    ("crates/pv-kernel/src/attachments/process_ext.rs", 2318),
    ("apps/pv-desktop/src/dialog_helpers/mod.rs", 2278),
    ("apps/pv-desktop/src/dialogs/attachments_nozzle.rs", 2272),
    ("apps/pv-desktop/src/dialogs/attachments_process.rs", 2254),
    ("apps/pv-desktop/src/project_dialogs/file_io.rs", 2245),
    ("crates/pv-export/src/dxf/projection/front_view.rs", 2229),
    ("crates/pv-export/src/dxf/details.rs", 2221),
    ("crates/pv-standards/src/rigid_ring.rs", 2108),
    ("crates/pv-fab-quote/src/bom/builder_attachments.rs", 2097),
    ("apps/pv-desktop/src/inspector_panel/inline_edit.rs", 2026),
    ("crates/pv-storage/src/ghpv/export_nodes.rs", 2015),
    ("crates/pv-ai/src/runtime/ai_tools/handlers.rs", 2007),
    ("crates/pv-engine/src/lib.rs", 1985),
    ("crates/pv-export/src/dxf/dialog_sheets.rs", 1965),
    (
        "apps/pv-desktop/src/dialog_helpers/skirt_and_parts.rs",
        1960,
    ),
    ("crates/pv-engine/src/tests.rs", 1953),
    ("crates/pv-model/src/lib.rs", 1927),
    ("crates/pv-calc/src/compliance.rs", 1918),
    ("apps/pv-desktop/src/inspector_panel/mod.rs", 1913),
    ("apps/pv-desktop/src/dialogs/attachments.rs", 1888),
    ("crates/pv-model/src/attachments.rs", 1882),
    ("crates/pv-calc/src/handbook.rs", 1879),
    (
        "apps/pv-desktop/src/inspector_panel/field_glossary.rs",
        1872,
    ),
    ("apps/pv-desktop/src/dialogs/constructors.rs", 1867),
    ("crates/pv-standards/src/saddle/tables.rs", 1797),
    ("crates/pv-kernel/src/main_parts.rs", 1772),
    ("apps/pv-desktop/src/app_overlays.rs", 1725),
    (
        "apps/pv-desktop/src/dialog_helpers/supports_and_access.rs",
        1683,
    ),
    ("crates/pv-fab-quote/src/weld_extractor.rs", 1635),
    ("apps/pv-desktop/src/dialogs/tools/calc_tools.rs", 1609),
    ("crates/pv-calc/src/strength_report/mod.rs", 1595),
    ("apps/pv-desktop/src/dialogs/main_parts.rs", 1546),
    ("apps/pv-desktop/src/tube_layout_dialog.rs", 1529),
    ("crates/pv-kernel/src/mesh_builders/perforated.rs", 1527),
    ("crates/pv-calc/src/validation/mod.rs", 1525),
    ("crates/pv-engine/src/wizard.rs", 1516),
];

/// 行是否为行注释（`//` 开头）；棘轮 rs 扫描统一按此口径排除注释行
#[must_use]
fn is_comment_line(line: &str) -> bool {
    line.trim_start().starts_with("//")
}

/// 单行是否命中任一禁用词（不区分大小写子串）
#[must_use]
fn line_hits_banned_term(line: &str) -> bool {
    let low = line.to_lowercase();
    AUDIT_BANNED_TERMS_LOWER.iter().any(|t| {
        if t.is_ascii() {
            // 英文类名/品牌代号按 AGENTS.md 第 14 条口径只统计「界面与导出用词」：
            // 仅当出现在字符串字面量内才算命中。源码标识符（如 EngineCommand::SaveCheckpoint、
            // doc.checkpoints）属于内部枚举/字段名，不是界面文案，不纳入禁用词统计。
            literal_contains_ci(line, t)
        } else {
            low.contains(t)
        }
    })
}

/// 该行中是否存在某个字符串字面量包含指定英文片段（不区分大小写）。
///
/// 仅扫描双引号包裹的内容，跳过 `\\` 转义；用于把禁用词统计限定在界面/导出文案上。
fn literal_contains_ci(line: &str, needle: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() {
                if bytes[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'"' {
                    break;
                }
                j += 1;
            }
            let end = j.min(bytes.len());
            if let Some(seg) = line.get(start..end)
                && seg.to_lowercase().contains(needle)
            {
                return true;
            }
            i = end.saturating_add(1);
            continue;
        }
        i += 1;
    }
    false
}

/// 跳过字面量（普通/原始/字节字符串、字符字面量）或注释（行/嵌套块注释）；
/// 若当前位置属于上述词法单元则推进 `idx` 并返回 `true`，否则返回 `false`。
fn skip_comment_or_literal(bytes: &[u8], idx: &mut usize) -> bool {
    let n = bytes.len();
    let i = *idx;
    if i >= n {
        return false;
    }
    // 行注释 // ...
    if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'/' {
        let mut j = i + 2;
        while j < n && bytes[j] != b'\n' {
            j += 1;
        }
        *idx = j;
        return true;
    }
    // 嵌套块注释 /* ... */
    if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'*' {
        let mut depth = 1usize;
        let mut j = i + 2;
        while j + 1 < n && depth > 0 {
            if bytes[j] == b'/' && bytes[j + 1] == b'*' {
                depth += 1;
                j += 2;
            } else if bytes[j] == b'*' && bytes[j + 1] == b'/' {
                depth -= 1;
                j += 2;
            } else {
                j += 1;
            }
        }
        *idx = if depth == 0 { j } else { n };
        return true;
    }
    // 原始字符串 r"..." / r#"..."# / br"..." / br#"..."#
    let raw_start = if bytes[i] == b'r' {
        Some(i + 1)
    } else if i + 1 < n && bytes[i] == b'b' && bytes[i + 1] == b'r' {
        Some(i + 2)
    } else {
        None
    };
    if let Some(mut j) = raw_start {
        let mut hashes = 0usize;
        while j < n && bytes[j] == b'#' {
            hashes += 1;
            j += 1;
        }
        if j < n && bytes[j] == b'"' {
            j += 1;
            while j < n {
                if bytes[j] == b'"' {
                    let mut matched = 0usize;
                    while matched < hashes && j + 1 + matched < n && bytes[j + 1 + matched] == b'#'
                    {
                        matched += 1;
                    }
                    if matched == hashes {
                        *idx = j + 1 + hashes;
                        return true;
                    }
                }
                j += 1;
            }
            *idx = n;
            return true;
        }
    }
    // 普通字符串 "..." / b"..."
    let str_quote = if bytes[i] == b'"' {
        Some(i)
    } else if i + 1 < n && bytes[i] == b'b' && bytes[i + 1] == b'"' {
        Some(i + 1)
    } else {
        None
    };
    if let Some(mut j) = str_quote {
        j += 1;
        while j < n {
            if bytes[j] == b'\\' && j + 1 < n {
                j += 2;
            } else if bytes[j] == b'"' {
                *idx = j + 1;
                return true;
            } else {
                j += 1;
            }
        }
        *idx = n;
        return true;
    }
    // 字符字面量 '\x' / 'a'（注意区分 Rust 生命周期 'a）
    if bytes[i] == b'\'' && i + 1 < n {
        if bytes[i + 1] == b'\\' {
            let mut j = i + 2;
            while j < n && bytes[j] != b'\'' && bytes[j] != b'\n' {
                j += if bytes[j] == b'\\' && j + 1 < n { 2 } else { 1 };
            }
            if j < n && bytes[j] == b'\'' {
                *idx = j + 1;
                return true;
            }
        } else if let Some(ch) = bytes.get(i + 1..)
            && let Ok(s) = std::str::from_utf8(ch)
            && let Some(c) = s.chars().next()
            && ch.get(c.len_utf8()) == Some(&b'\'')
        {
            *idx = i + 1 + c.len_utf8() + 1;
            return true;
        }
    }
    false
}

/// 精准剔除被 `#[cfg(test)]` 修饰的各个语法项（无论位于文件开头 `mod foo;`、
/// 中间 `#[cfg(test)] fn helper() { ... }` 还是末尾 `mod tests { ... }`），
/// 并保留被剔除区间的换行数以便排查行号对齐，不误截断后续生产代码。
#[must_use]
pub(crate) fn strip_test_items(text: &str) -> String {
    let bytes = text.as_bytes();
    let n = bytes.len();
    let needle = b"#[cfg(test)]";
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    let mut kept_from = 0usize;

    while i < n {
        if skip_comment_or_literal(bytes, &mut i) {
            continue;
        }
        if bytes[i..].starts_with(needle) {
            out.push_str(&text[kept_from..i]);
            let mut j = i + needle.len();
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut brace = 0usize;
            let mut seen_brace = false;
            while j < n {
                let before = j;
                if skip_comment_or_literal(bytes, &mut j) {
                    for &b in &bytes[before..j] {
                        if b == b'\n' {
                            out.push('\n');
                        }
                    }
                    continue;
                }
                if bytes[j] == b'\n' {
                    out.push('\n');
                }
                match bytes[j] {
                    b'(' => paren += 1,
                    b')' => paren = paren.saturating_sub(1),
                    b'[' => bracket += 1,
                    b']' => bracket = bracket.saturating_sub(1),
                    b'{' => {
                        seen_brace = true;
                        brace += 1;
                    }
                    b'}' => {
                        if brace > 0 {
                            brace -= 1;
                            if seen_brace && brace == 0 {
                                j += 1;
                                break;
                            }
                        }
                    }
                    b';' if !seen_brace && brace == 0 && paren == 0 && bracket == 0 => {
                        j += 1;
                        break;
                    }
                    _ => {}
                }
                j += 1;
            }
            i = j;
            kept_from = j;
            continue;
        }
        let step = text[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
    }

    if kept_from < n {
        out.push_str(&text[kept_from..]);
    }
    out
}

/// 递归收集指定扩展名的文件（跳过 target/.git）
fn collect_files_by_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name == "target" || name == ".git" {
                    continue;
                }
                collect_files_by_ext(&p, ext, out);
            } else if p.extension().is_some_and(|x| x == ext) {
                out.push(p);
            }
        }
    }
}

/// 把「实际命中计数」对照「基线表」生成违规列表：
/// 未入基线的新文件命中 → 新增违规；基线文件超量 → 回升违规
#[must_use]
fn compare_counts_to_baseline(
    actual: &[(String, usize)],
    baseline: &[(&str, usize)],
    label: &str,
) -> Vec<String> {
    let mut violations = Vec::new();
    for (path, count) in actual {
        match baseline.iter().find(|(b, _)| b == path) {
            Some((_, base)) if count > base => violations.push(format!(
                "[{label}回升] {path} 命中 {count} 行，超出基线 {base}（棘轮只降不升）"
            )),
            Some(_) => {}
            None => violations.push(format!(
                "[{label}新增] {path} 出现 {count} 行命中，不在基线 allowlist——先消词或经评审入基线"
            )),
        }
    }
    violations
}

/// ① 禁用词扫描：rs 源码（crates/apps，排除注释行）+ md 文档（docs/ 与
/// README/AGENTS/CHANGELOG），对照基线 allowlist 全部只降不升
fn check_banned_terms(root: &Path) -> Vec<String> {
    let mut violations = Vec::new();
    let mut rs_hits: Vec<(String, usize)> = Vec::new();
    let mut rs_total = 0usize;
    for base in ["crates", "apps"] {
        let mut files = Vec::new();
        collect_files_by_ext(&root.join(base), "rs", &mut files);
        files.sort();
        for path in files {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let n = text
                .lines()
                .filter(|l| !is_comment_line(l) && line_hits_banned_term(l))
                .count();
            if n > 0 {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(path.as_path())
                    .to_string_lossy()
                    .replace('\\', "/");
                rs_hits.push((rel, n));
                rs_total += n;
            }
        }
    }
    violations.extend(compare_counts_to_baseline(
        &rs_hits,
        AUDIT_RS_BASELINE,
        "禁用词",
    ));
    rs_hits.clear();

    let mut md_files = Vec::new();
    collect_files_by_ext(&root.join("docs"), "md", &mut md_files);
    for name in ["README.md", "AGENTS.md", "CHANGELOG.md"] {
        let p = root.join(name);
        if p.is_file() {
            md_files.push(p);
        }
    }
    md_files.sort();
    md_files.dedup();
    for path in md_files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let n = text.lines().filter(|l| line_hits_banned_term(l)).count();
        if n > 0 {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(path.as_path())
                .to_string_lossy()
                .replace('\\', "/");
            rs_hits.push((rel, n));
        }
    }
    violations.extend(compare_counts_to_baseline(
        &rs_hits,
        AUDIT_MD_BASELINE,
        "禁用词md",
    ));

    if violations.is_empty() {
        println!(
            "✅ 棘轮①禁用词：命中 rs {rs_total} 行（基线 {}）/ md {} 行（基线 {}），均未回升",
            AUDIT_RS_BASELINE.iter().map(|(_, n)| n).sum::<usize>(),
            rs_hits.iter().map(|(_, n)| n).sum::<usize>(),
            AUDIT_MD_BASELINE.iter().map(|(_, n)| n).sum::<usize>()
        );
    }
    violations
}

/// 行数棘轮纯函数：对「(相对路径, 当前行数)」清单对照基线生成违规列表
#[must_use]
fn check_file_length_counts(counts: &[(String, usize)]) -> Vec<String> {
    let mut violations = Vec::new();
    for (rel, n) in counts {
        if *n <= FILE_LEN_HARD_LIMIT {
            continue;
        }
        match FILE_LEN_BASELINE.iter().find(|(b, _)| b == &rel.as_str()) {
            Some((_, base)) if n > base => violations.push(format!(
                "[行数回升] {rel} 当前 {n} 行，超出基线 {base}（棘轮只降不升）"
            )),
            Some(_) => {}
            None => violations.push(format!(
                "[行数超限] {rel} 当前 {n} 行，超过新文件硬上限 {FILE_LEN_HARD_LIMIT} 行且不在基线——拆分模块或经评审入基线"
            )),
        }
    }
    violations
}

/// ② 单文件行数棘轮：crates/apps/xtask 的 .rs，新文件 >1500 行硬拦，基线文件行数只降不升
fn check_file_lengths(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for base in ["crates", "apps", "xtask"] {
        collect_files_by_ext(&root.join(base), "rs", &mut files);
    }
    files.sort();
    let mut counts: Vec<(String, usize)> = Vec::new();
    for path in files {
        let n = fs::read_to_string(&path)
            .map(|t| t.lines().count())
            .unwrap_or(0);
        counts.push((
            path.strip_prefix(root)
                .unwrap_or(path.as_path())
                .to_string_lossy()
                .replace('\\', "/"),
            n,
        ));
    }
    let violations = check_file_length_counts(&counts);
    if violations.is_empty() {
        println!(
            "✅ 棘轮②行数：{} 个存量超 1500 行文件均未回升，无新增超限文件",
            FILE_LEN_BASELINE.len()
        );
    }
    violations
}

/// 统计文本中非注释行出现 `clippy::too_many_arguments` 的行数
/// （覆盖 `#[allow(clippy::too_many_arguments)]`、复合属性及 `#![allow(...)]` crate 级放行）
#[must_use]
fn count_too_many_arguments_lines(text: &str) -> usize {
    text.lines()
        .filter(|l| !is_comment_line(l))
        .filter(|l| l.contains("clippy::too_many_arguments"))
        .count()
}

/// ③ too_many_arguments 总数棘轮：crates/apps 全部 .rs 非注释行，只降不升
fn check_too_many_arguments(root: &Path) -> Vec<String> {
    let mut violations = Vec::new();
    let mut files = Vec::new();
    for base in ["crates", "apps"] {
        collect_files_by_ext(&root.join(base), "rs", &mut files);
    }
    let mut total = 0usize;
    for path in files {
        if let Ok(text) = fs::read_to_string(&path) {
            total += count_too_many_arguments_lines(&text);
        }
    }
    if total > TOO_MANY_ARGS_BASELINE {
        violations.push(format!(
            "[too_many_arguments回升] 全仓非注释行计数 {total}，超出基线 {TOO_MANY_ARGS_BASELINE}（棘轮只降不升）"
        ));
    }
    if violations.is_empty() {
        println!(
            "✅ 棘轮③too_many_arguments：全仓 {total} 处（基线 {TOO_MANY_ARGS_BASELINE}），未回升"
        );
    }
    violations
}

/// ④a 零测试成员 crate 拦截：crates/ 与 apps/ 每个成员至少 1 个 `#[test]`
fn check_zero_test_crates(root: &Path) -> Vec<String> {
    let mut violations = Vec::new();
    let mut members = Vec::new();
    for base in ["crates", "apps"] {
        let dir = root.join(base);
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                members.push((
                    p.clone(),
                    base,
                    e.file_name().to_string_lossy().into_owned(),
                ));
            }
        }
    }
    members.sort();
    for (dir, base, name) in &members {
        let mut files = Vec::new();
        collect_files_by_ext(dir, "rs", &mut files);
        let tests = files
            .iter()
            .filter_map(|p| fs::read_to_string(p).ok())
            .map(|t| t.matches("#[test]").count())
            .sum::<usize>();
        if tests == 0 {
            violations.push(format!(
                "[零测试crate] {base}/{name} 未发现任何 #[test]——每业务成员至少 1 个单元测试"
            ));
        }
    }
    if violations.is_empty() {
        println!(
            "✅ 棘轮④零测试：{} 个成员 crate 全部含 #[test]",
            members.len()
        );
    }
    violations
}

/// 桌面端硬编码相对路径的字面量前缀（与 T1-D relative_path_gate.rs 同口径）
const HARDCODED_PATH_PREFIXES: &[&str] = &["\"config/", "\"output/", "\"projects/"];

/// ④b 桌面端硬编码相对路径拦截：apps/pv-desktop/src（跳过 tests/ 与 #[cfg(test)] 模块）
fn check_hardcoded_paths(root: &Path) -> Vec<String> {
    let mut violations = Vec::new();
    let mut files = Vec::new();
    collect_files_by_ext(&root.join("apps/pv-desktop/src"), "rs", &mut files);
    files.sort();
    let mut hits: Vec<(String, usize)> = Vec::new();
    let mut total = 0usize;
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let stripped = strip_test_items(&text);
        let n = stripped
            .lines()
            .filter(|l| !is_comment_line(l))
            .filter(|l| HARDCODED_PATH_PREFIXES.iter().any(|p| l.contains(p)))
            .count();
        if n > 0 {
            let rel = path
                .strip_prefix(root.join("apps/pv-desktop/src").as_path())
                .unwrap_or(path.as_path())
                .to_string_lossy()
                .replace('\\', "/");
            hits.push((rel, n));
            total += n;
        }
    }
    for (path, count) in &hits {
        match HARDCODED_PATH_BASELINE.iter().find(|(b, _)| b == path) {
            Some((_, base)) if count > base => violations.push(format!(
                "[硬编码路径回升] pv-desktop/src/{path} 命中 {count} 处，超出基线 {base}"
            )),
            Some(_) => {}
            None => violations.push(format!(
                "[硬编码路径新增] pv-desktop/src/{path} 出现 {count} 处 config//output//projects/ 相对路径——改走 AppPaths 标准目录"
            )),
        }
    }
    if violations.is_empty() {
        println!(
            "✅ 棘轮④硬编码路径：pv-desktop/src 命中 {total} 处（基线 {}），未回升",
            HARDCODED_PATH_BASELINE
                .iter()
                .map(|(_, n)| n)
                .sum::<usize>()
        );
    }
    violations
}

/// `egui::Context` 持锁闭包的常见方法后缀
const EGUI_CTX_LOCK_CALLS: &[&str] = &[
    ".data(",
    ".data_mut(",
    ".memory(",
    ".memory_mut(",
    ".fonts(",
    ".fonts_mut(",
    ".input(",
    ".input_mut(",
    ".output(",
    ".output_mut(",
    ".options(",
    ".options_mut(",
];

/// 在持锁闭包内部禁止调用的二次加锁入口或上下文重入模式
const REENTRANT_LOCK_TRIGGERS: &[&str] = &[
    "ctx.",
    "ui.ctx()",
    "clear_dialog_sheet_preview(",
    "clear_live_preview_debounce(",
    "live_preview_dispatch(",
    "render_dialog_sheet_preview(",
    "key_col_width(",
];

/// 去掉 Rust 源码中的注释与字符串字面量，仅保留纯代码标识文本与换行，供关键字精确检测
fn code_tokens_only(text: &str) -> String {
    let bytes = text.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0usize;
    while i < n {
        let before = i;
        if skip_comment_or_literal(bytes, &mut i) {
            for &b in &bytes[before..i] {
                if b == b'\n' {
                    out.push('\n');
                }
            }
            continue;
        }
        let step = text[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&text[i..i + step]);
        i += step;
    }
    out
}

/// 检查一段已剥除测试区和注释字符串的纯代码文本中，是否存在在 `egui::Context` 持锁闭包内
/// 再次请求 `ctx` 锁的重入风险点，返回 1-based 行号列表
#[must_use]
fn find_reentrant_egui_ctx_locks(text: &str) -> Vec<usize> {
    let stripped = strip_test_items(text);
    let bytes = stripped.as_bytes();
    let n = bytes.len();
    let mut hits = Vec::new();
    let mut i = 0usize;
    let mut line_no = 1usize;

    while i < n {
        let before = i;
        if skip_comment_or_literal(bytes, &mut i) {
            line_no += bytes[before..i].iter().filter(|&&b| b == b'\n').count();
            continue;
        }
        if bytes[i] == b'\n' {
            line_no += 1;
        }
        let matched = EGUI_CTX_LOCK_CALLS
            .iter()
            .find(|pat| bytes[i..].starts_with(pat.as_bytes()));
        if let Some(pat) = matched {
            let mut arg_start = i + pat.len();
            while arg_start < n && bytes[arg_start].is_ascii_whitespace() {
                arg_start += 1;
            }
            let is_closure = bytes.get(arg_start) == Some(&b'|')
                || (bytes[arg_start..].starts_with(b"move")
                    && bytes
                        .get(arg_start + 4)
                        .is_some_and(u8::is_ascii_whitespace)
                    && bytes[arg_start + 5..]
                        .iter()
                        .find(|b| !b.is_ascii_whitespace())
                        == Some(&b'|'));
            if is_closure {
                let mut j = i + pat.len();
                let mut paren_depth = 1usize;
                while j < n && paren_depth > 0 {
                    if skip_comment_or_literal(bytes, &mut j) {
                        continue;
                    }
                    match bytes[j] {
                        b'(' => paren_depth += 1,
                        b')' => paren_depth -= 1,
                        _ => {}
                    }
                    j += 1;
                }
                let body = code_tokens_only(&stripped[arg_start..j]);
                let reentrant = REENTRANT_LOCK_TRIGGERS.iter().any(|trig| {
                    body.match_indices(trig).any(|(pos, _)| {
                        pos == 0
                            || !body.as_bytes()[pos - 1].is_ascii_alphanumeric()
                                && body.as_bytes()[pos - 1] != b'_'
                    })
                });
                if reentrant {
                    hits.push(line_no);
                }
            }
        }
        let step = stripped[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
    }
    hits
}

/// ⑤ 拦截桌面/UI crate 中 `egui::Context` 同线程持锁重入风险
fn check_egui_ctx_reentrant_locks(root: &Path) -> Vec<String> {
    let mut violations = Vec::new();
    let mut files = Vec::new();
    for rel_dir in [
        "apps/pv-desktop/src",
        "crates/pv-ui-kit/src",
        "crates/pv-viewport-egui/src",
    ] {
        collect_files_by_ext(&root.join(rel_dir), "rs", &mut files);
    }
    files.sort();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for ln in find_reentrant_egui_ctx_locks(&text) {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(path.as_path())
                .to_string_lossy()
                .replace('\\', "/");
            violations.push(format!(
                "[egui重入锁风险] {rel}:{ln} 在 Context 持锁闭包内再次调用 ctx/清理函数，须移至锁外防止主线程死锁"
            ));
        }
    }
    if violations.is_empty() {
        println!("✅ 棘轮⑤egui重入锁：桌面与 UI 模块持锁闭包 0 处同线程重入风险");
    }
    violations
}

/// 汇总执行五道棘轮与安全门禁：任一违规即整体失败
pub(crate) fn run_audit_gates(root: &Path) -> Result<(), Vec<String>> {
    println!("=== PVStudio 硬核棘轮与安全门禁（audit-gates）===");
    let mut violations = Vec::new();
    violations.extend(check_banned_terms(root));
    violations.extend(check_file_lengths(root));
    violations.extend(check_too_many_arguments(root));
    violations.extend(check_zero_test_crates(root));
    violations.extend(check_hardcoded_paths(root));
    violations.extend(check_egui_ctx_reentrant_locks(root));
    if violations.is_empty() {
        println!("✅ audit-gates 全部门禁通过（基线只降不升）");
        Ok(())
    } else {
        Err(violations)
    }
}

#[cfg(test)]
mod audit_gates_tests {
    use super::{
        FILE_LEN_BASELINE, FILE_LEN_HARD_LIMIT, check_egui_ctx_reentrant_locks,
        check_file_length_counts, check_hardcoded_paths, check_zero_test_crates,
        compare_counts_to_baseline, count_too_many_arguments_lines, is_comment_line,
        line_hits_banned_term, strip_test_items,
    };
    use std::env;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("xtask_audit_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(&dir).is_ok(), "临时工作区创建失败");
        dir
    }

    fn write_file(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            assert!(fs::create_dir_all(parent).is_ok(), "父目录创建失败");
        }
        assert!(
            fs::write(path, content).is_ok(),
            "夹具写入失败: {}",
            path.display()
        );
    }

    #[test]
    fn comment_line_only_matches_line_comments() {
        assert!(is_comment_line("  // VCAD 说明"));
        assert!(!is_comment_line("let s = \"VCAD\";"));
        assert!(!is_comment_line("/* VCAD */"));
    }

    #[test]
    fn banned_terms_baseline_blocks_new_files_and_regressions() {
        let baseline = [("a.rs", 5usize)];
        let ok = compare_counts_to_baseline(&[("a.rs".to_string(), 3)], &baseline, "禁用词");
        assert!(ok.is_empty(), "基线内下降应放行: {ok:?}");
        let regressed = compare_counts_to_baseline(&[("a.rs".to_string(), 6)], &baseline, "禁用词");
        assert_eq!(regressed.len(), 1);
        assert!(regressed[0].contains("回升"));
        let fresh = compare_counts_to_baseline(&[("b.rs".to_string(), 1)], &baseline, "禁用词");
        assert_eq!(fresh.len(), 1);
        assert!(fresh[0].contains("新增"));
    }

    #[test]
    fn banned_terms_scan_flags_user_visible_strings_and_docs() {
        assert!(line_hits_banned_term("title: \"VCAD 钣金展开\""));
        assert!(line_hits_banned_term("检查点"));
        assert!(!line_hits_banned_term("let pvdoc = \"out.ghpv\";"));
        // 源码标识符不是界面用词：SaveCheckpoint / checkpoints 属内部枚举与字段名，不纳入禁用词
        assert!(!line_hits_banned_term(
            "EngineCommand::SaveCheckpoint { label }"
        ));
        assert!(!line_hits_banned_term(
            "tab.doc.checkpoints.push(NamedCheckpoint { label })"
        ));
        // 但界面文案里出现仍必须拦
        assert!(line_hits_banned_term("ui.label(\"SolidCraft 检查点\")"));

        let root = temp_workspace("banned");
        write_file(
            &root.join("crates/demo/src/lib.rs"),
            "pub const OK: &str = \"方案快照\";\n// 注释里的 VCAD 不计\npub const BAD: &str = \"VCAD\";\n",
        );
        write_file(&root.join("docs/note.md"), "# 说明\n\n存快照残留。\n");
        let violations = super::check_banned_terms(&root);
        assert_eq!(
            violations.len(),
            2,
            "应分别拦 rs 与 md 的新增命中: {violations:?}"
        );
        assert!(violations.iter().all(|v| v.contains("新增")));
    }

    #[test]
    fn file_length_ratchet_blocks_new_oversize_files() {
        let root = temp_workspace("len");
        let big = "x\n".repeat(FILE_LEN_HARD_LIMIT + 1);
        write_file(&root.join("crates/demo/src/new_big.rs"), &big);
        let violations = check_file_length_counts(&[(
            "crates/demo/src/new_big.rs".to_string(),
            FILE_LEN_HARD_LIMIT + 1,
        )]);
        assert_eq!(violations.len(), 1, "新文件超限应拦截: {violations:?}");
        assert!(violations[0].contains("行数超限"));

        let Some((sample_path, sample_base)) = FILE_LEN_BASELINE.first().copied() else {
            return;
        };
        let counts = vec![
            (sample_path.to_string(), sample_base.saturating_sub(1)),
            ("crates/demo/src/small.rs".to_string(), 100usize),
        ];
        assert!(check_file_length_counts(&counts).is_empty());
        let counts = vec![(sample_path.to_string(), sample_base + 1)];
        let regressed = check_file_length_counts(&counts);
        assert_eq!(regressed.len(), 1);
        assert!(regressed[0].contains("行数回升"));
    }

    #[test]
    fn too_many_arguments_counter_skips_comments() {
        let src = "#[allow(clippy::too_many_arguments)]\n\
                   #![allow(clippy::too_many_arguments, clippy::needless_range_loop)]\n\
                   #[allow(clippy::too_many_arguments, unused_variables)]\n\
                   fn f(a: u8, b: u8) {}\n\
                   // #[allow(clippy::too_many_arguments)] 注释不计\n";
        assert_eq!(count_too_many_arguments_lines(src), 3);
        assert_eq!(count_too_many_arguments_lines("fn g() {}"), 0);
    }

    #[test]
    fn zero_test_crates_are_blocked() {
        let root = temp_workspace("zerotest");
        write_file(
            &root.join("crates/no_test/src/lib.rs"),
            "pub fn f() -> u8 { 1 }\n",
        );
        write_file(
            &root.join("apps/with_test/src/lib.rs"),
            "#[test]\nfn t() {}\n",
        );
        let violations = check_zero_test_crates(&root);
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("no_test") && violations[0].contains("零测试"));
    }

    #[test]
    fn hardcoded_paths_scan_skips_test_regions() {
        // 文件前部外部测试模块声明与中间 #[cfg(test)] 函数不得遮蔽后续生产代码
        let sample = "#[cfg(test)]\n#[path = \"roundtrip_tests.rs\"]\nmod roundtrip_tests;\n\
                      pub fn prod_ok() {}\n\
                      #[cfg(test)]\nfn helper() { let _ = \"config/x\"; }\n\
                      pub fn prod_bad() { let _ = \"output/leak.csv\"; }\n";
        let stripped = strip_test_items(sample);
        assert!(stripped.contains("prod_ok"));
        assert!(stripped.contains("output/leak.csv"));
        assert!(!stripped.contains("config/x"));
        assert_eq!(stripped.lines().count(), sample.lines().count());

        let root = temp_workspace("hardpath");
        write_file(
            &root.join("apps/pv-desktop/src/feature.rs"),
            "#[cfg(test)]\nmod sub_tests;\npub fn prod() { let p = \"output/a.csv\"; }\n",
        );
        write_file(
            &root.join("apps/pv-desktop/src/tests_only.rs"),
            "#[cfg(test)]\nmod t {\n    let p = \"config/x.json\";\n}\n",
        );
        write_file(
            &root.join("apps/pv-desktop/tests/gate.rs"),
            "let p = \"projects/x.pvdoc\";\n",
        );
        write_file(
            &root.join("apps/pv-desktop/src/project_dialogs/file_io.rs"),
            "let p = \"config/recent_files.json\";\nlet q = \"projects/vessel.pvdoc\";\n",
        );
        let violations = check_hardcoded_paths(&root);
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("feature.rs") && violations[0].contains("硬编码路径新增"));
    }

    #[test]
    fn egui_ctx_reentrant_lock_gate_blocks_nested_calls_and_allows_safe_closures() {
        let root = temp_workspace("eguilock");
        write_file(
            &root.join("apps/pv-desktop/src/bad.rs"),
            "fn close(ctx: &egui::Context) {\n\
                 ctx.data_mut(|d| {\n\
                     d.remove_temp::<usize>(k);\n\
                     clear_dialog_sheet_preview(ctx, s);\n\
                 });\n\
             }\n",
        );
        write_file(
            &root.join("apps/pv-desktop/src/good.rs"),
            "fn close_ok(ctx: &egui::Context) {\n\
                 ctx.data_mut(|d| d.remove_temp::<usize>(k));\n\
                 clear_dialog_sheet_preview(ctx, s);\n\
                 let _ = pixmap.data_mut();\n\
             }\n\
             #[cfg(test)]\n\
             mod tests { fn t(ctx: &egui::Context) { ctx.data_mut(|_| clear_dialog_sheet_preview(ctx, s)); } }\n",
        );
        let violations = check_egui_ctx_reentrant_locks(&root);
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("bad.rs:2") && violations[0].contains("egui重入锁风险"));
    }
}
