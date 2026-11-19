#!/usr/bin/env bash
# 默认快速打包 macOS 应用，加 --optimized 使用最优化发布配置。
set -euo pipefail

APP_NAME="OpenInfiniFactory"
BIN_NAME="oif"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=package_common.sh
source "$ROOT_DIR/scripts/package_common.sh"
configure_package "$@"
DIST_DIR="$ROOT_DIR/dist"
APP_DIR="$DIST_DIR/$APP_NAME.app"
CONTENTS_DIR="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RESOURCES_DIR="$CONTENTS_DIR/Resources"

cd "$ROOT_DIR"
build_desktop_game "$BIN_NAME"

rm -rf "$APP_DIR"
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"

BIN_PATH="$BUILD_DIR/$BIN_NAME"
cp "$BIN_PATH" "$MACOS_DIR/$APP_NAME"
python3 "$ROOT_DIR/scripts/package_assets.py" copy "$ROOT_DIR/assets" "$RESOURCES_DIR/assets"

# 应用图标（Finder / Dock）
echo "==> Generating AppIcon.icns..."
"$ROOT_DIR/scripts/generate_app_icons.sh" --icns "$RESOURCES_DIR/AppIcon.icns"

# Cargo 已去除调试信息；最优化包再去除系统可剥离的符号。
if [[ "$BUILD_MODE" == optimized ]]; then
  strip "$MACOS_DIR/$APP_NAME" 2>/dev/null || true
fi
echo "binary: $(du -h "$MACOS_DIR/$APP_NAME" | awk '{print $1}') ($BUILD_MODE, profile=$BUILD_PROFILE)"

cat > "$CONTENTS_DIR/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>$APP_NAME</string>
  <key>CFBundleExecutable</key>
  <string>$APP_NAME</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>dev.openinfinifactory.prototype</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>$APP_NAME</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>0.1.0</string>
  <key>CFBundleVersion</key>
  <string>0.1.0</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST

echo "$APP_DIR"
