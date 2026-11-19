"""Blender 工厂块通用 PBR 图集材质，保持标准 glTF 导出连接。"""

from pathlib import Path

import bpy

from common.bpy_util import load_image, make_mat


def make_atlas_material(name: str, texture_dir: Path, *, use_occlusion: bool = False) -> bpy.types.Material:
    """内嵌颜色、法线和 ORM；颜色走 sRGB，法线与 ORM 走 Non-Color。"""
    albedo = load_image(texture_dir / "albedo.png")
    normal = load_image(texture_dir / "normal.png", is_data=True)
    orm = load_image(texture_dir / "orm.png", is_data=True)
    for image in (albedo, normal, orm):
        image.pack()
    mat = make_mat(name, (1, 1, 1, 1), texture=albedo, normal=normal)
    nt = mat.node_tree
    for node in nt.nodes:
        if node.type == "TEX_IMAGE":
            node.interpolation = "Linear"
            node.extension = "EXTEND"
    texture = nt.nodes.new("ShaderNodeTexImage")
    texture.image = orm
    texture.interpolation = "Linear"
    texture.extension = "EXTEND"
    split = nt.nodes.new("ShaderNodeSeparateColor")
    nt.links.new(texture.outputs["Color"], split.inputs["Color"])
    bsdf = next(node for node in nt.nodes if node.type == "BSDF_PRINCIPLED")
    nt.links.new(split.outputs["Green"], bsdf.inputs["Roughness"])
    nt.links.new(split.outputs["Blue"], bsdf.inputs["Metallic"])
    if use_occlusion:
        # glTF 用专用组输入识别 AO；单独输出 ORM.R，保持底色贴图不变。
        group = bpy.data.node_groups.get("glTF Material Output")
        if group is None:
            group = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree")
            group.interface.new_socket(name="Occlusion", in_out="INPUT", socket_type="NodeSocketFloat")
        settings = nt.nodes.new("ShaderNodeGroup")
        settings.node_tree = group
        nt.links.new(split.outputs["Red"], settings.inputs["Occlusion"])
    return mat
