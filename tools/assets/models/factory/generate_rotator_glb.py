"""用共享工业设计 token 生成顺向 / 逆向旋转器的低面 GLB。

用法：
  python3 tools/assets/textures/generate_rotator_textures.py
  Blender --background --python tools/assets/models/factory/generate_rotator_glb.py

Blender +Z 为工作盘朝向；从 +Z 俯视时顺向箭头为顺时针。
四侧箭头与工作盘箭头对应同一旋向，不靠机身颜色区分变体。
"""

from pathlib import Path
import math
import sys

import bpy
import bmesh
from mathutils import Vector

# 资源工具根路径供 Blender 脚本复用公共建模和设计模块。
_TOOLS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(_TOOLS))
from common.paths import FACTORY_BLOCKS
from common.bpy_util import (
    apply_mat,
    apply_transforms,
    boolean_diff,
    clear_scene,
    export_factory_glb,
    join_objects,
    mesh_cube,
    mesh_cylinder,
    set_active,
)
from common.factory_design import GEOMETRY, atlas_uv
from common.factory_surface import make_atlas_material
from common.rotator_design import BASE_H, BASE_Z0, BASE_Z1, CELL, CORNER_CHAMFER

# 两种旋向的输出资源目录。
VARIANTS = ((True, FACTORY_BLOCKS / "rotator"), (False, FACTORY_BLOCKS / "counter_rotator"))
# 共享图集与 generate_rotator_textures.py 的布局一致。
TEXTURE_DIR = FACTORY_BLOCKS / "_shared/rotator"
# 转环保留真实厚度，凹入工作盘隐藏在内缘下面。
RING_R = 0.43
RING_INNER = 0.38
RING_H = 0.14
DISK_R = 0.405
DISK_GAP_Z = 0.015


def build_base(mat: bpy.types.Material) -> bpy.types.Object:
    """生成倒角蓝灰底座，侧面箭头和固定点全部由 PBR 图集表现。"""
    body = mesh_cube("Base", Vector((1, 1, BASE_H)), Vector((0, 0, (BASE_Z0 + BASE_Z1) * 0.5)))
    apply_mat(body, mat)
    apply_transforms(body)
    mesh = bmesh.new()
    mesh.from_mesh(body.data)
    vertical = [edge for edge in mesh.edges if abs(edge.verts[0].co.z - edge.verts[1].co.z) > BASE_H * 0.9]
    bmesh.ops.bevel(mesh, geom=vertical, offset=CORNER_CHAMFER, segments=1, affect="EDGES")
    mesh.to_mesh(body.data)
    mesh.free()
    set_active(body)
    bevel = body.modifiers.new("PaintEdge", "BEVEL")
    bevel.width = GEOMETRY.edge_bevel
    bevel.segments = GEOMETRY.bevel_segments
    bpy.ops.object.modifier_apply(modifier=bevel.name)
    return body


def remove_hidden_faces(obj: bpy.types.Object, *, disk: bool) -> None:
    """删除被底座封住的环底面，以及被橙环遮住的盘侧面和底面。"""
    mesh = bmesh.new()
    mesh.from_mesh(obj.data)
    hidden = [face for face in mesh.faces if (face.normal.z < 0.5 if disk else face.normal.z < -0.99)]
    bmesh.ops.delete(mesh, geom=hidden, context="FACES")
    mesh.to_mesh(obj.data)
    mesh.free()
    obj.data.update()


def build_top(mat: bpy.types.Material) -> list[bpy.types.Object]:
    """建立有真实厚度的橙色转环和凹入盘面，螺钉由法线贴图表现。"""
    ring_z = BASE_Z1 + RING_H * 0.5
    ring = mesh_cylinder("Ring", RING_R, RING_H, Vector((0, 0, ring_z)), verts=GEOMETRY.radial_segments)
    apply_mat(ring, mat)
    apply_transforms(ring)
    boolean_diff(ring, mesh_cylinder("RingCut", RING_INNER, RING_H + 0.04, Vector((0, 0, ring_z)), verts=GEOMETRY.radial_segments))
    remove_hidden_faces(ring, disk=False)
    disk_top = BASE_Z1 + RING_H - DISK_GAP_Z
    disk = mesh_cylinder("Disk", DISK_R, 0.04, Vector((0, 0, disk_top - 0.02)), verts=GEOMETRY.radial_segments)
    apply_mat(disk, mat)
    apply_transforms(disk)
    remove_hidden_faces(disk, disk=True)
    return [ring, disk]


def side_coordinate(co: Vector, normal: Vector) -> float:
    """返回从侧面外侧观看时的水平坐标，保证四个箭头沿同一旋转切向。"""
    if abs(normal.x) > 0.999:
        return co.y if normal.x > 0 else -co.y
    return -co.x if normal.y > 0 else co.x


def map_surface(obj: bpy.types.Object, *, clockwise: bool) -> None:
    """为各面铺设带旋向的图格，并让圆环侧面使用连续平滑法线。"""
    mesh = obj.data
    uv = mesh.uv_layers.new(name="UVMap")
    for face in mesh.polygons:
        normal = face.normal
        top = abs(normal.z) > 0.999
        main_side = abs(normal.z) < 0.001 and max(abs(normal.x), abs(normal.y)) > 0.999
        if obj.name == "Base":
            index = (0 if clockwise else 1) if main_side else 2
        elif obj.name == "Disk":
            index = 3 if clockwise else 4
        else:
            index = 5
            if not top:
                face.use_smooth = True
        if obj.name == "Base" and main_side:
            # 在实际主平面内单独铺满图格，不把削角算进面板宽度。
            horizontal = [side_coordinate(mesh.vertices[i].co, normal) for i in face.vertices]
            left, right = min(horizontal), max(horizontal)
            bottom = min(mesh.vertices[i].co.z for i in face.vertices)
            upper = max(mesh.vertices[i].co.z for i in face.vertices)
        for loop_index in face.loop_indices:
            co = mesh.vertices[mesh.loops[loop_index].vertex_index].co
            if obj.name == "Disk" or (obj.name == "Ring" and top):
                radius = DISK_R if obj.name == "Disk" else RING_R
                u, v = co.x / (radius * 2) + 0.5, co.y / (radius * 2) + 0.5
            elif obj.name == "Ring":
                # 橙环窄侧壁采无螺钉的内部区域，避免盘面径向细节被拉伸。
                angle = math.atan2(co.y, co.x) / (2 * math.pi)
                u, v = 0.5 + angle * 0.4, 0.38 + (co.z - BASE_Z1) / RING_H * 0.12
            elif top:
                u, v = co.x + CELL, (co.y if normal.z > 0 else -co.y) + CELL
            elif main_side:
                horizontal = side_coordinate(co, normal)
                u, v = (horizontal - left) / (right - left), (co.z - bottom) / (upper - bottom)
            else:
                # 斜角及窄倒角仅采中心干净漆面，不出现框线、箭头或固定点。
                u, v = 0.45 + co.x * 0.05, 0.45 + co.z * 0.05
            uv.data[loop_index].uv = atlas_uv(index, 3, 2, u, v)


def main() -> None:
    """同时更新两种旋转器，确保配色、材质与造型完全同源。"""
    for clockwise, out_dir in VARIANTS:
        clear_scene()
        mat = make_atlas_material("RotatorSurface", TEXTURE_DIR, use_occlusion=True)
        parts = [build_base(mat), *build_top(mat)]
        for part in parts:
            map_surface(part, clockwise=clockwise)
        join_objects("Rotator", parts)
        export_factory_glb(out_dir / "model.glb", export_tangents=True)


if __name__ == "__main__":
    main()
