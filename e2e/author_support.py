"""编写连接、支撑与传送带的独立人工检查场景，不包含旧版测试场景。"""

from author import block, write_case


def expect_block(position, kind="Platform", **fields):
    """为明确坐标声明方块种类和需要核对的结构字段。"""
    return {"position": list(position), "expect": {"kind": kind, **fields}}


def checkpoint(turn, blocks, empty=()):
    """生成指定绝对回合的方块和空格断言。"""
    result = {"turn": turn, "blocks": blocks}
    if empty:
        result["empty"] = [list(position) for position in empty]
    return result


def write_support_cases():
    """用悬臂和落地对照区分连接锚定与整块结构的重力。"""
    chain = [block("Platform", x, 3, 0) for x in range(3)]
    write_case(
        "support_side_anchor", "01 连接：侧面锚定的悬臂",
        "三块相连平台仅左端贴住石块，整条悬臂应保持在高度 3；连接不是逐块单独支撑。",
        [block("stone", -1, 3, 0), *chain],
        [checkpoint(turn, [expect_block((x, 3, 0), structure={"anchored": True, "size": 3})
                           for x in range(3)], [(2, 2, 0)]) for turn in (0, 1, 4)],
    )
    write_case(
        "support_falling_connected", "02 支撑：相连结构一起落地",
        "没有侧面锚点的三块平台保持连接，每回合整体下落一格，第二回合落到石基后不再下落。",
        [*[block("stone", x, 0, 0) for x in range(3)], *chain],
        [checkpoint(0, [expect_block((x, 3, 0), structure={"anchored": False, "size": 3})
                        for x in range(3)]),
         checkpoint(1, [expect_block((x, 2, 0), structure={"size": 3}) for x in range(3)],
                    [(x, 3, 0) for x in range(3)]),
        checkpoint(2, [expect_block((x, 1, 0), structure={"anchored": False, "size": 3})
                        for x in range(3)], [(x, 2, 0) for x in range(3)]),
         checkpoint(4, [expect_block((x, 1, 0), structure={"anchored": False, "size": 3})
                        for x in range(3)])],
    )


def write_conveyor_support_cases():
    """用接触面与长货物检查传送带支撑不会变成刚性连接。"""
    write_case(
        "conveyor_top_separation", "03 传送带：顶面支撑但不连接",
        "固定传送带托住上方独立平台并向东送出；平台离开支撑后下落，传送带本体不跟随。",
        [block("stone", 0, 0, 1), block("Conveyor", 0, 0, 0, "East"), block("Platform", 0, 1, 0)],
        [checkpoint(0, [expect_block((0, 0, 0), "Conveyor", structure={"anchored": True, "size": 1}),
                        expect_block((0, 1, 0), structure={"anchored": False, "size": 1})]),
         checkpoint(1, [expect_block((0, 0, 0), "Conveyor"), expect_block((1, 1, 0))], [(0, 1, 0)]),
         checkpoint(2, [expect_block((0, 0, 0), "Conveyor"), expect_block((1, 0, 0))], [(1, 1, 0)])],
    )
    belts = [block("Conveyor", x, 0, 0, "East") for x in range(4)]
    cargo = [block("Platform", x, 1, 0) for x in range(3)]
    write_case(
        "conveyor_overhang_support", "04 传送带：悬空货物整体支撑",
        "三格相连长货物经过四格传送带。第三回合只剩左端接触传送带时仍保持水平；第四回合全部离开，第五回合才整体下落。",
        [block("stone", -1, 0, 0), *belts, *cargo],
        [checkpoint(0, [expect_block((x, 1, 0), structure={"anchored": False, "size": 3}) for x in range(3)]),
         checkpoint(1, [expect_block((x, 1, 0)) for x in range(1, 4)], [(0, 1, 0)]),
         checkpoint(3, [expect_block((x, 1, 0), structure={"size": 3}) for x in range(3, 6)]),
         checkpoint(4, [expect_block((x, 1, 0)) for x in range(4, 7)], [(3, 1, 0)]),
         checkpoint(5, [expect_block((x, 0, 0), structure={"size": 3}) for x in range(4, 7)],
                    [(x, 1, 0) for x in range(4, 7)])],
    )


def write_conveyor_reverse_cases():
    """分别检查固定顶面反推、闭环自推和反向传送带的底面工作。"""
    write_case(
        "conveyor_reverse_against_scene", "05 传送带：固定顶面反推本体",
        "东向传送带顶着不可移动石块，顶面不与石块连接，因此反向向西移动一格，失去接触后停止。",
        [block("stone", 0, 1, 0), block("Conveyor", 0, 0, 0, "East")],
        [checkpoint(0, [expect_block((0, 0, 0), "Conveyor", structure={"anchored": False, "size": 1})]),
         checkpoint(1, [expect_block((-1, 0, 0), "Conveyor")], [(0, 0, 0)]),
         checkpoint(3, [expect_block((-1, 0, 0), "Conveyor")], [(0, 0, 0)])],
    )
    write_case(
        "conveyor_self_push_loop", "06 传送带：同结构闭环自推",
        "三块平台从侧面绕到传送带上方，四块组成同一结构。东向传送带持续带整坨向西自推，每回合只移动一格。",
        [block("Conveyor", 0, 0, 0, "East"), block("Platform", 1, 0, 0),
         block("Platform", 1, 1, 0), block("Platform", 0, 1, 0)],
        [checkpoint(0, [expect_block((0, 0, 0), "Conveyor", structure={"anchored": False, "size": 4})]),
         checkpoint(1, [expect_block((-1, 0, 0), "Conveyor"), expect_block((0, 0, 0)),
                        expect_block((-1, 1, 0)), expect_block((0, 1, 0))], [(1, 0, 0), (1, 1, 0)]),
         checkpoint(3, [expect_block((-3, 0, 0), "Conveyor", structure={"size": 4}),
                        expect_block((-2, 0, 0)), expect_block((-3, 1, 0)), expect_block((-2, 1, 0))],
                    [(0, 0, 0), (0, 1, 0)])],
    )
    write_case(
        "conveyor_reverse_bottom_face", "07 反向传送带：底面搬运",
        "反向传送带顶面固定在石块上，底面与平台接触但不连接；东向反向传送带把下方平台向西送出。",
        [block("stone", 0, 2, 0), block("ReverseConveyor", 0, 1, 0, "East"), block("Platform", 0, 0, 0)],
        [checkpoint(0, [expect_block((0, 1, 0), "ReverseConveyor", structure={"anchored": True, "size": 1}),
                        expect_block((0, 0, 0), structure={"anchored": False, "size": 1})]),
         checkpoint(1, [expect_block((0, 1, 0), "ReverseConveyor"), expect_block((-1, 0, 0))], [(0, 0, 0)]),
         checkpoint(3, [expect_block((0, 1, 0), "ReverseConveyor"), expect_block((-1, 0, 0))])],
    )


def write_conveyor_priority_cases():
    """在历史次数相同时，分别隔离 X、Y、Z 优先级并检查受阻回退。"""
    write_case(
        "conveyor_priority_x", "08 方向冲突：较大 X 优先",
        "两格长货物同时压住东向与北向传送带。北向带的 X 较大，第一回合应整块向北，不能拆开或同时走两个方向。",
        [block("stone", 0, 0, 1), block("stone", 1, 0, 1),
         block("Conveyor", 0, 0, 0, "East"), block("Conveyor", 1, 0, 0, "North"),
         block("Platform", 0, 1, 0), block("Platform", 1, 1, 0)],
        [checkpoint(0, [expect_block((0, 1, 0), structure={"size": 2}), expect_block((1, 1, 0))]),
         checkpoint(1, [expect_block((0, 1, -1), structure={"size": 2}), expect_block((1, 1, -1))],
                    [(0, 1, 0), (1, 1, 0), (2, 1, 0)])],
    )
    cargo = [block("Platform", 0, 1, 0), *[block("Platform", 0, 2, z) for z in range(4)]]
    write_case(
        "conveyor_priority_y", "09 方向冲突：同 X 时较大 Y 优先",
        "阶梯状五格货物同时接触高低两条相反方向的带，X 相同而高带 Y 较大，因此首回合向西；货物保持五格连通。",
        [block("stone", -1, 0, 0), block("stone", -1, 1, 3),
         block("Conveyor", 0, 0, 0, "East"), block("Conveyor", 0, 1, 3, "West"), *cargo],
        [checkpoint(0, [expect_block((0, 1, 0), structure={"anchored": False, "size": 5})]),
         checkpoint(1, [expect_block((-1, 1, 0), structure={"size": 5}),
                        *[expect_block((-1, 2, z)) for z in range(4)]],
                    [(0, 1, 0), (0, 2, 0), (0, 2, 3)])],
    )
    write_case(
        "conveyor_priority_z", "10 方向冲突：同 X/Y 时较大 Z 优先",
        "两格货物压住同 X/Y 的两条相反方向传送带。Z 较大的西向带优先，第一回合向西平移一格。",
        [block("stone", 0, 0, 2), block("Conveyor", 0, 0, 0, "East"),
         block("Conveyor", 0, 0, 1, "West"), block("Platform", 0, 1, 0), block("Platform", 0, 1, 1)],
        [checkpoint(0, [expect_block((0, 1, 0), structure={"size": 2})]),
         checkpoint(1, [expect_block((-1, 1, 0), structure={"size": 2}), expect_block((-1, 1, 1))],
                    [(0, 1, 0), (0, 1, 1)])],
    )
    write_case(
        "conveyor_priority_blocked_fallback", "11 方向冲突：优先方向受阻后回退",
        "较大 X 的北向带被固定传感器工作面挡住，货物不能连接到该面。北向失败后应整块采用另一条带的东向运动。",
        [block("stone", 0, 0, 1), block("stone", 1, 0, 1), block("stone", 1, 1, -2),
         block("Detector", 1, 1, -1, "South"), block("Conveyor", 0, 0, 0, "East"),
         block("Conveyor", 1, 0, 0, "North"), block("Platform", 0, 1, 0), block("Platform", 1, 1, 0)],
        [checkpoint(0, [expect_block((0, 1, 0), structure={"anchored": False, "size": 2}),
                        expect_block((1, 1, -1), "Detector", structure={"anchored": True})]),
         checkpoint(1, [expect_block((1, 1, 0), structure={"size": 2}), expect_block((2, 1, 0)),
                        expect_block((1, 1, -1), "Detector")], [(0, 1, 0)])],
    )


if __name__ == "__main__":
    write_support_cases()
    write_conveyor_support_cases()
    write_conveyor_reverse_cases()
    write_conveyor_priority_cases()
