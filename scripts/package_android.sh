#!/usr/bin/env bash
# 默认快速打包 Android APK，加 --optimized 使用最优化发布配置。
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=package_common.sh
source "$ROOT_DIR/scripts/package_common.sh"
configure_package "$@"
cd "$ROOT_DIR"
ANDROID_DIR="$ROOT_DIR/mobile/android"
DIST_DIR="$ROOT_DIR/dist/android"
TARGET="${TARGET:-aarch64-linux-android}"
JNI_DIR="$ANDROID_DIR/app/src/main/jniLibs"

if [[ -z "${ANDROID_HOME:-}" ]]; then
  if [[ "$(uname -s)" == Darwin ]]; then
    export ANDROID_HOME="$HOME/Library/Android/sdk"
  else
    export ANDROID_HOME="${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}"
  fi
fi
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/27.0.12077973}"
if [[ -z "${JAVA_HOME:-}" && "$(uname -s)" == Darwin ]]; then
  export JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
fi
if [[ -n "${JAVA_HOME:-}" ]]; then
  export PATH="$JAVA_HOME/bin:$PATH"
fi

# 两档分别使用可调试 APK 和已签名的发布 APK，输出名称不同以便并存。
if [[ "$BUILD_MODE" == optimized ]]; then
  GRADLE_TASK="assembleRelease"
  APK_PATH="release/app-release.apk"
  APK_NAME="${ANDROID_APK_NAME:-OpenInfiniFactory.apk}"
  SKIP_ANDROID_ICONS="${SKIP_ANDROID_ICONS:-0}"
  USE_GRADLE_DAEMON="${USE_GRADLE_DAEMON:-0}"
else
  GRADLE_TASK="assembleDebug"
  APK_PATH="debug/app-debug.apk"
  APK_NAME="${ANDROID_APK_NAME:-OpenInfiniFactory-dev.apk}"
  SKIP_ANDROID_ICONS="${SKIP_ANDROID_ICONS:-1}"
  USE_GRADLE_DAEMON="${USE_GRADLE_DAEMON:-1}"
fi

# 1. 从过滤后的资源生成目录清单，测试方案不进入 APK 或运行时枚举。
PACKAGED_ASSETS="$ANDROID_DIR/app/build/generated/gameAssets"
python3 "$ROOT_DIR/scripts/package_assets.py" copy "$ROOT_DIR/assets" "$PACKAGED_ASSETS"
echo "==> Updating packaged asset directory manifest..."
python3 - "$PACKAGED_ASSETS" "$ROOT_DIR/src/shared/packaged_asset_dirs.txt" <<'PY'
from pathlib import Path
import sys

assets = Path(sys.argv[1])
manifest = Path(sys.argv[2])
directories = sorted(
    path.relative_to(assets).as_posix()
    for path in assets.rglob("*")
    if path.is_dir()
)
content = "\n".join(directories) + "\n"
if not manifest.exists() or manifest.read_text() != content:
    manifest.write_text(content)
    print(f"updated {manifest}")
else:
    print(f"unchanged {manifest}")
PY

# 2. 正式包刷新启动器图标；开发包可复用现有图标
if [ "${SKIP_ANDROID_ICONS:-0}" != "1" ]; then
  echo "==> Generating Android launcher icons..."
  "$ROOT_DIR/scripts/generate_app_icons.sh"
fi

# 3. 用 cargo-ndk 编译 .so 到 jniLibs
echo "==> Building .so with cargo-ndk..."
"$CARGO_BIN" ndk -t "$TARGET" -P 26 -o "$JNI_DIR" build --locked \
  --profile "$BUILD_PROFILE" -p open_infinifactory --lib --no-default-features

# 4. 用 Gradle 打包 APK
echo "==> Building APK with Gradle..."
cd "$ANDROID_DIR"
if [ "${USE_GRADLE_DAEMON:-0}" = "1" ]; then
  ./gradlew "$GRADLE_TASK"
else
  ./gradlew "$GRADLE_TASK" --no-daemon
fi

# 5. 收集产物
mkdir -p "$DIST_DIR"
cp "$ANDROID_DIR/app/build/outputs/apk/$APK_PATH" "$DIST_DIR/$APK_NAME"

echo "$DIST_DIR/$APK_NAME"
