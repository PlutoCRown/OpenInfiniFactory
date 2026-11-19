"""用 Blender 生成激光 / 镜子 / 分光镜外观 GLB。

几何对齐现有游戏零件（render_assets.rs），外观做成工厂块风格。
Blender Z-up；export_yup 后前进方向 → 游戏局部 -Z（Blender +Y）。

吸盘已拆到 generate_suction_cup_glb.py。

产出：
  assets/factory_blocks/laser/model.glb
  assets/factory_blocks/mirror/model.glb
  assets/factory_blocks/vertical_mirror/model.glb
  assets/factory_blocks/splitter/model.glb

用法：
  /Applications/Blender.app/Contents/MacOS/Blender --background \\
    --python tools/assets/models/factory/generate_optics_and_suction_glb.py
  # 只生成前后等轮廓的六边形分光镜：在命令末尾加 -- --only splitter
"""

from __future__ import annotations

import argparse
from pathlib import Path
import sys
_TOOLS = Path(__file__).resolve().parents[2]
if str(_TOOLS) not in sys.path:
    sys.path.insert(0, str(_TOOLS))
from common.paths import REPO_ROOT
from common.bpy_util import apply_mat, apply_transforms, clear_scene, export_factory_glb, join_by_material, link, make_mat, mesh_cube, set_active
from models.factory.generate_processing_machines_glb import generate_one

import bpy
import bmesh
from mathutils import Vector

# 光学资源与镜片厚度；激光器委托精细设备脚本生成。
OUT_ROOT = REPO_ROOT / "assets" / "factory_blocks"
THICK = 0.06


def mesh_from_faces(
    name: str,
    positions: list[Vector],
    faces: list[list[int]],
) -> bpy.types.Object:
    """由面顶点构造闭合镜片网格并统一法线。"""
    mesh = bpy.data.meshes.new(name)
    bm = bmesh.new()
    verts = [bm.verts.new(p) for p in positions]
    for face in faces:
        bm.faces.new([verts[i] for i in face])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(mesh)
    bm.free()
    return link(bpy.data.objects.new(name, mesh))


def thick_face(
    name: str,
    front: list[Vector],
    thickness: float = THICK,
) -> bpy.types.Object:
    """双面加厚镜片：front 为正面顶点（绕序使法线朝外）。"""
    n = len(front)
    normal = (front[1] - front[0]).cross(front[2] - front[0]).normalized()
    back = [p - normal * thickness for p in front]
    positions = list(front) + back
    faces: list[list[int]] = []
    for i in range(1, n - 1):
        faces.append([0, i, i + 1])
    for i in range(1, n - 1):
        faces.append([n, n + i + 1, n + i])
    for i in range(n):
        j = (i + 1) % n
        faces.append([i, j, n + j, n + i])
    return mesh_from_faces(name, positions, faces)


def game_to_blender(gx: float, gy: float, gz: float) -> Vector:
    """游戏 Y-up → Blender Z-up（export_yup 可还原）。"""
    return Vector((gx, -gz, gy))


def boolean_intersect(target: bpy.types.Object, other: bpy.types.Object) -> None:
    """将放大的镜片裁剪到格内，保留既有镜子模型生成行为。"""
    apply_transforms(other)
    set_active(target)
    mod = target.modifiers.new("Bool", "BOOLEAN")
    mod.operation = "INTERSECT"
    mod.solver = "EXACT"
    mod.object = other
    bpy.ops.object.modifier_apply(modifier=mod.name)
    bpy.data.objects.remove(other, do_unlink=True)


def expand_corners(corners: list[Vector], scale: float) -> list[Vector]:
    """从原点放大，保持平面与法线方向。"""
    return [c * scale for c in corners]


def glass_clipped_to_cell(
    name: str, corners: list[Vector], mat: bpy.types.Material, *, scale: float = 2.2
) -> bpy.types.Object:
    """加厚镜片放大后与 1×1×1 格立方体求交，只保留格内部分。"""
    glass = thick_face(name, expand_corners(corners, scale))
    apply_mat(glass, mat)
    apply_transforms(glass)
    boolean_intersect(
        glass, mesh_cube("CellClip", Vector((1.0, 1.0, 1.0)), Vector((0, 0, 0)))
    )
    apply_mat(glass, mat)
    apply_transforms(glass)
    return glass


def matched_lens_in_cell(name: str, corners: list[Vector], mat: bpy.types.Material) -> bpy.types.Object:
    """保留原点处的工作镜面，前后使用同一轮廓等厚延伸并整体容纳于格内。"""
    normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalized()
    # 给向后的厚度预留空间，六边形统一收缩，避免再被格子分别裁成不同轮廓。
    scale = min(
        (0.5 - abs(normal[axis]) * THICK) / extent
        for axis in range(3)
        if (extent := max(abs(corner[axis]) for corner in corners)) > 1e-8
    )
    glass = thick_face(name, [corner * scale for corner in corners])
    apply_mat(glass, mat)
    apply_transforms(glass)
    return glass


# ——— 镜子 / 垂直镜 / 分光镜 ———


def build_mirror() -> None:
    """平面镜：无边框；放大后与格立方体求交。"""
    mat_glass = make_mat(
        "Glass",
        (0.45, 0.88, 1.0, 1.0),
        metallic=0.55,
        roughness=0.18,
        emission=(0.10, 0.22, 0.30),
        emission_strength=0.6,
        alpha=0.72,
    )
    game = [
        (-0.5, -0.5, 0.5),
        (0.5, -0.5, -0.5),
        (0.5, 0.5, -0.5),
        (-0.5, 0.5, 0.5),
    ]
    glass_clipped_to_cell("Glass", [game_to_blender(*p) for p in game], mat_glass)


def build_vertical_mirror() -> None:
    """垂直镜：无边框；放大后与格立方体求交。"""
    mat_glass = make_mat(
        "Glass",
        (0.45, 0.88, 1.0, 1.0),
        metallic=0.55,
        roughness=0.18,
        emission=(0.10, 0.22, 0.30),
        emission_strength=0.6,
        alpha=0.72,
    )
    game = [
        (-0.5, -0.5, -0.5),
        (-0.5, -0.5, 0.5),
        (0.5, 0.5, 0.5),
        (0.5, 0.5, -0.5),
    ]
    glass_clipped_to_cell("Glass", [game_to_blender(*p) for p in game], mat_glass)


def build_splitter() -> None:
    """分光镜保持工作镜面中心与法线，前后均为一致的六边形镜片。"""
    mat_glass = make_mat(
        "Glass",
        (0.55, 0.92, 1.0, 1.0),
        metallic=0.5,
        roughness=0.2,
        emission=(0.12, 0.28, 0.35),
        emission_strength=0.7,
        alpha=0.68,
    )
    raw = [
        (0.5, -0.5, 0.0),
        (0.5, 0.0, -0.5),
        (0.0, 0.5, -0.5),
        (-0.5, 0.5, 0.0),
        (-0.5, 0.0, 0.5),
        (0.0, -0.5, 0.5),
    ]
    yawed = [(-x, y, -z) for x, y, z in raw]
    matched_lens_in_cell("Glass", [game_to_blender(*p) for p in yawed], mat_glass)


def run_one(label: str, out_dir: Path, builder) -> None:
    """按原流程构建一种镜片并导出，不参与激光器重新分组。"""
    clear_scene()
    out_dir.mkdir(parents=True, exist_ok=True)
    print(f"building {label}…", file=sys.stderr)
    builder()
    join_by_material()
    export_factory_glb(out_dir / "model.glb")


def main() -> None:
    """按需生成光学资源，激光器委托精细设备脚本。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only", choices=("laser", "mirror", "vertical_mirror", "splitter"))
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    if args.only in (None, "laser"):
        generate_one("laser")
    for name, build in (("mirror", build_mirror), ("vertical_mirror", build_vertical_mirror), ("splitter", build_splitter)):
        if args.only in (None, name):
            run_one(name, OUT_ROOT / name, build)


if __name__ == "__main__":
    main()
