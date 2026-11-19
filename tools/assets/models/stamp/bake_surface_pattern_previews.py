"""把最终印花 GLB 和滚刷贴图放在中性方块上，烘焙实际贴面效果供审阅。"""

import argparse
from pathlib import Path
import sys

import bpy

# 导入共用的资源工具与最终 GLB 预览器。
_TOOLS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(_TOOLS))
from common.bpy_util import apply_transforms, clear_scene, export_glb, make_mat
from common.paths import PAINT_MATERIALS, STAMP_MATERIALS
from models.factory.bake_factory_previews import render_model


def add_host(*, stamp: bool) -> None:
    """建立安装基准正确的宿主方块，印花宿主表面位于 Blender y=-0.5。"""
    bpy.ops.mesh.primitive_cube_add(size=1, location=(0, -1 if stamp else 0, 0))
    obj = bpy.context.object
    obj.name = "ReviewHost"
    obj.data.materials.append(make_mat("Host", (.17, .22, .27, 1), roughness=.65))
    apply_transforms(obj)
    bevel = obj.modifiers.new("HostEdge", "BEVEL")
    bevel.width = .006
    bevel.segments = 1


def add_paint(kind: str) -> None:
    """按游戏的整面 UV 和无光照涂层材质展示滚刷图案。"""
    mesh = bpy.data.meshes.new("PaintFace")
    mesh.from_pydata([(.5, .501, -.5), (-.5, .501, -.5), (-.5, .501, .5), (.5, .501, .5)], [], [(0, 1, 2, 3)])
    mesh.update()
    layer = mesh.uv_layers.new(name="PaintUV")
    for index, coord in enumerate(((0, 0), (1, 0), (1, 1), (0, 1))):
        layer.data[index].uv = coord
    obj = bpy.data.objects.new("PaintFace", mesh)
    bpy.context.collection.objects.link(obj)
    image = bpy.data.images.load(str(PAINT_MATERIALS / kind / "texture.png"))
    image.pack()
    mat = bpy.data.materials.new("UnlitPaint")
    mat.use_nodes = True
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    nodes.clear()
    texture = nodes.new("ShaderNodeTexImage")
    texture.image = image
    emission = nodes.new("ShaderNodeEmission")
    output = nodes.new("ShaderNodeOutputMaterial")
    links.new(texture.outputs["Color"], emission.inputs["Color"])
    links.new(emission.outputs[0], output.inputs["Surface"])
    obj.data.materials.append(mat)


def main() -> None:
    """保存可复查的示例场景并逐一从 GLB 重新导入烘焙八张预览。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-dir", required=True, type=Path)
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    for category in ("stamp", "paint"):
        for kind in ("red", "green", "blue", "yellow"):
            clear_scene()
            if category == "stamp":
                bpy.ops.import_scene.gltf(filepath=str(STAMP_MATERIALS / kind / "model.glb"))
            add_host(stamp=category == "stamp")
            if category == "paint":
                add_paint(kind)
            source = args.output_dir / "review_models" / f"{category}_{kind}.glb"
            export_glb(source)
            render_model(source, args.output_dir / f"{category}_{kind}.png", extended=False, icon=False, fit_bounds=True)


if __name__ == "__main__":
    main()
