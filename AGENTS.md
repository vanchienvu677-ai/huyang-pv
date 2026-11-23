# HuyangPV 开发守则（多 AI 会话唯一真源）

本仓库由多个 AI 应用（Claude Code / Gemini / Cursor / Codex / Antigravity / ZCode 等）**并行开发**。以下规则为强制约束，与 pre-commit 钩子配合执行。`GEMINI.md`、`CLAUDE.md`、`.cursorrules`、`.cursor/rules/huyang-pv.mdc` 均以本文件为准。

## 一、提交与并行纪律
1. **写前先看快照**：任何写操作/提交前先看 `git status` + `git log`；其他会话进行中的改动（`M`/`??`）不碰、不 stage、不替人提交。
2. **Worktree 并行隔离**：每个新任务使用 `./scripts/ai-worktree.sh create <名称>` 建独立工作树（同级目录 `../huyang-pv-<名称>`，分支 `feat/<名称>`）。多 AI 应用**绝不共享同一工作目录和同一分支**；`main` 工作树只做合并、门禁与发版，不直接开发。完成后 `sync` 到最新 `main` 走 PR 合并。
3. **共享编译缓存**：多 worktree 共享 Rust 编译缓存可在本地执行 `brew install sccache`，再取消 `.cargo/config.toml` 中 `rustc-wrapper = "sccache"` 的注释（互不抢 `target/` 锁）。
4. **门禁与禁止 `--no-verify`**：pre-commit 钩子强制跑 `cargo check --workspace` + `cargo xtask layers` + `cargo clippy --workspace --all-targets -- -D warnings`。**禁止 `--no-verify` 绕过**（除非用户明确要求）。提交前自跑四件套：
   `cargo check --workspace --all-targets && cargo xtask layers && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
5. **沙盒如实声明与禁止静默推送**：无法运行 `cargo` 的沙盒 AI 必须如实标注“待本地验证”，严禁在回复或提交说明中声称编译/测试已通过；未经用户明确确认，严禁执行 `git push`。
6. **中文 Conventional Commits**：`type(scope): 动宾短语≤50字`（`feat`/`fix`/`docs`/`refactor`/`perf`/`test`/`chore`），body 写清原因、改法与影响范围。

## 二、架构红线
7. **L0~L5 单向分层**：`L0 pv-geom/pv-standards` → `L1 pv-model` → `L2 pv-kernel` → `L3 pv-viewport` → `L4 pv-engine` → `L5 GUI（pv-ui-kit/pv-viewport-gpu/pv-viewport-egui/pv-desktop）`。新 crate 必须注册进 `xtask/src/main.rs` 层表。
8. **零违禁项**：workspace 级红线 `unsafe_code = forbid`，clippy `unwrap_used`/`expect_used`/`panic`/`todo`/`unimplemented = deny`，新代码不得引入任何违禁项。
9. **Cargo 路径**：`cargo` 位于 `~/.cargo/bin`，非交互 shell 需 `export PATH="$HOME/.cargo/bin:$PATH"`。

## 三、领域约束（工业设备）
10. **标准件数据可溯源**：法兰/封头/鞍座/管口等标准件参数必须有官方标准原文（PDF/JSON）依据，无依据字段不得编造数值，留 `TODO` 待补。
11. **UI 风格锁定**：严格 1:1 复刻 GHPV V2.1 亮色浅蓝经典风格（9 大 Ribbon + 多文档 + 三段式弹窗），不维护深色主题。
12. **产品边界**：仅面向压力容器/储罐/换热器/内衬防腐设备；**不做 FRP/玻璃钢设备**。
