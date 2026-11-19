#!/usr/bin/env bash
# 默认快速打包 Linux 程序，加 --optimized 使用最优化发布配置。
set -euo pipefail

APP_NAME="OpenInfiniFactory"
BIN_NAME="oif"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=package_common.sh
source "$ROOT_DIR/scripts/package_common.sh"
configure_package "$@"
DIST_DIR="$ROOT_DIR/dist/open-infinifactory-linux"

cd "$ROOT_DIR"
build_desktop_game "$BIN_NAME"

rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR"

cp "$BUILD_DIR/$BIN_NAME" "$DIST_DIR/$BIN_NAME"
python3 "$ROOT_DIR/scripts/package_assets.py" copy "$ROOT_DIR/assets" "$DIST_DIR/assets"

cat > "$DIST_DIR/$APP_NAME.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=$APP_NAME
Exec=$BIN_NAME
Terminal=false
Categories=Game;
DESKTOP

echo "$DIST_DIR"
