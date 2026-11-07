"""编写钻头、激光、镜子、吸盘与复杂活塞的当前 Free 存档用例。"""

from author import block, write_case


def floor(x0=-4, x1=7, z0=-5, z1=5):
    """为桌面实验台铺设石质地板，范围端点均包含。"""
    return [block("stone", x, 0, z) for x in range(x0, x1 + 1) for z in range(z0, z1 + 1)]


def supported_table(x0=-3, x1=4, z0=-3, z1=4):
    """石英斜面顶面不可连接，以碰撞提供静态支撑而不锚定实验结构。"""
    return (floor(x0 - 1, x1 + 1, z0 - 1, z1 + 1)
            + [block("quartz_slope", x, 1, z) for x in range(x0, x1 + 1) for z in range(z0, z1 + 1)])


def expected(position, kind, **fields):
    """声明一个方块的类型及额外响应字段子集。"""
    return {"position": list(position), "expect": {"kind": kind, **fields}}


def material(position):
    """检查运行时生成的材料，不依赖材料资源编号。"""
    return {"position": list(position), "expect": {"layer": "material", "kind_detail": {"type": "material"}}}


def generator(x, y, z):
    """第一回合生成一次材料，测试检查范围内不再次生成。"""
    return block("Generator", x, y, z, settings={"period": 100, "offset": 1, "material": "material_1"})


def laser_power():
    """给原点东向激光提供有独立检测目标的常亮信号。"""
    return [block("Wire", -1, 1, 0), block("Detector", -1, 1, -1, "North"),
            block("Platform", -1, 1, -2)]


def drill_cases():
    """验证钻头延迟销毁材料，并用工厂平台作不可销毁的对照。"""
    blocks = floor() + [block("Drill", 0, 1, 0, "East"), generator(1, 1, 0),
                        block("Drill", 0, 1, 3, "East"), block("Platform", 1, 1, 3)]
    write_case("drill_material_delayed_removal", "08 钻头：材料延迟移除与平台对照",
               "左侧生成器在第1回合开始时吐出材料；同回合钻头挂起销毁，第2回合材料消失。右侧平台始终保留。",
               blocks, [
                   {"turn": 1, "blocks": [material((1, 1, 0)), expected((1, 1, 3), "Platform")]},
                   {"turn": 2, "blocks": [expected((1, 1, 0), "Generator", layer="system"), expected((1, 1, 3), "Platform")]},
               ])


def laser_cases():
    """有电激光当回合摧毁材料，无电激光不工作。"""
    write_case("laser_powered_material_cut", "08 激光：通电后直线切削材料",
               "生成器第1回合开始时吐料，东向通电激光在同回合直接清除材料，发射器与供电装置保留。",
               floor() + laser_power() + [block("Laser", 0, 1, 0, "East"), generator(4, 1, 0)], [
                   {"turn": 1, "blocks": [expected((4, 1, 0), "Generator", layer="system")],
                    "queries": [{"endpoint": "/power?x=0&y=1&z=0", "path": "powered", "equals": True}]},
                   {"turn": 2, "blocks": [expected((4, 1, 0), "Generator", layer="system"), expected((0, 1, 0), "Laser")]},
               ])
    write_case("laser_unpowered_material_survives", "08 激光：无电时材料保留",
               "同样的东向激光没有导线供电，第1回合生成的材料到第4回合仍保留。",
               floor() + [block("Laser", 0, 1, 0, "East"), generator(4, 1, 0)], [
                   {"turn": 1, "blocks": [material((4, 1, 0))]},
                   {"turn": 4, "blocks": [material((4, 1, 0))],
                    "queries": [{"endpoint": "/power?x=0&y=1&z=0", "path": "powered", "equals": False}]},
               ])


def mirror_cases():
    """水平镜将光束转向北，垂直镜把东向光束反射向上。"""
    write_case("mirror_horizontal_turn_and_block", "09 水平镜：转弯与直线路径遮挡",
               "东向激光在北向水平镜处转向北：北侧材料被清除，镜子后方的直线对照材料保留。",
               floor() + laser_power() + [block("Laser", 0, 1, 0, "East"), block("Mirror", 3, 1, 0, "North"),
                                         generator(3, 1, -3), generator(5, 1, 0)], [
                   {"turn": 1, "blocks": [expected((3, 1, -3), "Generator", layer="system"), material((5, 1, 0))]},
                   {"turn": 2, "blocks": [expected((3, 1, -3), "Generator", layer="system"),
                                           material((5, 1, 0)), expected((3, 1, 0), "Mirror")]},
               ])
    write_case("mirror_vertical_upward_cut", "09 垂直镜：向上反射并切削",
               "东向激光经过南向垂直镜转向上方；高处材料下落进入竖直光路后被清除。右侧无激光的材料继续下落。",
               floor() + laser_power() + [block("Laser", 0, 1, 0, "East"), block("VerticalMirror", 3, 1, 0, "South"),
                                         generator(3, 4, 0), generator(6, 4, 0)], [
                   {"turn": 1, "blocks": [expected((3, 4, 0), "Generator", layer="system"), material((6, 3, 0))], "empty": [[3, 3, 0]]},
                   {"turn": 2, "blocks": [expected((3, 4, 0), "Generator", layer="system"), material((6, 2, 0)),
                                           expected((3, 1, 0), "VerticalMirror")], "empty": [[3, 3, 0]]},
               ])


def suction_cases():
    """对照通电吸盘悬挂平台与无电平台下落，并检查连续旋转的独立结构。"""
    base = floor() + [block("stone", 0, 1, 0), block("SuctionCup", 0, 2, 0, "East"),
                      block("Platform", 1, 2, 0)]
    powered = base + [block("stone", -1, 1, 0), block("stone", -1, 1, -1), block("stone", -1, 1, -2),
                      block("Wire", -1, 2, 0), block("Detector", -1, 2, -1, "North"), block("Platform", -1, 2, -2)]
    write_case("suction_powered_suspended_platform", "10 吸盘：通电悬挂独立平台",
               "东向吸盘固定在石柱上，前方平台下方只有空气。常亮信号让平台维持悬挂，且没有并入吸盘结构。",
               powered, [
                   {"turn": 0, "blocks": [expected((1, 2, 0), "Platform", structure={"size": 1})],
                    "queries": [{"endpoint": "/power?x=0&y=2&z=0", "path": "powered", "equals": True}]},
                   {"turn": 3, "blocks": [expected((1, 2, 0), "Platform", structure={"size": 1}), expected((0, 2, 0), "SuctionCup")],
                    "empty": [[1, 1, 0]]},
               ])
    write_case("suction_unpowered_platform_falls", "10 吸盘：无电时不提供粘连",
               "与悬挂用例相同的几何，但不接电。平台在第1回合下落到地板上，吸盘仍在石柱上。",
               base, [
                   {"turn": 0, "blocks": [expected((1, 2, 0), "Platform")]},
                   {"turn": 1, "blocks": [expected((1, 1, 0), "Platform"), expected((0, 2, 0), "SuctionCup")], "empty": [[1, 2, 0]]},
                   {"turn": 3, "blocks": [expected((1, 1, 0), "Platform")]},
               ])
    rotating = floor() + [
        block("Wire", 0, 1, 0), block("Detector", 0, 1, 1, "East"), block("Platform", 1, 1, 1),
        block("Rotator", 0, 2, 0), block("SuctionCup", 0, 3, 0, "East"),
        block("Wire", -1, 3, 0), block("Detector", -2, 3, 0, "South"),
        block("Platform", -2, 3, 1), block("Platform", -1, 3, 1),
        block("Platform", 1, 3, 0), block("Platform", 2, 3, 0),
    ]
    write_case("suction_rotating_two_structures", "10 吸盘：连续旋转保持两块独立结构",
               "底座旋转器与吸盘各自拥有常亮信号。吸盘粘住右侧两格平台旋转四次后回原位；平台结构始终为2格，吸盘结构始终为5格。",
               rotating, [
                   {"turn": 0, "blocks": [expected((0, 3, 0), "SuctionCup", facing="East", structure={"size": 5}),
                                           expected((1, 3, 0), "Platform", structure={"size": 2})]},
                   {"turn": 1, "blocks": [expected((0, 3, 0), "SuctionCup", facing="South", structure={"size": 5}),
                                           expected((0, 3, 1), "Platform", structure={"size": 2}), expected((0, 3, 2), "Platform")],
                    "empty": [[1, 3, 0], [2, 3, 0]]},
                   {"turn": 4, "blocks": [expected((0, 3, 0), "SuctionCup", facing="East", structure={"size": 5}),
                                           expected((1, 3, 0), "Platform", structure={"size": 2}), expected((2, 3, 0), "Platform")]},
               ])


def piston_reverse_case():
    """目标被场景挡住时反推自身一次，伸出后不重复后退。"""
    blocks = supported_table() + [block("Blocker", 0, 2, 0, "East"), generator(1, 2, 0), block("stone", 2, 2, 0)]
    write_case("piston_complex_reverse_against_wall", "11 活塞：顶住固定目标时反推一次",
               "生成器在第1回合产生材料，东侧石块挡住其去路。拦截器正推失败后向西退一格再伸出；之后保持，不继续后退。实验台顶面不粘接。",
               blocks, [
                   {"turn": 0, "blocks": [expected((0, 2, 0), "Blocker"), expected((1, 2, 0), "Generator")]},
                   {"turn": 1, "blocks": [expected((-1, 2, 0), "Blocker"), expected((0, 2, 0), "PusherHead", facing="East"),
                                           material((1, 2, 0))]},
                   {"turn": 3, "blocks": [expected((-1, 2, 0), "Blocker"), expected((0, 2, 0), "PusherHead", facing="East")]},
               ])


def piston_parallel_cases():
    """同向相连双杆在闭合小环中同步推动前半结构。"""
    front = [block("Platform", 1, 2, 0), block("Platform", 1, 2, 1)]
    checks = [
        {"turn": 1, "blocks": [expected((1, 2, 0), "PusherHead", facing="East"),
                                expected((1, 2, 1), "PusherHead", facing="East"),
                                expected((2, 2, 0), "Platform"), expected((2, 2, 1), "Platform")]},
        {"turn": 3, "blocks": [expected((1, 2, 0), "PusherHead"), expected((1, 2, 1), "PusherHead"),
                                expected((2, 2, 0), "Platform"), expected((2, 2, 1), "Platform")]},
    ]
    write_case("piston_complex_same_facing_connected", "11 活塞：同向相连双杆同步推动",
               "两只东向拦截器和两格前平台组成2×2闭环。第1回合两杆本体不动，两格平台一起向东移动一格，两个真实活塞头各占一格。",
               supported_table() + front + [block("Blocker", 0, 2, 0, "East"), block("Blocker", 0, 2, 1, "East")],
               [{"turn": 0, "blocks": [expected((0, 2, 0), "Blocker", structure={"size": 4})]}] + checks)
    powered = [block("Wire", -1, 2, 0), block("Wire", -1, 2, 1), block("Wire", -2, 2, 1),
               block("Detector", -2, 2, 0, "North"), block("Platform", -2, 2, -1)]
    write_case("piston_complex_powered_same_facing_pair", "11 活塞：接线双杆同步正推",
               "两只同向普通活塞通过后方导线接同一传感器。第1回合通电同步伸出，前方两格平台一起移动；之后保持伸出。",
               supported_table() + front + powered + [block("Pusher", 0, 2, 0, "East"), block("Pusher", 0, 2, 1, "East")],
               [{"turn": 0, "queries": [{"endpoint": "/power?x=0&y=2&z=0", "path": "powered", "equals": True},
                                        {"endpoint": "/power?x=0&y=2&z=1", "path": "powered", "equals": True}]}] + checks)


def piston_opposed_head_case():
    """先手推出对向杆，后手再正推已有活塞臂而不是反推自身。"""
    blocks = supported_table(z0=-3, z1=4) + [block("Blocker", 0, 2, 1, "North"), block("Blocker", 0, 2, 0, "South")]
    write_case("piston_complex_push_existing_head", "11 活塞：对向后手推动已有活塞臂",
               "北向拦截器先创建，占先手。第1回合它把南向杆推至z=-1；第2回合南向后手顶住已有头正推，将北向本体推至z=2，自己不反退。",
               blocks, [
                   {"turn": 1, "blocks": [expected((0, 2, 1), "Blocker", facing="North"),
                                           expected((0, 2, -1), "Blocker", facing="South"), expected((0, 2, 0), "PusherHead", facing="North")]},
                   {"turn": 2, "blocks": [expected((0, 2, 2), "Blocker", facing="North"),
                                           expected((0, 2, -1), "Blocker", facing="South"), expected((0, 2, 0), "PusherHead", facing="South"),
                                           expected((0, 2, 1), "PusherHead", facing="North")]},
               ])


def piston_ring_cases():
    """闭环中检查对向局部变形，以及普通活塞未通电时的耦合保持。"""
    ring = [block("Platform", x, y, 0) for x in (-1, 1) for y in (2, 3, 4)]
    ring += [block("Blocker", 0, 2, 0, "West"), block("Blocker", 0, 4, 0, "East")]
    counts = [
        {"endpoint": "/blocks?kind=Blocker", "path": "matched", "equals": 2},
        {"endpoint": "/blocks?kind=Platform", "path": "matched", "equals": 6},
        {"endpoint": "/blocks?kind=PusherHead", "path": "matched", "equals": 2},
        {"endpoint": "/blocks?kind=Blocker", "path": "blocks.0.structure.size", "equals": 8},
        {"endpoint": "/blocks?kind=Blocker", "path": "blocks.1.structure.size", "equals": 8},
    ]
    write_case("piston_complex_opposed_vertical_ring", "11 活塞：对向竖直闭环局部变形",
               "六格平台与上下两只对向拦截器组成竖直3×3环。伸出时应局部变形而不撕裂；两杆都有真实头，环仍是8格工厂结构。",
               supported_table() + ring, [
                   {"turn": 0, "blocks": [expected((0, 2, 0), "Blocker", structure={"size": 8})]},
                   {"turn": 1, "queries": counts},
                   {"turn": 3, "queries": counts},
               ])


def piston_reference_variants():
    """参考玩家现有活塞实验存档的独立板块，另建小档而不修改原档。"""
    chain = [block("Blocker", 0, 2, z, "North") for z in (0, 1, 2)]
    write_case("piston_complex_serial_three_bodies", "11 活塞：三个同向串联不能重叠活塞臂",
               "参考world_2/solutions/solution中x=4,z=-14..-12板块。三个北向拦截器前后串联，先手伸出及后手反推逐回合仲裁；已运动的同伴不能同回合再次被推动。",
               supported_table() + chain, [
                   {"turn": 0, "blocks": [expected((0, 2, 0), "Blocker"), expected((0, 2, 1), "Blocker"), expected((0, 2, 2), "Blocker")]},
                   {"turn": 1, "queries": [{"endpoint": "/blocks?kind=Blocker", "path": "matched", "equals": 3},
                                           {"endpoint": "/blocks?kind=PusherHead", "path": "matched", "equals": 2}]},
                   {"turn": 2, "blocks": [expected((0, 2, -1), "Blocker"), expected((0, 2, 1), "Blocker"), expected((0, 2, 2), "Blocker")],
                    "queries": [{"endpoint": "/blocks?kind=Blocker", "path": "matched", "equals": 3},
                                {"endpoint": "/blocks?kind=PusherHead", "path": "matched", "equals": 2}]},
               ])
    diagonal = [block("Blocker", 0, 2, 0, "East"), block("Blocker", 0, 2, 1, "North"), block("Blocker", 1, 2, 0, "South")]
    write_case("piston_complex_perpendicular_three_bodies", "11 活塞：三只垂直方向级联",
               "参考原存档x=8..9,z=-13..-12的三杆板块，构成东、北、南三个方向的折弯级联。检查全部本体与伸出头保留，防止交叉推挤丢块。",
               supported_table() + diagonal, [
                   {"turn": 0, "blocks": [expected((0, 2, 0), "Blocker", facing="East"), expected((0, 2, 1), "Blocker", facing="North"),
                                           expected((1, 2, 0), "Blocker", facing="South")]},
                   {"turn": 1, "queries": [{"endpoint": "/blocks?kind=Blocker", "path": "matched", "equals": 3},
                                           {"endpoint": "/blocks?kind=PusherHead", "path": "matched", "equals": 2}]},
                   {"turn": 2, "blocks": [expected((0, 2, 0), "Blocker", facing="East"), expected((0, 2, 2), "Blocker", facing="North"),
                                           expected((2, 2, 0), "Blocker", facing="South")],
                    "queries": [{"endpoint": "/blocks?kind=PusherHead", "path": "matched", "equals": 3}]},
               ])
    ring = [block("Platform", x, y, 0) for x in (-1, 1) for y in (2, 3, 4)]
    ring += [block("Platform", 0, 2, 0), block("Blocker", 0, 4, 0, "East")]
    write_case("piston_complex_single_actuator_vertical_ring", "11 活塞：刚性旁路阻止单杆撕裂闭环",
               "参考原存档x=12..14,z=12竖直环。完整平台底边构成刚性旁路，只有顶边单杆驱动，环应保持原形，不能伸头撕裂。对照双驱动环用例。",
               supported_table() + ring, [
                   {"turn": 0, "blocks": [expected((0, 4, 0), "Blocker", structure={"size": 8})]},
                   {"turn": 1, "queries": [{"endpoint": "/blocks?kind=Blocker", "path": "matched", "equals": 1},
                                           {"endpoint": "/blocks?kind=Platform", "path": "matched", "equals": 7},
                                           {"endpoint": "/blocks?kind=PusherHead", "path": "matched", "equals": 0},
                                           {"endpoint": "/blocks?kind=Blocker", "path": "blocks.0.structure.size", "equals": 8}]},
               ])
    mixed = [block("Platform", x, y, 0) for x in (-1, 1) for y in (2, 3, 4)]
    mixed += [block("Pusher", 0, 2, 0, "East"), block("Blocker", 0, 4, 0, "East")]
    write_case("piston_complex_mixed_vertical_ring", "11 活塞：上下同向异种活塞闭环",
               "参考原存档x=12..14,z=14竖直环。上边拦截器无电要伸出，下边普通活塞无电不伸；闭合两侧立柱不应被单杆撕开。",
               supported_table() + mixed, [
                   {"turn": 0, "blocks": [expected((0, 2, 0), "Pusher", structure={"size": 8}), expected((0, 4, 0), "Blocker")]},
                   {"turn": 2, "blocks": [expected((0, 2, 0), "Pusher", structure={"size": 8}), expected((0, 4, 0), "Blocker", structure={"size": 8})],
                    "queries": [{"endpoint": "/blocks?kind=PusherHead", "path": "matched", "equals": 0}]},
               ])
    parallel = [block("Pusher", 0, 2, 0, "East"), block("Blocker", 0, 2, 2, "East")]
    parallel += [block("Platform", 1, 2, z) for z in range(3)]
    write_case("piston_complex_parallel_idle_peer_drag", "11 活塞：同向前列相连时拖动未通电同伴",
               "参考原存档西侧平行双杆板块。两杆前方由三格平台相连，仅拦截器无电伸出；它推进前列时应连带拖走没有动作的普通活塞本体。",
               supported_table() + parallel, [
                   {"turn": 0, "blocks": [expected((0, 2, 0), "Pusher"), expected((0, 2, 2), "Blocker")]},
                   {"turn": 1, "blocks": [expected((1, 2, 0), "Pusher", facing="East"), expected((0, 2, 2), "Blocker"),
                                           expected((1, 2, 2), "PusherHead", facing="East"), expected((2, 2, 0), "Platform"),
                                           expected((2, 2, 1), "Platform"), expected((2, 2, 2), "Platform")], "empty": [[0, 2, 0]]},
               ])


def piston_moving_targets():
    """同回合已因重力或另一活塞运动的目标不得再次被叠加推动。"""
    falling = floor() + [block("quartz_slope", 0, 1, 0), block("Blocker", 0, 2, 0, "East"), generator(1, 2, 0)]
    write_case("piston_complex_falling_target_not_repushed", "11 活塞：不推动正在下落的目标",
               "拦截器稳定在斜面支座上，正面生成器下方悬空。第1回合材料应只向下落一格，不应在同回合再被向东叠加推动。",
               falling, [
                   {"turn": 0, "blocks": [expected((1, 2, 0), "Generator")]},
                   {"turn": 1, "blocks": [material((1, 1, 0)), expected((0, 2, 0), "Blocker")], "empty": [[2, 1, 0]]},
               ])
    crossing = [block("Blocker", -1, 2, 0, "East"), block("Blocker", 0, 2, -1, "South"), block("Platform", 0, 2, 0)]
    write_case("piston_complex_shared_target_one_move_per_turn", "11 活塞：交叉双杆共享目标只移动一次",
               "东向先手与南向后手同时面对同一格平台；先手向东推动后，后手不能把已运动目标再叠加向南。平台应位于(1,2,0)，不能斜移到(1,2,1)。",
               supported_table() + crossing, [
                   {"turn": 0, "blocks": [expected((0, 2, 0), "Platform")]},
                   {"turn": 1, "blocks": [expected((1, 2, 0), "Platform")], "empty": [[1, 2, 1]],
                    "queries": [{"endpoint": "/blocks?kind=Platform", "path": "matched", "equals": 1},
                                {"endpoint": "/blocks?kind=Blocker", "path": "matched", "equals": 2}]},
               ])
    mixed = [block("Platform", x, 2, z) for x in (0, 2) for z in (0, 1, 2)]
    mixed += [block("Blocker", 1, 2, 0, "East"), block("Pusher", 1, 2, 2, "East")]
    write_case("piston_complex_mixed_ring_idle_hold", "11 活塞：混合闭环无电保持耦合",
               "同向拦截器与普通活塞组成8格闭环。无电时前者想伸出、后者保持收回；闭环约束应使两者一起保持，不允许撕裂或独自反退。",
               supported_table() + mixed, [
                   {"turn": 0, "blocks": [expected((1, 2, 0), "Blocker", structure={"size": 8}), expected((1, 2, 2), "Pusher")]},
                   {"turn": 3, "blocks": [expected((1, 2, 0), "Blocker", structure={"size": 8}), expected((1, 2, 2), "Pusher", structure={"size": 8}),
                                           expected((2, 2, 0), "Platform"), expected((2, 2, 2), "Platform")],
                    "queries": [{"endpoint": "/blocks?kind=PusherHead", "path": "matched", "equals": 0}]},
               ])


def piston_periodic_regeneration_case():
    """重复生成材料跨过旧逻辑头号域，检查全部活塞在后续周期仍能动作。"""
    blocks = []
    for row in range(8):
        for column in range(8):
            x, z = column * 7, row * 20
            blocks.extend([
                block("Pusher", x, 2, z, "East"), block("stone", x, 1, z),
                block("Detector", x - 2, 2, z, "East"), block("stone", x - 2, 1, z),
                block("Generator", x - 1, 2, z, settings={"period": 4, "offset": 1, "material": "material_1"}),
                block("Conveyor", x - 1, 1, z, "North"), block("stone", x - 1, 0, z),
                block("Goal", x - 1, 2, z - 1, settings={"material": "material_1"}),
            ])
            for step in range(3):
                blocks.extend([block("Wire", x - step, 2, z + 1), block("stone", x - step, 1, z + 1)])
            for offset in range(16):
                zz = z + offset
                blocks.extend([
                    block("Generator", x + 1, 2, zz, settings={"period": 4, "offset": 1, "material": "material_1"}),
                    block("Goal", x + 2, 2, zz, settings={"material": "material_1"}),
                    block("stone", x + 1, 1, zz), block("stone", x + 2, 1, zz),
                ])
    checkpoints = []
    for turn in (1, 2, 5, 6, 9, 10, 13):
        active = turn % 4 == 1
        checkpoints.append({"turn": turn, "queries": [
            {"endpoint": "/blocks?kind=PusherHead", "path": "matched", "equals": 64 if active else 0},
            {"endpoint": "/blocks?kind=Pusher", "path": "matched", "equals": 64},
            {"endpoint": "/block?x=2&y=2&z=0", "path": "block.acceptor_count", "equals": (turn + 3) // 4},
            {"endpoint": "/block?x=51&y=2&z=140", "path": "block.acceptor_count", "equals": (turn + 3) // 4},
        ]})
    write_case("piston_complex_periodic_regeneration", "11 活塞：64组重复生成焊接材料不串号",
               "64组独立材料脉冲驱动活塞，每4回合新生成一条16格焊接材料并推入验收器。第1、5、9、13回合必须全部64杆伸出，随后全部收回；后续材料身份不能与变形图逻辑头混淆。",
               blocks, checkpoints,
               player={"x": 24.5, "y": 35.0, "z": 175.0, "yaw": 0.0, "pitch": -0.55, "flying": True})


if __name__ == "__main__":
    drill_cases()
    laser_cases()
    mirror_cases()
    suction_cases()
    piston_reverse_case()
    piston_parallel_cases()
    piston_opposed_head_case()
    piston_ring_cases()
    piston_reference_variants()
    piston_moving_targets()
    piston_periodic_regeneration_case()
