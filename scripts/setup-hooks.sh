#!/usr/bin/env bash
# 配置本仓库的 git 钩子路径（core.hooksPath 存在 .git/config，不随仓库分发，
# 新 clone 或其他会话的环境默认读 .git/hooks——导致 scripts/hooks 下的门禁不生效）。
# 每个新 clone / worktree 只需执行一次：./scripts/setup-hooks.sh
set -euo pipefail
REPO_ROOT="$(git rev-parse --show-toplevel)"
git -C "$REPO_ROOT" config core.hooksPath scripts/hooks
echo "✅ core.hooksPath 已指向 scripts/hooks（pre-commit 三件套 + pre-push 禁直推 main 生效）"
