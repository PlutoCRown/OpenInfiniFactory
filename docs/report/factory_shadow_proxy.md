# 工厂块阴影代理（Shadow Proxy）

## 背景

工厂块多时（尤其传送带），即使不跑模拟，渲染帧也会卡。平行光阴影是 cascaded shadow map，成本大致是：

```text
阴影成本 ≈ 可见工厂 mesh 面数 × cascade 数 × 可见实例数
```

场景块已走 chunk 合并；工厂块每格多个 `Mesh3d` 默认都进阴影。做法是：**高模只给主视角看，低模只负责投影**。

钻头使用立方体和 8 边圆锥投影。正向和反向传送带只接收动态阴影，凹槽明暗来自外壳的烘焙遮蔽和场景光照。

## 方案定案

| 角色 | 行为 |
|------|------|
| 工厂高模（GLB 零件） | 加 `NotShadowCaster`，不进 cascade |
| 阴影代理 mesh | 粗几何；用 `ShadowProxyMaterial` |
| `ShadowProxyMaterial` | 主视角 fragment `discard`（看不见）；`enable_shadows() = true`（阴影 pass 写深度） |
| 图标 bake / icon 层 | **不**挂代理、不改高模阴影（`icon_layer.is_some()` 时跳过） |
| 放置预览 | 整棵预览模型退出阴影绘制，跳过代理生成 |

未采用、且不要再试的路径：

- **RenderLayers 专用层 + 离屏相机**：Bevy 提取 mesh 需要 `ViewVisibility`；代理若不被任何相机「看见」就不会进渲染世界，阴影也没有。离屏相机补 `ViewVisibility` 在实践中不可靠。
- **在 `Material::specialize` 里全局关 `depth_write`**：会连阴影 pass 一起关掉，代理完全不投影。

## 关键文件

| 路径 | 作用 |
|------|------|
| [`spawn.rs`](../../src/game/world/rendering/spawn.rs) | 将世界传送带和放置预览的各级网格标记为 `NotShadowCaster` |
| [`shadow_proxy_material.rs`](../../src/game/world/rendering/shadow_proxy_material.rs) | `ShadowProxyMaterial` + Plugin |
| [`assets/shaders/shadow_proxy_material.wgsl`](../../assets/shaders/shadow_proxy_material.wgsl) | 主视角 discard（Metal 需 `discard` 后仍有 `return`） |
| [`model_spawn.rs`](../../src/game/blocks/model_spawn.rs) | 高模插 `NotShadowCaster`；spawn 代理子实体 |
| [`render_assets/mod.rs`](../../src/game/world/render_assets/mod.rs) | `shadow_proxy_material`、立方体（复用 `block`）、钻头圆锥 mesh |
| [`game/mod.rs`](../../src/game/mod.rs) | 注册 `ShadowProxyMaterialPlugin` |

```mermaid
flowchart TB
  Root[工厂块根 / model_root]
  High[GLB 高模 Mesh3d]
  Proxy[代理 Mesh3d + ShadowProxyMaterial]
  Main[主相机色缓冲]
  Shadow[平行光 cascade 深度]

  Root --> High
  Root --> Proxy
  High -->|NotShadowCaster| Main
  High -.->|不进| Shadow
  Proxy -->|fragment discard| Main
  Proxy -->|enable_shadows 深度| Shadow
```

## 运行时行为摘要

1. 世界传送带的网格统一带有 `NotShadowCaster`。每节省去一个代理实体及其级联阴影绘制，避免整格代理遮住真实侧槽。
2. `spawn_factory_drill` 给已放置的钻头生成一个立方体和一个沿局部 `-Z` 的 8 边圆锥。代理挂在固定根节点上，钻头自旋时投影保持稳定。
3. 材质：`enable_prepass = false`，`enable_shadows = true`；主 pass 用自定义 fragment discard。

## 后续：给新方块加代理

按复杂度选一档即可。

### A. 整格立方体就够（多数静态工厂块）

在方块的模型生成入口将可见零件标记为 `NotShadowCaster`，并为已放置的模型生成一个立方体代理。代理的外形需要考虑模型表面的凹陷，以免造成自遮挡。

### B. 需要自定义粗几何（多格、伸出、细长等）

1. 将可见零件标记为 `NotShadowCaster`。
2. 在 [`WorldRenderAssets`](../../src/game/world/render_assets/mod.rs) 增加代理 mesh（或复用已有）。
3. 在对应 spawn 路径（如 `spawn_factory_drill` / 将来的 pusher）里显式 spawn 代理子实体，使用：

   ```rust
   Mesh3d(assets.…),
   MeshMaterial3d(assets.shadow_proxy_material.clone()),
   Transform::…, // 局部对齐方块朝向 / 占用格
   ```

4. **动态部件**（活塞头、会动的 Stage）：代理挂在**会动的子根**上，否则影子留在原地。钻头旋转件例外：代理固定在块根，不跟 Head 转。

### C. 不要做的事

- 不要给代理加 `NotShadowCaster`。
- 不要用 `Visibility::Hidden` 藏代理（会连阴影一起裁掉）。
- 不要在 `specialize` 里无条件关闭 `depth_write`。
- 图标 / bake 路径保持 `icon_layer.is_some()` 时跳过即可，无需单独分支。

### 验收

1. 设置里打开阴影。
2. 拖动传送带或钻头的放置预览，确认地面只显示已放置方块的阴影。
3. 已放置的钻头在地面投下粗轮廓影。已放置的传送带只接收周围物体的投影，侧面凹槽在远近视角下均可辨认。
4. 对比：关阴影 vs 开阴影 + 代理，工厂密集存档的 Frame ms。

## 扩展优先级（建议）

| 优先级 | 种类 | 建议代理 |
|--------|------|----------|
| 已做 | Conveyor / ReverseConveyor | 仅接收阴影 |
| 已做 | Drill | 立方体 + 圆锥 |
| 高 | Wire / Pusher / Blocker / Detector | 立方体；伸出活塞可另挂头上小盒 |
| 中 | Rotator / CounterRotator / Lifter 等 | 立方体通常够用 |

场景 chunk、材料立方体维持现状（面数低或已合并），不必上代理。
