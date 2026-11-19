"""为激光器、滚刷机和印花机分别生成六格工业 PBR 图集。"""

from pathlib import Path
import sys

import numpy as np

# 普通 Python 复用喷漆、金属、法线与独立 AO 工具。
_TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(_TOOLS))
from common.factory_design import SURFACES, TEXTURE_SEED, TILE_SIZE
from common.paths import FACTORY_BLOCKS
from common.processing_design import LAYOUTS
from common.surface_texture import heightfield_ao, new_surface, smooth_mask, write_atlas

def make_tile(kind: str) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """依功能材料创建图格，浅接缝、固定点和加工纹理不增加几何。"""
    roles = {"vented": "body", "body": "body", "clean": "body", "orange": "orange", "frame": "orange", "steel": "tool_steel", "dark": "deck", "lens": "sensor_lens", "fiber": "roller_fiber", "rubber": "press_rubber"}
    surface = new_surface(roles[kind], TEXTURE_SEED + 60 + tuple(roles).index(kind))
    x, y = surface.x, surface.y
    carving = np.zeros_like(x)
    if kind in ("body", "vented", "frame"):
        seam = smooth_mask(abs(surface.edge - 0.055), 0.002, 0.005)
        carving -= seam * 0.0014
        fasteners = (0.035, 0.965) if kind == "frame" else (0.12, 0.88)
        for cx in fasteners:
            for cy in fasteners:
                screw = smooth_mask(np.hypot(x - cx, y - cy), 0.010, 0.004)
                slot = screw * smooth_mask(abs((x - cx) + (y - cy)), 0.0025, 0.003)
                carving -= screw * 0.0006 + slot * 0.0010
                surface.albedo *= (1 - slot * 0.35)[..., None]
        if kind == "vented":
            for cy in (0.38, 0.46, 0.54, 0.62):
                vent = smooth_mask(abs(y - cy), 0.015, 0.009) * smooth_mask(abs(x - 0.5), 0.24, 0.008)
                carving -= vent * 0.005
    elif kind == "steel":
        grain = surface.rng.normal(0, 1, (TILE_SIZE, 1))
        surface.albedo += grain[..., None] * 0.6
        surface.height += np.broadcast_to(grain, x.shape) * 0.000015
        surface.roughness[:] = SURFACES["tool_steel"].roughness + grain * 0.012
    elif kind == "fiber":
        weave = np.sin(x * np.pi * 100) * np.sin(y * np.pi * 100)
        nap = surface.rng.normal(0, 1, x.shape)
        surface.height += weave * 0.000045 + nap * 0.000020
        surface.albedo += (weave * 1.0 + nap * 0.7)[..., None]
        surface.roughness[:] = 0.82 + nap * 0.012
        # 边缘压实带仍属于织物，不画不同材质的硬色条。
        band = smooth_mask(abs(y - 0.045), 0.008, 0.006) + smooth_mask(abs(y - 0.955), 0.008, 0.006)
        carving -= band * 0.0008
    elif kind == "rubber":
        surface.height *= 0.3
        border = smooth_mask(abs(surface.edge - 0.06), 0.0025, 0.005)
        carving -= border * 0.001
        # 四个套准 L 刻线作为通用夹具标记，不预印具体图案。
        for sx in (-1, 1):
            for sy in (-1, 1):
                cx, cy = 0.5 + sx * 0.31, 0.5 + sy * 0.31
                horizontal = smooth_mask(abs(y - cy), 0.002, 0.004) * smooth_mask(abs(x - (cx - sx * 0.035)), 0.035, 0.004)
                vertical = smooth_mask(abs(x - cx), 0.002, 0.004) * smooth_mask(abs(y - (cy - sy * 0.035)), 0.035, 0.004)
                carving -= np.maximum(horizontal, vertical) * 0.0012
    elif kind == "lens":
        radius = np.hypot(x - 0.5, y - 0.5) * 2
        surface.height[:] = np.clip(1 - radius ** 2, 0, 1) * 0.0013
        surface.roughness[:] = 0.19 + surface.cloud * 0.012
        surface.metallic[:] = 0.06
    surface.height += carving
    albedo, normal, orm = surface.encode(edge_wear=kind not in ("fiber", "rubber", "lens"))
    if np.any(carving):
        orm[:, :, 0] = np.uint8(heightfield_ao(carving, physical_size=(1, 1)) * 255)
    return albedo, normal, orm


def main() -> None:
    """分别写出三种设备使用的图集，保证配色与材质角色同源。"""
    for kind, layout in LAYOUTS.items():
        write_atlas(FACTORY_BLOCKS / "_shared" / kind, [make_tile(tile) for tile in layout])


if __name__ == "__main__":
    main()
