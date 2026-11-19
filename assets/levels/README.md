# 内建关卡

这里的每个 `campaign-*` 目录都是标准 **Puzzle** 存档：`meta.json` 配置出生点、工厂方块白名单和教学说明；`blocks.bin` 只包含场景块、生成器和验收器，不含玩家工厂、不含运行时材料、不预置完成方案。首页“关卡模式”打开统一存档列表，官方 Puzzle 只读，只允许创建、编辑和管理自己的 Solution。方案保存在用户存储的 `saves/<campaign-id>/solutions/<方案名>/`，与普通模式的顶层列表分开显示。

| 顺序 | 存档 ID | 场景 | 谜题 | 新解锁设备 |
| --- | --- | --- | --- | --- |
| 1 | `campaign-01-conveyor` | 草地包围的石英直线工位 | 单块材料向南运输六格 | 传送带 |
| 2 | `campaign-02-welder` | 双车道与两侧石制焊接器座 | 两路独立材料同步到站，焊成横向两格成品 | 焊接器 |
| 3 | `campaign-03-detector` | 玻璃柱背景、不可拆的抬高实体石台 | 检测材料，再通过电线让活塞向东出料 | 方块传感器、电线、活塞 |
| 4 | `campaign-04-roller` | 石英涂装台、铁矿背景柱 | 为每块材料刷恰好一面红漆，再交货 | 滚刷机 |

白名单按关卡递增，只开放已经教授的设备。场景石座提供必要支撑，玩家无需使用尚未教授的平台、抬升机、转向器、切割设备等。第三关生成格下方是固定场景石块，不能铺传送带，玩家需要使用刚解锁的检测与电路设备。

第二关的两台生成器在空间上错开一格，输出偏移也相差一回合，使两路材料在传送途中同步。生成器彼此不相邻，因此不会在出生时自动焊在一起；验收器严格要求焊成同一个两格结构。第四关验收要求精确匹配一面红漆，未刷漆的原料不能直接交货。

`meta.level` 保留 `order`、`objective`、`hints`、`scene`，以及对应的 `*_en` 字段。运行时读取教学说明，不改变标准存档格式。本批关卡使用已有程序化天空与各自的光照配置，没有生成新的天空贴图。

## 编辑与生成

资源由 [生成脚本](../../tools/levels/generate.py) 声明，编辑脚本中的场景、谜题、白名单后执行：

```bash
python3 tools/levels/generate.py
```

重新生成会覆盖本目录中的官方谜题 `meta.json` 和 `blocks.bin`，同时更新 `tools/levels/reference_saves` 下的作者参考解法。参考解法位于 `assets` 外，不作为玩家默认方案分发。不要把这些作者 Free 存档放到关卡的 `solutions` 下。

内建清单位于 `src/shared/levels.rs` 的 `LEVELS`，通过 `include_str!` / `include_bytes!` 将各关 `meta.json` 和 `blocks.bin` 编译进游戏。新增关卡时，除了创建资源目录，还要在该清单中追加相应条目和嵌入路径。存储每次 hydrate 时更新官方模板，仅继承收藏状态 `favorite` 和最近游玩时间 `last_play_time`；关卡升级不会覆盖玩家的 Solution。

各平台使用 `scripts/package_assets.py` 过滤发行资源。关卡目录只分发 `kind: puzzle` 的 `meta.json`、`blocks.bin`，以及可选的 `skybox.png`、`cover.png`；`solutions/`、测试 Free 存档、作者配置等都不进入发行包，源文件仍保留。桌面复制资源和 Android 构建均使用过滤后的副本，Web 在 Trunk 暂存目录发布前应用同一规则。编译嵌入也只包含清单中明确声明的 Puzzle 文件。作者参考解法继续留在 `tools/levels`。

桌面发行版把玩家 Solution 保存到系统用户数据目录，不写入安装目录或包内的 `assets`：macOS 为 `~/Library/Application Support/OpenInfiniFactory/saves`，Windows 为 `%LOCALAPPDATA%/OpenInfiniFactory/saves`，Linux 为 `$XDG_DATA_HOME/OpenInfiniFactory/saves`（默认 `~/.local/share/OpenInfiniFactory/saves`）。Android 使用应用内部存储，Web 使用 IndexedDB。各关的方案仍位于该存储下的 `<campaign-id>/solutions/<方案名>/`；重新打包、更新官方谜题不会覆盖它们。开发构建保留现有本地 `saves` 行为；`--saves-dir` 和 `OPEN_INFINIFACTORY_SAVES_DIR` 的显式路径仍优先。

## 可解性验证

只检查文件和断言，不启动模拟：

```bash
python3 tools/levels/validate.py --validate-only
```

使用已有的无头二进制运行参考解法及缺设备反例，不触发编译：

```bash
python3 tools/levels/validate.py --binary target/debug/oif-debug-http
```

验证在临时存档集合运行，不读取或改动玩家的普通存档。四个正例均检查重复生产至 **10 次验收**；第二关另检查焊接结构，第三关另检查材料移除后断电。五个反例分别去掉传送带、焊接器、传感器、电线或滚刷机，检查没有成品通过验收。

已有二进制通过验证只证明该二进制能执行这些资源；如果 Rust 模拟源码之后发生改变，需要使用与该源码对应的二进制再次验证。
