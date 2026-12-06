#!/usr/bin/env bash
# PVStudio macOS 打包脚本（packaging/macos 版，票4 泳道 T4-D）
# release 构建 → .app 组装（Info.plist 模板 + 版本实读）→ 签名 → 隔离属性
# 清理 → 启动 /health 冒烟。
#
# 用法：
#   ./packaging/macos/package-macos-app.sh [--out <安装目录>] [--name <.app 名>]
#       [--skip-build] [--no-smoke] [--self-test-build-number]
#     --out        安装目录，默认 ~/Applications
#     --name       产物名，默认 PVStudio-v<版本>.app（版本实读 Cargo.toml
#                  [workspace.package]，脚本内零硬编码版本）
#     --skip-build 复用已有 release 产物（$CARGO_TARGET_DIR/release/pv-desktop）
#     --no-smoke   跳过启动冒烟（CI 无头环境使用）
#     --self-test-build-number 仅自检构建号校验与本地计数器，不执行打包
#
# 红线（务必保持）：本脚本绝不写入、替换或移动 /Applications/PVStudio.app——
# 那是现用生产安装位。试用包一律旁装：默认输出 ~/Applications，--out 指向
# /Applications 或产物路径解析为 /Applications/PVStudio.app 时立即拒绝执行。
#
# 签名占位：默认 ad-hoc（-s -）。接入正式开发者证书时导出
# PVSTUDIO_SIGN_IDENTITY（codesign -s 的身份名）与可选
# PVSTUDIO_ENTITLEMENTS（entitlements 文件路径），脚本自动切换；无证书环境
# 保持 ad-hoc + xattr -cr，分发给外部用户前由发版人完成公证。
#
# 并行开发时按仓库守则先在调用 shell export 共享缓存（脚本尊重已导出的值，
# 未导出时回落到本仓 target）：
#   export CARGO_TARGET_DIR=<主仓>/target CARGO_INCREMENTAL=0
#
# 冒烟端口：默认 127.0.0.1:27888；占用时自动从 27899 起挑空闲端口，
# 也可用 PVSTUDIO_CONTROL_PORT 显式指定（显式指定但被占用则直接报错）。
set -euo pipefail

APP_EXECUTABLE="pv-desktop"
DEFAULT_PORT=27888
PLISTBUDDY="/usr/libexec/PlistBuddy"

usage() {
  sed -n '3,31p' "$0" | sed 's/^# \{0,1\}//'
}

log()  { printf '==> %s\n' "$*"; }
die()  { printf '❌ %s\n' "$*" >&2; exit 1; }

is_valid_build_id() {
  [[ "$1" =~ ^[1-9][0-9]*$ ]]
}

next_local_build_id() {
  local counter_file="${CARGO_TARGET_DIR}/.pvstudio-build-number"
  local lock_dir="${counter_file}.lock"
  local attempts=0
  local previous=0
  local next

  mkdir -p "$CARGO_TARGET_DIR" || return 1
  until mkdir "$lock_dir" 2>/dev/null; do
    attempts=$((attempts + 1))
    [ "$attempts" -lt 200 ] || return 1
    sleep 0.05
  done

  PVSTUDIO_BUILD_LOCK_DIR="$lock_dir"
  trap 'if [ -n "${PVSTUDIO_BUILD_LOCK_DIR:-}" ]; then rmdir "$PVSTUDIO_BUILD_LOCK_DIR" 2>/dev/null || true; unset PVSTUDIO_BUILD_LOCK_DIR; fi' EXIT
  if [ -f "$counter_file" ]; then
    previous="$(cat "$counter_file")" || return 1
    [[ "$previous" =~ ^[0-9]+$ ]] || return 1
  fi
  next=$((10#$previous + 1))
  printf '%s\n' "$next" >"${counter_file}.tmp.$$" || return 1
  mv -f "${counter_file}.tmp.$$" "$counter_file" || return 1
  rmdir "$lock_dir" || return 1
  unset PVSTUDIO_BUILD_LOCK_DIR
  trap - EXIT
  printf '%s\n' "$next"
}

run_build_number_self_test() {
  local test_dir
  local first
  local second
  test_dir="$(mktemp -d)" || return 1
  CARGO_TARGET_DIR="$test_dir"
  if ! is_valid_build_id 1 || is_valid_build_id 0 || is_valid_build_id 2.5.0.1 || is_valid_build_id build-7; then
    rm -rf "$test_dir"
    return 1
  fi
  first="$(next_local_build_id)" || return 1
  second="$(next_local_build_id)" || return 1
  if [ "$first" != 1 ] || [ "$second" != 2 ] || [ "$(cat "$test_dir/.pvstudio-build-number")" != 2 ]; then
    rm -rf "$test_dir"
    return 1
  fi
  rm -rf "$test_dir"
  printf '构建号自检通过：显式值校验与本地序号递增正常。\n'
}

# ---- 参数解析 -------------------------------------------------------------
out_dir="$HOME/Applications"
app_name=""
skip_build=false
no_smoke=false
self_test_build_number=false

while [ $# -gt 0 ]; do
  case "$1" in
    --out)      [ $# -ge 2 ] || die "--out 需要参数"; out_dir="$2"; shift ;;
    --name)     [ $# -ge 2 ] || die "--name 需要参数"; app_name="$2"; shift ;;
    --skip-build) skip_build=true ;;
    --no-smoke) no_smoke=true ;;
    --self-test-build-number) self_test_build_number=true ;;
    -h|--help)  usage; exit 0 ;;
    *)          die "未知参数 $1（--help 查看用法）" ;;
  esac
  shift
done

if [ "$self_test_build_number" = true ]; then
  run_build_number_self_test || die "构建号自检失败"
  exit 0
fi

# ---- 仓库定位与工具链 ------------------------------------------------------
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_dir/../.." && pwd)"

if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

# 共享编译缓存：尊重调用方已导出的 CARGO_TARGET_DIR（守则要求并行时指向主仓
# target），未导出时回落到本仓 target。
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo_root/target}"

# ---- 统一构建号 ------------------------------------------------------------
if [ -n "${PVSTUDIO_BUILD_ID:-}" ]; then
  build_id="$PVSTUDIO_BUILD_ID"
elif [ -n "${GITHUB_RUN_NUMBER:-}" ]; then
  build_id="$GITHUB_RUN_NUMBER"
else
  build_id="$(next_local_build_id)" || die "无法递增本地构建号"
fi
is_valid_build_id "$build_id" || die "构建号必须是正整数（PVSTUDIO_BUILD_ID=${build_id}）"
export PVSTUDIO_BUILD_ID="$build_id"

# ---- 版本读取（Cargo.toml [workspace.package].version，不硬编码）-----------
version="$(awk '
  /^\[workspace\.package\]/ { in_sec = 1; next }
  /^\[/                     { in_sec = 0 }
  in_sec && /^version[[:space:]]*=/ {
    sub(/^version[[:space:]]*=[[:space:]]*"/, "")
    sub(/".*$/, "")
    print
    exit
  }
' "$repo_root/Cargo.toml")"
[ -n "$version" ] || die "无法从 Cargo.toml [workspace.package] 读取 version"

[ -n "$app_name" ] || app_name="PVStudio-v${version}.app"

# ---- 生产安装位红线 --------------------------------------------------------
# app_name 消毒：只允许字母/数字/点/下划线/连字符，禁止路径分隔符与「..」
# 片段，必须以 .app 结尾且以字母或数字开头——杜绝「--name ../PVStudio.app」
# 这类经中间目录解析穿越进生产安装位的写法。
case "$app_name" in
  *.app) ;;
  "") die "拒绝：--name 不能为空" ;;
  *) die "拒绝：--name 必须以 .app 结尾（当前：${app_name}）" ;;
esac
case "$app_name" in
  *..*) die "拒绝：--name 不得包含「..」片段（当前：${app_name}）" ;;
esac
case "$app_name" in
  */*) die "拒绝：--name 不得包含路径分隔符（当前：${app_name}）" ;;
esac
case "$app_name" in
  [A-Za-z0-9]*) ;;
  *) die "拒绝：--name 须以字母或数字开头（当前：${app_name}）" ;;
esac

case "$out_dir" in
  /Applications|/Applications/*)
    die "拒绝：--out 指向 /Applications 子树（生产安装位红线，试用包一律旁装）"
    ;;
esac

mkdir -p "$out_dir"
resolved_out="$(cd "$out_dir" && pwd -P)"
if [ "$resolved_out" = "/Applications" ]; then
  die "拒绝：--out 指向 /Applications（生产安装位红线，试用包一律旁装）"
fi
case "$resolved_out" in
  /Applications/*) die "拒绝：--out 落在 /Applications 子树（生产安装位红线，试用包一律旁装）" ;;
esac
app_dir="$out_dir/$app_name"

# ---- 构建 ------------------------------------------------------------------
if [ "$skip_build" = true ]; then
  log "跳过构建，复用已有 release 产物（${CARGO_TARGET_DIR}/release/${APP_EXECUTABLE}）"
else
  log "cargo build --locked --release -p ${APP_EXECUTABLE}（CARGO_TARGET_DIR=${CARGO_TARGET_DIR}）"
  if command -v caffeinate >/dev/null 2>&1; then
    caffeinate -i cargo build --locked --release -p "$APP_EXECUTABLE"
  else
    cargo build --locked --release -p "$APP_EXECUTABLE"
  fi
fi

bin="${CARGO_TARGET_DIR}/release/${APP_EXECUTABLE}"
if [ ! -x "$bin" ]; then
  die "未找到 release 产物 ${bin}（先构建或检查 CARGO_TARGET_DIR）"
fi

# ---- 组装 .app -------------------------------------------------------------
log "组装 ${app_dir}"
# 重建前三重校验：① 符号链接与非目录一律拒绝；② 已存在目录必须解析回安装
# 目录之内且不得落在 /Applications 子树；③ 整目录删除前必须具备 bundle 特征
# （Contents/Info.plist），防止把用户普通目录当重建目标整删。
if [ -L "$app_dir" ]; then
  die "拒绝：${app_dir} 是符号链接，疑似指向安装位"
fi
if [ -e "$app_dir" ]; then
  if [ ! -d "$app_dir" ]; then
    die "拒绝：${app_dir} 已存在且不是目录"
  fi
  real_target="$(cd "$app_dir" && pwd -P)"
  case "$real_target" in
    "$resolved_out"|"$resolved_out"/*) ;;
    *) die "拒绝：已存在目录解析后越出安装目录（${real_target}）" ;;
  esac
  case "$real_target" in
    /Applications|/Applications/*) die "拒绝：目标解析后落在 /Applications 子树（生产安装位红线）" ;;
  esac
  if [ ! -f "$app_dir/Contents/Info.plist" ]; then
    die "拒绝：${app_dir} 已存在但缺少 Contents/Info.plist（不像本脚本产出的 bundle），不执行整目录删除"
  fi
  rm -rf "$app_dir"
fi
mkdir -p "$app_dir/Contents/MacOS"
final_dir="$(cd "$app_dir" && pwd -P)"
case "$final_dir" in
  "$resolved_out"|"$resolved_out"/*) ;;
  *) die "拒绝：产物目录解析后越出安装目录（${final_dir}）" ;;
esac
case "$final_dir" in
  /Applications|/Applications/*) die "拒绝：产物目录解析后落在 /Applications 子树（生产安装位红线）" ;;
esac
cp "$bin" "$app_dir/Contents/MacOS/$APP_EXECUTABLE"
chmod 755 "$app_dir/Contents/MacOS/$APP_EXECUTABLE"

cp "$script_dir/Info.plist" "$app_dir/Contents/Info.plist"
log "PlistBuddy 写入版本 ${version} 与构建号 ${build_id}（CFBundleShortVersionString / CFBundleVersion）"
"$PLISTBUDDY" -c "Set :CFBundleShortVersionString $version" "$app_dir/Contents/Info.plist"
"$PLISTBUDDY" -c "Set :CFBundleVersion $build_id" "$app_dir/Contents/Info.plist"

# ---- 签名（正式证书占位 + ad-hoc 兜底）--------------------------------------
if [ -n "${PVSTUDIO_SIGN_IDENTITY:-}" ]; then
  log "codesign 正式签名（identity=${PVSTUDIO_SIGN_IDENTITY}）"
  if [ -n "${PVSTUDIO_ENTITLEMENTS:-}" ]; then
    codesign --force --deep --options runtime \
      --entitlements "$PVSTUDIO_ENTITLEMENTS" \
      -s "$PVSTUDIO_SIGN_IDENTITY" "$app_dir"
  else
    codesign --force --deep --options runtime \
      -s "$PVSTUDIO_SIGN_IDENTITY" "$app_dir"
  fi
else
  log "未设 PVSTUDIO_SIGN_IDENTITY，执行 codesign ad-hoc 深签名（-s -）"
  codesign --force --deep -s - "$app_dir"
fi
log "codesign --verify 回读校验"
codesign --verify --deep "$app_dir"

log "xattr -cr 清理隔离/扩展属性"
xattr -cr "$app_dir" 2>/dev/null || true

echo "✅ 打包完成：${app_dir}（版本 ${version}，构建号 ${build_id}）"

# ---- 启动冒烟 --------------------------------------------------------------
if [ "$no_smoke" = true ]; then
  log "按 --no-smoke 跳过启动冒烟"
  exit 0
fi

port_in_use() {
  local p="$1"
  (exec 3<>"/dev/tcp/127.0.0.1/${p}") 2>/dev/null
}

smoke_port="${PVSTUDIO_CONTROL_PORT:-$DEFAULT_PORT}"
if port_in_use "$smoke_port"; then
  if [ -n "${PVSTUDIO_CONTROL_PORT:-}" ]; then
    die "冒烟失败：显式指定的 PVSTUDIO_CONTROL_PORT=$smoke_port 已被占用"
  fi
  smoke_port=""
  candidate=$((DEFAULT_PORT + 11))   # 27899 起
  while [ "$candidate" -le $((DEFAULT_PORT + 31)) ]; do
    if ! port_in_use "$candidate"; then
      smoke_port="$candidate"
      break
    fi
    candidate=$((candidate + 1))
  done
  [ -n "$smoke_port" ] || die "冒烟失败：默认端口 $DEFAULT_PORT 被占用且 27899~27919 无空闲端口"
  echo "ℹ️  默认端口 ${DEFAULT_PORT} 被占用，冒烟自动改用 ${smoke_port}（可用 PVSTUDIO_CONTROL_PORT 显式指定）"
fi

smoke_log="$(mktemp -t pvstudio-smoke.XXXXXX)"
log "后台启动 .app（PVSTUDIO_CONTROL_PORT=${smoke_port}，日志 ${smoke_log}）"
PVSTUDIO_CONTROL_PORT="$smoke_port" "$app_dir/Contents/MacOS/$APP_EXECUTABLE" >"$smoke_log" 2>&1 &
app_pid=$!

smoke_ok=false
# 10 秒内轮询 /health（50 次 × 0.2s；GUI 冷启动偶发超 2 秒，放宽窗口）
i=0
while [ "$i" -lt 50 ]; do
  if curl -s --noproxy '*' --max-time 1 "http://127.0.0.1:$smoke_port/health" | grep -q '{'; then
    smoke_ok=true
    break
  fi
  i=$((i + 1))
  sleep 0.2
done

kill "$app_pid" 2>/dev/null || true
wait "$app_pid" 2>/dev/null || true

if [ "$smoke_ok" = true ]; then
  rm -f "$smoke_log"
  echo "✅ 冒烟通过：/health 在 10 秒窗口内返回 JSON（http://127.0.0.1:$smoke_port/health，进程已退出）"
  exit 0
else
  echo "❌ 冒烟失败：10 秒窗口内 /health 无 JSON 应答，日志尾部：" >&2
  tail -20 "$smoke_log" >&2 || true
  rm -f "$smoke_log"
  exit 1
fi
