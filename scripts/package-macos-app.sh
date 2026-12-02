#!/usr/bin/env bash
# PVStudio macOS 打包脚本：release 构建 → .app 组装 → Info.plist 版本写入 →
# ad-hoc 深签名 → 隔离属性清理 → 启动 /health 冒烟。
#
# 用法：
#   ./scripts/package-macos-app.sh [--out <安装目录>] [--name <.app 名>] [--skip-build] [--no-smoke]
#     --out        安装目录，默认 ~/Applications
#     --name       产物名，默认 PVStudio-v<版本>.app（版本取自 Cargo.toml [workspace.package]）
#     --skip-build 复用已有 release 产物（$CARGO_TARGET_DIR/release/pv-desktop），不重新构建
#     --no-smoke   跳过启动冒烟
#
# 红线（务必保持）：本脚本绝不写入、替换或移动 /Applications/PVStudio.app——那是现用生产安装位。
# 试用包一律旁装：默认输出 ~/Applications，--out 指向 /Applications 或产物路径解析为
# /Applications/PVStudio.app 时立即拒绝执行。
#
# 并行开发时按仓库守则先在调用 shell export 共享缓存（脚本尊重已导出的值，未导出时回落到本仓 target）：
#   export CARGO_TARGET_DIR=<主仓>/target CARGO_INCREMENTAL=0
#
# 冒烟端口：默认 127.0.0.1:27888；该端口已被占用时自动从 27899 起挑空闲端口，
# 也可用环境变量 PVSTUDIO_CONTROL_PORT 显式指定（显式指定但被占用则直接报错）。
set -euo pipefail

APP_EXECUTABLE="pv-desktop"
DEFAULT_PORT=27888
PLISTBUDDY="/usr/libexec/PlistBuddy"

usage() {
  sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
}

log()  { printf '==> %s\n' "$*"; }
die()  { printf '❌ %s\n' "$*" >&2; exit 1; }

# ---- 参数解析 -------------------------------------------------------------
out_dir="$HOME/Applications"
app_name=""
skip_build=false
no_smoke=false

while [ $# -gt 0 ]; do
  case "$1" in
    --out)      [ $# -ge 2 ] || die "--out 需要参数"; out_dir="$2"; shift ;;
    --name)     [ $# -ge 2 ] || die "--name 需要参数"; app_name="$2"; shift ;;
    --skip-build) skip_build=true ;;
    --no-smoke) no_smoke=true ;;
    -h|--help)  usage; exit 0 ;;
    *)          die "未知参数 $1（--help 查看用法）" ;;
  esac
  shift
done

# ---- 仓库定位与工具链 ------------------------------------------------------
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_dir/.." && pwd)"

if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

# 共享编译缓存：尊重调用方已导出的 CARGO_TARGET_DIR（守则要求并行时指向主仓 target），
# 未导出时回落到本仓 target，避免在工位里再长出一套产物。
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo_root/target}"

# ---- 版本读取（Cargo.toml [workspace.package].version）----------------------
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
mkdir -p "$out_dir"
resolved_out="$(cd "$out_dir" && pwd -P)"
if [ "$resolved_out" = "/Applications" ]; then
  die "拒绝：--out 指向 /Applications（生产安装位红线，试用包一律旁装）"
fi
app_dir="$out_dir/$app_name"
if [ -L "$app_dir" ]; then
  die "拒绝：$app_dir 是符号链接，疑似指向安装位"
fi
if [ -e "$app_dir" ] && [ "$(cd "$app_dir" && pwd -P)" = "/Applications/PVStudio.app" ]; then
  die "拒绝：产物路径解析为 /Applications/PVStudio.app（生产安装位红线）"
fi

# ---- 构建 ------------------------------------------------------------------
if [ "$skip_build" = true ]; then
  log "跳过构建，复用已有 release 产物（${CARGO_TARGET_DIR}/release/${APP_EXECUTABLE}）"
else
  log "cargo build --release -p ${APP_EXECUTABLE}（CARGO_TARGET_DIR=${CARGO_TARGET_DIR}）"
  if command -v caffeinate >/dev/null 2>&1; then
    caffeinate -i cargo build --release -p "$APP_EXECUTABLE"
  else
    cargo build --release -p "$APP_EXECUTABLE"
  fi
fi

bin="${CARGO_TARGET_DIR}/release/${APP_EXECUTABLE}"
if [ ! -x "$bin" ]; then
  die "未找到 release 产物 ${bin}（先用 --skip-build=false 构建或检查 CARGO_TARGET_DIR）"
fi

# ---- 组装 .app -------------------------------------------------------------
log "组装 ${app_dir}"
rm -rf "$app_dir"
mkdir -p "$app_dir/Contents/MacOS"
cp "$bin" "$app_dir/Contents/MacOS/$APP_EXECUTABLE"
chmod 755 "$app_dir/Contents/MacOS/$APP_EXECUTABLE"

cat > "$app_dir/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key>
	<string>PVStudio</string>
	<key>CFBundleDisplayName</key>
	<string>PVStudio</string>
	<key>CFBundleIdentifier</key>
	<string>com.pvstudio.desktop</string>
	<key>CFBundleExecutable</key>
	<string>$APP_EXECUTABLE</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>0.0.0</string>
	<key>CFBundleVersion</key>
	<string>0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
</dict>
</plist>
PLIST

log "PlistBuddy 写入版本 ${version}（CFBundleShortVersionString / CFBundleVersion）"
"$PLISTBUDDY" -c "Set :CFBundleShortVersionString $version" "$app_dir/Contents/Info.plist"
"$PLISTBUDDY" -c "Set :CFBundleVersion $version" "$app_dir/Contents/Info.plist"

# ---- ad-hoc 深签名与隔离属性清理 --------------------------------------------
log "codesign --force --deep -s -（ad-hoc 深签名）"
codesign --force --deep -s - "$app_dir"
log "codesign --verify 回读校验"
codesign --verify --deep "$app_dir"

log "xattr -cr 清理隔离/扩展属性"
xattr -cr "$app_dir" 2>/dev/null || true

echo "✅ 打包完成：${app_dir}（版本 ${version}）"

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
# 2 秒内轮询 /health（10 次 × 0.2s）
i=0
while [ "$i" -lt 10 ]; do
  if curl -s --max-time 1 "http://127.0.0.1:$smoke_port/health" | grep -q '{'; then
    smoke_ok=true
    break
  fi
  i=$((i + 1))
  sleep 0.2
done

kill "$app_pid" 2>/dev/null || true
wait "$app_pid" 2>/dev/null || true

if [ "$smoke_ok" = true ]; then
  echo "✅ 冒烟通过：/health 在 2 秒内返回 JSON（http://127.0.0.1:$smoke_port/health，进程已退出）"
  exit 0
else
  echo "❌ 冒烟失败：2 秒内 /health 无 JSON 应答，日志尾部：" >&2
  tail -20 "$smoke_log" >&2 || true
  rm -f "$smoke_log"
  exit 1
fi
