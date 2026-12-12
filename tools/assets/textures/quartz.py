"""生成三种石英模型共用的周期矿脉，所有形状共用同一张贴图。"""

import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from common.paths import SCENE_MATERIALS
from common.png_util import write_png_rgba


def quartz_texture(size: int = 384) -> np.ndarray:
    """用环绕采样的多尺度噪声生成石英底色和不规则的深浅脉络。"""
    rng = np.random.default_rng(42)
    y, x = np.indices((size, size)) / size

    def noise(u, v, cells):
        """网格首尾相接，保证石纹跨过贴图边缘时连续。"""
        grid = rng.uniform(-1, 1, (cells, cells))
        i, j = np.floor(u * cells).astype(int), np.floor(v * cells).astype(int)
        a, b = u * cells - i, v * cells - j
        a, b = a * a * (3 - 2 * a), b * b * (3 - 2 * b)
        lo = (1 - a) * grid[j % cells, i % cells] + a * grid[j % cells, (i + 1) % cells]
        hi = (1 - a) * grid[(j + 1) % cells, i % cells] + a * grid[(j + 1) % cells, (i + 1) % cells]
        return lo * (1 - b) + hi * b

    # 两个整数方向形成斜向层理，细小的扰动打散平直边缘。
    u, v = x + y, y - x
    warp = sum(noise(x, y, n) / n for n in (5, 11, 25, 53, 101))
    field = noise(u * 2 + warp * 0.55, v + warp * 0.35, 5)
    field += 0.31 * noise(u * 2, v + warp * 0.3, 12) + 0.09 * noise(x, y, 61)
    cloud = noise(x, y, 7)
    veins = np.exp(-abs(field) * 14) * (0.7 + 0.3 * cloud)
    fine = np.exp(-abs(field - 0.27) * 28)
    light = 5 * cloud + 6 * field + 3 * noise(x, y, 38) + rng.normal(0, 2.1, x.shape)
    light -= 47 * veins + 16 * fine
    rgb = np.array([237, 235, 231]) + light[..., None] * [1.0, 0.96, 0.85]
    return np.clip(rgb.round(), 0, 255).astype(np.uint8)


def write_quartz(path: Path) -> None:
    """输出建模和单独换肤共用的石英纹理。"""
    rgb = quartz_texture()
    height, width, _ = rgb.shape
    rgba = np.full((height, width, 4), 255, dtype=np.uint8)
    rgba[:, :, :3] = rgb
    write_png_rgba(path, width, height, rgba.ravel().tolist())


if __name__ == "__main__":
    write_quartz(SCENE_MATERIALS / "quartz" / "texture.png")
