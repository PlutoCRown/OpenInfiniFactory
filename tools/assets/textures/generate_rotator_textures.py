"""生成两种旋转器共用的六格工业 PBR 图集，方向图案与旋转逻辑一致。"""

from pathlib import Path
import math
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

# 资源工具路径供普通 Python 导入共享设计与贴图工具。
_TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(_TOOLS))
from common.factory_design import DETAILS, SURFACES, TEXTURE_SEED, TILE_SIZE
from common.paths import REPO_ROOT
from common.rotator_design import BASE_H, CELL, CORNER_CHAMFER, SIDE_WIDTH
from common.surface_texture import heightfield_ao, new_surface, smooth_mask, write_atlas

# 保留共享源贴图，两个模型使用同一套图集并内嵌导出。
OUT = REPO_ROOT / "assets/factory_blocks/_shared/rotator"


def polygon_mask(points: list[tuple[float, float]]) -> np.ndarray:
    """以四倍分辨率绘制功能图案后降采样，保持箭头边缘整洁。"""
    size = TILE_SIZE * 4
    image = Image.new("L", (size, size))
    ImageDraw.Draw(image).polygon([(round(x * (size - 1)), round(y * (size - 1))) for x, y in points], fill=255)
    return np.asarray(image.resize((TILE_SIZE, TILE_SIZE), Image.Resampling.LANCZOS), dtype=float) / 255


def arc_arrows(clockwise: bool) -> np.ndarray:
    """生成从 +Z 俯视时的双弧箭头；逆向版本只翻转功能标记。"""
    mask = np.zeros((TILE_SIZE, TILE_SIZE))
    for start in (math.radians(20), math.radians(200)):
        end = start - math.radians(110)
        angles = np.linspace(start, end, 100)
        outer = [(0.5 + math.cos(a) * 0.335, 0.5 - math.sin(a) * 0.335) for a in angles]
        inner = [(0.5 + math.cos(a) * 0.245, 0.5 - math.sin(a) * 0.245) for a in reversed(angles)]
        mask = np.maximum(mask, polygon_mask(outer + inner))
        center = np.array((math.cos(end), math.sin(end))) * 0.29
        tangent = np.array((math.sin(end), -math.cos(end)))
        tip = center + tangent * 0.15
        corners = [tip, np.array((math.cos(end), math.sin(end))) * 0.405, np.array((math.cos(end), math.sin(end))) * 0.175]
        mask = np.maximum(mask, polygon_mask([(0.5 + p[0], 0.5 - p[1]) for p in corners]))
    return mask if clockwise else np.fliplr(mask)


def make_side(clockwise: bool) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """箭头沿用蓝灰原材质，仅用凹槽法线与独立 AO 表现雕刻。"""
    surface = new_surface("body", TEXTURE_SEED + 20)
    x, y = surface.x, surface.y
    seam = smooth_mask(abs(surface.edge - DETAILS.panel_inset), DETAILS.panel_line_width, 0.005)
    surface.height -= seam * DETAILS.panel_depth
    for cx in (0.135, 0.865):
        for cy in (0.15, 0.85):
            screw = smooth_mask(np.hypot(x - cx, y - cy), 0.012, 0.004)
            slot = screw * smooth_mask(abs((x - cx) + (y - cy)), 0.003, 0.004)
            surface.height += screw * 0.001 - slot * 0.002
            surface.albedo *= (1 - slot * 0.48)[..., None]
    arrow = polygon_mask([(0.20, 0.445), (0.59, 0.445), (0.59, 0.32), (0.82, 0.50), (0.59, 0.68), (0.59, 0.555), (0.20, 0.555)])
    # 侧面 UV 的 U 轴为从外向内观察时的右方，顺时针切向指向左。
    if clockwise:
        arrow = np.fliplr(arrow)
    image = Image.fromarray(np.uint8(arrow * 255))
    well = np.asarray(image.filter(ImageFilter.MaxFilter(5)).filter(ImageFilter.GaussianBlur(1.2)), dtype=float) / 255
    carving = -well * 0.006
    surface.height += carving
    albedo, normal, orm = surface.encode(seam)
    orm[:, :, 0] = np.uint8(np.clip(heightfield_ao(carving, physical_size=(SIDE_WIDTH, BASE_H)) * 255, 0, 255))
    return albedo, normal, orm


def make_disk(clockwise: bool) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """深色工作盘使用双弧方向标记、同心车纹和浅中心盖。"""
    surface = new_surface("deck", TEXTURE_SEED + 21)
    x, y = surface.x * 2 - 1, 1 - surface.y * 2
    radius = np.hypot(x, y)
    rings = smooth_mask(abs(radius - 0.89), 0.006, 0.010) + smooth_mask(abs(radius - 0.25), 0.007, 0.010)
    surface.height -= rings * DETAILS.panel_depth
    turning = np.sin(radius * 950)
    surface.height += turning * 0.000016
    surface.roughness += turning * 0.015
    hub = smooth_mask(radius, 0.21, 0.012)
    surface.albedo += hub[..., None] * (np.array(SURFACES["root"].color_srgb) - surface.albedo) * 0.6
    surface.height += hub * 0.0015
    arrow = arc_arrows(clockwise)
    surface.albedo += arrow[..., None] * (np.array(SURFACES["orange"].color_srgb) - surface.albedo)
    surface.roughness += arrow * (SURFACES["orange"].roughness - SURFACES["deck"].roughness)
    surface.metallic += arrow * (SURFACES["orange"].metallic - SURFACES["deck"].metallic)
    surface.height += arrow * 0.00035
    return surface.encode(rings)


def make_base_top() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """顶底压边按模型八角轮廓等距内缩，四个削角使用斜向框线。"""
    surface = new_surface("body", TEXTURE_SEED + 22)
    x, y = abs(surface.x - CELL), abs(surface.y - CELL)
    boundary = np.minimum(np.minimum(CELL - x, CELL - y), (CELL * 2 - CORNER_CHAMFER - x - y) / np.sqrt(2))
    seam = smooth_mask(abs(boundary - 0.035), DETAILS.panel_line_width, 0.005)
    surface.height -= seam * DETAILS.panel_depth
    for cx in (0.12, 0.88):
        for cy in (0.12, 0.88):
            screw = smooth_mask(np.hypot(surface.x - cx, surface.y - cy), 0.013, 0.004)
            slot = screw * smooth_mask(abs(surface.x - cx), 0.003, 0.004)
            surface.height += screw * 0.001 - slot * 0.002
            surface.albedo *= (1 - slot * 0.55)[..., None]
    return surface.encode(seam)


def make_ring() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """橙色转环用径向压边与十二枚法线螺钉替代小圆柱几何。"""
    surface = new_surface("orange", TEXTURE_SEED + 23)
    x, y = surface.x * 2 - 1, 1 - surface.y * 2
    radius = np.hypot(x, y)
    rim = smooth_mask(abs(radius - 0.975), 0.004, 0.008) + smooth_mask(abs(radius - 0.900), 0.004, 0.008)
    surface.height -= rim * 0.0015
    for angle in np.linspace(0, 2 * math.pi, 12, endpoint=False):
        cx, cy = math.cos(angle) * 0.940, math.sin(angle) * 0.940
        screw = smooth_mask(np.hypot(x - cx, y - cy), 0.026, 0.010)
        slot = screw * smooth_mask(abs((x - cx) * math.cos(angle) + (y - cy) * math.sin(angle)), 0.006, 0.008)
        surface.albedo += screw[..., None] * (np.array(SURFACES["rod"].color_srgb) - surface.albedo)
        surface.albedo *= (1 - slot * 0.72)[..., None]
        surface.height += screw * 0.001 - slot * 0.002
        surface.metallic += screw * 0.65
        surface.roughness -= screw * 0.10
    return surface.encode(rim)


def main() -> None:
    """一次生成两种旋向的贴图，材质底层与活塞使用相同的 token。"""
    # 顺向侧面、逆向侧面、底座顶面、顺向盘、逆向盘、橙色转环。
    write_atlas(OUT, [make_side(True), make_side(False), make_base_top(), make_disk(True), make_disk(False), make_ring()])


if __name__ == "__main__":
    main()
