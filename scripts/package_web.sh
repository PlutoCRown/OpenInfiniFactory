#!/usr/bin/env bash
# 默认快速打包 Web，加 --optimized 启用完整 Rust 与 Wasm 优化。
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist/web"
FEATURES="${FEATURES:-webgpu}"
# shellcheck source=package_common.sh
source "$ROOT_DIR/scripts/package_common.sh"
configure_package "$@"

# trunk 常装在 ~/.cargo/bin，当前 shell PATH 可能没有
resolve_trunk() {
  if [[ -n "${TRUNK:-}" ]]; then
    echo "$TRUNK"
    return
  fi
  if command -v trunk >/dev/null 2>&1; then
    command -v trunk
    return
  fi
  if [[ -x "${HOME}/.cargo/bin/trunk" ]]; then
    echo "${HOME}/.cargo/bin/trunk"
    return
  fi
  echo "error: trunk not found (install: cargo install trunk; or set TRUNK=/path/to/trunk)" >&2
  exit 1
}

TRUNK_BIN="$(resolve_trunk)"

cd "$ROOT_DIR"

# trunk 0.21 把 NO_COLOR=1 解析成非法 --no-color 1；改成 true 或清掉
if [[ "${NO_COLOR:-}" == "1" ]]; then
  export NO_COLOR=true
fi

# 确保 wasm 目标已安装
if ! rustup target list --installed 2>/dev/null | grep -qx 'wasm32-unknown-unknown'; then
  rustup target add wasm32-unknown-unknown
fi

echo "trunk: $("$TRUNK_BIN" --version)"
echo "features: $FEATURES"
echo "dist: $DIST_DIR"

# 显式选择 Cargo profile 和 Trunk release，避免环境变量意外启用耗时后处理。
TRUNK_RELEASE=false
if [[ "$BUILD_MODE" == optimized ]]; then
  TRUNK_RELEASE=true
  echo "wasm-opt: -O4"
else
  echo "wasm-opt: disabled (fast build)"
fi
"$TRUNK_BIN" build --release="$TRUNK_RELEASE" --cargo-profile "$BUILD_PROFILE" \
  --locked --no-default-features --features "$FEATURES" --dist "$DIST_DIR"

echo "---"
du -sh "$DIST_DIR"/* 2>/dev/null | sort -hr | head -20
echo "web package: $DIST_DIR"
echo "preview: python3 -m http.server 8080 --directory $DIST_DIR"
