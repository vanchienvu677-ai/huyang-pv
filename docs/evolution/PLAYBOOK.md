# PVStudio 仓库作业手册（PLAYBOOK）

> 不超过 150 行。只做增量修订，每条带证据引用；失效条目删除。第 1 代建立于 2026-11-24。

## 环境

- `cargo` 在 `~/.cargo/bin`，非交互 shell 先 `export PATH="$HOME/.cargo/bin:$PATH"`（AGENTS.md 第 10 条）。
- 新任务先 `./scripts/ai-worktree.sh create <名称>` 建工位，在 `docs/TASK_BOARD.md` 认领（AGENTS.md 第 2 条）。
- 四件套：`cargo check --workspace --all-targets && cargo xtask layers && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`（AGENTS.md 第 4 条）。
- 提交走 pre-commit 钩子，禁 `--no-verify`（AGENTS.md 第 4 条）；纯 docs 改动钩子自动跳过编译门禁。

## 干活方式

- 先写会失败的测试再修（本代起为账本硬规则，见 LEDGER §7）。
- 每条修复一个提交；提交号回填 LEDGER §2。
- 禁 unwrap/expect/panic/todo/unimplemented（workspace lint deny）；新 crate 必须注册 `xtask/src/main.rs` 层表。
- 标准数值无原文依据留 `TODO(溯源)`，禁止编造（AGENTS.md 第 11 条）。
- 长任务（四件套）放后台跑，同时做代码侦察；冷编译一个新 worktree 约 3-5 分钟。

## 坑（第 1 代实测）

- `sed -n "$N,+16p"` 在 BSD sed 不可用，用 `sed -n "$N,$M p"` 或先 grep 行号。
- main 工作树共享，别在 main 里跑重型构建；用自己 worktree。
- 测试计数：`cargo test --workspace 2>&1 | grep "^test result" | awk -F'[ ;]+' '{s+=$4} END {print s}'`。
- `git diff main` 对比旧基工位会显示"新增文件被删"的假象（分支基点不同），判断他人改动范围要用 `git log main..分支`。

## 进化机制

- 每代闲时任务开工先读 `docs/evolution/LEDGER.md` 上一代总结与下一代任务书，对账表以"运行时实际状态为准"重查（main 会前进）。
- 教训能写成测试/门禁的必须写成测试/门禁，不能只记文字。
- 基准期望值不得为凑分修改；确属用例错误的在汇报单列。
