# Bevy 0.20 升级与 UI 精简

日期：2026-10-31。

## 版本与工具链

- Bevy、bevy_ecs：0.19.0 → 0.20.1，Cargo.lock 中 Bevy 子 crate 统一为 0.20.1。
- 模拟核心 glam：0.32 → 0.33，与 Bevy 使用的向量类型保持一致；锁定版本为 0.33.12。
- 本机默认 stable：Rust 1.95.0 → 1.99.1。项目 rust-toolchain.toml 跟随 stable，两个 package 声明 rust-version = 1.99.1。
- 开发构建使用 opt-level 1，第三方依赖使用 opt-level 3，遵循 Bevy 官方开发配置建议。首次开发编译会更久；逻辑测试仍使用未优化配置以缩短编译时间，release 配置保持原样。

## 优化评估与实施

优先用 Bevy 无样式控件接管交互与布局，保留页面状态驱动的 UI、业务动作和游戏外观。Feathers 的完整编辑器主题与本次需求关联较小，未引入额外主题适配层。按改动 Rust 文件中测试模块之前的文本统计，生产代码约减少 320 行，包含注释和空行；新增回归测试另计。

| 原实现 | 当前实现与收益 |
| --- | --- |
| 五组按钮指针观察器直接改背景、边框 | 内置 Button 维护 Pressed；Hovered 提供悬停状态；通用样式按状态变化更新，保留独立按下音效。 |
| 自建全局 UiHoverState，页面保存上次悬停实体 | 删除该资源和观察器，存档与设置页直接读取控件的 Hovered；减少状态重复维护。 |
| 自定义 ScrollContainer.offset/max_offset，逐帧修改内容 top/left | 原生 ScrollArea、ScrollPosition 和真实 ComputedNode 内容尺寸；删除逐帧范围估算、固定行高/卡片宽度计算和旧裁剪补丁。 |
| 通用滚轮系统遍历所有容器，忽略命中目标和滚轮单位 | 原生指针滚动事件定位到目标容器，并区分像素和行；横向方案列表保留纵向滚轮映射，拖动共用原生滚动位置。 |
| 存档封面、手持物品预览和验收器提示无条件写 Node；禁用材料槽每帧写样式 | 新旧值相同时保留组件，降低布局与渲染数据无效更新。 |
| 纯样式/位置系统也取得 UI 文案、图标快照和主线程标记 | 删除这些系统无用的 UiContext 参数。 |
| 通用按压外观可能覆盖页面选中样式 | 页面在通用样式变化后同步业务选中状态，普通按钮继续显示实际按压态。 |
| Bevy 0.19 / Parley 0.9 的 ICU 日志过滤补丁 | 启用 Bevy 内置 complex_script_segmentation，为中日韩文案提供分词模型；删除直接 icu_provider 依赖和全局日志过滤配置。 |

Bevy 0.20 的 UI 渲染会保留未变化节点的数据。因此减少相同组件写回与新版机制直接配合，但这些静态改进不等同于已经测得帧率提升。

## API 与资源迁移

- 指针事件从 Pointer<Click> 等迁到 PointerClick 等平铺事件；位置、指针身份从 pointer 字段读取。
- 用内置 InteractionDisabled 替代自定义禁用标记；弃用的 Interaction 全部替换为 Hovered。
- 文本输入明确同时挂载 EditableText 和 TextInput，删除旧 TextScroll。
- 为自定义提取组件声明 RenderApp，天空渲染改用 ViewDepthStencilTexture，色调映射导入迁到 render::view。
- 六个着色器资源迁为 WESL，更新引擎模块路径、MATERIAL_BIND_GROUP 常量引用和 Rust 侧资产路径。

## 验证与边界

使用 Rust 1.99.1 执行 cargo test --workspace --lib --no-fail-fast：模拟核心 47 项通过，主库 21 项通过，1 项既有 GPU smoke test 保持 ignored，共 68 项通过。

新增回归覆盖：原生按钮取消与空闲组件不变、嵌套内容滚轮命中及实际内容范围、按钮松开后设置页签选中外观。既有完整业务插件调度初始化测试也通过，检查了系统查询冲突。

首次升级的改动 Rust 文件已单独 rustfmt，git diff --check 通过，着色器资产路径存在性已核对。当时未启动游戏窗口或执行 GPU smoke test，后续实际启动结果与修复见下节。Web/Android 目标、滚动布局观感、中文输入和帧时间仍需专项验收。

macOS 链接测试可执行文件时提示 __eh_frame 超出 compact unwind 表编码范围；测试成功。该提示尚未针对发布包验证。

## 官方资料

- [Bevy 0.20 发布说明](https://bevy.org/news/bevy-0-20/)
- [Bevy 0.19 → 0.20 迁移指南](https://bevy.org/learn/migration-guides/0-19-to-0-20/)
- [Bevy 开发构建优化建议](https://bevy.org/learn/quick-start/getting-started/setup/#compile-with-performance-optimizations)
- [Rust 1.99.1 发布说明](https://blog.rust-lang.org/2026/10/15/Rust-1.99.1/)


## 后续实际启动：调度循环修复

用户反馈启动闪退后，实际启动客户端复现了 PostUpdate 调度循环：TransformSystems::Propagate → VisibilityPropagate → 内置菜单焦点系统 → UiSystems::PostLayout → 性能统计点 → TransformSystems::Propagate。

原因是 PerfPlugin 仍要求 UI 完成后的统计点运行在 Transform 传播之前。移除这条跨子系统约束，保留该统计点对 UI 完成的依赖，由引擎维护 UI、变换和可见性之间的顺序。

完整插件调度回归现已包含真实 TransformPlugin、VisibilityPlugin、UiPlugin 和 UiWidgetsPlugins。恢复旧约束时该测试确实报告同一调度循环，修复后通过；此前仅组装业务插件的测试漏掉了这个引擎组合。

已实际运行客户端，启动后持续存活，菜单背景演示推进到验收成功；天空 GPU smoke test 也通过了着色器管线、前景遮挡、尺寸变化和像素回读检查。实际启动另外发现默认分词入口仍会输出 ICU 缺失 ja 模型错误，改为启用 Bevy 自带 complex_script_segmentation，提供中日韩字典支持。

本轮构建期间还遇到继承的 SDKROOT 指向新版 CommandLineTools SDK、cc 使用另一套 Xcode 工具链的问题；验证命令清除 SDKROOT 后构建和链接通过，没有将本机 SDK 路径写入跨平台项目配置。

最终完整验证使用 cargo test --workspace --lib -- --include-ignored：模拟核心 47 项、主库 22 项，共 69 项通过，包含原生 GPU 测试。最终客户端重新构建后连续运行，背景演示多轮完成，启动日志无 panic、着色器错误或 ICU 缺失分词模型错误。验证客户端保持打开。


## 后续菜单交互：居中与拖拽修复

新版 Taffy 对绝对定位且四边 inset 为 Auto 的节点，不再用 Auto margin 吸收空余空间。普通面板现在明确定位到父容器 50% / 50%，再按自身尺寸平移 -50% / -50%，保持内容自适应高度；流式主菜单仍由父级布局定位。

标题栏使用独立的拖拽命中区域，标题文字穿透命中，关闭按钮独立响应点击。拖动开始时从真实布局换算父级局部位置并清除居中平移，后续使用鼠标增量除以 UiScale 更新位置，避免首个移动事件被吞掉、缩放时位移不一致或从流式布局切换时跳动。拖动状态记录指针身份，取消时清理。

新增两项无窗口交互回归，实际运行 Bevy UI 布局、命中检测和 PointerInput 鼠标事件：覆盖普通面板和流式面板、1 倍和 2 倍 UI 缩放、内容高度、隐藏重开居中、首帧拖动、释放结束与关闭按钮不带动面板。并非直接调用拖拽回调的单元测试。

本轮完整验证 cargo test --workspace --lib -- --include-ignored：模拟核心 47 项、主库 24 项，共 71 项全部通过，包含原生 GPU 测试。修复版另行构建；运行中的旧客户端需要重启才能应用 Rust 代码变化。

## 存档设置表单重做

原页面的方向、亮度和出生点通过弹窗编辑，方块名单另有选择器和确认按钮，而且每次操作立即写入存档。本次收拢为单个草稿表单：使用 Bevy 原生 EditableText / TextInput 和 Slider，底部固定一个总保存按钮。关闭后重新打开会重新读取已保存值；选择文件的结果绑定当前草稿，旧面板的结果不会写入新面板。

- 天空盒预览保持 4:3；已有图片显示替换、清空，空图片仅显示上传。使用 rfd 0.17.2 异步系统文件选择器并在后台读取，导入时校验 PNG 和水平十字贴图尺寸，取消和失败均保留原草稿。桌面和 Web 接入选择器；Android/iOS 的原生选择器桥接尚未实现，界面会明确提示。桌面端验证只覆盖本机 macOS，未手动完成系统对话框选文件操作。
- 光源方向拆成 XYZ；亮度使用 0–100000 lx 的滑条。出生点拆成 XYZ、水平朝向和俯仰角，界面以度数输入，保存时转换为弧度。保存前拒绝非有限数字、零方向和不合法俯仰角。
- 工厂方块始终显示，单按钮切换黑白名单；未选中图标保持干净，已选中图标下方显示白名单绿勾或黑名单红叉。移除选择器开关和局部确认逻辑。
- 清空使用存储层新增的单附件删除操作，原生文件系统与 Web IndexedDB 都保留其他附件。普通世界保存不再自动补回已清空的天空盒；只有新建顶层存档才补默认图。提交后渲染层通过现有资源身份变化自动切换天空。
- 表单采用分区卡片、窄屏换行和固定页脚。天空盒预览保持内容身份缓存，重新打开时直接借用存储的共享字节；未变化的文案不逐帧写回。滚动拖拽遇到原生文本输入时交给文本选择逻辑处理。

验证：cargo test --workspace --lib -- --include-ignored，以及对应的 --no-default-features 组合，均为 77 项通过（模拟核心 47、主库 30）。最终 cargo build --bin oif 成功，客户端已重新生成。覆盖草稿仅在总保存时提交、名单语义和标记切换、上传结果校验与取消、预览缓存复用、数字与角度转换、清空后再次普通保存仍保持空、单文件删除真正落盘，以及 1200×900 和 390×700 的真实 UI 布局。原生 GPU 另外导出顶部和底部截图，检查中文字体、天空盒比例、工厂图标与选中标记的位置。Web/Android/iOS 目标未进行构建或运行验收。

文件选择器依据 [rfd 官方文档](https://docs.rs/rfd/latest/rfd/) 的异步 API 接入。
