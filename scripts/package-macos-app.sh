#!/usr/bin/env bash
# 兼容旧调用路径，打包实现唯一真源位于 packaging/macos/package-macos-app.sh。
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$script_dir/../packaging/macos/package-macos-app.sh" "$@"
