"""为两类活塞提供共用 PBR 图集材质与逐面 UV。"""

import math

import bpy

from common.factory_design import atlas_uv
from common.factory_surface import make_atlas_material
from common.paths import REPO_ROOT

# 图集布局与 generate_piston_textures.py 的六格顺序一致。
TILE_NAMES = ("body", "blue_head", "orange_head", "frame", "rod", "root")
# 保留源贴图以供两种模型重复生成，导出时仍会内嵌进 GLB。
TEXTURE_DIR = REPO_ROOT / "assets/factory_blocks/_shared/piston"


def make_piston_material() -> bpy.types.Material:
    """创建可直接导出为 glTF 标准材质的颜色、法线与 ORM 节点。"""
    return make_atlas_material("PistonSurface", TEXTURE_DIR)


def map_piston_surface(obj: bpy.types.Object, *, orange_head: bool) -> None:
    """按零件与朝向铺图，保留 Body / Stage / Head 的动画节点约定。"""
    mesh = obj.data
    uv = mesh.uv_layers.new(name="UVMap")
    lower = [min(vertex.co[axis] for vertex in mesh.vertices) for axis in range(3)]
    upper = [max(vertex.co[axis] for vertex in mesh.vertices) for axis in range(3)]
    span = [max(hi - lo, 0.0001) for lo, hi in zip(lower, upper)]
    name = obj.name
    for face in mesh.polygons:
        normal = face.normal
        front_head = name.startswith("HeadPlate") and normal.y > 0.5
        tile = "body"
        if name.startswith("OrangeRing"):
            tile = "frame"
        elif name.startswith("HeadPlate"):
            tile = ("orange_head" if orange_head else "blue_head") if front_head else ("frame" if orange_head else "body")
        elif name.startswith("Root"):
            tile = "root"
        elif name.startswith("Tip"):
            tile = "rod"
        index = TILE_NAMES.index(tile)
        cylinder = name.startswith(("Root_", "Tip_"))
        if cylinder and abs(normal.y) < 0.5:
            face.use_smooth = True
        for loop_index in face.loop_indices:
            co = mesh.vertices[mesh.loops[loop_index].vertex_index].co
            xyz = [(co[axis] - lower[axis]) / span[axis] for axis in range(3)]
            if front_head:
                # 正面与相邻小倒角统一投影，让细槽一直连到面板边缘。
                u, v = xyz[0], 1 - xyz[2]
            elif cylinder and abs(normal.y) < 0.5:
                cx = (lower[0] + upper[0]) * 0.5
                cz = (lower[2] + upper[2]) * 0.5
                u = (math.atan2(co.z - cz, co.x - cx) / (2 * math.pi)) % 1
                v = xyz[1]
                # 接缝两端共享周向边，防止某个多边形横跨整张图。
                angle = (math.atan2(face.center.z - cz, face.center.x - cx) / (2 * math.pi)) % 1
                if angle > 0.75 and u < 0.25:
                    u = 1.0
            elif abs(normal.y) >= max(abs(normal.x), abs(normal.z)):
                u, v = (xyz[0] if normal.y > 0 else 1 - xyz[0]), 1 - xyz[2]
            elif abs(normal.z) >= abs(normal.x):
                u, v = (xyz[0] if normal.z > 0 else 1 - xyz[0]), xyz[1]
            else:
                u, v = (1 - xyz[2] if normal.x > 0 else xyz[2]), xyz[1]
            if name.startswith("HeadPlate") and not front_head and not orange_head:
                # 蓝色薄板的窄侧边只采样平整漆面，避免接缝纹理被压缩。
                u, v = 0.22 + u * 0.10, 0.22 + v * 0.10
            uv.data[loop_index].uv = atlas_uv(index, 3, 2, u, v)
