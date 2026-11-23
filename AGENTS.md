# HuyangPV AI 会话核心规则

完整守则见 [GEMINI.md](GEMINI.md)（单一事实源，本文件不复制正文），以下是不可违反的核心：

1. **并行隔离**：每任务用 `./scripts/ai-worktree.sh create <名称>` 建独立工作树（同级目录 `../huyang-pv-<名称>`，分支 `feat/<名称>`）；多 AI 应用（Antigravity / ZCode / Claude Code / Cursor / Codex）**绝不共享同一工作目录和同一分支**。写前先看 `git status`/`git log`，别人进行中的改动不碰、不 stage、不替人提交。
2. **门禁三件套 + 禁直推**：pre-commit 强制 `cargo check --workspace` + `cargo xtask layers` + `cargo clippy --workspace --all-targets -- -D warnings`；pre-push 禁止直推 `main`（一律走 PR）。`--no-verify` 仅限用户明确要求。
3. **提交前自跑四件套**：`cargo check --workspace --all-targets` + `cargo xtask layers` + `cargo clippy --workspace --all-targets -- -D warnings` + `cargo test --workspace`；一个任务一个 commit、≤400 行。
4. **中文 Conventional Commits**：`type(scope): 动宾短语≤50字`，body 写清为什么改 + 怎么改 + 影响范围。
5. **L0~L5 单向分层**：新 crate 注册进 `xtask/src/main.rs`；`unsafe`/`unwrap`/`expect`/`panic` 全线禁止。
6. **标准件数据必须可溯源**：无官方原文的数值不得编造，留 TODO。
7. **UI 1:1 复刻 GHPV V2.1 亮色浅蓝**；**不做 FRP/玻璃钢设备**。
8. **沙盒如实声明**：无法运行 cargo 的工位（如 AI Studio 沙盒）须显式标注“待本地验证”，不得声称测试通过；**未经用户明确确认严禁 `git push`**（含 Force push / 直推 main）。
