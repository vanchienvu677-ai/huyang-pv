# PVStudio 开发守则（多 AI 会话唯一真源）

本仓库由多个 AI 应用（Claude Code / Gemini / Cursor / Codex / Antigravity / ZCode 等）**并行开发**。以下规则为强制约束，与 pre-commit 钩子配合执行。`GEMINI.md`、`CLAUDE.md`、`.cursorrules`、`.cursor/rules/huyang-pv.mdc` 均以本文件为准。

## 一、提交与并行纪律
1. **写前先看快照**：任何写操作/提交前先看 `git status` + `git log`；其他会话进行中的改动（`M`/`??`）不碰、不 stage、不替人提交。
2. **Worktree 并行隔离**：每个新任务使用 `./scripts/ai-worktree.sh create <名称>` 建独立工作树（同级目录 `../huyang-pv-<名称>`，分支 `feat/<名称>`）。多 AI 应用**绝不共享同一工作目录和同一分支**；`main` 工作树只做合并、门禁与发版，不直接开发。完成后 `sync` 到最新 `main` 走 PR 合并。清理用 `clean <名称> [--delete-branch]`，执行前先 `cd` 回主仓库（脚本会拒绝删除当前 shell 所在的工位）。
3. **共享编译缓存**：多 worktree 共享 Rust 编译缓存可在本地执行 `brew install sccache`，再取消 `.cargo/config.toml` 中 `rustc-wrapper = "sccache"` 的注释（互不抢 `target/` 锁）。
4. **门禁与禁止 `--no-verify`**：pre-commit 钩子强制跑四步 `cargo fmt --all -- --check` + `cargo check --workspace` + `cargo xtask layers` + `cargo clippy --workspace --all-targets -- -D warnings`（以 `scripts/hooks/pre-commit` 为准；纯文档/纯杂项提交自动跳过编译门禁）。**禁止 `--no-verify` 绕过**（除非用户明确要求）。提交前自跑四件套，并在最前补 `cargo fmt --all -- --check` 与钩子对齐：
   `cargo fmt --all -- --check && cargo check --workspace --all-targets && cargo xtask layers && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
5. **合并必须经 CI 门禁脚本**：合并 PR 一律使用 `./scripts/pr-merge-when-green.sh <PR编号>`——仅当 CI 的三个 job（`编译 / 分层 / clippy`、`单元测试`、`Windows 编译 / 测试`）都明确 `SUCCESS`、且不存在任何失败或未完成的 check 时才合并；GREEN 必须绑定查询返回的 `headRefOid`，合并前重取 head/checks，head 变化则重新等待，并用 `--match-head-commit <SHA>` 原子校验；CI 未触发、查询失败、结果不明确一律不合并。**禁止手写等待逻辑或直接 `gh pr merge`**（私有仓库无服务端分支保护，该脚本是合并前 CI 门禁的唯一把关；改判定逻辑后先跑 `--self-test`）。
6. **沙盒如实声明与禁止静默推送**：无法运行 `cargo` 的沙盒 AI 必须如实标注“待本地验证”，严禁在回复或提交说明中声称编译/测试已通过；未经用户明确确认，严禁执行 `git push`。
7. **中文 Conventional Commits**：`type(scope): 动宾短语≤50字`（`feat`/`fix`/`docs`/`refactor`/`perf`/`test`/`chore`），body 写清原因、改法与影响范围。

## 二、架构红线
8. **L0~L5 单向分层**：`L0 (pv-geom, pv-standards, pv-text)` → `L1 (pv-model, pv-lining)` → `L2 (pv-kernel, pv-calc)` → `L3 (pv-viewport, pv-storage, pv-fab-quote, pv-export)` → `L4 (pv-engine)` → `L5 (pv-ui-kit, pv-viewport-gpu, pv-viewport-egui, pv-desktop, pv-server, pv-cli, pv-ai, pv-ext)`（共 20 个 crate；`pv-ai` / `pv-ext` 为 L5 无头成员，与 `pv-server` / `pv-cli` 同列无头纯净名单）。新 crate 必须注册进 `xtask/src/main.rs` 层表。
9. **零违禁项**：workspace 级红线 `unsafe_code = forbid`，clippy `unwrap_used`/`expect_used`/`panic`/`todo`/`unimplemented = deny`，新代码不得引入任何违禁项。
10. **Cargo 路径**：`cargo` 位于 `~/.cargo/bin`，非交互 shell 需 `export PATH="$HOME/.cargo/bin:$PATH"`。

## 三、领域约束（工业设备）
11. **标准件数据可溯源**：法兰/封头/鞍座/管口等标准件参数必须有官方标准原文（PDF/JSON）依据，无依据字段不得编造数值，留 `TODO` 待补。
12. **UI 风格锁定**：采用经典工业 CAD 亮色浅蓝专业风格（9 大 Ribbon + 多文档 + 三段式弹窗），不维护深色主题。
13. **产品边界**：仅面向压力容器/储罐/换热器/内衬防腐设备；**不做 FRP/玻璃钢设备**。
14. **界面与导出用词**：界面、提示与导出文件统一使用 PVStudio 品牌名与行业通用缩写（STEP、DXF、BOM、DN/PN 等）；**严禁出现外部开发参考词与内部类名代号**（如 `VCAD`、`Dlg_Config`、`CalculateView`、`PricingProfile`、`SEC-21`、`View交付包`、`SolidCraft`/`Checkpoint`、`mainmt` 等内部表名）；统一同义词——**方案快照**（不用「检查点/存快照」）、**参考底模**（不用「参考网格」）、**隔离显示**（不用「单独显示/仅显示」）、离线看图包、强度计算书/公式计算书、批量管口导入/管口表联动、平盖封头、外压加强圈、钢直梯/螺旋盘梯；中文与英文、数字之间保留半角空格。
