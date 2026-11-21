# HuyangPV 开发守则（所有 AI 会话必读）

本仓库由多个 AI 应用（Antigravity / ZCode / 其它）**并行开发**。以下规则为强制约束，与 pre-commit 钩子配合执行。

## 提交纪律
1. 任何写操作/提交前先看 `git status` + `git log` 快照：其他会话进行中的改动（M/?? 状态文件）不碰、不 stage、不替人提交。
2. pre-commit 钩子会强制跑 `cargo check --workspace` + `cargo xtask layers`（L0~L5 分层门禁）。**禁止 `--no-verify` 绕过**——唯一例外：用户明确要求。
3. 提交信息用中文 Conventional Commits：`type(scope): 动宾短语≤50字`（feat/fix/docs/refactor/perf/test/chore），body 写清楚为什么改 + 怎么改 + 影响范围。
4. 多步任务先开分支（`git checkout -b feat/xxx`）完成后合回 main；单步小改动可直接 main。提交前自跑 `cargo check --workspace` + 相关 crate 测试。

## 架构红线
5. 严格 L0~L5 单向分层：L0 pv-geom/pv-standards → L1 pv-model → L2 pv-kernel → L3 pv-viewport → L4 pv-engine → L5 GUI（pv-ui-kit/pv-viewport-gpu/pv-viewport-egui/pv-desktop）。新 crate 必须注册进 `xtask/src/main.rs` 层表。
6. workspace 级红线：`unsafe_code = forbid`、clippy `unwrap_used/expect_used/panic/todo/unimplemented = deny`。新代码不得引入违禁项。
7. cargo 在 `~/.cargo/bin`；非交互 shell 需 `export PATH="$HOME/.cargo/bin:$PATH"`。

## 领域约束（工业设备）
8. 标准件数据（法兰/封头/鞍座/管口等）必须可溯源：无官方标准原文（PDF/JSON）的字段不得编造数值，留 TODO 待补。
9. UI 严格 1:1 复刻 GHPV V2.1 亮色浅蓝经典风格（9 大 Ribbon + 多文档 + 三段式弹窗），不维护深色主题。
10. 产品范围：压力容器/储罐/换热器/内衬防腐设备；**不做 FRP/玻璃钢设备**。
