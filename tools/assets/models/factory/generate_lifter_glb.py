"""用统一工业材质生成抬升器，保留外扩八角顶环与独立发光盘节点。

用法：
  python3 tools/assets/textures/generate_lifter_textures.py
  /Applications/Blender.app/Contents/MacOS/Blender --background \\
    --python tools/assets/models/factory/generate_lifter_glb.py
"""

from pathlib import Path
import sys

import bpy
import bmesh

# Blender 建模脚本与贴图共用形状参数及 PBR 设计工具。
_TOOLS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(_TOOLS))
from common.paths import FACTORY_BLOCKS
from common.bpy_util import apply_mat, apply_transforms, boolean_diff, clear_scene, export_factory_glb, join_objects, link, mesh_cylinder, set_active
from common.factory_design import GEOMETRY, atlas_uv
from common.factory_surface import make_atlas_material
from common.lifter_design import BASE_HALF, BASE_CHAMFER, TOP_HALF, TOP_CHAMFER, GROOVE_HALF, GROOVE_CHAMFER, GROOVE_DEPTH, DISK_H, DISK_R, Z_BOT, SHAFT_Z1, FLARE_Z1, RING_Z1, chamfer_square_xy
from mathutils import Vector

# 抬升器模型与六格图集的资源目录。
OUT_DIR = FACTORY_BLOCKS / "lifter"
TEXTURE_DIR = FACTORY_BLOCKS / "_shared/lifter"


def mesh_loft(name: str, poly_bot: list[tuple[float, float]], poly_top: list[tuple[float, float]], z0: float, z1: float) -> bpy.types.Object:
    """将两层等顶点数轮廓连接成方柱或外扩台，保持原有功能比例。"""
    mesh = bpy.data.meshes.new(name)
    bm = bmesh.new()
    bot = [bm.verts.new((x, y, z0)) for x, y in poly_bot]
    top = [bm.verts.new((x, y, z1)) for x, y in poly_top]
    bm.faces.new(list(reversed(bot)))
    bm.faces.new(top)
    for i in range(len(bot)):
        j = (i + 1) % len(bot)
        bm.faces.new([bot[i], bot[j], top[j], top[i]])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    link(obj)
    return obj


def mesh_prism(name: str, half: float, chamfer: float, z0: float, z1: float) -> bpy.types.Object:
    """生成等截面的八角方柱，供柱身、顶环与凹槽刀具使用。"""
    poly = chamfer_square_xy(half, chamfer)
    return mesh_loft(name, poly, poly, z0, z1)


def build_base(mat: bpy.types.Material) -> bpy.types.Object:
    """蓝灰柱身只增加一段真实小倒角，侧面压边和上升刻线由贴图提供。"""
    shaft = mesh_prism("Shaft", BASE_HALF, BASE_CHAMFER, Z_BOT, SHAFT_Z1)
    apply_mat(shaft, mat)
    apply_transforms(shaft)
    set_active(shaft)
    bevel = shaft.modifiers.new("ShaftEdge", "BEVEL")
    bevel.width = GEOMETRY.edge_bevel
    bevel.segments = GEOMETRY.bevel_segments
    bpy.ops.object.modifier_apply(modifier=bevel.name)
    return shaft


def build_orange(mat: bpy.types.Material) -> list[bpy.types.Object]:
    """保留橙色外扩斜面与直角凹槽，八角顶环纹理按外轮廓生成。"""
    flare = mesh_loft("Flare", chamfer_square_xy(BASE_HALF, BASE_CHAMFER), chamfer_square_xy(TOP_HALF, TOP_CHAMFER), SHAFT_Z1, FLARE_Z1)
    ring = mesh_prism("Ring", TOP_HALF, TOP_CHAMFER, FLARE_Z1, RING_Z1)
    for obj in (flare, ring):
        apply_mat(obj, mat)
        apply_transforms(obj)
    cutter = mesh_prism("GrooveCut", GROOVE_HALF + 0.01, GROOVE_CHAMFER + 0.005, RING_Z1 - GROOVE_DEPTH, RING_Z1 + 0.04)
    boolean_diff(ring, cutter)
    return [flare, ring]


def build_disk(mat: bpy.types.Material) -> bpy.types.Object:
    """加工金属盘仍坐在原凹槽底部，保留运行时识别的独立节点。"""
    floor = RING_Z1 - GROOVE_DEPTH
    disk = mesh_cylinder("Disk", DISK_R, DISK_H, Vector((0, 0, floor + DISK_H * 0.5)), verts=32)
    apply_mat(disk, mat)
    apply_transforms(disk)
    return disk


def side_coordinate(co: Vector, normal: Vector) -> float:
    """把四个主侧面的横向坐标统一为从外侧观察时的右方。"""
    if abs(normal.x) > 0.999:
        return co.y if normal.x > 0 else -co.y
    return -co.x if normal.y > 0 else co.x


def map_surface(obj: bpy.types.Object) -> None:
    """分别铺满主侧面、八角平面和圆盘，斜角与窄壁只采干净材质。"""
    mesh = obj.data
    uv = mesh.uv_layers.new(name="UVMap")
    for poly in mesh.polygons:
        n = poly.normal
        main_side = obj.name == "Shaft" and abs(n.z) < 0.001 and max(abs(n.x), abs(n.y)) > 0.999
        if main_side:
            xs = [side_coordinate(mesh.vertices[i].co, n) for i in poly.vertices]
            zs = [mesh.vertices[i].co.z for i in poly.vertices]
            left, right, bottom, upper = min(xs), max(xs), min(zs), max(zs)
        if obj.name == "Disk" and abs(n.z) < 0.001:
            poly.use_smooth = True
        for loop_index in poly.loop_indices:
            co = mesh.vertices[mesh.loops[loop_index].vertex_index].co
            if obj.name == "Disk":
                index = 4
                if n.z > 0.999:
                    u, v = co.x / (DISK_R * 2) + 0.5, co.y / (DISK_R * 2) + 0.5
                else:
                    u, v = 0.45 + co.x * 0.1, 0.45 + co.z * 0.1
            elif main_side:
                index = 0
                u, v = (side_coordinate(co, n) - left) / (right - left), (co.z - bottom) / (upper - bottom)
            elif obj.name == "Shaft" and abs(n.z) > 0.999:
                index = 1
                u, v = co.x / (BASE_HALF * 2) + 0.5, (co.y if n.z > 0 else -co.y) / (BASE_HALF * 2) + 0.5
            elif obj.name == "Shaft":
                index = 5
                u, v = 0.45 + co.x * 0.1, 0.45 + co.z * 0.1
            elif obj.name == "Ring" and n.z > 0.999 and co.z > RING_Z1 - 0.001:
                index = 3
                u, v = co.x / (TOP_HALF * 2) + 0.5, co.y / (TOP_HALF * 2) + 0.5
            else:
                index = 2
                u, v = 0.35 + co.x * 0.25, 0.35 + co.z * 0.25
            uv.data[loop_index].uv = atlas_uv(index, 3, 2, u, v)


def main() -> None:
    """导出三个原有节点，确保顶盘的运行时自发光识别继续有效。"""
    clear_scene()
    mat = make_atlas_material("LifterSurface", TEXTURE_DIR, use_occlusion=True)
    mat_disk = mat.copy()
    mat_disk.name = "Disk"
    shaft = build_base(mat)
    orange = build_orange(mat)
    disk = build_disk(mat_disk)
    for obj in [shaft, *orange, disk]:
        map_surface(obj)
    join_objects("Part_Base", [shaft])
    join_objects("Part_Orange", orange)
    join_objects("Part_Disk", [disk])
    export_factory_glb(OUT_DIR / "model.glb", export_tangents=True)


if __name__ == "__main__":
    main()
