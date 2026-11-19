#!/usr/bin/env python3
"""打包公共资源，关卡仅分发标准 Puzzle 本体和附件，不分发作者的 Solution。"""

import argparse
import json
import os
from pathlib import Path
import shutil

# 标准谜题附件采用白名单，测试方案、配置和其他临时文件不会进入发行包。
PUZZLE_FILES = frozenset({"meta.json", "blocks.bin", "skybox.png", "cover.png"})


def puzzle_ids(assets):
    """只选择具有完整标准谜题文件的关卡目录。"""
    levels = assets / "levels"
    result = set()
    if not levels.is_dir():
        return result
    for directory in levels.iterdir():
        if not directory.is_dir() or directory.is_symlink():
            continue
        try:
            meta = json.loads((directory / "meta.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if isinstance(meta, dict) and meta.get("kind") == "puzzle" and (directory / "blocks.bin").is_file():
            result.add(directory.name)
    return result


def allowed_path(relative, puzzles):
    """保留其他游戏资源，关卡目录仅允许谜题本体的四种标准文件。"""
    parts = relative.parts
    if not parts or parts[0] != "levels" or len(parts) == 1:
        return True
    return parts[1] in puzzles and (
        len(parts) == 2 or (len(parts) == 3 and parts[2] in PUZZLE_FILES)
    )


def copy_assets(source, destination):
    """生成经过过滤的独立资源目录，不修改作者资源及测试方案。"""
    source, destination = source.resolve(), destination.resolve()
    if source == destination or source in destination.parents or destination in source.parents:
        raise ValueError("packaged assets must use a separate destination directory")
    if not source.is_dir():
        raise ValueError(f"asset source does not exist: {source}")
    puzzles = puzzle_ids(source)

    def ignored(directory, names):
        """在复制前过滤，避免测试方案进入打包中间目录。"""
        relative = Path(directory).relative_to(source)
        return [name for name in names if not allowed_path(relative / name, puzzles)]

    if destination.exists():
        shutil.rmtree(destination)
    shutil.copytree(source, destination, ignore=ignored)


def prune_levels(assets):
    """在 Web 发布前过滤 Trunk 暂存副本，不触碰源资源。"""
    puzzles = puzzle_ids(assets)
    levels = assets / "levels"
    if not levels.is_dir():
        return
    for directory in levels.iterdir():
        if directory.name not in puzzles:
            if directory.is_dir() and not directory.is_symlink():
                shutil.rmtree(directory)
            else:
                directory.unlink()
            continue
        for path in directory.iterdir():
            if path.name in PUZZLE_FILES and path.is_file():
                continue
            if path.is_dir() and not path.is_symlink():
                shutil.rmtree(path)
            else:
                path.unlink()


def main():
    """为桌面、Android 和 Trunk 提供共用的资源打包入口。"""
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    copy = commands.add_parser("copy")
    copy.add_argument("source", type=Path)
    copy.add_argument("destination", type=Path)
    commands.add_parser("trunk")
    args = parser.parse_args()
    if args.command == "copy":
        copy_assets(args.source, args.destination)
    else:
        staging = Path(os.environ["TRUNK_STAGING_DIR"]).resolve()
        assets = staging / "assets"
        if assets == Path(__file__).resolve().parents[1] / "assets":
            raise ValueError("Trunk must filter staged assets, not source assets")
        if not assets.is_dir():
            raise ValueError(f"Trunk staged assets not found: {assets}")
        prune_levels(assets)


if __name__ == "__main__":
    main()
