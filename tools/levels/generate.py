#!/usr/bin/env python3
"""生成循序渐进的标准 Puzzle 关卡及仅供开发者验收的 Free 参考解法。"""

import json
from pathlib import Path
import re
import struct
import sys

# 复用标准存档作者工具的种类表和方块声明，避免另维护一套方块编号。
REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "e2e"))
from author import FACINGS, KIND_IDS, SCENE_IDS, SYSTEM_KINDS, block, encode_string

# 统一出生在工位南侧上空，向下看清生成器、工作台和验收器。
SPAWN = {"x": 4.5, "y": 8.5, "z": 12.5, "yaw": 0.25, "pitch": -0.5, "flying": True}


def encode_settings(item):
    """按游戏现有协议编码生成器、验收器和滚刷机设置。"""
    settings = item["settings"]
    if item["kind"] == "Generator":
        period, offset = settings["period"], settings["offset"]
        assert 0 <= offset < period
        return (struct.pack("<BQQ", 0, period, offset)
                + encode_string(settings.get("material", "material_1"))
                + bytes([FACINGS[settings.get("facing", "North")]]))
    if item["kind"] == "Goal":
        result = bytearray(encode_string(settings.get("material", "material_1")))
        result.append(FACINGS[settings.get("facing", "North")])
        for field in ("stamps", "paints"):
            values = settings.get(field, [])
            assert len(values) <= 4
            for value in [*values, *([None] * (4 - len(values)))]:
                result.append(int(value is not None))
                if value is not None:
                    result.extend(encode_string(value))
        return result
    if item["kind"] == "Roller":
        return encode_string(settings["paint"])
    raise ValueError(f"unsupported settings for {item['kind']}")


def encode_section(items, scene=False):
    """写入一个标准存档分层，所有方块都显式保存朝向。"""
    result = bytearray(struct.pack("<I", len(items)))
    for item in items:
        result.extend(struct.pack("<iii", *item["position"]))
        result.extend(encode_string(item["kind"]) if scene else bytes([KIND_IDS[item["kind"]]]))
        settings = item.get("settings")
        result.extend(bytes([1 | (2 if settings is not None else 0), FACINGS[item["facing"]]]))
        if settings is not None:
            result.extend(encode_settings(item))
    return result


def encode_blocks(items, puzzle=False):
    """区分场景、系统和工厂段，并拒绝谜题中夹带玩家工厂或重复坐标。"""
    scene, system, factory = [], [], []
    occupied = set()
    for item in items:
        kind = item["kind"]
        system_kind = re.sub(r"(?<!^)(?=[A-Z])", "_", kind).lower() in SYSTEM_KINDS
        key = ("system" if system_kind else "main", *item["position"])
        assert key not in occupied, f"duplicate block at {key}"
        occupied.add(key)
        if kind in SCENE_IDS:
            scene.append(item)
        elif system_kind:
            system.append(item)
        else:
            assert not puzzle, f"Puzzle cannot store factory block {kind}"
            factory.append(item)
    return (b"OIF\x00\x01\x00" + encode_section(scene, True)
            + encode_section(system) + encode_section(factory) + struct.pack("<I", 0))


def terrain(theme, x0=-5, x1=7, z0=-4, z1=10):
    """铺设有色工作区、草地边缘与外围小景观，保持工作高度完全开放。"""
    blocks = []
    for x in range(x0, x1 + 1):
        for z in range(z0, z1 + 1):
            interior = -2 <= x <= 3 and -1 <= z <= 7
            blocks.append(block("quartz" if interior else "grass", x, 0, z))
    # 背景柱只在工位边缘，既提供视觉主题也不会挡住材料。
    for x, z, height in ((-4, -3, 2), (6, -3, 3), (6, 8, 2)):
        for y in range(1, height + 1):
            blocks.append(block(theme, x, y, z))
    return blocks


def generator(x, z, period=12, offset=1):
    """在材料运输高度放置周期生成器，周期留足空档供玩家单步观察。"""
    return block("Generator", x, 2, z, settings={"period": period, "offset": offset})


def goal(x, z, paints=None):
    """在材料运输高度声明一个验收格，可要求指定颜色的漆面。"""
    return block("Goal", x, 2, z, settings={"paints": paints or []})


def belts(x, start, end):
    """生成朝南的参考传送带，末端停在验收器前一格。"""
    return [block("Conveyor", x, 1, z, "South") for z in range(start, end + 1)]


def conveyor_level():
    """第一关以直线工位教授传送带的高度、朝向和逐回合运输。"""
    return {
        "id": "campaign-01-conveyor", "name": "01 · 第一条运输线", "order": 1,
        "objective": "用传送带把生成器产出的方块送到南侧绿色验收器。",
        "objective_en": "Carry the generated block to the green goal in the south using conveyors.",
        "hints": ["传送带放在材料正下方：材料高度为 2，传送带高度为 1。", "让箭头朝向验收器，连接生成器下方到验收器前的六格。", "运行模拟或逐回合前进，绿色验收计数增加即说明运输成功。"],
        "hints_en": ["Place conveyors one cell below the material (material y=2, conveyor y=1).", "Point the arrows south and connect the six cells from under the generator to the goal.", "Start or step the simulation; an increasing green goal count means the delivery works."],
        "scene": "草地上的石英运输练习台", "scene_en": "A quartz training pad in a grassy clearing",
        "allowed": ["Conveyor"],
        "puzzle": terrain("stone") + [generator(0, 0), goal(0, 6), block("stone", 0, 1, 6)],
        "solution": belts(0, 0, 5), "first_accept_turn": 6, "repeat_accept_turn": 18,
        "extra_checks": [],
    }


def welder_level():
    """第二关用错开位置但同步到站的双路材料，要求焊成两格成品后验收。"""
    return {
        "id": "campaign-02-welder", "name": "02 · 两块成为一体", "order": 2,
        "objective": "把两路独立材料焊成横向两格成品，再同时送进并排的两个验收格。",
        "objective_en": "Weld the two independent inputs into a two-block product and deliver it to the paired goal.",
        "hints": ["两路生成器的节拍已调好，铺好朝南的双车道后，材料会并排到达工作站。", "两格材料都必须处在焊点上：在工位两侧各放一台焊接器，工作面相向。", "只有相邻还不够；两个验收格要求同一个焊接结构。"],
        "hints_en": ["The inputs are timed to arrive side by side when carried south on two lanes.", "Each input needs its own weld point: place a welder on each side of the station, facing inward.", "Adjacent loose blocks will not pass; both goal cells require one welded structure."],
        "scene": "双车道石英装配台，两侧预留焊接器石座", "scene_en": "A two-lane assembly pad with stone welder pedestals",
        "allowed": ["Conveyor", "Welder"],
        "puzzle": terrain("quartz") + [generator(0, 0, offset=2), generator(1, -1), goal(0, 6), goal(1, 6),
            block("stone", -1, 1, 2), block("stone", 2, 1, 2), block("stone", 0, 1, 6), block("stone", 1, 1, 6)],
        "solution": belts(0, 0, 5) + belts(1, -1, 5)
            + [block("Welder", -1, 2, 2, "East"), block("Welder", 2, 2, 2, "West")],
        "first_accept_turn": 7, "repeat_accept_turn": 19,
        "extra_checks": [{"turn": 3, "blocks": [
            {"position": [x, 2, 2], "expect": {"kind_detail": {"type": "material"}, "structure": {"size": 2}}}
            for x in (0, 1)]}],
    }


def detector_level():
    """第三关用不可拆的实体台面阻止下铺传送带，让检测信号驱动活塞出料。"""
    worktop = [block("stone", x, 1, z) for x in range(-2, 3) for z in range(-1, 2)]
    return {
        "id": "campaign-03-detector", "name": "03 · 看见才推动", "order": 3,
        "objective": "检测生成格里的材料，用电线给活塞供电，把它向东推入相邻验收格。",
        "objective_en": "Detect material in the input cell and wire the signal to a pusher that delivers it east into the goal.",
        "hints": ["石台占住了材料下方，不能在生成格下铺传送带。活塞应放在生成格西侧、朝东。", "把方块传感器放在生成格南侧、朝北，让它看见材料；用一格电线连接传感器与活塞的侧面。", "有材料时信号变亮、活塞伸出；验收后断电，活塞收回，等待下一块。"],
        "hints_en": ["The solid worktop prevents a conveyor below the input. Place an east-facing pusher west of the generator.", "Place a north-facing detector south of the input, then join it to the pusher's side with one wire.", "Material turns the signal on and extends the pusher. After acceptance, the signal drops and the pusher retracts."],
        "scene": "抬高的实体石台与玻璃背景柱", "scene_en": "A raised solid worktop with glass pillars",
        "allowed": ["Conveyor", "Welder", "Detector", "Wire", "Pusher"],
        "puzzle": terrain("glass") + worktop + [generator(0, 0, period=8), goal(1, 0)],
        "solution": [block("Pusher", -1, 2, 0, "East"), block("Detector", 0, 2, 1, "North"), block("Wire", -1, 2, 1)],
        "first_accept_turn": 1, "repeat_accept_turn": 9,
        "extra_checks": [{"turn": 2, "blocks": [{"position": [1, 2, 0], "expect": {"kind": "Goal", "layer": "system"}}], "queries": [
            {"endpoint": "/power?x=-1&y=2&z=0", "path": "powered", "equals": False}]}],
    }


def roller_level():
    """第四关在已学运输线上增加漆面加工，验收器严格要求一面红漆。"""
    return {
        "id": "campaign-04-roller", "name": "04 · 红色出厂标准", "order": 4,
        "objective": "给每块材料刷上一面红漆，再送进南侧验收器；未刷或多刷都不合格。",
        "objective_en": "Paint exactly one face of each block red before delivering it to the southern goal.",
        "hints": ["先像第一关一样搭一条朝南的运输线。", "石座上可放滚刷机，让工作面朝向运输线，并把漆色配置为红色。", "滚刷完成的漆面下一回合生效，工作站与验收器之间留出运输距离。验收只要求恰好一面红漆。"],
        "hints_en": ["Build a southbound conveyor line as in the first lesson.", "Place a roller on the pedestal, face it toward the line, and configure red paint.", "Paint takes effect at the start of the next turn. Leave travel distance after the roller; the goal requires exactly one red face."],
        "scene": "白色石英涂装台与红色矿石背景柱", "scene_en": "A quartz finishing pad with iron-ore pillars",
        "allowed": ["Conveyor", "Welder", "Detector", "Wire", "Pusher", "Roller"],
        "puzzle": terrain("iron") + [generator(0, 0), goal(0, 6, ["red"]), block("stone", 0, 1, 6), block("stone", 1, 1, 2)],
        "solution": belts(0, 0, 5) + [block("Roller", 1, 2, 2, "West", {"paint": "red"})],
        "first_accept_turn": 6, "repeat_accept_turn": 18, "extra_checks": [],
    }


def write_json(path, value):
    """以稳定缩进写入中文 JSON，便于审阅和重复生成比较。"""
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def write_level(level):
    """写入玩家 Puzzle 与开发者参考 Free，绝不向玩家预置已经完成的 Solution。"""
    directory = REPO / "assets/levels" / level["id"]
    reference = REPO / "tools/levels/reference_saves" / ("reference-" + level["id"])
    directory.mkdir(parents=True, exist_ok=True)
    reference.mkdir(parents=True, exist_ok=True)
    info = {key: level[key] for key in ("order", "objective", "objective_en", "hints", "hints_en", "scene", "scene_en")}
    meta = {"version": 1, "kind": "puzzle", "name": level["name"], "solution_spawn": SPAWN,
            "factory_block_filter": {"mode": "whitelist", "kinds": level["allowed"]},
            "sun": {"direction": [0.76, 0.94, 0.4], "illuminance": 7600, "skybox_brightness": 850},
            "ambient": {"brightness": 240}, "level": info}
    write_json(directory / "meta.json", meta)
    (directory / "blocks.bin").write_bytes(encode_blocks(level["puzzle"], puzzle=True))
    write_json(reference / "meta.json", {"version": 1, "kind": "free", "name": level["name"] + "（参考解法）", "player": SPAWN})
    (reference / "blocks.bin").write_bytes(encode_blocks(level["puzzle"] + level["solution"]))
    checks = [
        {"turn": 0, "queries": [{"endpoint": "/acceptors", "path": "acceptors.0.count", "equals": 0}]},
        {"turn": level["first_accept_turn"], "queries": [{"endpoint": "/acceptors", "path": "acceptors.0.count", "equals": 1}]},
        {"turn": level["repeat_accept_turn"], "queries": [{"endpoint": "/acceptors", "path": "acceptors.0.count", "equals": 2}]},
        {"turn": level["first_accept_turn"] + 9 * (level["repeat_accept_turn"] - level["first_accept_turn"]),
         "queries": [{"endpoint": "/acceptors", "path": "acceptors.0.count", "equals": 10}]},
        *level["extra_checks"],
    ]
    checks.sort(key=lambda item: item["turn"])
    write_json(reference / "test.json", {"version": 1, "name": level["name"], "description": level["objective"], "checkpoints": checks})
    write_json(reference / "solution.json", {"puzzle_id": level["id"], "blocks": level["solution"]})


def main():
    """按教学顺序生成四个关卡，并验证所有参考解法只使用已解锁的方块。"""
    for level in (conveyor_level(), welder_level(), detector_level(), roller_level()):
        assert all(item["kind"] in level["allowed"] for item in level["solution"])
        write_level(level)
        print(f"Generated {level['id']}")


if __name__ == "__main__":
    main()
