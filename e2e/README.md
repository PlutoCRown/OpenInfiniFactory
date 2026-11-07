# 自由存档自动化测试

每个 `saves/<id>/` 都是可以在游戏里正常打开、编辑、保存的 Free 存档。
`meta.json` 和 `blocks.bin` 是唯一的初始世界数据；`test.json` 只保存指定回合的预期状态，不另外维护一份方块场景。
这些用例根据当前模拟规则新建，没有恢复已删除的历史 fixture。

## 进入游戏检查

在仓库根目录执行：

```bash
# 查看全部测试存档，自由选择并开始模拟
cargo run -- --saves-dir=e2e/saves

# 直接进入某个测试存档
cargo run -- --saves-dir=e2e/saves --load-save=conveyor_self_push_loop
```

同样可以直接运行编译后的 `target/debug/oif`，参数不变。
测试列表和普通列表共用界面与存档功能；保存世界不会改写 `test.json`。
默认的界面与窗口配置单独保存在该集合的 `config.ron`，可用 `--config=其他路径` 覆盖。

## 自动运行

需要 Python 3 和已编译的无头调试程序，不需要 Bun、Node 或第三方 Python 包：

```bash
cargo build --bin oif-debug-http
python3 e2e/run.py

# 只运行指定用例，可重复传入 --case
python3 e2e/run.py --case conveyor_self_push_loop

# 指定其他构建产物或存档集合
python3 e2e/run.py --binary=target/release/oif-debug-http --saves-dir=e2e/saves

# 不启动游戏，仅检查用例配置
python3 e2e/run.py --validate-only
python3 -m unittest discover -s e2e -p 'test_*.py'
```

运行器为每轮测试启动独立的本机无头服务，自动选择空闲端口，并使用临时配置。
每个用例重新加载初始存档，从第 0 回合开始模拟；检查点采用绝对回合数，并检查实际回合数。
任何断言失败会输出存档名、回合和实际状态，进程以非零状态退出；模拟结果不写回初始存档。
结束时只清理自己启动的子进程。

## 预期状态配置

`test.json` 示例：

```json
{
  "version": 1,
  "name": "平台落地",
  "description": "平台每回合下落一格，第 2 回合落在地面上，此后保持稳定。",
  "checkpoints": [
    {
      "turn": 0,
      "blocks": [
        {"position": [0, 3, 0], "expect": {"kind": "Platform", "layer": "factory"}}
      ]
    },
    {
      "turn": 2,
      "blocks": [
        {"position": [0, 1, 0], "expect": {"kind": "Platform"}}
      ],
      "empty": [[0, 3, 0]]
    }
  ]
}
```

- `turn` 是从开局起算的绝对回合数，必须从非负数开始并严格递增。
- `blocks` 检查指定坐标的方块。`expect` 递归匹配声明的字段，支持种类、朝向、结构、焊接关系等 `/block` 返回的状态。
- `empty` 检查指定坐标没有方块，适合验证移动、钻切和激光销毁。
- `queries` 检查其他只读调试状态。例如 `{"endpoint":"/power?x=0&y=1&z=0","path":"powered","equals":true}` 检查电信号；`{"endpoint":"/acceptors","path":"acceptors.0.count","equals":1}` 检查验收结果。

可查询 `/status`、`/block`、`/blocks`、`/power`、`/structure`、`/acceptors`。
`path` 使用点分隔对象字段，数组用数字下标；`equals` 也支持对象字段子集。
所有检查点的断言都满足才算用例通过。

## 添加与编辑用例

用 `--saves-dir=e2e/saves` 启动，在列表中新建自由存档，搭建并保存初始世界，再在同目录添加 `test.json`。
材料属于运行时状态，不保存到 Free 存档里；需要材料的场景应配置生成器在模拟时产生。
保存模拟中的世界会使用模拟开始前的初始快照，与普通 Free 存档一致。

`author.py` 和分组 `author_*.py` 是初建场景的编写工具，会覆盖对应存档文件。
正常检查、运行自动测试和用游戏编辑存档都不需要重新生成场景。

## 当前用例索引

独立下落的结构先登记本回合运动，活塞不得再次卷入；活塞自身结构仍先尝试形变，失败后才回退到重力。这样同时覆盖“下落物不可再推”和闭环活塞自身的形变。

活塞用例参考了现有 `saves/world_2/solutions/solution` 中的独立板块，另按当前规则补充分支与对照。原始玩家存档没有修改。

| 存档目录 ID | 游戏中的显示名 |
|---|---|
| `conveyor_overhang_support` | 04 传送带：悬空货物整体支撑 |
| `conveyor_priority_blocked_fallback` | 11 方向冲突：优先方向受阻后回退 |
| `conveyor_priority_x` | 08 方向冲突：较大 X 优先 |
| `conveyor_priority_y` | 09 方向冲突：同 X 时较大 Y 优先 |
| `conveyor_priority_z` | 10 方向冲突：同 X/Y 时较大 Z 优先 |
| `conveyor_reverse_against_scene` | 05 传送带：固定顶面反推本体 |
| `conveyor_reverse_bottom_face` | 07 反向传送带：底面搬运 |
| `conveyor_self_push_loop` | 06 传送带：同结构闭环自推 |
| `conveyor_top_separation` | 03 传送带：顶面支撑但不连接 |
| `drill_material_delayed_removal` | 08 钻头：材料延迟移除与平台对照 |
| `laser_powered_material_cut` | 08 激光：通电后直线切削材料 |
| `laser_unpowered_material_survives` | 08 激光：无电时材料保留 |
| `mirror_horizontal_turn_and_block` | 09 水平镜：转弯与直线路径遮挡 |
| `mirror_vertical_upward_cut` | 09 垂直镜：向上反射并切削 |
| `piston_basic_pulse_retract` | 07 活塞：材料触发后伸出并收回 |
| `piston_complex_falling_target_not_repushed` | 11 活塞：不推动正在下落的目标 |
| `piston_complex_mixed_ring_idle_hold` | 11 活塞：混合闭环无电保持耦合 |
| `piston_complex_mixed_vertical_ring` | 11 活塞：上下同向异种活塞闭环 |
| `piston_complex_opposed_vertical_ring` | 11 活塞：对向竖直闭环局部变形 |
| `piston_complex_parallel_idle_peer_drag` | 11 活塞：同向前列相连时拖动未通电同伴 |
| `piston_complex_periodic_regeneration` | 11 活塞：64组重复生成焊接材料不串号 |
| `piston_complex_perpendicular_three_bodies` | 11 活塞：三只垂直方向级联 |
| `piston_complex_powered_same_facing_pair` | 11 活塞：接线双杆同步正推 |
| `piston_complex_push_existing_head` | 11 活塞：对向后手推动已有活塞臂 |
| `piston_complex_reverse_against_wall` | 11 活塞：顶住固定目标时反推一次 |
| `piston_complex_same_facing_connected` | 11 活塞：同向相连双杆同步推动 |
| `piston_complex_serial_three_bodies` | 11 活塞：三个同向串联不能重叠活塞臂 |
| `piston_complex_shared_target_one_move_per_turn` | 11 活塞：交叉双杆共享目标只移动一次 |
| `piston_complex_single_actuator_vertical_ring` | 11 活塞：刚性旁路阻止单杆撕裂闭环 |
| `sensor_material_pulse` | 06 传感器：材料经过时通断 |
| `sensor_target_matrix` | 06 传感器：检测目标对照 |
| `suction_powered_suspended_platform` | 10 吸盘：通电悬挂独立平台 |
| `suction_rotating_two_structures` | 10 吸盘：连续旋转保持两块独立结构 |
| `suction_unpowered_platform_falls` | 10 吸盘：无电时不提供粘连 |
| `support_falling_connected` | 02 支撑：相连结构一起落地 |
| `support_side_anchor` | 01 连接：侧面锚定的悬臂 |
| `weld_down_pair` | 05 焊接：向下焊接器 |
| `weld_pair_control` | 05 焊接：双焊点与单焊点对照 |
| `wire_connected_pusher` | 07 电线活塞：连通供电并保持伸出 |
| `wire_gap_pusher_idle` | 07 电线活塞：断线不能供电 |

`piston_complex_periodic_regeneration` 会检查 64 组活塞在第 1、5、9、13 回合全部伸出，
并在第 2、6、10 回合全部收回。每组每周期新生成一条 16 格焊接材料，专门覆盖
后续材料身份不能与旧变形图逻辑头混淆的回归问题。
