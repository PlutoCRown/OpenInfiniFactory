"""生成钻头的喷漆端盖、散热钢壳、前法兰与加工切削金属 PBR 图集。"""

from pathlib import Path
import sys

import numpy as np

# 普通 Python 导入项目共享设计与贴图工具。
_TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(_TOOLS))
from common.factory_design import DETAILS, SURFACES, TEXTURE_SEED, TILE_SIZE
from common.paths import FACTORY_BLOCKS
from common.surface_texture import heightfield_ao, new_surface, smooth_mask, write_atlas

# 六格依次对应后盖、散热壳、前法兰、钻头钢材、切削齿、纯橙漆面。
OUT = FACTORY_BLOCKS / "_shared/drill"


def make_rear() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """蓝灰后盖有完整浅压边和四个固定点。"""
    surface = new_surface("body", TEXTURE_SEED + 40)
    seam = smooth_mask(abs(surface.edge - DETAILS.panel_inset), DETAILS.panel_line_width, 0.005)
    surface.height -= seam * DETAILS.panel_depth
    for cx in (0.14, 0.86):
        for cy in (0.14, 0.86):
            screw = smooth_mask(np.hypot(surface.x - cx, surface.y - cy), 0.012, 0.005)
            slot = screw * smooth_mask(abs(surface.x - cx), 0.003, 0.004)
            surface.height += screw * 0.001 - slot * 0.002
            surface.albedo *= (1 - slot * 0.40)[..., None]
    return surface.encode(seam)


def make_metal(role: str, seed: int, *, cooling: bool = False) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """加工纹理顺着轴向或车削方向分布，真实散热槽继续由几何提供。"""
    surface = new_surface(role, seed)
    grain_shape = (1, TILE_SIZE) if cooling else (TILE_SIZE, 1)
    grain = surface.rng.normal(0, 1, grain_shape)
    surface.albedo += grain[..., None] * DETAILS.brushed_color * 0.6
    surface.height += np.broadcast_to(grain, surface.x.shape) * DETAILS.brushed_height * 0.5
    surface.roughness[:] = SURFACES[role].roughness + grain * DETAILS.brushed_roughness * 0.7
    return surface.encode()


def make_flange() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """前法兰保留橙色喷漆，孔周压圈和角部螺钉均由贴图表现。"""
    surface = new_surface("orange", TEXTURE_SEED + 42)
    radius = np.hypot(surface.x - 0.5, surface.y - 0.5)
    seam = smooth_mask(abs(surface.edge - 0.04), 0.002, 0.005)
    collar = smooth_mask(abs(radius - 0.425), 0.004, 0.005)
    carving = -collar * 0.002
    surface.height += carving - seam * DETAILS.panel_depth
    for cx in (0.09, 0.91):
        for cy in (0.09, 0.91):
            screw = smooth_mask(np.hypot(surface.x - cx, surface.y - cy), 0.016, 0.005)
            slot = screw * smooth_mask(abs((surface.x - cx) + (surface.y - cy)), 0.003, 0.004)
            surface.albedo += screw[..., None] * (np.array(SURFACES["root"].color_srgb) - surface.albedo)
            surface.height -= screw * 0.001 + slot * 0.001
            surface.albedo *= (1 - slot * 0.40)[..., None]
            surface.metallic += screw * 0.45
    albedo, normal, orm = surface.encode(seam)
    orm[:, :, 0] = np.uint8(heightfield_ao(carving, physical_size=(1, 1)) * 255)
    return albedo, normal, orm


def main() -> None:
    """写出钻头全部外观图格，不改变 Body / Head 的动画职责。"""
    write_atlas(OUT, [make_rear(), make_metal("root", TEXTURE_SEED + 41, cooling=True), make_flange(), make_metal("tool_steel", TEXTURE_SEED + 43), make_metal("rod", TEXTURE_SEED + 44), new_surface("orange", TEXTURE_SEED + 45).encode()])


if __name__ == "__main__":
    main()
