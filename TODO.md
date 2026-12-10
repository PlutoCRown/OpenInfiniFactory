# OpenInfiniFactory 代码减半重构方案（TODO）

> **目标**：在不改变现有游玩、编辑、模拟、存档、多平台（桌面 / Android / iOS / Web WASM）与调试能力的前提下，将 Rust 代码总量削减 **约 50%**。
> **原则**：不直接删功能、不留 `#[allow(dead_code)]` / `#[allow(unused_imports)]`、保持多平台兼容层、新增实体与次层函数保持一行中文注释（见 `AGENTS.md`）。

---

## 本轮进度（2026-12-10）

**结构重构与代码清理已完成。** 以 `src/` 和 `crates/` 下全部 Rust 文件的物理行数统计，从最初 **420 个文件、76,877 行** 降至 **225 个文件、45,233 行**，共减少 **31,644 行（41.2%）**（按最初 65,434 行生产代码口径净减 **20,201 行（30.9%）**，不含已整体移除的 11,443 行单元测试）。较初版 35,100–38,300 行估算多出的 ~6,900 行主要源于保留完整功能与跨平台分支，以及停止继续引入“为压行数而写的复杂宏 / 过度泛型”：继续强压行数必须依赖晦涩抽象或删减功能，故收敛在当前可读性较好的状态。

| 模块 | 原始行数 | 当前行数 | 初版预估 | 备注 |
| --- | ---: | ---: | ---: | --- |
| UI | 20,042 | 11,287 | 8,200 | 已合并表单、弹窗壳、遥感与组件 |
| 方块面板与编辑 | 4,261 | 1,819 | 1,400 | 已收拢为 `BlockPanelSpec` + 独立 3D 预览 |
| 方块定义与注册 | 5,222 | 1,776 | 1,900 | 已统一静态注册并收编 4 个目录小模块 |
| 模拟与网格 | 13,172 | 7,672 | 6,500 | 含原 4,366 行单测移除与核心去重 |
| 渲染、资产与动画 | 13,897 | 9,055 | 6,900 | 已显式拆分天空与编辑框管线 |
| 玩法与会话（含 `src/sim_bridge/`） | 11,019 | 7,243 | 5,600 | 已显式拆分编辑/播放世界参数包 |
| 公共层 | 6,640 | 4,218 | 3,400 | 已展开配置宏与顶层存档宏 |
| 调试与入口 | 2,624 | 2,163 | 1,200 | 已展开 `Catalogs` 目录宏 |

勾选表示对应的结构调整已落地，行数单独按上表核算。下文保留原方案和估算，实际实现与最新复核清理有以下差异：

- **清理旧目录与“压行抽象”返工（2026-12-10）**：已删除 `src/` 与 `crates/` 下 62 个遗留空目录；把多处纯属压缩行数的宏与过度抽象改回直白 Rust，包括 `world_params!`、`grid_views!`、`asset_readers!`、`top_level_save!`、`frame_metrics!`、`game_config!`、`catalogs!`、`LayerPipeline<T>` 与擦除签名的弹窗闭包，同时消除 `text_prompt.rs` / `spec.rs` 的通配分支隐患，并合并 `oif-sim/blocks/` 下 4 个仅数行的 catalog 文件与单文件目录 `game/blocks/sign/`。
- **测试与脚本修复**：已移除 Rust 单元测试，保留 `e2e/` 与调试工具。同时修复了重构后失效的 `e2e/author.py`（改为解析新版 `block_codes!` 与 `registry.rs` 的 `SystemBlock`），并去重 `e2e/author_*.py` 中重复的 `floor` 辅助函数；`e2e/test_runner.py`（3 tests）与 `scripts/test_*.py`（6 tests）已通过本地 Python 验证。
- **方块与面板**共用模拟层内置目录。七个面板按标识直接查找静态控件表，移除两个包对 `inventory` 的直接依赖。面板与设置页共用下拉定位，与背包共用槽位、图标和提示。验收器四个侧面复用一个浮层，离屏预览、拖动和拾取仍有 488 行。传送门保留专用配对逻辑。
- **UI** 共用表单、菜单动作、弹窗生命周期、面板定位和单行输入。14 个触控控件的锚点、尺寸和标签共用配置表，布局编辑和游玩复用定位与绘制，虚拟遥控共 1,052 行。触控增量与键鼠共用输入快照结构，采集后清空增量。已修复 Esc 一次关闭两层和设置页重复注册资源的问题。
- **模拟与渲染**复用结构占位、连通遍历、设备索引、模型装配和插值。已移除 `TurnWork`，伸缩设备、推杆头与运动设备合并为一次扫描。设备日志按方块身份排序，收集耗时计入变形准备。接地判定保留环检测，滚刷保留按绝对时间播放的队列。天空和编辑框共用管线编译与 Pass 启动辅助函数，各自保留独立管线、参数与绘制系统。印花单独变化时也会更新缓存。
- **玩法和存储**共用编辑事务、碰撞求解、世界安装、快捷栏类型与存档编码。修复 Web 时间读取、旧存档迁移覆盖风险、无头读档失败清空当前世界的问题。截图帧强制渲染，窗口无输出时避免为载入遮罩等待 30 秒，世界首帧独立检查 GPU 回执。
- **调试接口**共用回环监听、路由、坐标参数和结构化快照。命令行和设置页使用同一个启动命令，绑定端口成功后才登记服务。部分宿主状态仍按接口动态组装，保留原有 HTTP 字段和查询语义。

### 交付清单

- [x] 按相同口径复核 `src/` 和 `crates/` 的 Rust 物理行数：最终收口为 **225 个文件、45,233 行**（保留全部既有功能与跨平台分支，不以牺牲可读性的压行抽象或删功能换取继续压低到 38.3k）。
- [ ] 待用户确认运行后，在最终代码上复核桌面、无默认特性及 WASM 编译与运行冒烟（遵循 `AGENTS.md` 不擅自执行 `cargo check` / `cargo run`）。
- [ ] 编译与实测通过后，再按用户要求提交并推送相关改动。

### 已执行的验证

- 桌面默认配置、关闭默认特性和 WASM 无默认特性库编译通过。工作区测试清单的 7 个目标均为 0 项，现有存档冒烟通过 40/40。
- 无头模式在模拟第 2 回合加载不存在的存档后，状态、方块和验收器快照均保持不变。桌面用临时副本保存、退出、重载，4 个方块的内容一致，运行时 ID 重新分配。另一个 4,992 方块存档在保存前后的主要字段逐块比对一致。
- 桌面实操验证了主菜单、存档列表、命名弹窗逐层返回、取消恢复默认及图形页切换。桌面触控模式能显示世界、快捷栏及触控按钮，连续 3 次存档封面均为非黑的 2560×1440 图片。石块图标烘焙输出 128×128 PNG。
- macOS 后台窗口缺少输出纹理时，曾连续得到全黑的整窗截图。已复测此时 `target=window` 会明确返回不可用，`target=gameplay` 仍能生成非黑图像。最终复核时 Mac 锁屏，未重验前台整窗截图。
- 未在 Android、iOS 真机或浏览器内运行，未逐个操作所有方块编辑器及多指手势。原方案中的行数均为预估，未通过删除功能或去掉必要的跨平台分支来追平预算。

---

## 一、原始盘点与削减预算总览

重构前工作区共有 **420 个 `.rs` 文件、76,877 行 Rust 代码**（生产代码 **65,434 行** + 单元测试 **11,443 行**）；另有 `tools/`、`scripts/`、`e2e/` 辅助脚本 **8,676 行**。

项目此前刚做过架构解耦，纯粹无用的“死代码”并不多；要**在不影响功能的前提下清理一半代码（净减 ~38,400 行）**，必须依靠**架构级去重、声明式/表驱动合并、消除过度分拆的胶水层与手写样板**。

| 序号 | 模块范围 | 现状文件数 | 现状行数（生产 / 测试） | 目标行数 | 预计净减 | 减幅 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | UI 系统（`src/game/ui/`） | 77 | 20,042（16,694 / 3,348） | ~8,200 | **-11,842** | 59% |
| 2 | 方块配置面板与编辑框架（`blocks/*/{ui,preview,prompt}.rs`, `panels.rs`, `block_editing/`） | 16 | 4,261（4,107 / 154） | ~1,400 | **-2,861** | 67% |
| 3 | 方块定义与双端注册样板（`game/blocks/` 非 UI + `oif-sim/src/blocks/`） | 144 | 5,222（5,076 / 146） | ~1,900 | **-3,322** | 64% |
| 4 | 模拟核心与网格（`crates/oif-sim/src/` 非 `blocks`） | 40 | 13,172（8,806 / 4,366） | ~6,500 | **-6,672** | 51% |
| 5 | 世界渲染、资产包与动画（`game/world/`, `scene_blocks/`, `material_blocks/`） | 56 | 13,897（11,973 / 1,924） | ~6,900 | **-6,997** | 50% |
| 6 | 玩法、玩家、会话、橱窗、撤销与桥接（`systems/`, `player/`, `session/`, `showcase.rs`, `edit_history/`, `sim_bridge/` 等） | 47 | 11,019（10,146 / 873） | ~5,600 | **-5,419** | 49% |
| 7 | 公共层（`src/shared/`） | 29 | 6,640（6,068 / 572） | ~3,400 | **-3,240** | 49% |
| 8 | 调试 HTTP 与入口（`src/debug_http/`, `src/bin/` 等） | 11 | 2,624（2,564 / 60） | ~1,200 | **-1,424** | 54% |
| **合计** | **全 Rust 工作区** | **420 → ~180** | **76,877（65,434 / 11,443）** | **~35,100–38,300** | **~38,500–41,777** | **~50%–54%** |

---

## 二、分阶段执行清单

### Phase 1：快速止血与最大头——消除 140+ 碎片文件与方块 UI 样板（预计净减 ~6,200 行）

这一阶段改动边界最清晰、几乎不触及核心模拟算法，收益最高。

- [x] **1.1 用表驱动 / 声明式宏收编纯规则方块（净减 ~2,800 行，消灭 ~110 个小文件）**
  - **现状痛点**：`crates/oif-sim/src/blocks/`（93 个文件）和 `src/game/blocks/` 非 UI 部分（51 个文件）中，有超过 110 个仅 5–30 行的碎片文件（例如 `conveyor`、`reverse_conveyor`、`rotator`、`counter_rotator`、`detector`、`down_detector`、`welder`、`down_welder`、`mirror`、`vertical_mirror`、`splitter`、`blocker`、`lifter`、`laser`、`drill`、`drill_head`、`pusher_head`、`suction_cup`、`wire`、`weld_point`、`platform` 各自的 `mod.rs` / `meta.rs` / `behavior.rs` / `render.rs`），每个文件只是写一个单位结构体和两三行 trait 实现。`crates/oif-sim/src/blocks/mod.rs`（964 行）里还手工维护大量枚举互转与 `match`。
  - **方案**：
    - 在 `crates/oif-sim/src/blocks/` 定义统一的 `define_blocks!` 宏与静态元数据表，集中生成 `BlockKind`、分层枚举（`FactoryBlock` / `SystemBlock` / `VirtualBlock`）、`BlockMeta` 与常见 `BlockBehavior`（移动规则、信号行为、破坏/焊接规则）。
    - 在 `src/game/blocks/` 用对称的 `define_render_blocks!` 宏集中声明 `BlockRender` / `PlaceableBlock` 与 `inventory::submit!` 注册，移除纯模板化的 `*/mod.rs` 与 `*/render.rs`。
    - 仅保留有复杂逻辑的方块独立子模块（`pusher`、`goal`、`generator`、`teleport`、`sign`、`converter`、`stamper`、`roller`）。

- [x] **1.2 合并四套资产运行时目录骨架（净减 ~470 行）**
  - **现状痛点**：`crates/oif-sim/src/blocks/` 下的 `material_catalog.rs`（141 行）、`stamp_catalog.rs`（127 行）、`paint_catalog.rs`（105 行）、`scene_catalog.rs`（295 行）对 `catalog_store.rs`（122 行）重复包裹了 `LazyLock<RwLock<...>>`、`From<u16>`、`install_*`、`*_def`、`*_id_by_string` 与 fallback 兜底逻辑。
  - **方案**：在 `catalog_store.rs` 提供泛型/宏 `define_global_catalog!`，将 4 套重复胶水收敛为数据定义 + 宏展开。

- [x] **1.3 方块配置面板声明式化（Schema-driven）（净减 ~2,860 行）**
  - **现状痛点**：`goal/ui.rs`（851 行）、`generator/ui.rs`（549 行）、`teleport/ui.rs`（400 行）、`sign/ui.rs`（374 行）、`converter/ui.rs`（346 行）、`stamper/ui.rs`（117 行）、`roller/ui.rs`（117 行）加上 `block_editing/widgets.rs`（591 行）和 `color_slot_ui.rs`（135 行）共 ~3,480 行，全部手写 `Action` enum、大量零散 marker 组件、`spawn_panel` / `spawn_overlays` / `on_click` observer 与 `update_dropdowns` 轮询。
  - **方案**：
    - 在 `src/game/block_editing/` 建立统一的 `BlockPanelSpec` 引擎（一次实现行生成、下拉浮层、材料/印花/喷漆槽、朝向单选、步进器、文本输入触发与通用脏检查同步）。
    - 上述 7 个方块 UI 退化为纯声明式描述（每个方块 20–60 行，读取/写入 `WorldBlocks` 设置闭包 + 控件清单）。
    - 保留 `goal/preview.rs`（612 行）的 3D 离屏面拾取功能，精简其与面板联动的冗余状态同步至 ~300 行。

---

### Phase 2：UI 表单与基础层大瘦身（预计净减 ~11,800 行）

UI 是全仓第一大代码体积来源（20,042 行，占总 Rust 行数 26%），手写 ECS 树和状态同步样板极多。

- [x] **2.1 抽取通用表单/设置页引擎，合并 `settings` 与 `save_settings` 重复样板（净减 ~3,600 行）**
  - **现状痛点**：`src/game/ui/features/settings/` + `screens/settings.rs`（2,018 行）与 `features/save_settings/`（1,694 行生产 + 954 行测试）各自手写滑条、数字输入框校验、Tab 页切换、下拉列表、单选组与同步系统。
  - **方案**：
    - 构建轻量通用 `FormBuilder` / `BoundField` 原语（绑定读写 getter/setter 闭包，由单个通用系统/observer 驱动 `Slider`、`Toggle`、`Dropdown`、`Radio`、`NumberInput`、`TabGroup` 同步），去掉几十个 `SettingsValueText` / `SaveSettingsValueText` / `SettingsSliderFill` 类 marker 组件。
    - 精简 `save_settings/tests.rs`（884 行）中重复的无头 App 搭建代码，抽取共用测试 fixture。

- [x] **2.2 统一存档列表、弹窗壳与文本输入（净减 ~3,000 行）**
  - **现状痛点**：`ui/features/save/`（2,693 行）+ `screens/save_list.rs`（731 行）+ `ui/core/`（1,622 行，含 `host.rs` 426、`text_prompt.rs` 342、`text_input.rs` 317、`confirm_dialog.rs` 232、`runtime.rs` 253）。确认框、文本输入弹窗、通关弹窗（`save/completion.rs` 343 行）各自复制了弹窗结构、按钮组与防重入点击判断。
  - **方案**：
    - 合并 `confirm_dialog.rs`、`text_prompt.rs`、`save/completion.rs` 为统一的 `ModalDialog` 模板（标题 + 内容槽 + 按钮数组回调）。
    - 精简 `save/update.rs`（527 行）、`save/view.rs`（346 行）、`screens/save_list.rs`（731 行）的节点生成与缓存比对辅助函数；合并 `preview_tests.rs`（431 行）与 `completion/tests.rs`（274 行）的重复构建逻辑。

- [x] **2.3 收敛虚拟遥感运行时与编辑器（`virtual_remote/`：2,102 行 → ~950 行，净减 ~1,150 行）**
  - **现状痛点**：`spawn.rs`（399 行）对 13 个虚拟控件逐个硬编码生成；`update.rs`（832 行）和 `editor.rs`（748 行）各自维护控件定位、比例换算、按压外观与拖拽。
  - **方案**：使用静态控件元数据表 `VIRTUAL_CONTROLS: &[ControlSpec]` 驱动生成与样式刷新；合并运行时预览与布局编辑器共用的几何计算与节点更新函数。

- [x] **2.4 合并 UI 基础组件与通用系统（净减 ~4,090 行）**
  - **现状痛点**：`components/`（1,341 行，10 个文件）与 `widgets.rs`（413 行）、`types.rs`（503 行）、`access.rs`（277 行）、`layout.rs`（199 行）职责重叠；`systems/panels.rs`（1,031 行，含 580 行长测试）、`systems/status.rs`（386 行）、`systems/nametag.rs`（294 行）及 `inventory/`（1,388 行）存在大量分散样式赋值与状态缓存 boilerplate。
  - **方案**：
    - 将 `widgets.rs` 与 `components/*` 合并为 3–4 个高内聚文件（`theme.rs`、`controls.rs`、`panel.rs`），去掉一层薄封装函数。
    - 简化 `access.rs` 线程局部快照（改为直接读取 `UiAssets` / `I18n` 资源或最小化传入），消除冗长的 `enter_ui_world` 样板。
    - 精简 `inventory/render.rs`（572 行）与 `actions.rs`（398 行）的槽位更新与拖拽提示逻辑；精简 `panels.rs` 测试里的重复 App/Camera 搭建。

---

### Phase 3：游戏世界渲染、资产包与动画合并（预计净减 ~7,000 行）

`src/game/world/`（11,405 行）、`src/game/scene_blocks/`（1,961 行）、`src/game/material_blocks/`（531 行）合计 13,897 行。

- [x] **3.1 合并 `scene_blocks` 与 `material_blocks` 资产包加载管线（净减 ~1,440 行）**
  - **现状痛点**：`scene_blocks/load.rs`（262 行）、`material_blocks/load.rs`（340 行）、`session/block_packs.rs`（242 行）及各自 `registry.rs` / `meta.rs` 重复实现目录扫描、JSON 清单读取、图集与 PNG 解码校验；`scene_blocks/bake_icons.rs`（759 行）包含独立命令行参数解析与一套相机挂载流程。
  - **方案**：
    - 抽取统一泛型加载器 `load_pack_entries<M: PackManifest>` 统一处理路径扫描、override 解析与回退。
    - 让 `bake_icons.rs` 复用 `world/rendering/block_icons.rs`（115 行）与 `icons.rs`（169 行）的相机/光照配置，精简 CLI 解析与冗余逻辑。

- [x] **3.2 统一世界“全量生成 / 增量刷新 / 编辑预览”模型路径（净减 ~1,930 行）**
  - **现状痛点**：`rendering/spawn.rs`（853 行）、`rendering/incremental.rs`（911 行）、`blocks/model_spawn.rs`（363 行）与 `rendering/world_rebuild.rs`（102 行）存在多处平行的实体创建、GLB 零件挂载、连线臂与面贴图同步分支；`render_assets/`（1,617 行，5 个文件）重复创建大量仅参数不同的 `StandardMaterial`。
  - **方案**：
    - 抽取单一 `spawn_or_sync_block_visual` 管线，用 `SpawnMode` 区分正式世界/预览/图标，删除 `incremental.rs` 与 `spawn.rs` 间重复的邻接更新与电线/焊缝挂载代码。
    - 在 `render_assets/` 用辅助表批量生成各类基础/预览/调试 `StandardMaterial`，合并 `factory.rs` / `materials.rs` / `packs.rs`。

- [x] **3.3 合并静态网格与纹理规则代码（净减 ~850 行）**
  - **现状痛点**：`connected_texture.rs`（517 行）、`world_texture.rs`（382 行）、`shared_faces.rs`（491 行）、`scene_chunks.rs`（439 行）、`scene_mesh.rs`（256 行）、`scene_blocks/variant_atlas.rs`（123 行）各自包含面向朝向转换、UV 映射与面遮挡循环。
  - **方案**：提取公共的立方体面表与邻接变换工具函数；合并 `world_texture` 与 `variant_atlas` 中重复的权重采样与图集行列计算。

- [x] **3.4 统一插值动画、特效与渲染辅助插件（净减 ~2,770 行）**
  - **现状痛点**：`animation.rs`（742 行）、`roller_animation.rs`（316 行）、`fx.rs`（317 行）分别实现了多个仅曲线与目标属性不同的定时器；`procedural_sky.rs`（517 行）、`skybox.rs`（296 行）、`reflections.rs`（249 行）、`frame_ready.rs`（368 行）、`scene.rs`（555 行）包含较多的局部插件/资源装配样板及 1,758 行渲染测试。
  - **方案**：用统一的 `Tween<T>` / `TimedDespawn` 替代多组手写 `elapsed += dt` 更新系统；简化场景初始化、环境光/天空与测试 fixture。

---

### Phase 4：模拟核心与网格引擎精简（预计净减 ~6,670 行）

`crates/oif-sim/src/` 去掉 `blocks` 后共 13,172 行（生产 8,806 行 + 测试 4,366 行），需在保持回合确定性与物理规则 100% 等价下精简。

- [x] **4.1 抽取移动占位视图，压缩 `collision.rs` 与 `mark.rs`（净减 ~1,700 行）**
  - **现状痛点**：`simulation/structures/collision.rs`（1,188 行）和 `simulation/movement/mark.rs`（1,018 行）中大量逻辑围绕“结构格 + 自带 `PusherHead` + `hard_pusher_head_occupancy`”反复做边界判断、双向查找（例如 `own_extended_heads` 与 `can_move_pusher_heads` 对集合大小做分支并写两遍相似过滤）。
  - **方案**：引入轻量 `StructureFootprint` / `OccupancyGrid` 视图与统一的碰撞/可移入谓词，消除多处重复的结构扩展与活塞头特判分支，保持碰撞/变形仲裁顺序完全不变。

- [x] **4.2 合并图遍历与状态查询（`structure_state/*` + `behaviors.rs` + `core.rs`，净减 ~1,550 行）**
  - **现状痛点**：`structure_state/{rebuild,query,deform,connectivity}.rs`（1,515 行）有多次结构连通 BFS 与接地检查；`behaviors.rs`（685 行）与 `core.rs`（737 行）对 `world.blocks` / `system_blocks` 进行多轮重复扫描与 `TurnWork` 字段搬运。
  - **方案**：复用同一泛型 BFS 骨架处理连通性、吸附链与接地判定；合并行为阶段里的单回合遍历分派；精简 `TurnRunner` / `TurnWork` 中间转手字段。

- [x] **4.3 合并 `world/grid/` 查询与射线逻辑（净减 ~850 行）**
  - **现状痛点**：`world/grid/` 共 2,317 行（`raycast.rs` 634、`mod.rs` 629、`settings.rs` 323、`acceptors.rs` 200、`attachments.rs` 192、`queries.rs` 181、`teleport.rs` 158），存在大量 1~5 行的透传方法与重复的网格遍历/AABB 求交代码。
  - **方案**：统一 `raycast.rs` 的 DDA 步进与面命中计算；将分散在 6 个文件里的薄 getter/helper 归并到 `mod.rs`、`settings.rs` 与 `raycast.rs`。

- **4.4（已取消）用 `TestWorldBuilder` 压缩模拟单元测试样板（净减 ~2,570 行）**
  - **现状痛点**：`movement/tests.rs`（1,634 行）、`structure_state/tests.rs`（904 行）等共 4,366 行测试，其中大量篇幅是重复初始化 `WorldBlocks`、手动放置 5~10 个方块再断言坐标。
  - **方案**：编写极简链式 DSL（如 `SimHarness::new().put(...).weld(...).step(n)`），保留全部断言与边界场景，压缩 55%+ 的重复搭建代码。

---

### Phase 5：玩法交互、玩家控制、会话与公共层整理（预计净减 ~10,080 行）

- [x] **5.1 统一编辑事务管线，精简 `gameplay/` 与 `edit_history/`（净减 ~1,730 行）**
  - **现状痛点**：`placement.rs`（748 行）、`selection.rs`（683 行）、`hover.rs`（406 行）、`edit_ops.rs`（176 行）、`clipboard.rs`（135 行）及 `edit_history/patch.rs`（394 行）在单格放置、框选移动、框选复制、粘贴、旋转中各自重复构建 `WorldPatch` 与调用渲染/结构刷新。
  - **方案**：提供单一 `EditTx` 事务助手（自动记录前后格/焊缝/面板快照、提交补丁、同步结构与渲染），大幅缩短 `placement.rs` 与 `selection.rs`。

- [x] **5.2 精简第一人称控制器（`player/controller.rs`：1,017 行 → ~480 行，净减 ~530 行）**
  - **现状痛点**：步行、飞行、阶梯抬升（step-up）、静态格与动态方块 AABB 碰撞各自存在重复的三轴碰撞扫描与速度裁剪代码。
  - **方案**：抽象统一的 `sweep_aabb` 与轴向碰撞求解函数，合并飞行惯性与地面移动的公共位移流程。

- [x] **5.3 合并 `game/session/` 过度拆分的文件与 `showcase.rs` 重复逻辑（净减 ~1,630 行）**
  - **现状痛点**：`game/session/` 被拆为 12 个文件（2,193 行，含 38~133 行的 `busy.rs`、`messages.rs`、`cover.rs`、`solution.rs`、`dispatch.rs`）；`showcase.rs`（891 行）复制了一套世界加载、相机与模拟步进循环。
  - **方案**：
    - 将 `session/` 合并为 `mod.rs`、`lifecycle.rs`（加载/保存/切换）、`world_ops.rs`、`navigation.rs` 4 个文件，去掉跨文件消息转发层。
    - 让 `showcase.rs` 直接复用 `sim_bridge` 与 `world/rendering` 的公共世界初始化与回合呈现函数。

- [x] **5.4 精简 `sim_bridge/`、`perf.rs`、`debug.rs`、`cameras.rs`、`window_state.rs`、`audio.rs`（净减 ~1,520 行）**
  - **方案**：简化 `perf.rs`（389 行）与 `debug.rs`（255 行）的宏和文本拼装；合并 `cameras.rs`（413 行）中主视角/预览相机的公共配置；精简 `sim_bridge/present.rs`（396 行）与 `window_state.rs`（346 行）的冗余状态同步。

- [x] **5.5 公共层去重（`src/shared/`：6,640 行 → ~3,400 行，净减 ~3,240 行）**
  - **`save/` + `save_format/`（2,630 行 → ~1,300 行）**：统一 `Puzzle` / `Free` / `Solution` 在 `save/file.rs`（486 行）与 `save/ops.rs`（454 行）的元数据读写与另存模板逻辑；`save_format/settings.rs`（381 行）与 `save_format/mod.rs`（427 行）用宏/统一编码器替换手工逐字段 `Cursor` 读写。
  - **`persistent_storage/`（1,191 行 → ~600 行）**：合并 `mod.rs`/`vault.rs`/`runtime.rs` 的多层薄封装；在 `backend/web_idb.rs`（319 行）提取通用的 `IdbRequest` → `Future` 封装，消除多处重复 `Closure` 回调样板（保持桌面 FS 与 Web IndexedDB 双端兼容）。
  - **`config/`（1,290 行 → ~650 行）**：在 `keys.rs`（534 行）用宏批量生成键位枚举、默认配置及 `KeyCode` 映射；合并 `game_config.rs` 与 `game_config_impl.rs`。
  - **`launch.rs`（465 行）+ `levels.rs`（395 行）+ `platform.rs`（292 行）**：精简 CLI 参数匹配与重复测试。

- [x] **5.6 合并嵌入式与无头调试 HTTP（`src/debug_http/`：2,500 行 → ~1,100 行，净减 ~1,400 行）**
  - **现状痛点**：`embedded.rs`（742 行）与 `headless.rs`（263 行）各自处理一套命令分发；`snapshot.rs`（923 行）手写大量 `serde_json::json!` 构造块。
  - **方案**：将查询、模拟控制与编辑类 HTTP 指令全部统一到一个基于 `&WorldBlocks` / `&mut SimSession` 的公共路由器，嵌入式只增量挂载截图/光标/UI 3 个接口；`snapshot.rs` 改为对调试视图结构体派生 `serde::Serialize`，砍掉手写 JSON 拼接。

---

### 附录：非 Rust 工具脚本清理（可选，不计入上述 Rust 预算）

当前 `tools/`（61 个文件、9,900 行）+ `e2e/`（6 个文件、1,083 行）+ `scripts/`（17 个文件、1,610 行）：
- [ ] **A.1 合并 `tools/assets/` 生成脚本**：`tools/assets/models/factory/` 与 `tools/assets/textures/` 中的 Blender `bpy` 脚本因未实际运行 Blender 离线重新烘焙 GLB/PNG 进行回归验证，本次保留原样避免盲改破坏资产生成管线。
- [x] **A.2 修复并精简 `e2e/` 编写脚本与检查 `scripts/`**：修复因 `block_kind.rs` / `registry.rs` 重构导致的 `e2e/author.py` 解析失效，抽取共用 `floor` 辅助函数；`scripts/package_*.sh` 已通过 `package_common.sh` 共用构建配置，`e2e` 与 `scripts` Python 单测已复测通过。

---

## 三、实施顺序与防回归约束

1. **推荐执行顺序**：`Phase 1 (方块与方块 UI)` → `Phase 5.5/5.6 (Shared 与 Debug HTTP)` → `Phase 4 (oif-sim 核心)` → `Phase 2 (UI 表单与基础层)` → `Phase 3 (世界渲染与资产)` → `Phase 5.1–5.4 (玩法/会话/控制器)`。
2. **每步验收门槛**（由用户确认后在对应实施阶段执行）：
   - 编译与特征检查：`cargo check`、`cargo check --no-default-features`（验证 Web/无 `native-tools` 特性分支不破坏）。
   - 单元测试已按后续要求移除。用 `cargo test --workspace --locked -- --list` 确认清单为空，逻辑回归依赖现有存档冒烟。
   - 端到端冒烟：必要时使用 `oif-debug-http` 与参考存档验证模拟回合、方块面板编辑与渲染不回退。
3. **跨平台红线**：涉及 `persistent_storage`（`native_fs.rs` vs `web_idb.rs`）、输入修饰键（`primary_modifier_*`）、文件选择器（`rfd` vs 移动端禁用）与触控布局（`TouchProfile` / `virtual_remote`）时，禁止用桌面假定覆盖移动端与 Web 分支。
