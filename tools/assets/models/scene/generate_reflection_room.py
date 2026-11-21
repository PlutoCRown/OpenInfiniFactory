"""用 Blender 生成反射室的烤漆构件、带缝面板和对应图标。"""

from pathlib import Path
import sys
import tempfile

import bpy
from mathutils import Vector

ASSETS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ASSETS))
from common.bpy_util import clear_scene, mesh_cube, make_mat, finish, join_objects, export_glb
from common.paths import REPO_ROOT, SCENE_BLOCKS
from models.factory.bake_factory_previews import render_model

ROOM = REPO_ROOT / "tools/levels/render_scenes/reflection_room/assets/scene_blocks"


def image(name, width, height, colors):
    """创建颜色图，供 glTF 导出和立方体预览烘焙使用。"""
    img = bpy.data.images.new(name, width, height)
    img.pixels = [v for rgb in colors for v in (*rgb, 1.)]
    img.pack()
    return img


def shape(name, size, center, radius, material):
    """制作窄倒角盒体并把位置烘进网格。"""
    obj = finish(mesh_cube(name, Vector(size), Vector(center)), material)
    if radius:
        bevel = obj.modifiers.new("Edge", "BEVEL")
        bevel.width = radius
        bevel.segments = 3
        bpy.ops.object.modifier_apply(modifier=bevel.name)
        normals = obj.modifiers.new("Normals", "WEIGHTED_NORMAL")
        bpy.ops.object.modifier_apply(modifier=normals.name)
    return obj


def fixture(name, palette, parts, roughness, metal):
    """用单材质色板输出装饰件，满足场景块单 primitive 的加载约定。"""
    clear_scene()
    swatch = image(name, len(palette), 1, palette)
    mat = make_mat(name, (1, 1, 1, 1), texture=swatch, roughness=roughness, metallic=metal)
    objects = []
    for size, center, radius, color in parts:
        obj = shape(name, size, center, radius, mat)
        uv = obj.data.uv_layers.new()
        for corner in uv.data:
            corner.uv = ((color + .5) / len(palette), .5)
        objects.append(obj)
    if len(objects) > 1:
        join_objects(name, objects)
    dest = ROOM / name
    export_glb(dest / "model.glb")
    (dest / "meta.json").write_text('{"id": "' + name + '", "collision": false}\n')
    render_model(dest / "model.glb", dest / "icon.png", extended=False, icon=True)


def panel(dest, roughness, reflectance):
    """画一张完整的双格板，并从贴好原点相位的单位立方体烘焙图标。"""
    clear_scene()
    dest.mkdir(parents=True, exist_ok=True)
    n = 256
    shades = [(0.33, .37, .39), (.59, .62, .63), (.835, .845, .84)]
    img = image("Porcelain", n, n, (shades[min(2, x, y, n-1-x, n-1-y)] for y in range(n) for x in range(n)))
    img.filepath_raw = str(dest / "texture.png")
    img.file_format = "PNG"
    img.save()
    mat = make_mat("Porcelain", (1, 1, 1, 1), texture=img, roughness=roughness)
    bsdf = next(node for node in mat.node_tree.nodes if node.type == "BSDF_PRINCIPLED")
    # 两个预览都按各自釉面的正入射反射率换算折射率。
    bsdf.inputs["IOR"].default_value = (1 + .4*reflectance) / (1 - .4*reflectance)
    obj = shape("Panel", (1,1,1), (0,0,0), 0, mat)
    uv = obj.data.uv_layers.new()
    for face in obj.data.polygons:
        for loop in face.loop_indices:
            x,y,z = obj.data.vertices[obj.data.loops[loop].vertex_index].co
            u,v = (x,-y) if abs(face.normal.z)>.5 else ((x,z) if abs(face.normal.y)>.5 else (y,z))
            uv.data[loop].uv = ((u+.5)/2,(v+.5)/2)
    with tempfile.TemporaryDirectory() as directory:
        model = Path(directory)/"panel.glb"
        export_glb(model)
        render_model(model, dest / "icon.png", extended=False, icon=True)


if __name__ == "__main__":
    panel(SCENE_BLOCKS / "porcelain_panel", .23, .5)
    panel(ROOM / "lab_glazed_wall", .19, .94)
    (ROOM / "lab_glazed_wall/meta.json").write_text(
        '{"id":"lab_glazed_wall","world_texture":{"size":[2,2],"roughness":0.19,"reflectance":0.94}}\n')
    # 底座、台面和四角定位线均有真实厚度，一块只占一个逻辑格。
    button = [
        ((.95,.95,.052),(0,0,-.474),.012,0),
        ((.95,.95,.13),(0,0,-.386),.022,1),
        ((.83,.83,.046),(0,0,-.302),.009,0),
        ((.82,.82,.135),(0,0,-.217),.022,2),
    ]
    for x in (-1,1):
        for y in (-1,1):
            button.extend([
                ((.057,.010,.002),(x*.317,y*.344,-.149),.0008,1),
                ((.010,.057,.002),(x*.341,y*.320,-.149),.0008,1),
            ])
    fixture("lab_pressure_pad",[(.075,.088,.10),(.9,.915,.92),(.58,.009,.035)],button,.31,.06)
    frame = [(.045,.066,.099),(.76,.79,.80),(.15,.19,.235)]
    # 每段端面内退半毫米；柱脚处横梁止于立柱侧边，接头不共面。
    def sill_between(left, right):
        width, cx = right-left, (right+left)/2
        return [((width,.25,.312),(cx,-.345,-.344),.004,1),
                ((width,.296,.095),(cx,-.350,-.135),.008,0)]
    pillar = [((.20,.296,.999),(-.40,-.350,0),.006,0)]
    foot = [
        ((.20,.378,.119),(-.40,-.309,-.44),.016,2),
        ((.20,.296,.879),(-.40,-.350,.060),.006,0),
    ]
    fixture("lab_sill",frame,sill_between(-.4995,.4995),.27,.26)
    fixture("lab_mullion",frame,pillar,.27,.26)
    fixture("lab_window_foot",frame,sill_between(-.2995,.4995)+foot,.27,.26)
    grate = [((.44,.28,.014), (0,0,-.493),.006,0)]
    for i in range(10):
        grate.append(((.39,.010,.009),(0,-.111+i*.024,-.481),.002,2))
    fixture("lab_vent",frame,grate,.43,.4)
