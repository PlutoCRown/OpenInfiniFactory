#!/usr/bin/env bash
# 直接打开橱窗存档集合，保存后由首页运行时读取，无需复制或发布。
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ACTION="${1:-}"
SCENE_ID="${2:-}"

usage() {
  echo "Usage:"
  echo "  scripts/showcase_author.sh edit <transport|conversion|welding|pusher|lifter>"
  echo "  scripts/showcase_author.sh list"
}

if [[ "$ACTION" == "list" ]]; then
  cd "$ROOT_DIR"
  exec cargo run -- --debug-http --saves-dir="$ROOT_DIR/assets/showcases"
fi

if [[ "$ACTION" != "edit" ]]; then
  usage
  exit 2
fi

ASSET_DIR="$ROOT_DIR/assets/showcases/$SCENE_ID"
if [[ -z "$SCENE_ID" || ! -f "$ASSET_DIR/meta.json" || ! -f "$ASSET_DIR/blocks.bin" ]]; then
  echo "error: unknown showcase '$SCENE_ID'" >&2
  usage
  exit 2
fi

cd "$ROOT_DIR"
exec cargo run -- --debug-http --saves-dir="$ROOT_DIR/assets/showcases" --load-save="$SCENE_ID"
