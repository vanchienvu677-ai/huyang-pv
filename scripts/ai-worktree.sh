#!/usr/bin/env bash
# 多 AI 应用并行开发 Git Worktree 一键管理脚本
# 用法：
#   ./scripts/ai-worktree.sh create <名称> [分支名] [基准分支]
#   ./scripts/ai-worktree.sh list
#   ./scripts/ai-worktree.sh sync <名称>
#   ./scripts/ai-worktree.sh clean <名称> [--delete-branch] [--force]
#   ./scripts/ai-worktree.sh clean-all

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
REPO_NAME="$(basename "$REPO_ROOT")"
PARENT_DIR="$(dirname "$REPO_ROOT")"

usage() {
  cat <<EOF
多 AI 并行开发 Git Worktree 管理工具（仓库：${REPO_NAME}）

用法：
  $(basename "$0") create <名称> [分支名] [基准分支]
      在同级目录创建独立工作树 ../${REPO_NAME}-<名称>
      默认分支名：feat/<名称>，默认基准分支：main
      示例：$(basename "$0") create dxf
            $(basename "$0") create ui fix/dialog-layout main

  $(basename "$0") list
      列出当前所有 worktree 及其分支和脏状态

  $(basename "$0") sync <名称>
      在工作树干净的前提下，将其分支 rebase 到最新 main

  $(basename "$0") clean <名称> [--delete-branch] [--force]
      安全移除 ../${REPO_NAME}-<名称> 工作树（默认有未提交改动会拦截）
      加 --delete-branch 可同时删除已合并的本地分支
      加 --force 强制移除含未提交改动的工作树

  $(basename "$0") clean-all
      清理所有状态干净的 ${REPO_NAME}-* 并行工作树（保留主目录）
EOF
}

cmd_create() {
  if [[ $# -lt 1 ]]; then
    echo "错误：请指定工作树名称，例如：$(basename "$0") create calc" >&2
    exit 1
  fi
  local name="$1"
  local branch="${2:-feat/${name}}"
  local base="${3:-main}"
  local wt_dir="${PARENT_DIR}/${REPO_NAME}-${name}"

  if [[ -e "$wt_dir" ]]; then
    echo "错误：目标目录已存在：${wt_dir}" >&2
    exit 1
  fi

  if git -C "$REPO_ROOT" show-ref --verify --quiet "refs/heads/${branch}"; then
    echo "检测到本地已存在分支 ${branch}，直接检出至 ${wt_dir}..."
    git -C "$REPO_ROOT" worktree add "$wt_dir" "$branch"
  else
    echo "基于 ${base} 创建新分支 ${branch} 并检出至 ${wt_dir}..."
    git -C "$REPO_ROOT" worktree add -b "$branch" "$wt_dir" "$base"
  fi

  cat <<EOF

✅ 已就绪：
  目录：${wt_dir}
  分支：${branch}
  建议：在对应的 AI 应用（Claude Code / Gemini / Cursor）中直接打开上述目录，勿改动主目录 main。
EOF
}

cmd_list() {
  echo "当前 ${REPO_NAME} 的所有 Git Worktree："
  git -C "$REPO_ROOT" worktree list --porcelain | awk '
    /^worktree / { path = substr($0, 10) }
    /^branch /   { branch = substr($0, 8); sub(/^refs\/heads\//, "", branch) }
    /^detached$/ { branch = "(detached)" }
    /^$/ {
      if (path != "") {
        cmd = "git -C \"" path "\" status --porcelain 2>/dev/null | wc -l | tr -d \" \""
        cmd | getline dirty
        close(cmd)
        state = (dirty + 0 > 0) ? ("未提交改动 " dirty " 项") : "干净"
        printf "  %-55s  分支: %-24s  [%s]\n", path, branch, state
        path = ""; branch = ""
      }
    }
    END {
      if (path != "") {
        cmd = "git -C \"" path "\" status --porcelain 2>/dev/null | wc -l | tr -d \" \""
        cmd | getline dirty
        close(cmd)
        state = (dirty + 0 > 0) ? ("未提交改动 " dirty " 项") : "干净"
        printf "  %-55s  分支: %-24s  [%s]\n", path, branch, state
      }
    }
  '
}

cmd_sync() {
  if [[ $# -lt 1 ]]; then
    echo "错误：请指定要同步的工作树名称，例如：$(basename "$0") sync calc" >&2
    exit 1
  fi
  local name="$1"
  local wt_dir="${PARENT_DIR}/${REPO_NAME}-${name}"

  if [[ ! -d "$wt_dir" ]]; then
    echo "错误：未找到工作树目录：${wt_dir}" >&2
    exit 1
  fi
  if [[ -n "$(git -C "$wt_dir" status --porcelain)" ]]; then
    echo "错误：${wt_dir} 存在未提交改动，请先提交或暂存后再同步 main。" >&2
    exit 1
  fi
  echo "正在将 ${wt_dir} rebase 到 main..."
  git -C "$wt_dir" rebase main
  echo "✅ 同步完成。"
}

cmd_clean() {
  if [[ $# -lt 1 ]]; then
    echo "错误：请指定要清理的工作树名称，例如：$(basename "$0") clean calc" >&2
    exit 1
  fi
  local name="$1"
  shift
  local delete_branch=false
  local force_flag=()
  for arg in "$@"; do
    case "$arg" in
      --delete-branch) delete_branch=true ;;
      --force) force_flag=(--force) ;;
      *)
        echo "错误：未知参数 ${arg}" >&2
        exit 1
        ;;
    esac
  done

  local wt_dir="${PARENT_DIR}/${REPO_NAME}-${name}"
  if [[ ! -d "$wt_dir" ]]; then
    echo "未找到目录 ${wt_dir}，执行 git worktree prune..."
    git -C "$REPO_ROOT" worktree prune
    exit 0
  fi

  local branch
  branch="$(git -C "$wt_dir" rev-parse --abbrev-ref HEAD 2>/dev/null || true)"

  echo "正在移除工作树 ${wt_dir}..."
  git -C "$REPO_ROOT" worktree remove "${force_flag[@]}" "$wt_dir"
  git -C "$REPO_ROOT" worktree prune

  if [[ "$delete_branch" == true && -n "$branch" && "$branch" != "HEAD" && "$branch" != "main" ]]; then
    echo "正在删除本地已合并分支 ${branch}..."
    git -C "$REPO_ROOT" branch -d "$branch"
  fi
  echo "✅ 清理完成。"
}

cmd_clean_all() {
  local removed=0
  local skipped=0
  while IFS= read -r line; do
    local wt_path
    wt_path="$(echo "$line" | awk '{print $1}')"
    if [[ "$wt_path" == "$REPO_ROOT" ]]; then
      continue
    fi
    if [[ "$(basename "$wt_path")" != "${REPO_NAME}-"* ]]; then
      continue
    fi
    if [[ -n "$(git -C "$wt_path" status --porcelain 2>/dev/null)" ]]; then
      echo "⚠ 跳过含未提交改动的工作树：${wt_path}"
      skipped=$((skipped + 1))
      continue
    fi
    echo "正在移除干净工作树：${wt_path}"
    git -C "$REPO_ROOT" worktree remove "$wt_path"
    removed=$((removed + 1))
  done < <(git -C "$REPO_ROOT" worktree list)

  git -C "$REPO_ROOT" worktree prune
  echo "✅ 批量清理完成：已移除 ${removed} 个，跳过 ${skipped} 个。"
}

case "${1:-}" in
  create)    shift; cmd_create "$@" ;;
  list)      cmd_list ;;
  sync)      shift; cmd_sync "$@" ;;
  clean)     shift; cmd_clean "$@" ;;
  clean-all) cmd_clean_all ;;
  -h|--help|"") usage ;;
  *)
    echo "错误：未知子命令 ${1}" >&2
    usage
    exit 1
    ;;
esac
