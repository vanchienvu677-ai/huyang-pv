#!/usr/bin/env bash
# 等 Pull Request 的 CI 全部明确通过后才合并；任何“无法确认”一律不合并。
#
# 设计动机（本仓两次事故）：等待 CI 的脚本若用“排除法”（排掉 pending / fail，剩下的都算通过），
# 会把空输出、网络超时的报错误判成绿灯，导致未经验证就合并。本脚本只用“肯定法”：
# 仅当 PR 仍为 OPEN、不存在任何失败的 check、所有 check 均已 COMPLETED、
# 且期望的每个 CI job 都给出 SUCCESS 时，才判定通过并合并。
# 判定绑定查询返回的 headRefOid；合并前重取 checks 并复核 SHA，合并调用再以
# --match-head-commit 做服务端原子校验，避免把旧 head 的 GREEN 用于新提交。
#
# 用法：
#   ./scripts/pr-merge-when-green.sh <PR编号> [--expect "jobA|jobB"] [--timeout 秒] [--poll 秒] [--method rebase|merge|squash] [--no-delete-branch]
#   ./scripts/pr-merge-when-green.sh --check <PR编号>      # 只判定一次，不等待、不合并
#
# 退出码：
#   0  已合并（--check 模式：CI 已明确全绿）
#   2  存在失败的 check
#   3  超时或始终无法确认（CI 未触发、仍在进行、网络异常、PR 已不是 OPEN 等）
#   4  参数错误 / 无法推导仓库
#   5  合并调用失败，回读未确认到 MERGED
#
# 注意：
#   - 本脚本只适用于尚未合并的 PR（已合并 PR 的 checks 查询返回空，会被判为“无法确认”）；
#   - 私有仓库无服务端分支保护（GitHub Pro 才有），本脚本是合并前 CI 门禁的唯一把关；
#   - 兼容 macOS 自带 bash 3.2：不使用关联数组、mapfile、${var,,} 等特性。
#     另：bash 3.2 会把紧跟在变量名后的多字节字符首字节拼进变量名，变量后接中文/全角字符时须写 ${var}。
set -euo pipefail

DEFAULT_EXPECT='编译 / 分层 / clippy|单元测试|Windows 编译 / 测试'

usage() {
  cat <<EOF
用法：
  $(basename "$0") <PR编号> [--expect "jobA|jobB"] [--timeout 秒] [--poll 秒] [--method rebase|merge|squash] [--no-delete-branch]
      轮询等待 PR 的 CI 明确全部通过后，以 rebase 方式合并（保持线性历史），默认同时删除远端分支。

  $(basename "$0") --check <PR编号>
      只判定一次并返回，不等待、不合并。

  $(basename "$0") --self-test
      用数据回放验证脚本自身的纯逻辑，并用 fake gh 回放 head 竞态 / Windows 缺失，不需要网络。

  --expect   必须明确 SUCCESS 的 CI job 名称（默认：“${DEFAULT_EXPECT}”；
             .github/workflows/ci.yml 的 job 改名时须同步修改）
  --timeout  最长等待秒数（默认 1800）
  --poll     轮询间隔秒数（默认 20）
  --method   合并方式：rebase（默认，保持线性历史）/ merge（保留分支合并拓扑，含
             merge 提交的集成分支只能用它）/ squash（压成单提交）。仅影响 GREEN 后
             的合并调用，不影响 CI 判定
EOF
}

# 从 origin 远端地址推导 GitHub 的 Owner/Name；不是形如 github.com[:/]owner/name[.git] 的地址则输出空。
derive_repo() {
  printf '%s\n' "$1" | sed -nE 's#^.*github\.com[:/]([^/]+)/([^/]+)/?$#\1/\2#p' | sed -E 's#\.git$##'
}

# 结构化判定：输出 GREEN / FAIL / PENDING / NOT_OPEN 之一；查询失败或结果不认识一律输出 UNKNOWN。
# 肯定法要点：
#   FAIL     —— 任一 check 已完成但结论属于失败类；
#   PENDING  —— 无失败，但还有 check 未完成，或期望的 job 尚未出现 / 尚未 SUCCESS（含 CI 未触发）；
#   GREEN    —— 仅当期望集合中每个 job 都以 SUCCESS 完成，且不存在任何失败或未完成的 check。
# 输入为 gh pr view --json state,headRefOid,statusCheckRollup 的结果；期望集合取自环境变量 PR_GATE_EXPECT。
# 缺少有效 head SHA 时必须 UNKNOWN，不能把 checks 当成当前 head 的证明。
JUDGE='(env.PR_GATE_EXPECT | split("|")) as $exp
| ([.statusCheckRollup[]? | select((.name // .context) != null)
     | {name: (.name // .context),
        status: (.status // (if (.state // "") == "PENDING" or (.state // "") == "EXPECTED" then "IN_PROGRESS" else "COMPLETED" end)),
        conclusion: (.conclusion // .state // "")}]) as $c
| (["FAILURE", "CANCELLED", "TIMED_OUT", "ACTION_REQUIRED", "STARTUP_FAILURE", "STALE"]) as $fail
| if (.headRefOid // "" | test("^[0-9a-fA-F]{40}$") | not) then "UNKNOWN"
  elif .state != "OPEN" then "NOT_OPEN"
  elif ([$c[] | select(.status == "COMPLETED" and (.conclusion as $x | $fail | index($x) != null))] | length) > 0 then "FAIL"
  elif ([$c[] | select(.status != "COMPLETED")] | length) > 0 then "PENDING"
  elif ([$exp[] as $n | select([$c[] | select(.name == $n and .conclusion == "SUCCESS")] | length == 0)] | length) > 0 then "PENDING"
  else "GREEN" end'

# 判定表达式数据回放自测（需要独立 jq 命令）：./scripts/pr-merge-when-green.sh --self-test
self_test() {
  command -v jq >/dev/null 2>&1 || { echo "self-test 需要独立 jq 命令（macOS 自带 /usr/bin/jq）" >&2; exit 4; }
  export PR_GATE_EXPECT="$DEFAULT_EXPECT"
  local passed=0 failed=0
  local job_a='编译 / 分层 / clippy' job_b='单元测试' job_windows='Windows 编译 / 测试'
  local head_a='aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' head_b='bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb'
  t() {  # t <用例说明> <期望分类> <state> <statusCheckRollup JSON 数组> [headRefOid]
    local got=""
    # 输入整体交给 jq 构造（-n：不从标准输入读数据），避免手工拼接出非法 JSON
    got="$(jq -rn --arg state "$3" --argjson rollup "$4" --arg head "${5-$head_a}" \
            "{state:\$state, headRefOid:\$head, statusCheckRollup:\$rollup} | $JUDGE" 2>/dev/null)" || got="<jq 报错>"
    if [ "$got" = "$2" ]; then
      passed=$((passed + 1)); printf '  ✓ %-44s -> %s\n' "$1" "$got"
    else
      failed=$((failed + 1)); printf '  ✗ %-44s 期望 %s，实际 %s\n' "$1" "$2" "$got"
    fi
  }
  local both_ok="[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  local all_ok="[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"

  echo "判定表达式自测（期望集合：${DEFAULT_EXPECT}）"
  t "三个 job 均 SUCCESS"                       GREEN    OPEN "$all_ok"
  t "第二个 job FAILURE"                        FAIL     OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"FAILURE\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "第二个 job 尚未完成"                        PENDING  OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"IN_PROGRESS\",\"conclusion\":null},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "第二个 job 排队中"                          PENDING  OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"QUEUED\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "CI 尚未触发（无任何 check）"                PENDING  OPEN "[]"
  t "statusCheckRollup 为 null"                 PENDING  OPEN "null"
  t "只有单元测试，缺少 static-gate"             PENDING  OPEN "[{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "期望 job 被跳过（SKIPPED）"                 PENDING  OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SKIPPED\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "期望 job 已 COMPLETED 但无结论"             PENDING  OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "期望 job 被取消"                            FAIL     OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"CANCELLED\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "期望 job 超时"                              FAIL     OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"TIMED_OUT\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "期望 job 名称不符（CI 改名未同步）"          PENDING  OPEN "[{\"name\":\"编译/分层/clippy\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "第三方 check 失败"                          FAIL     OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"lint\",\"status\":\"COMPLETED\",\"conclusion\":\"FAILURE\"}]"
  t "第三方 check 被跳过不阻塞"                   GREEN    OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"lint\",\"status\":\"COMPLETED\",\"conclusion\":\"SKIPPED\"}]"
  t "第三方 check 进行中"                        PENDING  OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"lint\",\"status\":\"IN_PROGRESS\"}]"
  t "旧式 commit status 格式（context/state）"   GREEN    OPEN "[{\"context\":\"$job_a\",\"state\":\"SUCCESS\"},{\"context\":\"$job_b\",\"state\":\"SUCCESS\"},{\"context\":\"$job_windows\",\"state\":\"SUCCESS\"}]"
  t "旧式格式中 PENDING 归一化为未完成"          PENDING  OPEN "[{\"context\":\"$job_a\",\"state\":\"SUCCESS\"},{\"context\":\"$job_b\",\"state\":\"PENDING\"},{\"context\":\"$job_windows\",\"state\":\"SUCCESS\"}]"
  t "CI 重跑后同一 job 新旧并存（旧的失败）"     FAIL     OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"FAILURE\"},{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"}]"
  t "PR 已合并"                                  NOT_OPEN MERGED "$all_ok"
  t "PR 已关闭"                                  NOT_OPEN CLOSED "$all_ok"
  t "Windows job 缺失不得 GREEN"                PENDING  OPEN "$both_ok"
  t "Windows job FAILURE"                      FAIL     OPEN "[{\"name\":\"$job_a\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_b\",\"status\":\"COMPLETED\",\"conclusion\":\"SUCCESS\"},{\"name\":\"$job_windows\",\"status\":\"COMPLETED\",\"conclusion\":\"FAILURE\"}]"
  t "缺少 headRefOid 不得判定"                  UNKNOWN  OPEN "$all_ok" ""
  t "headRefOid 非法不得判定"                   UNKNOWN  OPEN "$all_ok" "HEAD"
  echo "自测结果：判定表达式 通过 ${passed}，失败 ${failed}"
  [ "$failed" -eq 0 ] || return 1

  # 仓库地址推导
  local r_fail=0
  r() {  # r <远端地址> <期望 Owner/Name（空串表示应拒绝）>
    local got=""
    got="$(derive_repo "$1")"
    if [ "$got" = "$2" ]; then
      printf '  ✓ %-44s -> %s\n' "$1" "${2:-（拒绝）}"
    else
      r_fail=$((r_fail + 1)); printf '  ✗ %-44s 期望 %s，实际 %s\n' "$1" "${2:-（拒绝）}" "${got:-（空）}"
    fi
  }
  echo "仓库地址推导自测"
  r "https://github.com/vanchienvu677-ai/huyang-pv.git"   "vanchienvu677-ai/huyang-pv"
  r "https://github.com/vanchienvu677-ai/huyang-pv"        "vanchienvu677-ai/huyang-pv"
  r "https://github.com/vanchienvu677-ai/huyang-pv/"       "vanchienvu677-ai/huyang-pv"
  r "git@github.com:vanchienvu677-ai/huyang-pv.git"        "vanchienvu677-ai/huyang-pv"
  r "https://gitlab.com/someone/other.git"                 ""
  r "https://github.com/someone/other/extra/path"          ""
  [ "$r_fail" -eq 0 ] || return 1

  # 完整脚本回放：不仅验证 jq，还验证 GREEN 后 head 前进时不会调用 merge。
  local fake_tmp script_path fake_rc fake_output
  fake_tmp="$(mktemp -d)"
  trap 'rm -rf "$fake_tmp"' EXIT
  script_path="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
  cat > "$fake_tmp/git" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' 'https://github.com/example/huyang-pv.git'
EOF
  cat > "$fake_tmp/sleep" <<'EOF'
#!/usr/bin/env bash
exit 0
EOF
  cat > "$fake_tmp/gh" <<'EOF'
#!/usr/bin/env bash
set -eu
if [ "$1" = "pr" ] && [ "$2" = "merge" ]; then
  # gh CLI 以「pr merge …」子命令形态调用（$1=pr, $2=merge），原死分支 $1=merge 永不命中
  printf '%s\n' "$*" >> "$FAKE_GH_DIR/merge.log"
  : > "$FAKE_GH_DIR/merged"
  exit 0
fi
[ "$1" = "pr" ] && [ "$2" = "view" ] || exit 1
if [ -f "$FAKE_GH_DIR/merged" ]; then
  # 模拟合并成功后的状态回读（--jq .state 只输出状态字面量）
  echo "MERGED"
  exit 0
fi
count=0
[ ! -f "$FAKE_GH_DIR/count" ] || count="$(cat "$FAKE_GH_DIR/count")"
count=$((count + 1))
printf '%s\n' "$count" > "$FAKE_GH_DIR/count"
if [ "$FAKE_GH_MODE" = "green-stable" ]; then
  cat <<JSON
{"state":"OPEN","headRefOid":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"name":"编译 / 分层 / clippy","status":"COMPLETED","conclusion":"SUCCESS"},{"name":"单元测试","status":"COMPLETED","conclusion":"SUCCESS"},{"name":"Windows 编译 / 测试","status":"COMPLETED","conclusion":"SUCCESS"}]}
JSON
elif [ "$FAKE_GH_MODE" = "windows-missing" ]; then
  cat <<JSON
{"state":"OPEN","headRefOid":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"name":"编译 / 分层 / clippy","status":"COMPLETED","conclusion":"SUCCESS"},{"name":"单元测试","status":"COMPLETED","conclusion":"SUCCESS"}]}
JSON
elif [ "$count" -eq 1 ]; then
  cat <<JSON
{"state":"OPEN","headRefOid":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"name":"编译 / 分层 / clippy","status":"COMPLETED","conclusion":"SUCCESS"},{"name":"单元测试","status":"COMPLETED","conclusion":"SUCCESS"},{"name":"Windows 编译 / 测试","status":"COMPLETED","conclusion":"SUCCESS"}]}
JSON
else
  cat <<JSON
{"state":"OPEN","headRefOid":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"name":"编译 / 分层 / clippy","status":"COMPLETED","conclusion":"SUCCESS"},{"name":"单元测试","status":"COMPLETED","conclusion":"SUCCESS"},{"name":"Windows 编译 / 测试","status":"IN_PROGRESS","conclusion":null}]}
JSON
fi
EOF
  chmod +x "$fake_tmp/git" "$fake_tmp/sleep" "$fake_tmp/gh"
  run_fake() {  # run_fake <模式> <参数...>
    : > "$fake_tmp/count"
    : > "$fake_tmp/merge.log"
    if fake_output="$(PATH="$fake_tmp:$PATH" FAKE_GH_DIR="$fake_tmp" FAKE_GH_MODE="$1" bash "$script_path" "${@:2}" 2>&1)"; then
      fake_rc=0
    else
      fake_rc=$?
    fi
  }
  fake_rc=0
  run_fake head-race 1 --timeout 0
  if [ "$fake_rc" -eq 3 ] && [ ! -s "$fake_tmp/merge.log" ] \
      && printf '%s' "$fake_output" | grep -q 'head 已变化'; then
    passed=$((passed + 1)); printf '  ✓ %-44s -> 拒绝合并\n' 'fake-gh GREEN(A) → head B pending'
  else
    failed=$((failed + 1)); printf '  ✗ %-44s 退出码 %s\n%s\n' 'fake-gh GREEN(A) → head B pending' "$fake_rc" "$fake_output"
  fi
  fake_rc=0
  run_fake windows-missing --check 1
  if [ "$fake_rc" -eq 3 ] && [ ! -s "$fake_tmp/merge.log" ] \
      && printf '%s' "$fake_output" | grep -q 'PENDING'; then
    passed=$((passed + 1)); printf '  ✓ %-44s -> 拒绝合并\n' 'fake-gh Windows job 缺失'
  else
    failed=$((failed + 1)); printf '  ✗ %-44s 退出码 %s\n%s\n' 'fake-gh Windows job 缺失' "$fake_rc" "$fake_output"
  fi
  fake_rc=0
  run_fake green-stable 1 --timeout 0 --method merge
  if [ "$fake_rc" -eq 0 ] && grep -q -- '--merge' "$fake_tmp/merge.log" \
      && grep -q -- '--match-head-commit aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' "$fake_tmp/merge.log"; then
    passed=$((passed + 1)); printf '  ✓ %-44s -> GREEN 后以 merge 方式合并\n' 'fake-gh --method merge 转发'
  else
    failed=$((failed + 1)); printf '  ✗ %-44s 退出码 %s\n%s\n' 'fake-gh --method merge 转发' "$fake_rc" "$fake_output"
  fi
  fake_rc=0
  run_fake green-stable 1 --timeout 0 --method bogus
  if [ "$fake_rc" -eq 4 ]; then
    passed=$((passed + 1)); printf '  ✓ %-44s -> 拒绝非法方式\n' 'fake-gh --method bogus'
  else
    failed=$((failed + 1)); printf '  ✗ %-44s 退出码 %s\n%s\n' 'fake-gh --method bogus' "$fake_rc" "$fake_output"
  fi
  trap - EXIT
  rm -rf "$fake_tmp"
  echo "自测结果：全部 通过 ${passed}，失败 ${failed}（含 fake-gh 回放）"
  [ "$failed" -eq 0 ]
}

num=""
expect="$DEFAULT_EXPECT"
timeout=1800
poll=20
method=rebase
delete_branch=true
check_only=false

while [ $# -gt 0 ]; do
  case "$1" in
    --check) check_only=true ;;
    --self-test) self_test; exit $? ;;
    --expect) [ $# -ge 2 ] || { echo "错误：--expect 需要参数" >&2; exit 4; }; expect="$2"; shift ;;
    --timeout) [ $# -ge 2 ] || { echo "错误：--timeout 需要参数" >&2; exit 4; }; timeout="$2"; shift ;;
    --poll) [ $# -ge 2 ] || { echo "错误：--poll 需要参数" >&2; exit 4; }; poll="$2"; shift ;;
    --method) [ $# -ge 2 ] || { echo "错误：--method 需要参数" >&2; exit 4; }; method="$2"; shift ;;
    --no-delete-branch) delete_branch=false ;;
    -h|--help) usage; exit 0 ;;
    -*) echo "错误：未知参数 $1" >&2; usage >&2; exit 4 ;;
    *) [ -z "$num" ] || { echo "错误：只能指定一个 PR 编号" >&2; exit 4; }; num="$1" ;;
  esac
  shift
done

if ! [[ "$num" =~ ^[0-9]+$ ]]; then
  echo "错误：需要 PR 编号" >&2
  usage >&2
  exit 4
fi
case "$method" in
  rebase|merge|squash) ;;
  *) echo "错误：--method 仅支持 rebase / merge / squash" >&2; exit 4 ;;
esac
if ! [[ "$timeout" =~ ^[0-9]+$ ]] || ! [[ "$poll" =~ ^[0-9]+$ ]] || [ "$poll" -lt 1 ]; then
  echo "错误：--timeout / --poll 必须是正整数秒" >&2
  exit 4
fi

# 从 origin 远端推导 Owner/Name（离线可用）
repo="$(derive_repo "$(git remote get-url origin 2>/dev/null || true)")"
if [ -z "$repo" ] || ! [[ "$repo" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]]; then
  echo "错误：无法从 origin 推导 GitHub 仓库（origin 须为 github.com[:/]Owner/Name 形式），请在仓库内运行" >&2
  exit 4
fi
export GH_PROMPT_DISABLED=1
export PR_GATE_EXPECT="$expect"   # 供上方 jq 表达式经 env.PR_GATE_EXPECT 读取

# 一次查询同时固定 state/head/checks/mergeability；查询失败一律 UNKNOWN。
fetch_snapshot() {
  gh pr view "$num" --repo "$repo" \
    --json state,headRefOid,statusCheckRollup,mergeable,mergeStateStatus \
    --jq '{state, headRefOid, statusCheckRollup, mergeable, mergeStateStatus}' 2>/dev/null
}

# 输出“判定<TAB>SHA”；只有完整、可识别的快照才接受。
classify_snapshot() {
  local result=""
  result="$(printf '%s' "$1" | jq -er --arg expect "$expect" \
    '. as $snapshot | ($snapshot | '"$JUDGE"') as $verdict
     | [$verdict, ($snapshot.headRefOid // "")] | @tsv' 2>/dev/null)" || return 1
  case "$result" in
    GREEN*|FAIL*|PENDING*|NOT_OPEN*|UNKNOWN*) printf '%s\n' "$result" ;;
    *) return 1 ;;
  esac
}

# 将快照分类结果写入 verdict/head_sha；异常时两者均不可用于合并。
classify_current() {
  local classified
  if classified="$(classify_snapshot "$snapshot")"; then
    verdict="${classified%%$'\t'*}"
    head_sha="${classified#*$'\t'}"
  else
    verdict="UNKNOWN"
    head_sha=""
  fi
}

describe() {
  printf '%s' "$snapshot" | jq -r '.statusCheckRollup[]? |
    "  - \(.name // .context // "?")  \(.status // .state // "?")  \(.conclusion // "")"' 2>/dev/null \
    || echo "  （check 明细解析失败）"
}

show_verdict() {
  echo "PR #${num}（${repo}）判定：$verdict head：${head_sha:-未知}"
  describe
}

deadline=$(( $(date +%s) + timeout ))
tries=0
while :; do
  if snapshot="$(fetch_snapshot)" && [ -n "$snapshot" ]; then
    classify_current
  else
    snapshot=""
    verdict="UNKNOWN"
    head_sha=""
  fi
  show_verdict

  case "$verdict" in
    FAIL)
      echo "❌ 存在失败的 check，不合并。" >&2
      exit 2 ;;
    NOT_OPEN)
      echo "❌ PR 已不是 OPEN 状态，不合并。" >&2
      exit 3 ;;
    GREEN)
      if [ "$check_only" = true ]; then
        echo "✅ CI 已明确全部通过（head ${head_sha}）。"
        exit 0
      fi
      target_sha="$head_sha"
      break ;;
  esac

  if [ "$check_only" = true ]; then
    echo "⏳ CI 尚未明确全部通过（${verdict}）。" >&2
    exit 3
  fi
  if [ "$(date +%s)" -ge "$deadline" ]; then
    echo "⏱ 超过 ${timeout}s 仍无法确认 CI 全部通过（最后判定：${verdict}），不合并。" >&2
    exit 3
  fi
  sleep "$poll"
  tries=$((tries + 1))
done

# 合并前重新取 head + checks；若 head 已前进，旧 SHA 的 GREEN 立即作废，
# 回到等待循环，直到新 SHA 自身全部 checks 明确成功。
while :; do
  if snapshot="$(fetch_snapshot)" && [ -n "$snapshot" ]; then
    classify_current
  else
    snapshot=""
    verdict="UNKNOWN"
    head_sha=""
  fi
  mergeable="$(printf '%s' "$snapshot" | jq -r '"\(.mergeable // "?") \(.mergeStateStatus // "?")"' 2>/dev/null)" || mergeable=""
  echo "合并前复核：判定 $verdict head：${head_sha:-未知} 状态：${mergeable:-查询失败}"
  describe

  if [ "$head_sha" != "$target_sha" ]; then
    echo "PR head 已变化（${target_sha} → ${head_sha:-未知}），旧 SHA 的 GREEN 作废。" >&2
    target_sha="$head_sha"
  fi

  case "$verdict" in
    FAIL)
      echo "❌ 当前 head 存在失败的 check，不合并。" >&2
      exit 2 ;;
    NOT_OPEN)
      echo "❌ PR 已不是 OPEN 状态，不合并。" >&2
      exit 3 ;;
    GREEN)
      if [ "$head_sha" = "$target_sha" ]; then
        case "$mergeable" in
          MERGEABLE*) break ;;
          *)
            echo "❌ PR 当前不可合并（${mergeable:-无法确认}）。若为 DIRTY/UNKNOWN，请先在工作树执行 ./scripts/ai-worktree.sh sync 后重试；不合并。" >&2
            exit 4 ;;
        esac
      fi ;;
  esac

  if [ "$(date +%s)" -ge "$deadline" ]; then
    echo "⏱ 超过 ${timeout}s 仍无法确认当前 head 的 CI 全部通过，不合并。" >&2
    exit 3
  fi
  sleep "$poll"
  tries=$((tries + 1))
  while :; do
    if snapshot="$(fetch_snapshot)" && [ -n "$snapshot" ]; then
      classify_current
    else
      snapshot=""
      verdict="UNKNOWN"
      head_sha=""
    fi
    echo "[$tries] $(date '+%H:%M:%S') 判定：$verdict head：${head_sha:-未知}"
    case "$verdict" in
      FAIL) describe; echo "❌ 当前 head 存在失败的 check，不合并。" >&2; exit 2 ;;
      NOT_OPEN) echo "❌ PR 已不是 OPEN 状态，不合并。" >&2; exit 3 ;;
      GREEN) break ;;
    esac
    if [ "$(date +%s)" -ge "$deadline" ]; then
      echo "⏱ 超过 ${timeout}s 仍无法确认当前 head 的 CI 全部通过，不合并。" >&2
      exit 3
    fi
    sleep "$poll"
    tries=$((tries + 1))
  done
done

if ! [[ "$target_sha" =~ ^[0-9a-fA-F]{40}$ ]]; then
  echo "❌ 无法确认合并目标 head SHA，不合并。" >&2
  exit 3
fi

delete_arg=""
[ "$delete_branch" = true ] && delete_arg="--delete-branch"
echo "🚀 head ${target_sha} 的 CI 已明确全部通过，执行 ${method} 合并…"
merge_rc=0
gh pr merge "$num" --repo "$repo" "--$method" --match-head-commit "$target_sha" ${delete_arg:+"$delete_arg"} || merge_rc=$?

# 合并调用可能因网络在“实际已成功”之后才报错，以回读为准。
state=""
i=0
while [ "$i" -lt 6 ]; do
  state="$(gh pr view "$num" --repo "$repo" --json state --jq .state 2>/dev/null)" || state=""
  [ "$state" = "MERGED" ] && break
  if [ "$state" = "OPEN" ] && [ "$merge_rc" -ne 0 ]; then break; fi
  i=$((i + 1))
  sleep 5
done
if [ "$state" = "MERGED" ]; then
  echo "✅ PR #$num 已合并。"
  exit 0
elif [ "$merge_rc" -ne 0 ]; then
  echo "❌ 合并调用失败（退出码 ${merge_rc}），回读状态：${state:-未知}。若提示 can't be rebased，多半是分支含 merge 提交，请改用 --method merge 重试。" >&2
  exit 5
else
  echo "⚠ 合并调用返回成功但回读仍为 ${state:-未知}，请人工确认。" >&2
  exit 5
fi
