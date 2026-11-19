"""生成抬升器的八角壳体、同材质上升刻线、橙色顶环和加工金属盘。"""

from pathlib import Path
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

# 贴图脚本与模型读取同一份抬升器形状参数。
_TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(_TOOLS))
from common.factory_design import DETAILS, TEXTURE_SEED, TILE_SIZE
from common.lifter_design import BASE_HALF, BASE_CHAMFER, TOP_HALF, TOP_CHAMFER, DISK_R, SHAFT_Z1, Z_BOT
from common.paths import FACTORY_BLOCKS
from common.surface_texture import heightfield_ao, new_surface, smooth_mask, write_atlas

# 六格依次为柱身主侧面、八角底面、橙色侧壁、八角顶环、圆盘、纯蓝灰漆面。
OUT = FACTORY_BLOCKS / "_shared/lifter"


def octagon_distance(x: np.ndarray, y: np.ndarray, half: float, chamfer: float) -> np.ndarray:
    """计算到八条外边的内向距离，让顶底框线跟随削角。"""
    return np.minimum(np.minimum(half - abs(x), half - abs(y)), (2 * half - chamfer - abs(x) - abs(y)) / np.sqrt(2))


def make_shaft() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """四个主侧面有完整压边与向上凹刻箭头，箭头沿用机壳原材质。"""
    surface = new_surface("body", TEXTURE_SEED + 50)
    seam = smooth_mask(abs(surface.edge - DETAILS.panel_inset), DETAILS.panel_line_width, 0.005)
    surface.height -= seam * DETAILS.panel_depth
    size = TILE_SIZE * 4
    image = Image.new("L", (size, size))
    points = [(0.5, 0.25), (0.76, 0.49), (0.59, 0.49), (0.59, 0.77), (0.41, 0.77), (0.41, 0.49), (0.24, 0.49)]
    ImageDraw.Draw(image).polygon([(round(x * (size - 1)), round(y * (size - 1))) for x, y in points], fill=255)
    image = image.resize((TILE_SIZE, TILE_SIZE), Image.Resampling.LANCZOS).filter(ImageFilter.GaussianBlur(1.0))
    carving = -np.asarray(image, dtype=float) / 255 * 0.0035
    surface.height += carving
    albedo, normal, orm = surface.encode(seam)
    orm[:, :, 0] = np.uint8(heightfield_ao(carving, physical_size=(2 * BASE_HALF - 2 * BASE_CHAMFER, SHAFT_Z1 - Z_BOT)) * 255)
    return albedo, normal, orm


def make_octagon(role: str, half: float, chamfer: float, seed: int, *, top: bool) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """八角底面和顶环都使用按实际轮廓内缩的压边。"""
    surface = new_surface(role, seed)
    x, y = (surface.x - 0.5) * half * 2, (surface.y - 0.5) * half * 2
    distance = octagon_distance(x, y, half, chamfer)
    seam = smooth_mask(abs(distance - (0.013 if top else 0.025)), 0.0015, 0.004)
    surface.height -= seam * 0.0012
    if top:
        for cx, cy in ((0.44, 0), (-0.44, 0), (0, 0.44), (0, -0.44)):
            screw = smooth_mask(np.hypot(x - cx, y - cy), 0.006, 0.003)
            slot = screw * smooth_mask(abs((x - cx) + (y - cy)), 0.0015, 0.002)
            surface.height -= screw * 0.0008 + slot * 0.001
            surface.albedo *= (1 - slot * 0.35)[..., None]
    return surface.encode(seam)


def make_disk() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """银灰工作盘以浅同心刻线和拉丝反光代替画在底色里的明暗渐变。"""
    surface = new_surface("rod", TEXTURE_SEED + 54)
    radius = np.hypot(surface.x - 0.5, surface.y - 0.5) * 2
    grain = np.sin(radius * 440)
    surface.height += grain * 0.000010
    surface.roughness[:] = 0.34 + grain * 0.012 + surface.cloud * 0.035
    rings = smooth_mask(abs(radius - 0.90), 0.0035, 0.006) + smooth_mask(abs(radius - 0.65), 0.0025, 0.005)
    carving = -rings * 0.0010
    surface.height += carving
    albedo, normal, orm = surface.encode()
    orm[:, :, 0] = np.uint8(heightfield_ao(carving, physical_size=(2 * DISK_R, 2 * DISK_R)) * 255)
    return albedo, normal, orm


def main() -> None:
    """输出全部抬升器材质，斜角独立采样干净漆面。"""
    write_atlas(OUT, [make_shaft(), make_octagon("body", BASE_HALF, BASE_CHAMFER, TEXTURE_SEED + 51, top=False), new_surface("orange", TEXTURE_SEED + 52).encode(), make_octagon("orange", TOP_HALF, TOP_CHAMFER, TEXTURE_SEED + 53, top=True), make_disk(), new_surface("body", TEXTURE_SEED + 55).encode()])


if __name__ == "__main__":
    main()
