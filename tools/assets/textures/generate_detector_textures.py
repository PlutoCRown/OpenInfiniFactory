"""为方块传感器生成喷漆壳体、紧固边框与单面 3×3 红色感应点阵。"""

from pathlib import Path
import sys

import numpy as np

# 普通 Python 通过资源工具根目录导入公共设计 token。
_TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(_TOOLS))
from common.factory_design import DETAILS, SURFACES, TEXTURE_SEED
from common.paths import FACTORY_BLOCKS
from common.surface_texture import new_surface, smooth_mask, write_atlas

# 三格图集依次为蓝灰机壳、橙色框体、深色感应面。
OUT = FACTORY_BLOCKS / "_shared/detector"


def make_body() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """沿用活塞的细喷漆、面板压边和少量固定点，中央留给功能部件。"""
    surface = new_surface("body", TEXTURE_SEED + 30)
    x, y = surface.x, surface.y
    seam = smooth_mask(abs(surface.edge - DETAILS.panel_inset), DETAILS.panel_line_width, 0.005)
    surface.height -= seam * DETAILS.panel_depth
    for cx in (0.16, 0.84):
        for cy in (0.16, 0.84):
            screw = smooth_mask(np.hypot(x - cx, y - cy), 0.009, 0.005)
            slot = screw * smooth_mask(abs(x - cx), 0.002, 0.003)
            surface.height += screw * 0.001 - slot * 0.002
            surface.albedo *= (1 - slot * 0.48)[..., None]
    for cy in (0.76, 0.79, 0.82):
        tick = smooth_mask(abs(y - cy), 0.002, 0.004) * smooth_mask(abs(x - 0.81), 0.045, 0.005)
        surface.height -= tick * 0.0006
        surface.albedo *= (1 - tick * 0.18)[..., None]
    return surface.encode(seam)


def make_frame() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """橙色平直边框用喷漆细纹与螺钉贴图表现连接耳，内孔不画倒角。"""
    surface = new_surface("orange", TEXTURE_SEED + 31)
    for cx in (0.06122449, 0.93877551):
        screw = smooth_mask(np.hypot(surface.x - cx, surface.y - 0.5), 0.015, 0.005)
        slot = screw * smooth_mask(abs(surface.y - 0.5), 0.003, 0.003)
        surface.albedo += screw[..., None] * (np.array(SURFACES["root"].color_srgb) - surface.albedo)
        surface.albedo *= (1 - slot * 0.40)[..., None]
        surface.height -= screw * 0.001 + slot * 0.001
        surface.metallic += screw * 0.40
        surface.roughness -= screw * 0.05
    return surface.encode()


def make_sensor_face() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """在一张平面的 PBR 贴图中生成九个圆形红色镜片，不增加圆点网格。"""
    surface = new_surface("deck", TEXTURE_SEED + 32)
    lens = SURFACES["sensor_lens"]
    # 深色底面保持干净，圆点的高光由法线和真实光照产生。
    surface.height *= 0.20
    surface.roughness[:] = 0.36 + surface.cloud * 0.035
    surface.metallic[:] = 0.12
    for cx in (0.24, 0.50, 0.76):
        for cy in (0.24, 0.50, 0.76):
            radius = np.hypot(surface.x - cx, surface.y - cy)
            socket = smooth_mask(radius, 0.103, 0.010)
            dot = smooth_mask(radius, 0.087, 0.008)
            surface.albedo *= (1 - socket * 0.32)[..., None]
            surface.albedo += dot[..., None] * (np.array(lens.color_srgb) - surface.albedo)
            surface.height -= socket * 0.0007
            profile = np.clip(1 - (radius / 0.087) ** 2, 0, 1)
            surface.height += profile * 0.0011
            surface.roughness += dot * (lens.roughness - 0.36)
            surface.metallic += dot * (lens.metallic - 0.12)
    return surface.encode()


def main() -> None:
    """输出可重复生成的三张 PBR 图集，模型导出时内嵌使用。"""
    write_atlas(OUT, [make_body(), make_frame(), make_sensor_face()])


if __name__ == "__main__":
    main()
