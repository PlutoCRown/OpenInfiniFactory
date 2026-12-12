"""用 Blender 生成石英场景块：quartz / quartz_pillar / quartz_slope。

普通石英使用默认立方体，柱和斜坡只导出网格，三者共用场景材质。

用法：
  /Applications/Blender.app/Contents/MacOS/Blender --background \\
    --python tools/assets/models/scene/generate_quartz.py
图标：
  ./scripts/bake_scene_icons.sh --scene-only --only <id>
"""

from __future__ import annotations

from pathlib import Path
import sys

_TOOLS = Path(__file__).resolve().parents[2]
if str(_TOOLS) not in sys.path:
    sys.path.insert(0, str(_TOOLS))
from common.paths import SCENE_BLOCKS as ROOT
from common.bpy_util import (
    apply_transforms,
    clear_scene,
    export_glb,
    link,
    set_active,
)

from textures.quartz import write_quartz
from common.paths import SCENE_MATERIALS

import bpy
from mathutils import Vector


def build_slope() -> bpy.types.Object:
    """斜坡：高边在 Blender +Y（游戏 -Z），低边在 -Y（游戏 +Z）。"""
    h = 0.5
    # 游戏→Blender：bl=(gx, -gz, gy)
    verts = [
        Vector((-h, h, -h)),   # a
        Vector((h, h, -h)),    # b
        Vector((h, -h, -h)),   # c
        Vector((-h, -h, -h)),  # d
        Vector((-h, h, h)),    # e
        Vector((h, h, h)),     # f
    ]
    faces = [
        [0, 1, 2, 3],  # bottom
        [1, 0, 4, 5],  # back (high)
        [1, 5, 2],     # +X tri
        [0, 3, 4],     # -X tri
        [4, 3, 2, 5],  # slope
    ]
    mesh = bpy.data.meshes.new("QuartzSlope")
    mesh.from_pydata([tuple(v) for v in verts], [], faces)
    mesh.update()
    obj = bpy.data.objects.new("QuartzSlope", mesh)
    link(obj)
    apply_transforms(obj)
    set_active(obj)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.mesh.quads_convert_to_tris(quad_method="BEAUTY", ngon_method="BEAUTY")
    bpy.ops.object.mode_set(mode="OBJECT")
    return obj


def build_pillar(
    half: float = 0.42, chamfer: float = 0.08
) -> bpy.types.Object:
    """八角柱（平面朝向轴，倒角环）。"""
    w, c = half, chamfer
    ring_xz = [
        (-w + c, w),
        (w - c, w),
        (w, w - c),
        (w, -w + c),
        (w - c, -w),
        (-w + c, -w),
        (-w, -w + c),
        (-w, w - c),
    ]
    # 游戏环在 XZ、柱沿 Y → Blender 环在 X(-Y)、柱沿 Z
    # game (x,y,z) → bl (x, -z, y)：环 game (x,z) → bl (x, -z)，y=±0.5 → z=±0.5
    z0, z1 = -0.5, 0.5
    verts: list[Vector] = []
    for x, gz in ring_xz:
        verts.append(Vector((x, -gz, z0)))
    for x, gz in ring_xz:
        verts.append(Vector((x, -gz, z1)))
    faces = []
    for i in range(8):
        a, b = i, (i + 1) % 8
        faces.append([a, b, b + 8, a + 8])
    # 顶 / 底扇形
    verts.append(Vector((0.0, 0.0, z1)))
    top_c = len(verts) - 1
    for i in range(8):
        faces.append([top_c, 8 + i, 8 + (i + 1) % 8])
    verts.append(Vector((0.0, 0.0, z0)))
    bot_c = len(verts) - 1
    for i in range(8):
        faces.append([bot_c, (i + 1) % 8, i])

    mesh = bpy.data.meshes.new("QuartzPillar")
    mesh.from_pydata([tuple(v) for v in verts], [], faces)
    mesh.update()
    obj = bpy.data.objects.new("QuartzPillar", mesh)
    link(obj)
    apply_transforms(obj)
    set_active(obj)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.mesh.quads_convert_to_tris(quad_method="BEAUTY", ngon_method="BEAUTY")
    bpy.ops.object.mode_set(mode="OBJECT")
    return obj


def export_named(name: str, builder) -> None:
    """导出只有形状的场景网格。"""
    clear_scene()
    builder()
    export_glb(ROOT / name / "model.glb")


def main() -> None:
    """生成一份石纹和两种非立方体形状。"""
    write_quartz(SCENE_MATERIALS / "quartz" / "texture.png")
    export_named("quartz_slope", build_slope)
    export_named("quartz_pillar", build_pillar)


if __name__ == "__main__":
    main()
