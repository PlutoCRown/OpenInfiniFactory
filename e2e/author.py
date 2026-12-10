"""为人工检查编写标准 Free 存档；编码与当前 save_format 的版本 1 对齐。"""

import json
from pathlib import Path
import re
import struct


# 从当前 Rust 编码表读取固定种类编号，避免维护另一份方块 ID 表。
REPO = Path(__file__).resolve().parents[1]
_block_codes = re.search(
    r"block_codes!\s*\{([^}]*)\}",
    (REPO / "src/shared/save_format/block_kind.rs").read_text(encoding="utf-8"),
)
if not _block_codes:
    raise RuntimeError("failed to locate block_codes! in block_kind.rs")
KIND_IDS = {name: int(value) for name, value in re.findall(r"([A-Z]\w*)\s*=\s*(\d+)", _block_codes.group(1))}
# 场景目录名与系统块分类使用当前资源和注册表定义。
SCENE_IDS = {p.name for p in (REPO / "assets/scene_blocks").iterdir() if p.is_dir()}
_system_section = re.search(
    r"System\s+SystemBlock\s*\{([^}]*)\}",
    (REPO / "crates/oif-sim/src/blocks/registry.rs").read_text(encoding="utf-8"),
)
if not _system_section:
    raise RuntimeError("failed to locate SystemBlock in registry.rs")
SYSTEM_KINDS = {
    re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()
    for name in re.findall(r"^\s*([A-Z]\w*):", _system_section.group(1), flags=re.MULTILINE)
}
FACINGS = {name: index for index, name in enumerate(("North", "East", "South", "West"))}


def block(kind, x, y, z, facing="North", settings=None):
    """声明一个存档方块；小写资源名表示场景块，材料必须由生成器产生。"""
    return {"kind": kind, "position": [x, y, z], "facing": facing, "settings": settings}


def floor(x0=-4, x1=7, z0=-5, z1=5, material="stone"):
    """为实验台铺设静态观察地板，范围端点均包含。"""
    return [block(material, x, 0, z) for x in range(x0, x1 + 1) for z in range(z0, z1 + 1)]


def encode_string(value):
    """按存档协议写入 UTF-8 字符串及其双字节长度。"""
    encoded = value.encode("utf-8")
    return struct.pack("<H", len(encoded)) + encoded


def encode_settings(item):
    """编码用例所需的生成器或验收器设置，其他类型明确报错。"""
    settings = item["settings"]
    material = encode_string(settings.get("material", "material_1"))
    facing = bytes([FACINGS[settings.get("facing", "North")]])
    if item["kind"] == "Generator":
        period = settings.get("period", 100)
        offset = settings.get("offset", 0)
        if type(period) is not int or period < 1 or type(offset) is not int or not 0 <= offset < period:
            raise ValueError("Generator requires period >= 1 and 0 <= offset < period")
        return struct.pack("<BQQ", 0, period, offset) + material + facing
    if item["kind"] == "Goal":
        return material + facing + bytes(8)
    raise ValueError(f"unsupported settings for {item['kind']}")


def encode_section(items, scene=False):
    """写入场景或普通方块段，允许附带朝向和标准方块设置。"""
    result = bytearray(struct.pack("<I", len(items)))
    for item in items:
        result.extend(struct.pack("<iii", *item["position"]))
        kind = item["kind"]
        if scene:
            result.extend(encode_string(kind))
        else:
            result.append(KIND_IDS[kind])
        settings = item.get("settings")
        result.append(1 | (2 if settings is not None else 0))
        result.append(FACINGS[item["facing"]])
        if settings is not None:
            if scene:
                raise ValueError("scene blocks cannot contain settings")
            result.extend(encode_settings(item))
    return result


def encode_blocks(blocks):
    """生成 scene/system/factory/panels 四段的标准 blocks.bin，不保存运行时材料。"""
    scene, system, factory = [], [], []
    occupied = set()
    for item in blocks:
        kind = item["kind"]
        if kind not in SCENE_IDS and kind not in KIND_IDS:
            raise ValueError(f"unknown persistent block kind: {kind}")
        if kind in ("WeldPoint", "DrillHead", "PusherHead"):
            raise ValueError(f"generated marker cannot be saved: {kind}")
        layer = "system" if re.sub(r"(?<!^)(?=[A-Z])", "_", kind).lower() in SYSTEM_KINDS else "main"
        position = (layer, *item["position"])
        if position in occupied:
            raise ValueError(f"duplicate block position: {position}")
        occupied.add(position)
        (scene if kind in SCENE_IDS else system if layer == "system" else factory).append(item)
    return (b"OIF\x00" + struct.pack("<H", 1) + encode_section(scene, True)
            + encode_section(system) + encode_section(factory) + struct.pack("<I", 0))


def write_case(save_id, name, description, blocks, checkpoints, player=None):
    """同时写入可游玩的 Free 存档和独立回合断言，供同一加载入口使用。"""
    if not re.fullmatch(r"[A-Za-z0-9_-]+", save_id):
        raise ValueError(f"invalid save id: {save_id}")
    directory = REPO / "e2e/saves" / save_id
    directory.mkdir(parents=True, exist_ok=True)
    meta = {
        "version": 1, "kind": "free", "name": name,
        "player": player or {"x": 6.5, "y": 5.5, "z": 10.5, "yaw": 0.5, "pitch": -0.35, "flying": True},
    }
    test = {"version": 1, "name": name, "description": description, "checkpoints": checkpoints}
    (directory / "meta.json").write_text(json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (directory / "blocks.bin").write_bytes(encode_blocks(blocks))
    (directory / "test.json").write_text(json.dumps(test, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return directory
