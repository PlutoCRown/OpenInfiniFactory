"""创建焊接器、传感器、电线和基础活塞的标准自由模式测试存档。"""

from author import block, write_case


def floor(x0, x1, z0, z1):
    """铺设静态观察地板；需要移动的工厂块另用非连接工作面支撑。"""
    return [block("stone", x, 0, z) for x in range(x0, x1 + 1) for z in range(z0, z1 + 1)]


def expect_block(position, kind=None, **fields):
    """声明只比较相关字段的方块断言。"""
    if kind is not None:
        fields["kind"] = kind
    return {"position": list(position), "expect": fields}


def power(position, powered):
    """查询指定导线或设备所在网络的通电状态。"""
    x, y, z = position
    return {"endpoint": f"/power?x={x}&y={y}&z={z}", "path": "powered", "equals": powered}


def generator(x, z, period=31):
    """只在首回合生成材料，长周期方便人工单步观察。"""
    return block("Generator", x, 2, z, settings={"period": period, "offset": 1, "material": "material_1"})


def weld_lane(x, paired=True, downward=False):
    """让两份独立生成的材料经过传送带进入相邻焊点，排除共生成自动焊接。"""
    blocks = []
    for i in range(2):
        xx = x + i
        blocks.extend([
            generator(xx, 0, 31 + 6 * i),
            block("Conveyor", xx, 1, 0, "South"),
            block("stone", xx, 1, 1),
            block("stone", xx, 1, 2),
        ])
        if not paired and i == 1:
            continue
        if downward:
            blocks.extend([
                block("stone", xx, 2, 2),
                block("stone", xx, 3, 2),
                block("DownWelder", xx, 3, 1),
            ])
        else:
            blocks.append(block("Welder", xx, 2, 2, "North"))
    return blocks


def create_welding_cases():
    """生成双焊点与单焊点对照，以及向下焊接的独立场景。"""
    blocks = floor(-2, 8, -2, 4) + weld_lane(0) + weld_lane(5, paired=False)
    write_case(
        "weld_pair_control", "05 焊接：双焊点与单焊点对照",
        "左侧两个不同周期生成器在第1回合同时输出，材料被送到双焊点后必须焊成两格结构；右侧只有一个焊点，材料虽相邻仍须分离。第3回合两组结果保持。",
        blocks,
        [{"turn": turn, "blocks": [
            expect_block((0, 2, 1), kind_detail={"type": "material"}, structure={"size": 2}),
            expect_block((1, 2, 1), kind_detail={"type": "material"}, structure={"size": 2}),
            expect_block((5, 2, 1), kind_detail={"type": "material"}, structure={"size": 1}),
            expect_block((6, 2, 1), kind_detail={"type": "material"}, structure={"size": 1}),
        ]} for turn in (1, 3)],
    )
    write_case(
        "weld_down_pair", "05 焊接：向下焊接器",
        "两台向下焊接器由后方石柱固定。两份不同周期生成的材料在第1回合从传送带进入下方相邻焊点，必须形成两格焊接结构，且第3回合保持。",
        floor(-2, 4, -2, 4) + weld_lane(0, downward=True),
        [{"turn": turn, "blocks": [
            expect_block((0, 2, 1), kind_detail={"type": "material"}, structure={"size": 2}),
            expect_block((1, 2, 1), kind_detail={"type": "material"}, structure={"size": 2}),
            expect_block((0, 3, 1), "DownWelder"),
            expect_block((1, 3, 1), "DownWelder"),
        ]} for turn in (1, 3)],
    )


def create_sensor_cases():
    """比较可检测目标、不可检测目标及材料经过时的瞬时通断。"""
    blocks = floor(-3, 14, -2, 3)
    for x, target in ((0, "Platform"), (4, "Conveyor"), (8, "stone")):
        blocks.extend([
            block("Detector", x, 1, 0, "East"),
            block(target, x + 1, 1, 0),
            block("Wire", x - 1, 1, 0),
        ])
    blocks.extend([
        block("DownDetector", 12, 2, 0),
        block("Platform", 12, 1, 0),
        block("Wire", 11, 2, 0),
        block("stone", 11, 1, 0),
    ])
    write_case(
        "sensor_target_matrix", "06 传感器：检测目标对照",
        "从左到右依次检测平台、传送带、地形方块；只有平台应使导线通电。最右侧向下传感器检测下方平台，应通电。开始前和第3回合都检查，所有电路彼此隔离。",
        blocks,
        [{"turn": turn, "queries": [
            power((-1, 1, 0), True), power((3, 1, 0), False),
            power((7, 1, 0), False), power((11, 2, 0), True),
        ]} for turn in (0, 3)],
        player={"x": 6.5, "y": 7.5, "z": 14.5, "yaw": 0.0, "pitch": -0.35, "flying": True},
    )
    blocks = floor(-4, 3, -2, 6) + [generator(0, 0)]
    blocks += [block("Conveyor", 0, 1, z, "South") for z in range(5)]
    blocks += [
        block("Detector", -1, 2, 1, "East"),
        block("Wire", -2, 2, 1), block("stone", -2, 1, 1),
        block("DownDetector", 0, 3, 3), block("Wire", -1, 3, 3),
        block("stone", -1, 1, 3), block("stone", -1, 2, 3),
    ]
    write_case(
        "sensor_material_pulse", "06 传感器：材料经过时通断",
        "一份材料由南向传送带逐回合运输。侧面传感器只在第1回合末检测到材料；向下传感器只在第3回合末检测到材料。离开工作格后必须立即断电。",
        blocks,
        [
            {"turn": 0, "queries": [power((-2, 2, 1), False), power((-1, 3, 3), False)]},
            {"turn": 1, "blocks": [expect_block((0, 2, 1), kind_detail={"type": "material"})],
             "queries": [power((-2, 2, 1), True), power((-1, 3, 3), False)]},
            {"turn": 2, "blocks": [expect_block((0, 2, 2), kind_detail={"type": "material"})],
             "queries": [power((-2, 2, 1), False), power((-1, 3, 3), False)]},
            {"turn": 3, "blocks": [expect_block((0, 2, 3), kind_detail={"type": "material"})],
             "queries": [power((-2, 2, 1), False), power((-1, 3, 3), True)]},
            {"turn": 4, "blocks": [expect_block((0, 2, 4), kind_detail={"type": "material"})],
             "queries": [power((-2, 2, 1), False), power((-1, 3, 3), False)]},
        ],
    )


def piston_station(gap=False, pulse=False):
    """固定活塞本体并用未通电旋转器的非连接顶面支撑前方平台，导线从侧面供电。"""
    blocks = floor(-4, 4, -3, 3)
    blocks += [
        block("Pusher", 0, 2, 0, "East"), block("stone", 0, 1, 0),
        block("Platform", 1, 2, 0), block("Rotator", 1, 1, 0), block("Rotator", 2, 1, 0),
        block("Detector", -2, 2, 0, "East"), block("stone", -2, 1, 0),
        block("Wire", -2, 2, 1), block("Wire", 0, 2, 1),
    ]
    if not gap:
        blocks.append(block("Wire", -1, 2, 1))
    if pulse:
        blocks += [generator(-1, 0), block("Conveyor", -1, 1, 0, "North")]
        blocks += [block("Conveyor", -1, 1, z, "North") for z in (-1, -2)]
    else:
        blocks += [block("Platform", -1, 2, 0), block("stone", -1, 1, 0)]
    return blocks


def create_wire_piston_cases():
    """生成持续供电、断线反例以及脉冲供电后收回三个场景。"""
    write_case(
        "wire_connected_pusher", "07 电线活塞：连通供电并保持伸出",
        "左侧传感器检测固定平台，三格导线从侧面给活塞供电。第1回合推出前方平台一格；持续供电到第3回合不能再次推进。平台下方是未通电旋转器的非连接顶面，避免地形锚定和额外位移。",
        piston_station(),
        [{"turn": turn, "blocks": [
            expect_block((0, 2, 0), "Pusher"), expect_block((1, 2, 0), "PusherHead"),
            expect_block((2, 2, 0), "Platform"),
        ], "queries": [power((0, 2, 0), True)]} for turn in (1, 3)],
    )
    write_case(
        "wire_gap_pusher_idle", "07 电线活塞：断线不能供电",
        "与连通电路对照，仅移除中间一格导线。传感器一侧导线有电，活塞一侧无电；第1与第3回合活塞都不能伸出，平台必须留在身前。",
        piston_station(gap=True),
        [{"turn": turn, "blocks": [
            expect_block((0, 2, 0), "Pusher"), expect_block((1, 2, 0), "Platform"),
        ], "empty": [[2, 2, 0]], "queries": [power((-2, 2, 1), True), power((0, 2, 0), False)]}
         for turn in (1, 3)],
    )
    write_case(
        "piston_basic_pulse_retract", "07 活塞：材料触发后伸出并收回",
        "第1回合初生成的材料使传感器触发活塞，随后材料被北向传送带送离。第1回合末平台已被推出且网络已断电；第2回合活塞收回并拉回初始绑定的平台，第3回合保持。",
        piston_station(pulse=True),
        [
            {"turn": 0, "blocks": [expect_block((1, 2, 0), "Platform")],
             "queries": [power((0, 2, 0), False)]},
            {"turn": 1, "blocks": [expect_block((1, 2, 0), "PusherHead"), expect_block((2, 2, 0), "Platform")],
             "queries": [power((0, 2, 0), False)]},
            {"turn": 2, "blocks": [expect_block((1, 2, 0), "Platform")], "empty": [[2, 2, 0]],
             "queries": [power((0, 2, 0), False)]},
            {"turn": 3, "blocks": [expect_block((1, 2, 0), "Platform")], "empty": [[2, 2, 0]]},
        ],
    )


if __name__ == "__main__":
    create_welding_cases()
    create_sensor_cases()
    create_wire_piston_cases()
