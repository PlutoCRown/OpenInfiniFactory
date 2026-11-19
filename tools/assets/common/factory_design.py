"""工厂块设计 token：颜色用 sRGB 字节，几何与高度用格，图面位置用 0–1 UV。"""

from dataclasses import dataclass


# 材质角色描述基础色与反光属性，不依赖 Blender 或 NumPy。
@dataclass(frozen=True)
class SurfaceToken:
    """定义一个材质角色的颜色、粗糙度和金属度。"""

    color_srgb: tuple[int, int, int]
    roughness: float
    metallic: float


# 细节参数统一微表面强度、边缘磨损和浅凹槽的尺度。
@dataclass(frozen=True)
class DetailTokens:
    """定义程序贴图共用的细节强度，避免每个方块重新猜数值。"""

    color_grain: float = 0.6
    color_cloud: float = 6.0
    height_grain: float = 0.000018
    roughness_cloud: float = 0.13
    roughness_grain: float = 0.006
    wear_width: float = 0.014
    wear_feather: float = 0.008
    wear_metallic: float = 0.45
    wear_polish: float = 0.13
    panel_inset: float = 0.065
    panel_line_width: float = 0.002
    panel_depth: float = 0.0018
    panel_shade: float = 0.20
    recess_depth: float = 0.008
    recess_shade: float = 0.70
    recess_roughness: float = 0.14
    brushed_color: float = 2.0
    brushed_height: float = 0.000035
    brushed_roughness: float = 0.025


# 几何默认值用于真实轮廓，平面上的微细节交给贴图。
@dataclass(frozen=True)
class GeometryTokens:
    """定义小倒角与常规圆件的默认精度，允许按轮廓需求覆盖。"""

    edge_bevel: float = 0.005
    bevel_segments: int = 1
    radial_segments: int = 48


# 材质角色沿用已确认的 Pusher / Blocker 配色，并加入深色工作盘。
SURFACES = {
    "body": SurfaceToken((116, 137, 157), 0.49, 0.32),
    "orange": SurfaceToken((231, 142, 46), 0.43, 0.16),
    "rod": SurfaceToken((184, 195, 204), 0.25, 0.85),
    "root": SurfaceToken((94, 113, 130), 0.38, 0.68),
    "deck": SurfaceToken((48, 60, 71), 0.57, 0.40),
    "edge_metal": SurfaceToken((184, 193, 199), 0.30, 0.85),
    "sensor_lens": SurfaceToken((205, 49, 54), 0.26, 0.10),
    "tool_steel": SurfaceToken((145, 157, 168), 0.32, 0.88),
    "roller_fiber": SurfaceToken((192, 187, 159), 0.82, 0.03),
    "press_rubber": SurfaceToken((34, 41, 45), 0.85, 0.0),
}
# 细节和轮廓默认值供生成脚本直接导入。
DETAILS = DetailTokens()
GEOMETRY = GeometryTokens()
# 标准图格分辨率、采样内缩和确定性种子。
TILE_SIZE = 256
ATLAS_GUTTER = 2.5
TEXTURE_SEED = 1847


def atlas_uv(index: int, columns: int, rows: int, u: float, v: float) -> tuple[float, float]:
    """把图格内 UV 映射到图集，并内缩边界以减少相邻图格串色。"""
    inner = TILE_SIZE - 2 * ATLAS_GUTTER
    u = (ATLAS_GUTTER + u * inner) / TILE_SIZE
    v = (ATLAS_GUTTER + v * inner) / TILE_SIZE
    return ((index % columns + u) / columns, (rows - 1 - index // columns + v) / rows)
