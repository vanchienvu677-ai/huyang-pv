#!/usr/bin/env bash
# 多 AI 应用并行开发 Git Worktree 一键管理脚本
# 用法：
#   ./scripts/ai-worktree.sh create <名称> [分支名] [基准分支]
#   ./scripts/ai-worktree.sh list
#   ./scripts/ai-worktree.sh sync <名称>
#   ./scripts/ai-worktree.sh clean <名称> [--delete-branch] [--force]
#   ./scripts/ai-worktree.sh clean-all

set -euo pipefail

# 通过 .git 公共目录定位主仓库：无论在主仓库还是任一并行工作树内运行，都解析到同一个主仓库。
# （在 worktree 内 git rev-parse --show-toplevel 返回的是该 worktree 自身，会使同级目录推导错位。）
GIT_COMMON_DIR="$(cd "$(git rev-parse --git-common-dir)" && pwd -P)"
REPO_ROOT="$(dirname "$GIT_COMMON_DIR")"
REPO_NAME="$(basename "$REPO_ROOT")"
PARENT_DIR="$(dirname "$REPO_ROOT")"

usage() {
  cat <<EOF
多 AI 并行开发 Git Worktree 管理工具（仓库：${REPO_NAME}）

用法：
  $(basename "$0") create <名称> [分支名] [基准分支]
      在同级目录创建独立工作树 ../${REPO_NAME}-<名称>
      默认分支名：feat/<名称>，默认基准分支：origin/main（无远端时回退 main）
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
  local base="${3:-}"
  if [[ -z "$base" ]]; then
    base="main"
    git -C "$REPO_ROOT" fetch origin --quiet 2>/dev/null || true
    if git -C "$REPO_ROOT" show-ref --verify --quiet refs/remotes/origin/main; then base="origin/main"; fi
  fi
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
    # --no-track：避免 feat 分支的 upstream 被设成 origin/main（否则 push 可能误指向 main）
    git -C "$REPO_ROOT" worktree add -b "$branch" --no-track "$wt_dir" "$base"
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
  # 以 origin/main 为基准（尽力 fetch 刷新），避免 rebase 到过期的本地 main
  local upstream="main"
  git -C "$wt_dir" fetch origin --quiet 2>/dev/null || echo "⚠ 拉取远端失败（离线？），按本地已有的 origin/main 同步"
  if git -C "$wt_dir" show-ref --verify --quiet refs/remotes/origin/main; then upstream="origin/main"; fi
  echo "正在将 ${wt_dir} rebase 到 ${upstream}..."
  git -C "$wt_dir" rebase "$upstream"
  echo "✅ 同步完成。"
}

# 删除“内容已合入”的本地分支：
#   - SHA 祖先关系成立（fast-forward / merge 合并）或补丁内容已全部在上游（rebase / squash 合并后 SHA 已变）→ 删除；
#   - 仍含上游没有的提交 → 拒绝删除，交由用户确认。
#   上游默认 origin/main（尽力 fetch 刷新，离线时沿用本地认知）；无远端跟踪分支时回退本地 main。
delete_merged_branch() {
  local branch="$1"
  local upstream="origin/main"
  if git -C "$REPO_ROOT" show-ref --verify --quiet "refs/remotes/${upstream}"; then
    git -C "$REPO_ROOT" fetch origin --quiet 2>/dev/null || true
  else
    upstream="main"
  fi
  local unique=""
  unique="$(git -C "$REPO_ROOT" cherry "$upstream" "$branch" 2>/dev/null | grep '^+' || true)"
  if git -C "$REPO_ROOT" merge-base --is-ancestor "$branch" "$upstream" 2>/dev/null || [[ -z "$unique" ]]; then
    echo "分支 ${branch} 的内容已全部合入 ${upstream}，删除本地分支..."
    if git -C "$REPO_ROOT" branch -D "$branch" >/dev/null 2>&1; then
      echo "✅ 已删除本地分支 ${branch}"
    else
      echo "⚠ 本地分支 ${branch} 删除失败（可能被其他工作树占用），请手动处理" >&2
    fi
  else
    echo "⚠ 分支 ${branch} 仍含未合入 ${upstream} 的提交，已保留本地分支：" >&2
    printf '%s\n' "$unique" | head -5 >&2
    echo "   确认后可手动执行：git branch -D ${branch}" >&2
  fi
}

# 当前 shell 的物理目录是否位于给定目录内。
# 用于清理前拦截：删掉当前 shell 所在的目录会让该 shell 失去工作目录（此后任何命令都报 ENOENT）。
is_cwd_inside() {
  local target here
  target="$(cd "$1" 2>/dev/null && pwd -P)" || return 1
  here="$(pwd -P)"
  [[ "$here" == "$target" || "$here" == "$target"/* ]]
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

  if is_cwd_inside "$wt_dir"; then
    echo "错误：当前 shell 正位于 ${wt_dir} 内。删除该目录会让当前 shell 失去工作目录；请先 cd 到其他目录再清理。" >&2
    exit 1
  fi

  local branch
  branch="$(git -C "$wt_dir" rev-parse --abbrev-ref HEAD 2>/dev/null || true)"

  echo "正在移除工作树 ${wt_dir}..."
  # bash 3.2（macOS 自带 /bin/bash）在 set -u 下展开空数组会报 unbound variable，须用 ${arr[@]+...} 守卫
  git -C "$REPO_ROOT" worktree remove ${force_flag[@]+"${force_flag[@]}"} "$wt_dir"
  git -C "$REPO_ROOT" worktree prune

  if [[ "$delete_branch" == true && -n "$branch" && "$branch" != "HEAD" && "$branch" != "main" ]]; then
    delete_merged_branch "$branch"
  fi
  echo "✅ 清理完成。"
}

cmd_clean_all() {
  local removed=0
  local skipped=0
  local wt_path
  # 必须用 --porcelain 取路径：普通格式的 git worktree list 会把含非 ASCII 字符的路径
  # 输出成八进制转义形式（如 /…/\345\274\200…），git -C 该路径必然失败；若再用 2>/dev/null 吞掉，
  # 每个工位都会被误判为“干净”。
  while IFS= read -r wt_path; do
    [[ -n "$wt_path" ]] || continue
    if [[ "$wt_path" == "$REPO_ROOT" ]]; then
      continue
    fi
    if [[ "$(basename "$wt_path")" != "${REPO_NAME}-"* ]]; then
      continue
    fi
    if is_cwd_inside "$wt_path"; then
      echo "⚠ 跳过当前 shell 所在的工作树（请 cd 到其他目录后单独 clean）：${wt_path}"
      skipped=$((skipped + 1))
      continue
    fi
    if ! git -C "$wt_path" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
      echo "⚠ 跳过无法访问的工作树（请先 git worktree prune）：${wt_path}"
      skipped=$((skipped + 1))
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
  done < <(git -C "$REPO_ROOT" worktree list --porcelain | awk '/^worktree /{print substr($0, 10)}')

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
