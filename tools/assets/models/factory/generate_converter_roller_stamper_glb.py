"""转换器原有生成流程，以及滚刷机 / 印花机精细模型的批量入口。

滚刷机与印花机已拆入 generate_processing_machines_glb.py，避免此入口重建旧原型。
先运行 textures/generate_processing_textures.py，再用 Blender 执行本脚本。
可加 -- --only converter / roller / stamper 指定一种设备。
"""

from __future__ import annotations

import argparse
from pathlib import Path
import sys

# 既有批量入口共用新的加工设备生成器，转换器本次不改外观。
_TOOLS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(_TOOLS))
from common.paths import FACTORY_BLOCKS
from common.bpy_util import apply_mat, apply_transforms, clear_scene, export_factory_glb, join_by_material, make_mat, mesh_cube, set_active
from models.factory.generate_processing_machines_glb import generate_one

import bpy
import bmesh
from mathutils import Vector


def bevel_object(obj: bpy.types.Object, width: float = 0.03, segments: int = 2) -> None:
    """保留转换器原有的两段外棱倒角。"""
    apply_transforms(obj)
    set_active(obj)
    bpy.ops.object.mode_set(mode="EDIT")
    bm = bmesh.from_edit_mesh(obj.data)
    for edge in bm.edges:
        edge.select = True
    bmesh.update_edit_mesh(obj.data)
    bpy.ops.mesh.bevel(offset=width, segments=segments, affect="EDGES")
    bpy.ops.object.mode_set(mode="OBJECT")


def finish_cube(name: str, size: Vector, loc: Vector, mat: bpy.types.Material, *, bevel: float = 0.028) -> bpy.types.Object:
    """创建转换器旧模型使用的倒角方块。"""
    obj = mesh_cube(name, size, loc)
    apply_mat(obj, mat)
    bevel_object(obj, width=bevel)
    apply_mat(obj, mat)
    return obj


def build_converter() -> None:
    """保留转换器的中部机箱、青色进料口、橙色出料口与顶桥。"""
    mat_body = make_mat("Body", (0.16, 0.18, 0.20, 1.0), metallic=0.28, roughness=0.46)
    mat_in = make_mat("In", (0.18, 0.62, 1.0, 1.0), metallic=0.08, roughness=0.35, emission=(0.10, 0.35, 0.85), emission_strength=1.6)
    mat_out = make_mat("Out", (1.0, 0.54, 0.18, 1.0), metallic=0.08, roughness=0.35, emission=(0.85, 0.28, 0.04), emission_strength=1.6)
    mat_accent = make_mat("Accent", (0.42, 0.46, 0.50, 1.0), metallic=0.45, roughness=0.38)
    finish_cube("Body", Vector((0.78, 0.70, 0.62)), Vector((0, -0.02, 0)), mat_body)
    finish_cube("InPort", Vector((0.22, 0.22, 0.22)), Vector((-0.30, 0, 0.22)), mat_in, bevel=0.02)
    finish_cube("OutPort", Vector((0.22, 0.22, 0.22)), Vector((0.30, 0, 0.22)), mat_out, bevel=0.02)
    finish_cube("Bridge", Vector((0.62, 0.14, 0.12)), Vector((0, 0, 0.22)), mat_accent, bevel=0.018)
    finish_cube("BaseSkirt", Vector((0.92, 0.92, 0.10)), Vector((0, 0, -0.36)), mat_accent, bevel=0.02)


def main() -> None:
    """转换器沿原流程导出，其余两个名称调用新的精细设备生成器。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only", choices=("converter", "roller", "stamper"))
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    for kind in (args.only,) if args.only else ("converter", "roller", "stamper"):
        if kind == "converter":
            clear_scene()
            build_converter()
            join_by_material()
            export_factory_glb(FACTORY_BLOCKS / kind / "model.glb")
        else:
            generate_one(kind)


if __name__ == "__main__":
    main()
