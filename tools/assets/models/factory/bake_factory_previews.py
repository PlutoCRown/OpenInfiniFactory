"""从导出的 GLB 烘焙工厂块图标与审阅预览，无需启动游戏或编译 Rust。

用法：Blender --background --python tools/assets/models/factory/bake_factory_previews.py
      -- --only rotator counter_rotator --output-dir /tmp/oif-preview --bake-icons --top-view
"""

import argparse
import json
import math
from pathlib import Path
import sys

import bpy
from mathutils import Matrix, Vector

# 资源工具目录，用于复用场景清理和仓库路径。
_TOOLS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(_TOOLS))
from common.bpy_util import clear_scene
from common.paths import REPO_ROOT

# 两套烘焙器共用的工厂图标构图，焦点高度相对方块本体中心。
ICON_FRAMING = json.loads((_TOOLS / "common/factory_icon_framing.json").read_text())


def apply_preview_occlusion() -> None:
    """让 Blender 预览显示 glTF 的独立 AO 通道，不改动导出的底色贴图。"""
    for mat in bpy.data.materials:
        if not mat.use_nodes:
            continue
        nt = mat.node_tree
        settings = next((node for node in nt.nodes if node.type == "GROUP" and node.inputs.get("Occlusion") is not None and node.inputs["Occlusion"].is_linked), None)
        bsdf = next((node for node in nt.nodes if node.type == "BSDF_PRINCIPLED"), None)
        if settings is None or bsdf is None:
            continue
        color = bsdf.inputs["Base Color"]
        multiply = nt.nodes.new("ShaderNodeMixRGB")
        multiply.blend_type = "MULTIPLY"
        multiply.inputs[0].default_value = 1.0
        if color.is_linked:
            nt.links.new(color.links[0].from_socket, multiply.inputs[1])
        else:
            multiply.inputs[1].default_value = tuple(color.default_value)
        nt.links.new(settings.inputs["Occlusion"].links[0].from_socket, multiply.inputs[2])
        nt.links.new(multiply.outputs[0], color)


def add_light(name: str, location: tuple, power: float, size: float, color: tuple) -> None:
    """添加柔和面光以检查法线凹槽和金属表面的光照响应。"""
    data = bpy.data.lights.new(name, "AREA")
    data.energy = power
    data.shape = "DISK"
    data.size = size
    data.color = color
    obj = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(obj)
    obj.location = location
    obj.rotation_euler = (Vector((0, 0.25, 0)) - obj.location).to_track_quat("-Z", "Y").to_euler()


def render_model(source: Path, target: Path, *, extended: bool, icon: bool, top_view: bool = False, front_view: bool = False, side_view: bool = False, bottom_view: bool = False, downward: bool = False, reverse_conveyor: bool = False, camera_direction: tuple = None, fit_bounds: bool = False) -> None:
    """重新导入 GLB 渲染，确保预览使用游戏实际读取的内嵌贴图。"""
    clear_scene()
    bpy.ops.import_scene.gltf(filepath=str(source))
    apply_preview_occlusion()
    if downward or reverse_conveyor:
        # 朝下的工作面绕 X 轴转四分之一圈，反向传送带绕同轴翻转半圈。
        rotation = Matrix.Rotation(math.pi if reverse_conveyor else -math.pi * 0.5, 4, "X")
        for obj in bpy.context.scene.objects:
            if obj.parent is None:
                obj.matrix_world = rotation @ obj.matrix_world
    # 包围盒用于完整模型预览；有独立图标取景配置时以本体格为准。
    points = [obj.matrix_world @ Vector(corner) for obj in bpy.context.scene.objects if obj.type == "MESH" for corner in obj.bound_box]
    lower = Vector(tuple(min(point[axis] for point in points) for axis in range(3)))
    upper = Vector(tuple(max(point[axis] for point in points) for axis in range(3)))
    stamp = source.parent.parent.name == "stamp_materials"
    large_model = not extended and (max(upper - lower) > 1.6 or stamp or fit_bounds)
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 32 if icon else 48
    scene.cycles.use_denoising = True
    scene.render.resolution_x = 128 if icon else 800
    scene.render.resolution_y = 128 if icon else 800
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.film_transparent = icon
    scene.view_settings.view_transform = "AgX"
    world = bpy.data.worlds.new("FactoryPreviewWorld")
    scene.world = world
    world.use_nodes = True
    background = world.node_tree.nodes.new("ShaderNodeBackground")
    output = world.node_tree.nodes.new("ShaderNodeOutputWorld")
    world.node_tree.links.new(background.outputs["Background"], output.inputs["Surface"])
    background.inputs["Color"].default_value = (0.055, 0.075, 0.10, 1)
    background.inputs["Strength"].default_value = 0.55
    add_light("Key", (2, 4, 6), 650, 4, (1.0, 0.91, 0.79))
    add_light("Fill", (-4, 2, 2), 400, 4, (0.71, 0.83, 1.0))
    add_light("Rim", (1, -4, 4), 850, 3, (0.69, 0.82, 1.0))
    if bottom_view:
        add_light("Bottom", (2, 3, -5), 650, 4, (1.0, 0.91, 0.79))
    camera_data = bpy.data.cameras.new("FactoryPreviewCamera")
    camera = bpy.data.objects.new("FactoryPreviewCamera", camera_data)
    bpy.context.collection.objects.link(camera)
    center = Vector((0, 0.45 if extended else 0, 0))
    framing = ICON_FRAMING.get(source.parent.name) if icon and source.parent.parent.name == "factory_blocks" else None
    if framing:
        center = Vector((0, 0, framing["center_height"]))
    elif large_model:
        center = (lower + upper) * 0.5
    camera.location = center + Vector((0, 0, 7) if top_view else (3.2, 5.0, 3.1))
    if icon and not stamp:
        # 传送带保留从箭头同侧观察的朝向；三轴绝对值相等。
        camera.location = center + Vector((-4 if source.parent.name == "conveyor" else 4, 4, 4))
    if front_view:
        camera.location = center + Vector((0, 7, 0))
    if side_view:
        camera.location = center + Vector((-7, 0, 0))
    if bottom_view:
        camera.location = center + Vector((0, 0, -7))
    if camera_direction is not None:
        camera.location = center + Vector(camera_direction).normalized() * 7
    camera.rotation_euler = (center - camera.location).to_track_quat("-Z", "Y").to_euler()
    camera_data.type = "ORTHO"
    camera_data.ortho_scale = 2.5 if extended else (1.8 if icon else 1.85)
    if top_view or front_view or side_view or bottom_view:
        camera_data.ortho_scale = 1.45
    if framing:
        camera_data.ortho_scale = framing["ortho_size"]
    elif large_model:
        orientation = camera.rotation_euler.to_quaternion()
        right = orientation @ Vector((1, 0, 0))
        up = orientation @ Vector((0, 1, 0))
        width = max(point.dot(right) for point in points) - min(point.dot(right) for point in points)
        height = max(point.dot(up) for point in points) - min(point.dot(up) for point in points)
        camera_data.ortho_scale = max(width, height) * 1.15
    scene.camera = camera
    target.parent.mkdir(parents=True, exist_ok=True)
    scene.render.filepath = str(target)
    bpy.ops.render.render(write_still=True)


def main() -> None:
    """为指定方块生成统一光照的预览，并按需更新图标与俯视核对图。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--bake-icons", action="store_true")
    parser.add_argument("--icons-only", action="store_true", help="只刷新图标，不渲染审阅图")
    parser.add_argument("--asset-type", choices=("factory", "stamp"), default="factory")
    parser.add_argument("--only", nargs="+", required=True)
    parser.add_argument("--top-view", action="store_true")
    parser.add_argument("--front-view", action="store_true")
    parser.add_argument("--side-view", action="store_true")
    parser.add_argument("--bottom-view", action="store_true")
    parser.add_argument("--camera-direction", nargs=3, type=float, help="额外渲染从指定 Blender 方向观察的核对图")
    parser.add_argument("--downward-variant", action="store_true", help="同时烘焙 +Y 工作面朝下的预览与 icon_down.png")
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    for kind in args.only:
        if Path(kind).name != kind:
            parser.error("--only 必须是资源目录名")
        root = REPO_ROOT / "assets" / ("stamp_materials" if args.asset_type == "stamp" else "factory_blocks") / kind
        if not (root / "model.glb").is_file():
            parser.error(f"缺少 {root / 'model.glb'}")
        if args.icons_only or args.bake_icons:
            render_model(root / "model.glb", root / "icon.png", extended=False, icon=True, front_view=args.asset_type == "stamp")
            if args.asset_type == "factory" and kind == "conveyor":
                render_model(root / "model.glb", root / "icon_reverse.png", extended=False, icon=True, reverse_conveyor=True)
            if args.downward_variant or (args.asset_type == "factory" and kind in ("detector", "welder")):
                render_model(root / "model.glb", root / "icon_down.png", extended=False, icon=True, downward=True)
        if args.icons_only:
            continue
        for state in ("model", "extended"):
            if not (root / f"{state}.glb").is_file():
                continue
            render_model(root / f"{state}.glb", args.output_dir / f"{kind}_{state}.png", extended=state == "extended", icon=False)
        if args.top_view:
            render_model(root / "model.glb", args.output_dir / f"{kind}_top.png", extended=False, icon=False, top_view=True)
        if args.front_view:
            render_model(root / "model.glb", args.output_dir / f"{kind}_front.png", extended=False, icon=False, front_view=True)
        if args.side_view:
            render_model(root / "model.glb", args.output_dir / f"{kind}_side.png", extended=False, icon=False, side_view=True)
        if args.bottom_view:
            render_model(root / "model.glb", args.output_dir / f"{kind}_bottom.png", extended=False, icon=False, bottom_view=True)
        if args.camera_direction is not None:
            render_model(root / "model.glb", args.output_dir / f"{kind}_custom.png", extended=False, icon=False, camera_direction=tuple(args.camera_direction))
        if args.downward_variant:
            render_model(root / "model.glb", args.output_dir / f"{kind}_down.png", extended=False, icon=False, downward=True)


if __name__ == "__main__":
    main()
