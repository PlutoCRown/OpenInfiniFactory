"""基于原型重设计激光器、滚刷机和印花机，使用统一工业 PBR 材质。

先运行 textures/generate_processing_textures.py，再用 Blender 执行本脚本。
可加 -- --only laser（或 roller / stamper）只生成一种设备。
Blender +Y 是工作方向；所有结构位于原先的一格范围内。
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import math
from pathlib import Path
import sys

import bpy
import bmesh
from mathutils import Euler, Vector

# 资源工具根路径供 Blender 复用共享建模、贴图和材质模块。
_TOOLS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(_TOOLS))
from common.bpy_util import apply_mat, apply_transforms, boolean_diff, boolean_union, clear_scene, export_factory_glb, join_objects, mesh_cube, mesh_cylinder, set_active
from common.factory_design import GEOMETRY, atlas_uv
from common.factory_surface import make_atlas_material
from common.paths import FACTORY_BLOCKS
from common.power_port_geom import add_textured_block_port, make_power_port_material
from common.processing_design import LAYOUTS


# 零件记录保存贴图角色、节点分组和圆柱轴向，供统一导出。
@dataclass
class Part:
    """描述一个模型零件的材质和铺图方式。"""

    obj: bpy.types.Object
    role: str | None
    group: str
    axis: int | None = None
    clean_front: bool = False


# 三种机器共享低面零件构造与按真实平面范围铺图的规则。
class Machine:
    """组织设备零件，并将共用 PBR 图格嵌入最终 GLB。"""

    def __init__(self, kind: str) -> None:
        """加载当前设备的六格图集，其他设备的贴图不嵌入本模型。"""
        self.kind = kind
        self.layout = LAYOUTS[kind]
        self.material = make_atlas_material(f"{kind.title()}Surface", FACTORY_BLOCKS / "_shared" / kind, use_occlusion=True)
        self.parts: list[Part] = []
        self.lens_material = None

    def add(self, obj: bpy.types.Object, role: str, group: str, *, axis: int | None = None, clean_front: bool = False) -> bpy.types.Object:
        """登记零件，只有激光镜片使用局部弱自发光。"""
        mat = self.material
        if role == "lens":
            if self.lens_material is None:
                self.lens_material = mat.copy()
                self.lens_material.name = "LaserLens"
                bsdf = next(node for node in self.lens_material.node_tree.nodes if node.type == "BSDF_PRINCIPLED")
                bsdf.inputs["Emission Color"].default_value = (0.60, 0.018, 0.025, 1)
                bsdf.inputs["Emission Strength"].default_value = 0.9
            mat = self.lens_material
        apply_mat(obj, mat)
        apply_transforms(obj)
        self.parts.append(Part(obj, role, group, axis, clean_front))
        return obj

    def box(self, name: str, size: tuple, location: tuple, role: str = "body", group: str = "Part_Body", *, bevel: float = GEOMETRY.edge_bevel, clean_front: bool = False) -> bpy.types.Object:
        """创建有少量轮廓倒角的机壳、支架或压垫。"""
        obj = mesh_cube(name, Vector(size), Vector(location))
        apply_transforms(obj)
        if bevel > 0:
            set_active(obj)
            modifier = obj.modifiers.new("MachinedEdge", "BEVEL")
            modifier.width = bevel
            modifier.segments = 1
            bpy.ops.object.modifier_apply(modifier=modifier.name)
        return self.add(obj, role, group, clean_front=clean_front)

    def cylinder(self, name: str, radius: float, length: float, location: tuple, role: str = "steel", group: str = "Part_Metal", *, axis: str = "Y", vertices: int = 28) -> bpy.types.Object:
        """创建沿工作轴或横轴的低面圆件，侧面使用平滑法线。"""
        rotation = Euler((math.pi / 2, 0, 0)) if axis == "Y" else Euler((0, math.pi / 2, 0))
        obj = mesh_cylinder(name, radius, length, Vector(location), rot=rotation, verts=vertices)
        return self.add(obj, role, group, axis=1 if axis == "Y" else 0)

    def ring(self, name: str, outer: float, inner: float, length: float, location: tuple, role: str, group: str, *, axis: str = "Y", vertices: int = 28) -> bpy.types.Object:
        """圆环保留真实开口与壁厚，内部可容纳轴、压杆或镜片。"""
        obj = self.cylinder(name, outer, length, location, role, group, axis=axis, vertices=vertices)
        rotation = Euler((math.pi / 2, 0, 0)) if axis == "Y" else Euler((0, math.pi / 2, 0))
        cutter = mesh_cylinder("BoreCut", inner, length + 0.04, Vector(location), rot=rotation, verts=vertices)
        boolean_diff(obj, cutter)
        return obj

    def map_part(self, part: Part) -> None:
        """主平面完整铺图，窄倒角与切槽侧壁仅采干净原材质。"""
        if part.role is None:
            return
        obj = part.obj
        mesh = obj.data
        uv = mesh.uv_layers.new(name="UVMap")
        lower = [min(v.co[i] for v in mesh.vertices) for i in range(3)]
        upper = [max(v.co[i] for v in mesh.vertices) for i in range(3)]
        center = [(lo + hi) * 0.5 for lo, hi in zip(lower, upper)]
        for face in mesh.polygons:
            n = face.normal
            role = part.role
            clean = max(abs(component) for component in n) < 0.999
            if role == "orange" and role not in self.layout:
                # 印花机的橙框图格也提供连接衬套的干净橙漆。
                role = "frame"
                clean = True
            if role == "vented":
                role = "vented" if abs(n.x) > 0.999 else "body"
            if part.clean_front and n.y > 0.999:
                clean = True
            if part.axis is not None:
                clean = role in ("body", "vented", "orange", "frame", "dark")
                if abs(n[part.axis]) < 0.95:
                    face.use_smooth = True
            if clean and role in ("body", "vented"):
                role = "clean" if "clean" in self.layout else "body"
            tile = self.layout.index(role)
            normal_axis = max(range(3), key=lambda i: abs(n[i]))
            horizontal, vertical = ((0, 2) if normal_axis == 1 else ((0, 1) if normal_axis == 2 else (1, 2)))
            points = [mesh.vertices[i].co for i in face.vertices]
            lo_u, hi_u = min(co[horizontal] for co in points), max(co[horizontal] for co in points)
            lo_v, hi_v = min(co[vertical] for co in points), max(co[vertical] for co in points)
            for loop_index in face.loop_indices:
                co = mesh.vertices[mesh.loops[loop_index].vertex_index].co
                if part.axis is not None and abs(n[part.axis]) < 0.95:
                    radial = (co.z - center[2], co.y - center[1]) if part.axis == 0 else (-(co.z - center[2]), co.x - center[0])
                    radial_center = (face.center.z - center[2], face.center.y - center[1]) if part.axis == 0 else (-(face.center.z - center[2]), face.center.x - center[0])
                    u = math.atan2(*radial) / math.tau % 1
                    face_u = math.atan2(*radial_center) / math.tau % 1
                    if face_u > 0.75 and u < 0.25:
                        u = 1.0
                    elif face_u < 0.25 and u > 0.75:
                        u = 0.0
                    v = (co[part.axis] - lower[part.axis]) / (upper[part.axis] - lower[part.axis])
                elif part.role in ("frame", "rubber") and n.y > 0.999:
                    u = (upper[0] - co.x) / (upper[0] - lower[0])
                    v = (co.z - lower[2]) / (upper[2] - lower[2])
                else:
                    u = (co[horizontal] - lo_u) / max(hi_u - lo_u, 0.0001)
                    v = (co[vertical] - lo_v) / max(hi_v - lo_v, 0.0001)
                    if (normal_axis == 1 and n.y > 0) or (normal_axis == 2 and n.z < 0) or (normal_axis == 0 and n.x < 0):
                        u = 1 - u
                if clean or (part.role in ("frame", "rubber") and n.y <= 0.999):
                    u, v = 0.40 + u * 0.10, 0.40 + v * 0.10
                uv.data[loop_index].uv = atlas_uv(tile, 3, 2, u, v)

    def export(self) -> None:
        """按功能节点分组导出，并保留独立镜片与原型工作部件名称。"""
        groups: dict[str, list[bpy.types.Object]] = {}
        for part in self.parts:
            self.map_part(part)
            groups.setdefault(part.group, []).append(part.obj)
        for name, objects in groups.items():
            join_objects(name, objects)
        export_factory_glb(FACTORY_BLOCKS / self.kind / "model.glb", export_tangents=True)


def build_laser(machine: Machine) -> None:
    """散热机壳、聚焦筒、真实开口和凹入红镜片围绕格中心发射轴布置。"""
    machine.box("EmitterHousing", (0.78, 0.63, 0.64), (0, -0.15, 0), "vented", bevel=0.018, clean_front=True)
    machine.box("MountingFoot", (0.88, 0.78, 0.10), (0, -0.06, -0.37), "dark", bevel=0.012)
    machine.box("RearServiceCap", (0.68, 0.035, 0.54), (0, -0.466, 0), "body", bevel=0.008)
    machine.ring("FocusCollar", 0.23, 0.135, 0.10, (0, 0.18, 0), "orange", "Part_Orange")
    machine.ring("FocusingTube", 0.17, 0.12, 0.21, (0, 0.315, 0), "steel", "Part_Laser")
    machine.ring("FrontShroud", 0.20, 0.123, 0.10, (0, 0.44, 0), "body", "Part_Laser")
    machine.ring("OpticalRetainer", 0.132, 0.107, 0.018, (0, 0.476, 0), "steel", "Part_Laser")
    machine.cylinder("RedOptic", 0.109, 0.018, (0, 0.459, 0), "lens", "Part_Lens", vertices=32)
    port = add_textured_block_port("Power", Vector((0, -0.15, 0.336)), "+Z", make_power_port_material("block"))
    machine.parts.append(Part(port, None, "Part_Power"))


def build_roller(machine: Machine) -> None:
    """裸露双导轨与一体圆头轴承臂支撑横轴，移除无功能的橙色装饰。"""
    body = machine.box("PaintUnit", (0.96, 0.62, 0.94), (0, -0.19, 0), bevel=0.012, clean_front=True)
    for side in (-1, 1):
        x = side * 0.38
        boolean_diff(body, mesh_cube("GuidePocket", Vector((0.115, 0.12, 0.72)), Vector((x, 0.105, 0))))
        machine.box(f"Rail_{side}", (0.065, 0.050, 0.66), (x, 0.095, 0), "steel", "Part_Metal", bevel=0.003)
        # 圆头与滑臂布尔合并，轴心被支架完整包围，不再悬在矩形臂的前缘。
        carriage = machine.box(f"BearingCarriage_{side}", (0.105, 0.255, 0.12), (x, 0.2025, 0), "orange", "Part_Signal", bevel=0)
        head = mesh_cylinder("BearingNose", 0.068, 0.105, Vector((x, 0.345, 0)), rot=Euler((0, math.pi / 2, 0)), verts=16)
        boolean_union(carriage, head)
        bore = mesh_cylinder("BearingBore", 0.043, 0.14, Vector((x, 0.345, 0)), rot=Euler((0, math.pi / 2, 0)), verts=16)
        boolean_diff(carriage, bore)
        set_active(carriage)
        edge = carriage.modifiers.new("BearingArmEdge", "BEVEL")
        edge.width = 0.003
        edge.segments = 1
        bpy.ops.object.modifier_apply(modifier=edge.name)
        for face in carriage.data.polygons:
            if abs(face.normal.x) < 0.01 and face.center.y > 0.33:
                face.use_smooth = True
        # 同轴衬套穿过支架，内侧接滚筒端圈，外侧端盖封住横轴。
        machine.ring(f"BearingInsert_{side}", 0.0435, 0.028, 0.113, (x, 0.345, 0), "dark", "Part_Axle", axis="X", vertices=16)
        machine.cylinder(f"BearingCap_{side}", 0.037, 0.018, (side * 0.445, 0.345, 0), "steel", "Part_Axle", axis="X", vertices=20)
        machine.cylinder(f"DrumCollar_{side}", 0.060, 0.022, (side * 0.319, 0.345, 0), "dark", "Part_Axle", axis="X", vertices=24)
    machine.cylinder("RollerShaft", 0.028, 0.892, (0, 0.345, 0), "steel", "Part_Axle", axis="X", vertices=20)
    drum = machine.cylinder("FabricRoller", 0.145, 0.62, (0, 0.345, 0), "fiber", "Part_Brush", axis="X", vertices=40)
    # 圆柱工作面独立换图案，两端仍保留原织物材质，运行时一起绕横轴转动。
    caps = drum.copy()
    caps.data = drum.data.copy()
    caps.name = "RollerEndFaces"
    bpy.context.collection.objects.link(caps)
    for obj, keep_caps in ((drum, False), (caps, True)):
        bm = bmesh.new()
        bm.from_mesh(obj.data)
        bmesh.ops.delete(bm, geom=[face for face in bm.faces if (abs(face.normal.x) > 0.99) != keep_caps], context="FACES")
        bmesh.ops.delete(bm, geom=[vert for vert in bm.verts if not vert.link_faces], context="VERTS")
        bm.to_mesh(obj.data)
        bm.free()
    machine.add(caps, "fiber", "Part_BrushEnds", axis=0)


def build_stamper(machine: Machine) -> None:
    """四导柱和中央压杆连接可更换的前端压印头，黑色压垫藏边贴框。"""
    machine.box("PressHousing", (0.88, 0.51, 0.88), (0, -0.225, 0), bevel=0.014, clean_front=True)
    machine.box("RearCap", (0.80, 0.035, 0.80), (0, -0.475, 0), "body", bevel=0.006)
    for sx in (-1, 1):
        for sz in (-1, 1):
            x, z = sx * 0.34, sz * 0.34
            machine.cylinder(f"GuidePost_{sx}_{sz}", 0.032, 0.32, (x, 0.16, z), "steel", "Part_Mechanism", vertices=16)
            machine.ring(f"GuideBushing_{sx}_{sz}", 0.059, 0.033, 0.065, (x, 0.0475, z), "orange", "Part_Frame")
    machine.cylinder("RamBody", 0.17, 0.16, (0, 0.065, 0), "dark", "Part_Mechanism")
    machine.cylinder("PressPiston", 0.11, 0.20, (0, 0.22, 0), "steel", "Part_Mechanism")
    frame = machine.box("PlatenCassette", (0.90, 0.10, 0.90), (0, 0.35, 0), "frame", "Part_Frame", bevel=0.006)
    boolean_diff(frame, mesh_cube("RubberPocket", Vector((0.73, 0.05, 0.73)), Vector((0, 0.397, 0))))
    machine.box("StampPad", (0.738, 0.022, 0.738), (0, 0.378, 0), "rubber", "Part_StampFace", bevel=0.001)
    for side in (-1, 1):
        machine.box(f"CassetteLatch_{side}", (0.075, 0.065, 0.15), (side * 0.45, 0.346, 0), "steel", "Part_Mechanism", bevel=0.005)


def generate_one(kind: str) -> None:
    """生成指定设备，供独立命令和旧批量入口共同调用。"""
    clear_scene()
    machine = Machine(kind)
    {"laser": build_laser, "roller": build_roller, "stamper": build_stamper}[kind](machine)
    machine.export()


def main() -> None:
    """默认更新三种精细模型，也允许指定一个设备生成。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only", choices=tuple(LAYOUTS))
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    for kind in (args.only,) if args.only else LAYOUTS:
        generate_one(kind)


if __name__ == "__main__":
    main()
