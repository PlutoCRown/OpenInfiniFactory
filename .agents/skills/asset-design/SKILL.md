---
name: asset-design
description: >-
  OpenInfiniFactory 资源设计：设计或修改工厂块、材料块、场景块和印花的
  模型、贴图、PBR 材质与图标。工厂块遵循共享工业设计 token，使用可复用
  Python / Blender bpy 脚本生成 GLB，并从模型烘焙图标。适用于外观设计、
  减面和 assets 下的 texture.png / model.glb / icon.png 编辑；不处理模拟逻辑。
---

# 资源设计

## 工厂块的设计语言

设计或修改工厂块时先读 [工业外观规范](references/factory-style.md)。默认沿用
已确认的 Pusher / Blocker 风格：蓝灰喷漆壳体、橙色功能结构、深色工作面、
克制的金属与边缘磨损；通过粗糙度、法线和少量结构细节丰富大色块。
材料与自然场景资源保持自身的材质和色彩，不强制套用工厂配色。

实现时复用以下模块，避免复制一套略有不同的硬编码数值：

- `tools/assets/common/factory_design.py`：材质角色、细节尺度、倒角、图格分辨率与 UV 内缩。
- `tools/assets/common/surface_texture.py`：程序微表面、边缘磨损、高度转法线与图集写出（普通 Python）。
- `tools/assets/common/factory_surface.py`：标准 glTF 颜色 / 法线 / ORM 材质节点（Blender）。
- `tools/assets/models/factory/bake_factory_previews.py`：从最终 GLB 烘焙统一光照预览、俯视图和图标。

新增材质角色或跨机器通用的参数放进 token；箭头、接口、独有接缝等功能造型留在各机器脚本。
用户要求不同的美术方向时以用户要求为准，不把默认配色变成所有资源的限制。

## 何时启用

- 新建或改 `texture.png` / `model.glb` / `icon.png`
- 用户说 Texture、贴图、PNG、GLB、Icon、图标、材质外观、Blender、bpy
- 目录在 `assets/material_blocks|scene_blocks|stamp_materials|paint_materials|factory_blocks/`

**不要**为「加一种外观」去改 Rust catalog；扫描资源包即可。模拟逻辑问题走 `sim-debug-http`。

---

## 硬规则（必须遵守）

1. **写文件用可复用 Python 脚本**，落到 `tools/assets/`；禁止只跑一次就丢的 heredoc。
2. **新建 / 大改 `model.glb` → 默认用 Blender `bpy`**（倒角、布尔、多物件合成很常见）。仿写 `tools/assets/models/factory/generate_*.py` 或 `tools/assets/models/material/generate_aluminum_glb.py`；公共 API 见 `tools/assets/common/bpy_util.py`。
3. **仅改贴图、网格不动**：可用纯 Python 换 GLB 内嵌 PNG（`common/glb_embed.py` / `textures/generate_gypsum_texture.py`），或只写 `texture.png`。
4. **`icon.png` 禁止手绘**。外观就绪后跑 bake。
5. 有视觉：可用 Read 看 PNG。无视觉：用 PIL 查尺寸/像素。
6. `id`：`^[a-z][a-z0-9_]*$`，目录名 = `meta.json` 的 `id`；材料勿与场景撞名（`glass`→`glass_material`）。

---

## 目录结构

```text
tools/assets/
  common/           paths / bpy_util / png_util / glb_embed
  models/factory/   工厂块 bpy → GLB
  models/material/  材料块 bpy → GLB
  models/scene/     场景块 bpy → GLB
  models/stamp/     印花薄板 bpy → GLB
  textures/         PIL / zlib 只写贴图
```

按功能划分：`models/` 出网格（一律 bpy），`textures/` 出贴图；子目录按资源类型（factory / material / scene / stamp）。

---

## 模型怎么做：bpy 优先

| 情况                               | 做法                                                |
| ---------------------------------- | --------------------------------------------------- |
| 新网格、倒角、布尔、多物件、多材质 | **`bpy`** + `bpy.ops.export_scene.gltf`             |
| 单位立方体 / 只要六面同图          | 只写 `texture.png`，不要假 GLB                      |
| 已有 GLB，只换皮                   | `common.glb_embed.replace_glb_texture`，或 bpy 重导 |

### bpy 脚本约定

```text
/Applications/Blender.app/Contents/MacOS/Blender --background \
  --python tools/assets/models/<area>/generate_<id>_glb.py
```

- 脚本开头把 `tools/assets` 加入 `sys.path`，再 `from common.bpy_util import ...`、`from common.paths import REPO_ROOT`
- 清空场景 → 建 mesh/mat →（可选）join → 工厂块用 `export_factory_glb(...)`（`export_yup=True`；默认烘**顶点色 AO** 到 COLOR_0，不用贴图乘色）
- **坐标系**：Blender Z-up；导出后与游戏一致。块心原点，约 `[-0.5, 0.5]^3`
- 贴图：嵌入 GLB；有 `model.glb` 后通常删掉外部临时贴图（铝块脚本即如此）

模板优先读：

- `tools/assets/models/factory/generate_pusher_glb.py`（多部件 + 导出）
- `tools/assets/models/factory/generate_conveyor_glb.py`（布尔 / 贴图）
- `tools/assets/models/material/generate_aluminum_glb.py`（倒角立方 + 烤贴图进 GLB）
- `tools/assets/common/bpy_util.py`（不要再复制 clear_scene / mesh_cube / export_glb）

**不要**为「可能有倒角」的新模型去手写 glTF 顶点；一律 bpy + `common.bpy_util`。

---

## 资源包规律

| 类型 | 目录                           | 外观优先级                  | icon                    |
| ---- | ------------------------------ | --------------------------- | ----------------------- |
| 材料 | `assets/material_blocks/<id>/` | `model.glb` ≻ `texture.png` | bake `--materials-only` |
| 场景 | `assets/scene_blocks/<id>/`    | 同上；可选 `collision.glb`  | bake `--scene-only`     |
| 印花 | `assets/stamp_materials/<id>/` | **必须** `model.glb`        | bake `--stamps-only`    |
| 滚刷 | `assets/paint_materials/<id>/` | **仅** `texture.png`        | texture 可作预览        |
| 工厂 | `assets/factory_blocks/<id>/`  | `model.glb`（bpy）          | bake `--factory-only`   |

- **单位方块的 `texture.png`**：可沿用已有 32×32 像素风；工厂 PBR 图集按共享 token 的分辨率生成，不压成 32×32。
- **`icon.png`**：128×128，bake 生成。
- **`meta.json`**：逻辑字段；新包补 i18n（`docs/report/add_material_block.md` / `add_scene_block.md`）。

加载口诀：**有 GLB 用 GLB；否则 texture 贴单位立方体；两者都无报错跳过。**

---

## 现成脚本

### bpy → GLB

- 工厂：`tools/assets/models/factory/generate_*.py`
- 材料：`tools/assets/models/material/generate_aluminum_glb.py`
- 场景：`tools/assets/models/scene/generate_{quartz,grass,short_grass_and_glass}.py`
- 印花：`tools/assets/models/stamp/generate_stamp_glb.py`

### 贴图 / 换皮（PIL）

| 脚本                                               | 用途                             |
| -------------------------------------------------- | -------------------------------- |
| `tools/assets/textures/generate_pixel_textures.py` | 多种 32×32 像素贴图              |
| `tools/assets/textures/generate_gypsum_texture.py` | 立方体贴图 + 斜坡 GLB 换 PNG     |
| `tools/assets/textures/generate_face_textures.py`  | material_1~4 面板 texture+normal |
| `tools/assets/textures/generate_surface_patterns.py` | 印花标识、滚刷平铺纹样和对应 i18n 名称 |

### Icon

工厂 GLB 可直接使用 Blender 烘焙，无需编译或运行游戏：

```bash
Blender --background --python tools/assets/models/factory/bake_factory_previews.py \
  -- --only rotator counter_rotator --output-dir /tmp/oif-preview --bake-icons --top-view
```

`--only` 可指定其他资源目录；有 `extended.glb` 时会同时生成伸出预览。
图标仍为 128×128 透明 PNG，不能画一个与实际模型不一致的替代图。
既有游戏渲染器 bake 入口如下；会调用 `cargo run`，仅在会话允许运行时使用，
遵守 AGENTS.md 和用户指令，不能因烘图标自行绕过运行限制。

```bash
./scripts/bake_scene_icons.sh --materials-only --only <id>
./scripts/bake_scene_icons.sh --scene-only --only <id>
./scripts/bake_scene_icons.sh --stamps-only --only <id>
./scripts/bake_factory_icons.sh
./scripts/bake_factory_icons.sh --only conveyor
```

---

## 工作流

```
1. 定类型与 id → assets/.../<id>/
2. 要网格？ → 仿写 bpy generate_*_glb.py（复用 common.bpy_util）→ Blender --background --python …
   只要立方体贴图？ → textures/ 下 PIL 脚本写 texture.png
3. （新包）meta.json + i18n
4. bake icon
5. 抽查 PNG / 进游戏看一眼
```

### 只改贴图、保留网格

`generate_gypsum_texture.py` / `glb_embed.replace_glb_texture`，或 bpy 改材质后重导。

### 新斜坡 / 异形 / 机器

**bpy** 建模导出；坐标系与现有块一致。

---

## 贴图脚本写法（非 bpy）

```python
from pathlib import Path
import sys
_TOOLS = Path(__file__).resolve().parents[1]  # tools/assets
sys.path.insert(0, str(_TOOLS))
from common.paths import REPO_ROOT, MATERIAL_BLOCKS
from PIL import Image

OUT = MATERIAL_BLOCKS / "<id>"
```

确定性 seed；不要在脚本里画 isometric icon。

---

## 反模式

- 新模型用手写 glTF「省事」（遇到倒角/布尔就崩）
- 手绘 `icon.png`
- 绝对路径、一次性 heredoc 不落盘
- 在脚本里再复制一份 `clear_scene` / `export_glb`（用 `common.bpy_util`）
- paint 包加 GLB / stamp 无 GLB
- 改完外观不 bake
