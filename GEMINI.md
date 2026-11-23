# HuyangPV 开发守则（所有 AI 会话必读）

本仓库由多个 AI 应用（Antigravity / ZCode / 其它）**并行开发**。以下规则为强制约束，与 pre-commit 钩子配合执行。

## 提交纪律
1. 任何写操作/提交前先看 `git status` + `git log` 快照：其他会话进行中的改动（M/?? 状态文件）不碰、不 stage、不替人提交。
2. pre-commit 钩子会强制跑 `cargo check --workspace` + `cargo xtask layers`（L0~L5 分层门禁）+ `cargo clippy --workspace --all-targets -- -D warnings`（含测试目标）。**禁止 `--no-verify` 绕过**——唯一例外：用户明确要求。
3. 提交信息用中文 Conventional Commits：`type(scope): 动宾短语≤50字`（feat/fix/docs/refactor/perf/test/chore），body 写清楚为什么改 + 怎么改 + 影响范围。
4. **并行隔离**：每个任务用 `./scripts/ai-worktree.sh create <名称>` 建独立工作树（同级目录 `../huyang-pv-<名称>`，分支 `feat/<名称>`）。多 AI 应用（Antigravity / ZCode / Claude Code / Cursor / Codex）**绝不共享同一工作目录和同一分支**；完成后 `sync` 到最新 main 走 PR 合并，`main` 工作树只做合并、不直接开发。提交前自跑四件套：`cargo check --workspace --all-targets` + `cargo xtask layers` + `cargo clippy --workspace --all-targets -- -D warnings` + `cargo test --workspace`。
5. 多 worktree 共享编译缓存：`brew install sccache` 后在 `.cargo/config.toml` 取消 `rustc-wrapper = "sccache"` 注释即可（共享缓存且互不抢 target 锁）。

## 架构红线
6. 严格 L0~L5 单向分层：L0 pv-geom/pv-standards → L1 pv-model/pv-lining → L2 pv-kernel/pv-calc → L3 pv-viewport/pv-storage/pv-fab-quote/pv-export → L4 pv-engine → L5 GUI（pv-ui-kit/pv-viewport-gpu/pv-viewport-egui/pv-desktop）。新 crate 必须注册进 `xtask/src/main.rs` 层表。
7. workspace 级红线：`unsafe_code = forbid`、clippy `unwrap_used/expect_used/panic/todo/unimplemented = deny`。新代码不得引入违禁项。
8. cargo 在 `~/.cargo/bin`；非交互 shell 需 `export PATH="$HOME/.cargo/bin:$PATH"`。

## 领域约束（工业设备）
9. 标准件数据（法兰/封头/鞍座/管口等）必须可溯源：无官方标准原文（PDF/JSON）的字段不得编造数值，留 TODO 待补。
10. UI 严格 1:1 复刻 GHPV V2.1 亮色浅蓝经典风格（9 大 Ribbon + 多文档 + 三段式弹窗），不维护深色主题。
11. 产品范围：压力容器/储罐/换热器/内衬防腐设备；**不做 FRP/玻璃钢设备**。

## AI 工位纪律（沙盒 / 远程工位）
12. **无法运行 cargo 的工位（如 AI Studio 沙盒）须如实声明“待本地验证”**：凡未在本地跑过四件套（check / layers / clippy / test）的产出，提交说明里必须显式标注，不得声称“测试通过”。
13. **未经用户明确确认严禁 `git push`**：任何会话不得静默推送或回推远端（含 Force push、直接推 main）；推送与合并一律走 PR 且由用户点头后执行。
