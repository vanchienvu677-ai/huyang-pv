# HuyangPV 并行任务板

> **规则**：① 开干前先认领（加一行）；② 撞车（同文件同目标）以认领人为准，未认领先加行；③ 完成改"待审"并 @审查方；④ 合入改"已合"。
>
> **门禁组合**（GitHub Pro 未开通，服务端无分支保护，2026-11-23 定）：
> 本地 `pre-push` 钩子禁直推 `main` + 一律走 PR + CI 双 check（编译/分层/clippy、单元测试）+ 审查方只审 PR（diff 冻结边界）。
> `--no-verify` 仅限用户明确要求；未经用户确认严禁 `git push`。

| 任务 | 负责会话/人 | worktree / 分支 | 状态 | 备注 |
|---|---|---|---|---|
| ai-worktree.sh + sccache 共享编译缓存 | Gemini 桌面 | 工作树在途（未提交） | 进行中 | `scripts/ai-worktree.sh` + `.cargo/config.toml`，提交后需复核 |
| TASK_BOARD 认领板 + PR 模板 | ZCode | docs/parallel-board | 待审 | 本 PR |
| 介质分组/PWHT/弯头半径等工程遗留 4 条 | 待派 | — | 待办 | PWHT 需用户提供 GB/T 150.4-2024 表 4 数值 |
| vesselcad-rs 遗留 31 行未提交（视口滑杆读出/viewcube） | 待派 | — | 待办 | 低风险，宜提交或回退 |

## 历史认领（已合入，留存备查）

| 任务 | 负责 | 提交 | 状态 |
|---|---|---|---|
| 企业数据库中心与元件库复用 | Gemini 桌面 | 52e8191 / 1d203c2 | 已合 |
| CSV 公式注入 + 介质分组 fail-safe | Gemini 桌面 | 1d203c2 | 已合 |
| 规则文件同源 + pre-push 钩子 + 沙盒纪律 | ZCode | 4c94750 / f196552 / 0984cdb | 已合 |
