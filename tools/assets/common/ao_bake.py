# 工厂 GLB：顶点色 AO 烘焙（无 UV，避免贴图串面）
"""把 Cycles Ambient Occlusion 烘到 Color Attribute（导出为 glTF COLOR_0）。

Bevy StandardMaterial 会把顶点色乘进 base_color，凹槽自遮挡变深，且不依赖 UV 布局。
短射线 + strength 软混，避免整块发黑。

Blender 5 的 glTF 导出：顶点色必须接到材质节点树里才会写出 COLOR_0。
"""

from __future__ import annotations

import sys

import bpy


def bake_vertex_ao(
    *,
    samples: int = 64,
    max_ray_distance: float = 0.22,
    strength: float = 0.42,
    attr_name: str = "Col",
) -> None:
    """对场景内全部 Mesh 烘 AO → 顶点色，并按 strength 软混向白色。"""
    meshes = [
        obj
        for obj in bpy.context.scene.objects
        if obj.type == "MESH" and not _is_power_port_mesh(obj)
    ]
    if not meshes:
        print("ao_bake: no mesh objects", file=sys.stderr)
        return

    if bpy.context.scene.world is None:
        bpy.context.scene.world = bpy.data.worlds.new("World")

    for obj in meshes:
        mesh = obj.data
        existing = mesh.color_attributes.get(attr_name)
        if existing is not None:
            mesh.color_attributes.remove(existing)
        attr = mesh.color_attributes.new(
            name=attr_name, type="BYTE_COLOR", domain="CORNER"
        )
        mesh.color_attributes.active_color = attr

    scene = bpy.context.scene
    prev_engine = scene.render.engine
    prev_device = scene.cycles.device
    prev_samples = scene.cycles.samples
    prev_bake_type = scene.cycles.bake_type
    bake = scene.render.bake
    prev_target = bake.target
    prev_clear = bake.use_clear
    prev_selected_to_active = bake.use_selected_to_active
    prev_ao_distance = scene.world.light_settings.distance

    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = samples
    scene.cycles.bake_type = "AO"
    bake.target = "VERTEX_COLORS"
    bake.use_selected_to_active = False
    bake.use_clear = True
    # Cycles 的 AO 烘焙读取世界遮蔽距离；BakeSettings.max_ray_distance 仅用于投射匹配。
    scene.world.light_settings.distance = max_ray_distance

    bpy.ops.object.select_all(action="DESELECT")
    for obj in meshes:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = meshes[0]

    print(
        f"ao_bake: vertex AO samples={samples} ray={max_ray_distance} "
        f"strength={strength} meshes={len(meshes)}",
        file=sys.stderr,
    )
    try:
        result = bpy.ops.object.bake(type="AO")
        if "FINISHED" not in result:
            raise RuntimeError(f"AO bake did not finish: {result}")
    finally:
        scene.world.light_settings.distance = prev_ao_distance
        bake.target = prev_target
        bake.use_clear = prev_clear
        bake.use_selected_to_active = prev_selected_to_active
        scene.cycles.bake_type = prev_bake_type
        scene.cycles.device = prev_device
        scene.cycles.samples = prev_samples
        scene.render.engine = prev_engine

    # 软混：v = 1 - (1 - ao) * strength，保留凹槽对比但不压死亮面
    for obj in meshes:
        attr = obj.data.color_attributes.get(attr_name)
        if attr is None:
            continue
        for loop in attr.data:
            ao = float(loop.color[0])
            v = 1.0 - (1.0 - ao) * strength
            loop.color = (v, v, v, 1.0)

    # 同 mesh 上 PowerPort 面：顶点色置白，避免 COLOR_0 乘暗金属贴图
    for obj in bpy.context.scene.objects:
        if obj.type != "MESH" or not obj.data.materials:
            continue
        attr = obj.data.color_attributes.get(attr_name)
        if attr is None:
            continue
        for poly in obj.data.polygons:
            mat = obj.data.materials[poly.material_index]
            if mat is None or not mat.name.startswith("PowerPort"):
                continue
            for li in poly.loop_indices:
                attr.data[li].color = (1.0, 1.0, 1.0, 1.0)

    _wire_vertex_colors_for_gltf_export(attr_name)

    # 只保留 AO 这一层，避免导出多余 COLOR_n（全白占位）
    for obj in meshes:
        mesh = obj.data
        for name in [a.name for a in mesh.color_attributes if a.name != attr_name]:
            mesh.color_attributes.remove(mesh.color_attributes[name])
        if mesh.color_attributes.get(attr_name) is not None:
            mesh.color_attributes.active_color = mesh.color_attributes[attr_name]

    print("ao_bake: vertex AO done", file=sys.stderr)


def _is_power_port_mesh(obj: bpy.types.Object) -> bool:
    """供电口贴图件：已有 AO/PBR 贴图，不再烘顶点色以免压暗金属。"""
    if not obj.data.materials:
        return False
    mat = obj.data.materials[0]
    return mat is not None and mat.name.startswith("PowerPort")


def _wire_vertex_colors_for_gltf_export(attr_name: str) -> None:
    """把 Color Attribute 乘进 Base Color，否则 Blender 5 不导出 COLOR_0。"""
    wired = 0
    for mat in bpy.data.materials:
        if not mat.use_nodes or mat.node_tree is None:
            continue
        if mat.name.startswith("PowerPort"):
            continue
        nt = mat.node_tree
        if any(
            n.type == "ATTRIBUTE" and getattr(n, "attribute_name", "") == attr_name
            for n in nt.nodes
        ):
            wired += 1
            continue
        bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
        if bsdf is None:
            continue
        base_in = bsdf.inputs.get("Base Color")
        if base_in is None:
            continue

        attrn = nt.nodes.new("ShaderNodeAttribute")
        attrn.attribute_name = attr_name
        attrn.location = (-450.0, 180.0)

        mul = nt.nodes.new("ShaderNodeMix")
        mul.data_type = "RGBA"
        mul.blend_type = "MULTIPLY"
        mul.inputs["Factor"].default_value = 1.0
        mul.location = (-220.0, 80.0)

        if base_in.is_linked:
            from_sock = base_in.links[0].from_socket
            nt.links.remove(base_in.links[0])
            nt.links.new(from_sock, mul.inputs["A"])
        else:
            rgb = nt.nodes.new("ShaderNodeRGB")
            rgb.outputs[0].default_value = tuple(base_in.default_value)
            rgb.location = (-450.0, 0.0)
            base_in.default_value = (1.0, 1.0, 1.0, 1.0)
            nt.links.new(rgb.outputs[0], mul.inputs["A"])

        nt.links.new(attrn.outputs["Color"], mul.inputs["B"])
        nt.links.new(mul.outputs["Result"], base_in)
        wired += 1

    print(f"ao_bake: wired vertex color into {wired} materials", file=sys.stderr)


def bake_occlusion_texture(
    obj: bpy.types.Object, *, size: int, distance: float, strength: float
) -> None:
    """给单材质、无贴图的静态部件展开 UV，并烘到 glTF 的独立 Occlusion 输入。"""
    if len(obj.data.materials) != 1 or obj.data.uv_layers:
        raise ValueError("Occlusion baking requires a single-material mesh without existing UVs")

    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    obj.data.uv_layers.new(name="OcclusionUV")
    bpy.ops.object.mode_set(mode="EDIT")
    try:
        bpy.ops.mesh.select_all(action="SELECT")
        # 两个 UV 岛之间留出两侧各八像素的扩边，其余面积留给窄槽侧壁。
        bpy.ops.uv.smart_project(island_margin=16 / size, margin_method="FRACTION")
    finally:
        bpy.ops.object.mode_set(mode="OBJECT")

    material = obj.data.materials[0]
    tree = material.node_tree
    image = bpy.data.images.new(f"{obj.name}_AO", size, size, alpha=False)
    image.colorspace_settings.name = "Non-Color"
    image.generated_color = (1.0, 1.0, 1.0, 1.0)
    texture = tree.nodes.new("ShaderNodeTexImage")
    texture.label = "Baked ambient occlusion"
    texture.image = image
    texture.extension = "EXTEND"
    tree.nodes.active = texture

    scene = bpy.context.scene
    if scene.world is None:
        scene.world = bpy.data.worlds.new("World")
    bake = scene.render.bake
    previous = (
        scene.render.engine, scene.cycles.device, scene.cycles.samples,
        scene.world.light_settings.distance, bake.target, bake.use_clear,
        bake.use_selected_to_active, bake.margin,
    )
    try:
        scene.render.engine = "CYCLES"
        scene.cycles.device = "CPU"
        scene.cycles.samples = 256
        scene.world.light_settings.distance = distance
        bake.target = "IMAGE_TEXTURES"
        # 保留 UV 岛外的白底，缩小采样时空白区域仍表示无遮挡。
        bake.use_clear = False
        bake.use_selected_to_active = False
        bake.margin = 8
        if "FINISHED" not in bpy.ops.object.bake(type="AO"):
            raise RuntimeError(f"Occlusion bake did not finish for {obj.name}")
    finally:
        (
            scene.render.engine, scene.cycles.device, scene.cycles.samples,
            scene.world.light_settings.distance, bake.target, bake.use_clear,
            bake.use_selected_to_active, bake.margin,
        ) = previous

    # 调整线性遮蔽强度，底色和已有法线贴图保持各自的数据。
    import numpy as np

    pixels = np.empty(size * size * 4, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    rgb = pixels.reshape((-1, 4))[:, :3]
    # 抬起最深的接触阴影，同时让浅遮蔽向外衰减的区域在游戏里也读得出来。
    blocked = 1.0 - np.clip(rgb, 0.0, 1.0)
    rgb[:] = 1.0 - strength * np.sqrt(blocked)
    image.pixels.foreach_set(pixels)
    image.update()
    image.pack()

    group = bpy.data.node_groups.get("glTF Material Output")
    if group is None:
        group = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree")
        group.interface.new_socket(name="Occlusion", in_out="INPUT", socket_type="NodeSocketFloat")
    settings = tree.nodes.new("ShaderNodeGroup")
    settings.node_tree = group
    channels = tree.nodes.new("ShaderNodeSeparateColor")
    tree.links.new(texture.outputs["Color"], channels.inputs["Color"])
    tree.links.new(channels.outputs["Red"], settings.inputs["Occlusion"])
