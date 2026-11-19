"""用 Blender 为 stamp_materials/<id>/ 生成薄板 model.glb。

约定（与告示牌 / 运行时 facing.yaw 一致）：
  - 游戏局部 +Z 朝宿主，宿主侧始终在 z=+0.5
  - 尺寸 0.78×0.72×0.025，单段微倒角形成薄标识边缘
  - 贴图用同目录 texture.png（嵌入 GLB）
  - Blender：厚沿 -Y；export_yup 后 → 游戏 +Z

用法：
  /Applications/Blender.app/Contents/MacOS/Blender --background \\
    --python tools/assets/models/stamp/generate_stamp_glb.py
"""

from __future__ import annotations

from pathlib import Path
import sys

_TOOLS = Path(__file__).resolve().parents[2]
if str(_TOOLS) not in sys.path:
    sys.path.insert(0, str(_TOOLS))
from common.paths import STAMP_MATERIALS as ROOT
from common.bpy_util import (
    apply_transforms,
    clear_scene,
    export_glb,
    link,
    make_mat,
)

import bpy
import bmesh
from mathutils import Vector

# 游戏 (x,y,z)=(0.78,0.72,0.025)；Blender 尺寸 (x, z厚度→y, y→z)。
SIZE = Vector((0.78, 0.025, 0.72))
# 宿主侧停在 Blender y=-0.5，减薄后仍保持原来的安装基准。
CENTER_Y = -0.5 + SIZE.y / 2


def build_plate(mat: bpy.types.Material) -> bpy.types.Object:
    """建薄板并烘焙变换。"""
    mesh = bpy.data.meshes.new("Stamp")
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=SIZE, verts=bm.verts)
    bmesh.ops.bevel(bm, geom=list(bm.edges), offset=0.002, segments=1, affect="EDGES")
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new("Stamp", mesh)
    link(obj)
    obj.location = Vector((0.0, CENTER_Y, 0.0))
    obj.data.materials.append(mat)
    apply_transforms(obj)

    # 外侧大面完整使用图案，侧壁与背面只采样同一图的深灰边缘。
    uv = mesh.uv_layers.new(name="StampUV")
    front = next(face for face in mesh.polygons if face.normal.y > 0.99)
    front_points = [mesh.vertices[index].co for index in front.vertices]
    xmin, xmax = min(p.x for p in front_points), max(p.x for p in front_points)
    zmin, zmax = min(p.z for p in front_points), max(p.z for p in front_points)
    for face in mesh.polygons:
        for index, loop in enumerate(face.loop_indices):
            point = mesh.vertices[mesh.loops[loop].vertex_index].co
            if face.index == front.index:
                uv.data[loop].uv = ((xmax - point.x) / (xmax - xmin), (point.z - zmin) / (zmax - zmin))
            else:
                uv.data[loop].uv = ((0.001, 0.001), (0.008, 0.001), (0.008, 0.008), (0.001, 0.008))[index % 4]
    return obj


def export_one(pack: Path) -> None:
    """清空场景、挂贴图、导出该印花包。"""
    tex_path = pack / "texture.png"
    if not tex_path.is_file():
        print(f"skip (no texture.png): {pack.name}", file=sys.stderr)
        return
    clear_scene()
    img = bpy.data.images.load(str(tex_path))
    img.pack()
    mat = make_mat(
        pack.name,
        (1.0, 1.0, 1.0, 1.0),
        roughness=0.72,
        texture=img,
        backface_culling=False,
    )
    for node in mat.node_tree.nodes:
        if node.type == "TEX_IMAGE":
            node.interpolation = "Linear"
    build_plate(mat)
    export_glb(pack / "model.glb")


def main() -> None:
    """为全部印花资源重建单网格、单材质的薄标识牌。"""
    if not ROOT.is_dir():
        raise SystemExit(f"missing {ROOT}")
    for pack in sorted(p for p in ROOT.iterdir() if p.is_dir()):
        export_one(pack)


if __name__ == "__main__":
    main()
