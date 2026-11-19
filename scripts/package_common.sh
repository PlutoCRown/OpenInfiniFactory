#!/usr/bin/env bash
# 各平台 Bash 打包脚本共用的模式、目标与产物路径配置。

# 解析统一打包参数，默认选择快速构建并拒绝冲突或未知参数。
configure_package() {
  BUILD_MODE=fast
  BUILD_PROFILE=package-fast
  local selected_mode=""
  local requested_mode=""
  for arg in "$@"; do
    case "$arg" in
      --fast) requested_mode=fast ;;
      --optimized) requested_mode=optimized ;;
      -h|--help)
        echo "Usage: $0 [--fast | --optimized]"
        echo "Default: --fast (incremental, opt-level=1, LTO off)"
        echo "--optimized: release (opt-level=3, fat LTO, codegen-units=1)"
        exit 0
        ;;
      *) echo "error: unknown argument: $arg" >&2; exit 2 ;;
    esac
    if [[ -n "$selected_mode" && "$selected_mode" != "$requested_mode" ]]; then
      echo "error: --fast and --optimized cannot be combined" >&2
      exit 2
    fi
    selected_mode="$requested_mode"
    BUILD_MODE="$requested_mode"
  done
  if [[ "$BUILD_MODE" == optimized ]]; then
    BUILD_PROFILE=release
  fi
  CARGO_BIN="${CARGO:-cargo}"
  TARGET="${TARGET:-${CARGO_BUILD_TARGET:-}}"
  TARGET_ROOT="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"
  if [[ "$TARGET_ROOT" != /* ]]; then
    TARGET_ROOT="$ROOT_DIR/$TARGET_ROOT"
  fi
  if [[ -n "$TARGET" ]]; then
    BUILD_DIR="$TARGET_ROOT/$TARGET/$BUILD_PROFILE"
  else
    BUILD_DIR="$TARGET_ROOT/$BUILD_PROFILE"
  fi
  echo "build mode: $BUILD_MODE (Cargo profile: $BUILD_PROFILE)"
}

# 根据构建模式和可选目标，只编译桌面游戏入口。
build_desktop_game() {
  if [[ -n "$TARGET" ]]; then
    "$CARGO_BIN" build --locked --profile "$BUILD_PROFILE" --target "$TARGET" \
      -p open_infinifactory --bin "$1"
  else
    "$CARGO_BIN" build --locked --profile "$BUILD_PROFILE" \
      -p open_infinifactory --bin "$1"
  fi
}
