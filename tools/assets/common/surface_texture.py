"""用统一设计 token 生成工厂块 PBR 微表面，供普通 Python 贴图脚本复用。"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

from common.factory_design import DETAILS, SURFACES, TILE_SIZE


def smooth_mask(distance: np.ndarray, width: float, feather: float = 0.004) -> np.ndarray:
    """把距离场转换为抗锯齿遮罩，用于凹槽、螺钉和磨损。"""
    return np.clip((width - distance) / feather + 0.5, 0.0, 1.0)


def heightfield_ao(height: np.ndarray, *, physical_size: tuple[float, float], directions: int = 24, radius: int = 24) -> np.ndarray:
    """按高度场各方向的遮挡地平线积分余弦加权环境光，独立生成 AO。"""
    rows, columns = height.shape
    padded = np.pad(height, radius, mode="edge")
    visibility = np.zeros_like(height)
    distances = sorted({min(radius, step) for step in (1, 2, 3, 4, 6, 8, 12, 18, radius)})
    for angle in np.linspace(0, 2 * np.pi, directions, endpoint=False):
        horizon = np.zeros_like(height)
        offsets = {(round(np.sin(angle) * step), round(np.cos(angle) * step)) for step in distances}
        for dy, dx in offsets:
            distance = np.hypot(dx * physical_size[0] / (columns - 1), dy * physical_size[1] / (rows - 1))
            if distance == 0:
                continue
            neighbor = padded[radius + dy:radius + dy + rows, radius + dx:radius + dx + columns]
            horizon = np.maximum(horizon, (neighbor - height) / distance)
        visibility += 1 / (1 + horizon ** 2)
    return visibility / directions


# 生成中的浮点贴图可被各机器脚本添加独有的功能细节。
@dataclass
class SurfaceMaps:
    """保存颜色、高度和材质通道，并统一编码为 glTF 使用的贴图。"""

    x: np.ndarray
    y: np.ndarray
    edge: np.ndarray
    noise: np.ndarray
    cloud: np.ndarray
    albedo: np.ndarray
    height: np.ndarray
    roughness: np.ndarray
    metallic: np.ndarray
    rng: np.random.Generator

    def encode(self, groove: np.ndarray | None = None, *, groove_shade: float = DETAILS.panel_shade, edge_wear: bool = True) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
        """加入克制的边缘露底，输出颜色、OpenGL 法线及 ORM 三张图。"""
        if edge_wear:
            wear = smooth_mask(self.edge, DETAILS.wear_width, DETAILS.wear_feather) * np.clip(self.cloud * 3 + self.noise * 0.15, 0, 0.6)
            self.albedo += wear[..., None] * (np.array(SURFACES["edge_metal"].color_srgb) - self.albedo)
            self.metallic += wear * DETAILS.wear_metallic
            self.roughness -= wear * DETAILS.wear_polish
        if groove is not None:
            self.albedo *= (1 - groove * groove_shade)[..., None]
            self.roughness += groove * DETAILS.recess_roughness
        dy, dx = np.gradient(self.height, 1 / (self.height.shape[0] - 1))
        normal = np.stack((-dx, dy, np.ones_like(dx)), axis=-1)
        normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
        orm = np.stack((np.ones_like(dx), self.roughness, self.metallic), axis=-1)
        return (
            np.uint8(np.clip(self.albedo, 0, 255)),
            np.uint8(np.clip((normal * 0.5 + 0.5) * 255, 0, 255)),
            np.uint8(np.clip(orm * 255, 0, 255)),
        )


def new_surface(role: str, seed: int, *, size: int = TILE_SIZE) -> SurfaceMaps:
    """生成无光照污染的喷漆底层，保留低频色差和轻微微表面变化。"""
    token = SURFACES[role]
    rng = np.random.default_rng(seed)
    y, x = np.mgrid[0:size, 0:size] / (size - 1)
    edge = np.minimum.reduce((x, 1 - x, y, 1 - y))
    noise = rng.normal(0, 1, x.shape)
    image = Image.fromarray(np.uint8(rng.uniform(0, 255, (32, 32))))
    cloud = np.asarray(image.resize((size, size), Image.Resampling.BICUBIC).filter(ImageFilter.GaussianBlur(5))) / 255 - 0.5
    albedo = np.full((*x.shape, 3), token.color_srgb, dtype=np.float64)
    albedo += (noise * DETAILS.color_grain + cloud * DETAILS.color_cloud)[..., None]
    height = noise * DETAILS.height_grain
    roughness = np.full(x.shape, token.roughness) + cloud * DETAILS.roughness_cloud + noise * DETAILS.roughness_grain
    metallic = np.full(x.shape, token.metallic)
    return SurfaceMaps(x, y, edge, noise, cloud, albedo, height, roughness, metallic, rng)


def write_atlas(out_dir: Path, tiles: list[tuple[np.ndarray, np.ndarray, np.ndarray]], *, columns: int = 3) -> None:
    """把同尺寸图格写成颜色、法线、ORM 图集，供 Blender 内嵌。"""
    out_dir.mkdir(parents=True, exist_ok=True)
    size = tiles[0][0].shape[0]
    rows = (len(tiles) + columns - 1) // columns
    atlases = [Image.new("RGB", (size * columns, size * rows)) for _ in range(3)]
    for index, tile in enumerate(tiles):
        for atlas, pixels in zip(atlases, tile):
            atlas.paste(Image.fromarray(pixels), ((index % columns) * size, (index // columns) * size))
    for name, atlas in zip(("albedo", "normal", "orm"), atlases):
        atlas.save(out_dir / f"{name}.png", optimize=True)
