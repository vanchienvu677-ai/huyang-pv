# HuyangPV 开发守则（Claude Code 入口）

完整规则以仓库唯一真源 [AGENTS.md](AGENTS.md) 为准（所有 AI 共用，避免多份副本漂移）。开工前必读并严格遵守：

1. **并行隔离**：写前先看 `git status`/`git log`，不碰他人未提交改动；新任务用 `./scripts/ai-worktree.sh create <名称>` 建独立 worktree，不在 `main` 直接开发。
2. **门禁与如实声明**：禁止 `--no-verify`；提交前须过 `cargo check` / `xtask layers` / `clippy -D warnings` / `cargo test`；无法运行 `cargo` 的沙盒会话须如实声明“待本地验证”，未经用户确认严禁 `git push`。
3. **提交格式**：中文 Conventional Commits（`type(scope): 动宾短语≤50字`）。
4. **架构红线**：严格 L0~L5 单向分层；`unsafe`/`unwrap`/`expect`/`panic`/`todo!` 全线禁止。
5. **领域红线**：标准件数据可溯源不编造；UI 1:1 复刻 GHPV V2.1 亮色浅蓝；不做 FRP/玻璃钢设备。
