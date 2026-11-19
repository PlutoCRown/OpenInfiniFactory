#!/usr/bin/env python3
"""复跑关卡参考解法，并用删掉教学设备的反例确认每关确实需要新知识。"""

import argparse
import json
from pathlib import Path
import sys
import tempfile

from generate import REPO, conveyor_level, detector_level, encode_blocks, roller_level, welder_level

# 使用项目同一套无头 E2E 客户端，验证不会触碰普通存档或启动图形界面。
sys.path.insert(0, str(REPO / "e2e"))
from run import read_case, run_suite


def validate_resources(level, source):
    """确认发行谜题与参考工厂来自同一份场景，避免只验证过期参考存档。"""
    puzzle = REPO / "assets/levels" / level["id"]
    reference = source / ("reference-" + level["id"])
    meta = json.loads((puzzle / "meta.json").read_text(encoding="utf-8"))
    if meta["kind"] != "puzzle":
        raise ValueError(f"{level['id']}: player resource must be a Puzzle")
    if meta["factory_block_filter"] != {"mode": "whitelist", "kinds": level["allowed"]}:
        raise ValueError(f"{level['id']}: regenerate the stale factory block whitelist")
    if (puzzle / "blocks.bin").read_bytes() != encode_blocks(level["puzzle"], puzzle=True):
        raise ValueError(f"{level['id']}: shipped Puzzle differs from the tested scene")
    if (reference / "blocks.bin").read_bytes() != encode_blocks(level["puzzle"] + level["solution"]):
        raise ValueError(f"{level['id']}: regenerate the stale reference factory")
    for field in ("objective", "objective_en", "hints", "hints_en"):
        if meta["level"][field] != level[field]:
            raise ValueError(f"{level['id']}: regenerate stale tutorial text: {field}")


def main():
    """先检查参考存档，再在临时集合运行正例和缺设备反例。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=REPO / "target/debug/oif-debug-http")
    parser.add_argument("--validate-only", action="store_true", help="只检查资源与断言格式，不启动已有二进制")
    args = parser.parse_args()
    source = REPO / "tools/levels/reference_saves"
    levels = (conveyor_level(), welder_level(), detector_level(), roller_level())
    for level in levels:
        validate_resources(level, source)
    cases = [("reference-" + level["id"], read_case(source / ("reference-" + level["id"]))) for level in levels]
    if args.validate_only:
        print(f"Validated {len(cases)} tutorial reference saves")
        return 0
    binary = args.binary.resolve()
    if not binary.is_file():
        parser.error(f"existing debug binary not found: {binary}")
    with tempfile.TemporaryDirectory(prefix="oif-levels-") as temporary:
        root = Path(temporary)
        for level in levels:
            reference_id = "reference-" + level["id"]
            directory = root / reference_id
            directory.mkdir()
            for filename in ("meta.json", "blocks.bin", "test.json"):
                (directory / filename).write_bytes((source / reference_id / filename).read_bytes())
        for level, omitted in ((levels[0], "Conveyor"), (levels[1], "Welder"),
                               (levels[2], "Detector"), (levels[2], "Wire"), (levels[3], "Roller")):
            case_id = level["id"] + "-without-" + omitted.lower()
            directory = root / case_id
            directory.mkdir()
            meta = {"version": 1, "kind": "free", "name": case_id}
            (directory / "meta.json").write_text(json.dumps(meta), encoding="utf-8")
            items = level["puzzle"] + [item for item in level["solution"] if item["kind"] != omitted]
            (directory / "blocks.bin").write_bytes(encode_blocks(items))
            case = {"version": 1, "name": case_id, "description": f"缺少 {omitted} 必须无法交货。",
                    "checkpoints": [{"turn": level["repeat_accept_turn"], "queries": [
                        {"endpoint": "/acceptors", "path": "acceptors.0.count", "equals": 0}]}]}
            cases.append((case_id, case))
        print(f"Using existing binary: {binary}; this does not compile current Rust sources.", flush=True)
        return run_suite(binary, root, cases, 15)


if __name__ == "__main__":
    sys.exit(main())
