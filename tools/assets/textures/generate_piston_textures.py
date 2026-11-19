"""生成 Pusher / Blocker 共用的喷漆、接缝与拉丝金属 PBR 图集。"""

from pathlib import Path
import sys

import numpy as np

# 资源工具根目录，用于解析仓库路径。
_TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(_TOOLS))
from common.paths import REPO_ROOT
from common.factory_design import DETAILS, SURFACES, TEXTURE_SEED, TILE_SIZE
from common.surface_texture import new_surface, smooth_mask, write_atlas

# 六格图集依次对应机壳、蓝头、橙头、橙框、亮杆和根节。
TILES = ("body", "blue_head", "orange_head", "frame", "rod", "root")
OUT = REPO_ROOT / "assets/factory_blocks/_shared/piston"
# 头面板十字为同漆色的细浅通槽，区别于深色填充或异材质嵌条。
HEAD_GROOVE_HALF_WIDTH = 0.005
HEAD_GROOVE_FEATHER = 0.006
HEAD_GROOVE_DEPTH = 0.0025
HEAD_GROOVE_SHADE = 0.04


def make_tile(kind: str, seed: int) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """用高度场生成凹槽法线，并独立控制颜色、粗糙度与金属度。"""
    head = kind.endswith("head")
    orange = kind in ("orange_head", "frame")
    metal = kind in ("rod", "root")
    role = kind if metal else ("orange" if orange else "body")
    surface = new_surface(role, seed)
    x, y, edge = surface.x, surface.y, surface.edge
    albedo, height = surface.albedo, surface.height
    roughness, metallic = surface.roughness, surface.metallic
    groove = np.zeros_like(x)
    if head:
        # 十字延伸至四边，沿用面板的漆色与反光，主要由法线表现刻槽。
        cross_distance = np.minimum(abs(x - 0.5), abs(y - 0.5))
        groove = smooth_mask(cross_distance, HEAD_GROOVE_HALF_WIDTH, HEAD_GROOVE_FEATHER)
        height -= groove * HEAD_GROOVE_DEPTH
        albedo *= (1 - groove * HEAD_GROOVE_SHADE)[..., None]
        rim = smooth_mask(abs(edge - 0.037), 0.002, 0.005)
        height -= rim * 0.0014
        albedo *= (1 - rim * 0.12)[..., None]
    elif kind == "body":
        # 环绕面板的压边与短刻线避开中央供电口。
        groove = smooth_mask(abs(edge - DETAILS.panel_inset), DETAILS.panel_line_width, 0.005)
        height -= groove * DETAILS.panel_depth
        for cx in (0.16, 0.84):
            screw = smooth_mask(np.hypot(x - cx, y - 0.16), 0.009, 0.005)
            slot = screw * smooth_mask(abs(x - cx), 0.002, 0.003)
            height += screw * 0.001 - slot * 0.002
            albedo *= (1 - slot * 0.48)[..., None]
        for cy in (0.76, 0.79, 0.82):
            tick = smooth_mask(abs(y - cy), 0.002, 0.004) * smooth_mask(abs(x - 0.81), 0.045, 0.005)
            albedo *= (1 - tick * 0.18)[..., None]
            height -= tick * 0.0006
    elif metal:
        # 沿活塞轴的细拉丝与密封带只改变贴图，不添加环形几何。
        grain = surface.rng.normal(0, 1, (1, TILE_SIZE))
        albedo += grain[..., None] * DETAILS.brushed_color
        height += np.broadcast_to(grain, x.shape) * DETAILS.brushed_height
        roughness[:] = SURFACES[kind].roughness + grain * DETAILS.brushed_roughness
        metallic[:] = SURFACES[kind].metallic
        bands = smooth_mask(abs(y - 0.08), 0.008, 0.006) + smooth_mask(abs(y - 0.92), 0.008, 0.006)
        albedo *= (1 - bands * 0.26)[..., None]
        roughness += bands * 0.17
        height -= bands * 0.001
    else:
        groove = smooth_mask(abs(x - 0.10), 0.003, 0.006)
        height -= groove * 0.0015
    # 同漆色刻槽不套深凹槽的强压黑和额外粗糙度，避免看起来像嵌条。
    return surface.encode() if head else surface.encode(groove)


def main() -> None:
    """写出可复用的三张无光照 PBR 图集，供 Blender 嵌入模型。"""
    write_atlas(OUT, [make_tile(kind, TEXTURE_SEED + index) for index, kind in enumerate(TILES)])


if __name__ == "__main__":
    main()
