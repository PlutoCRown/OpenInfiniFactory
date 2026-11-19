"""用 Blender 生成小面积、平直边框与单面红色点阵的方块传感器。

用法：
  python3 tools/assets/textures/generate_detector_textures.py
  /Applications/Blender.app/Contents/MacOS/Blender --background \\
    --python tools/assets/models/factory/generate_detector_glb.py

Blender +Y 为工作面；机体前面仍凹入格边 0.1，五个电力接口保持原位置。
"""

from pathlib import Path
import math
import sys

import bpy
import bmesh
from mathutils import Vector

# Blender 脚本复用项目的建模、PBR 与图集采样工具。
_TOOLS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(_TOOLS))
from common.paths import FACTORY_BLOCKS
from common.bpy_util import (
    apply_mat,
    apply_transforms,
    boolean_diff,
    boolean_union,
    clear_scene,
    export_factory_glb,
    join_objects,
    mesh_cube,
)
from common.factory_design import GEOMETRY, atlas_uv
from common.factory_surface import make_atlas_material
from common.power_port_geom import add_textured_block_port, make_power_port_material

# 传感器资源与三格 PBR 图集的目录。
OUT_DIR = FACTORY_BLOCKS / "detector"
TEXTURE_DIR = FACTORY_BLOCKS / "_shared/detector"
# 机体保持原有尺寸与工作面位置。
CELL = 0.5
BODY_Y_MIN = -CELL
BODY_Y_MAX = 0.4
BODY_Y = BODY_Y_MAX - BODY_Y_MIN
BODY_Y_CENTER = (BODY_Y_MIN + BODY_Y_MAX) * 0.5
# 工作面上、下两条长棱使用大圆角，从侧面形成 C 字形轮廓。
BODY_FRONT_RADIUS = 0.18
BODY_FRONT_SEGMENTS = 6
# 感应组件由原先 0.56 缩至 0.42 格，框口内缘保持直角。
FRAME_OUTER = 0.42
FRAME_INNER = 0.30
FRAME_DEPTH = 0.045
FRAME_Y_CENTER = BODY_Y_MAX + FRAME_DEPTH * 0.5 - 0.001
FRAME_FRONT = FRAME_Y_CENTER + FRAME_DEPTH * 0.5
# 两个连接耳各与边框重叠 0.025 格，并通过布尔并集合为同一实体。
EAR_X = 0.215
EAR_WIDTH = 0.06
EAR_HEIGHT = 0.06
FRAME_TOTAL_WIDTH = EAR_X * 2 + EAR_WIDTH
# 感应面每侧压入框口 0.004 格，仅比框正面低 0.001，消除露缝。
SCREEN_SIZE = FRAME_INNER + 0.008
SCREEN_Y = FRAME_FRONT - 0.001


def build_body(mat: bpy.types.Material) -> bpy.types.Object:
    """机壳前端上、下保留真实大圆角，背面轮廓采用小倒角。"""
    body = mesh_cube("Body", Vector((1, BODY_Y, 1)), Vector((0, BODY_Y_CENTER, 0)))
    apply_mat(body, mat)
    apply_transforms(body)
    mesh = bmesh.new()
    mesh.from_mesh(body.data)
    front_edges = [
        edge for edge in mesh.edges
        if all(abs(vertex.co.y - BODY_Y_MAX) < 0.001 for vertex in edge.verts)
        and abs(edge.verts[0].co.x - edge.verts[1].co.x) > 0.9
    ]
    bmesh.ops.bevel(mesh, geom=front_edges, offset=BODY_FRONT_RADIUS, segments=BODY_FRONT_SEGMENTS, profile=0.5, affect="EDGES")
    back_edges = [edge for edge in mesh.edges if all(abs(vertex.co.y - BODY_Y_MIN) < 0.001 for vertex in edge.verts)]
    bmesh.ops.bevel(mesh, geom=back_edges, offset=GEOMETRY.edge_bevel, segments=GEOMETRY.bevel_segments, affect="EDGES")
    mesh.to_mesh(body.data)
    mesh.free()
    body.data.update()
    # 圆弧用解析圆柱法线接到平直面，避免低面圆角出现分段高光。
    normals = [(0, 0, 1)] * len(body.data.loops)
    for poly in body.data.polygons:
        curved = is_front_curve(poly.normal)
        poly.use_smooth = curved
        for loop_index in poly.loop_indices:
            normal = poly.normal
            if curved:
                co = body.data.vertices[body.data.loops[loop_index].vertex_index].co
                center_z = math.copysign(CELL - BODY_FRONT_RADIUS, co.z)
                normal = Vector((0, co.y - (BODY_Y_MAX - BODY_FRONT_RADIUS), co.z - center_z)).normalized()
            normals[loop_index] = tuple(normal)
    body.data.normals_split_custom_set(normals)
    return body


def is_front_curve(normal: Vector) -> bool:
    """识别工作面上下大圆角的侧壁，用于平滑法线和连续漆面采样。"""
    return abs(normal.x) < 0.001 and normal.y > 0.001 and abs(normal.z) > 0.001


def build_frame(mat: bpy.types.Material) -> bpy.types.Object:
    """生成没有内倒角的直角框，并把两侧连接耳真正并入框体。"""
    frame = mesh_cube("DisplayFrame", Vector((FRAME_OUTER, FRAME_DEPTH, FRAME_OUTER)), Vector((0, FRAME_Y_CENTER, 0)))
    apply_mat(frame, mat)
    apply_transforms(frame)
    boolean_diff(frame, mesh_cube("FrameCut", Vector((FRAME_INNER, FRAME_DEPTH + 0.04, FRAME_INNER)), Vector((0, FRAME_Y_CENTER, 0))))
    for x in (-EAR_X, EAR_X):
        ear = mesh_cube("MountingEar", Vector((EAR_WIDTH, FRAME_DEPTH, EAR_HEIGHT)), Vector((x, FRAME_Y_CENTER, 0)))
        boolean_union(frame, ear)
    return frame


def build_sensor_face(mat: bpy.types.Material) -> bpy.types.Object:
    """九个圆点只占一个带贴图的四边面，面板四周隐藏在边框下。"""
    bpy.ops.mesh.primitive_plane_add(size=SCREEN_SIZE, location=(0, SCREEN_Y, 0), rotation=(math.radians(-90), 0, 0))
    face = bpy.context.active_object
    face.name = "SensorFace"
    face.data.name = "Mesh_SensorFace"
    apply_mat(face, mat)
    apply_transforms(face)
    return face


def map_surface(obj: bpy.types.Object) -> None:
    """按零件分配图格；窄侧壁采干净漆面，正面保留完整点阵与紧固纹理。"""
    mesh = obj.data
    uv = mesh.uv_layers.active or mesh.uv_layers.new(name="UVMap")
    for poly in mesh.polygons:
        normal = poly.normal
        for loop_index in poly.loop_indices:
            co = mesh.vertices[mesh.loops[loop_index].vertex_index].co
            if obj.name == "SensorFace":
                index = 2
                u, v = co.x / SCREEN_SIZE + 0.5, 0.5 - co.z / SCREEN_SIZE
            elif obj.name == "DisplayFrame":
                index = 1
                if normal.y > 0.99:
                    u, v = co.x / FRAME_TOTAL_WIDTH + 0.5, 0.5 - co.z / FRAME_OUTER
                else:
                    u, v = 0.4 + co.x * 0.1, 0.25 + co.z * 0.1
            else:
                index = 0
                y = (co.y - BODY_Y_MIN) / BODY_Y
                if is_front_curve(normal):
                    # 大圆角采连续干净漆面，避免面板压边在曲面上被挤压。
                    u = 0.30 + (co.x + CELL) * 0.40
                    v = 0.40 + math.atan2(abs(co.z) - (CELL - BODY_FRONT_RADIUS), co.y - (BODY_Y_MAX - BODY_FRONT_RADIUS)) / math.pi * 0.20
                elif abs(normal.y) >= max(abs(normal.x), abs(normal.z)):
                    u, v = (co.x if normal.y > 0 else -co.x) + 0.5, 0.5 - co.z
                elif abs(normal.z) >= abs(normal.x):
                    u, v = (co.x if normal.z > 0 else -co.x) + 0.5, y
                else:
                    u, v = (1 - y if normal.x > 0 else y), co.z + 0.5
            uv.data[loop_index].uv = atlas_uv(index, 3, 1, u, v)


def main() -> None:
    """生成传感器模型，沿用标准五面供电口并内嵌所有 PBR 贴图。"""
    clear_scene()
    mat = make_atlas_material("DetectorSurface", TEXTURE_DIR)
    body, frame, face = build_body(mat), build_frame(mat), build_sensor_face(mat)
    for part in (body, frame, face):
        map_surface(part)
    join_objects("Housing", [body, frame])
    mat_port = make_power_port_material("block")
    ports = []
    pad = 0.016
    for name, center, axis in (
        ("PosZ", (0, 0, CELL + pad), "+Z"),
        ("NegZ", (0, 0, -CELL - pad), "-Z"),
        ("PosX", (CELL + pad, 0, 0), "+X"),
        ("NegX", (-CELL - pad, 0, 0), "-X"),
        ("NegY", (0, -CELL - pad, 0), "-Y"),
    ):
        add_textured_block_port(name, Vector(center), axis, mat_port, ports)
    join_objects("PowerPorts", ports)
    export_factory_glb(OUT_DIR / "model.glb", export_tangents=True)


if __name__ == "__main__":
    main()
