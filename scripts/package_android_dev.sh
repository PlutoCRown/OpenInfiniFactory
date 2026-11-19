#!/usr/bin/env bash
# 保留 Android 开发包快捷入口，与主打包脚本使用相同的参数和默认快速模式。
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

exec "$ROOT_DIR/scripts/package_android.sh" "$@"
