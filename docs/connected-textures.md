# 制作可连接纹理的方块

场景块和材料块使用同一套资源格式。把资源放在全局 `assets/scene_blocks/<id>/` 或 `assets/material_blocks/<id>/`，也可以放在关卡目录里的同名 `assets/` 子目录。关卡方案继承所属谜题的资源。每种方块使用原有的字符串 ID 和图标，运行时根据邻接关系选择面片。

## 最简素材

在方块目录内写 `meta.json`，并放一张可平铺、不透明的方形 `base.png`。示例使用 112 × 112 像素。

```json
{
  "id": "example_panel",
  "connected_texture": {
    "atlas": "connected.png"
  }
}
```

运行同一个生成工具。它需要 Pillow，会生成图集和用于回退的 `texture.png`。加 `--icon` 时还会生成 `icon.png`，可省略这个参数以保留自己的图标。

```sh
python3 tools/assets/textures/build_connected_texture.py assets/scene_blocks/example_panel --icon
```

## 自定义收边

以下三张图用带透明通道的 PNG。每张图都只画一个方向，工具旋转到另外几个方向。直边两端应能自然接续，角图与直边的颜色、线宽和透明度在接合处应当一致。

| 文件 | 112 像素底纹示例 | 画法 |
| --- | --- | --- |
| `edge.png` | 112 × 16 | 画面上边缘向下 16 像素的一条完整边框。 |
| `outer_corner.png` | 16 × 16 | 左上外角，边框沿上边和左边。 |
| `inner_corner.png` | 16 × 16 | 左上凹角，素材覆盖当前方块因左上对角缺口而露出的四分之一角。 |

直边可单独提供。缺省角图会从直边剖面合成，直边也可以使用工具内置的默认样式。

需要顶面或底面单独铺一张图时，在 `connected_texture` 里增加 `"top": "top.png"` 或 `"bottom": "bottom.png"`，图片尺寸与底纹相同。工具把专用面一起打进图集。省略的面沿用侧面的连接规则。

## 游戏示例

- `joined_wall_panel` 使用默认边框和六面连接。
- `joined_floor_panel` 的侧面连接，顶面和底面分别使用独立贴图。
- `joined_enamel` 是可加工的浅色材料块。
- `joined_copper` 是可加工的铜板材料块，带三张自定义边框素材。

连接只看同种方块的共面邻居。墙面外轮廓和凹角保留收边，底纹密度按一格一张保留。连接纹理用于标准实心立方体，沿用现有碰撞、焊接、滚刷与印花设置。场景块继续按区块合批，材料块在邻居变动或动画落位时刷新受影响的网格。

## 按世界坐标平铺和选花色

普通立方体场景块、材料块都可以在 `meta.json` 中配置 `world_texture`。例如，以下草地在每格采样一张完整贴图，普通草地和有花草地的权重分别为 95 和 5。

```json
{
  "id": "meadow",
  "world_texture": {
    "size": [1, 1],
    "variant_scope": "cell",
    "variants": [
      { "texture": "grass.png", "weight": 95 },
      { "texture": "flowers.png", "weight": 5 }
    ]
  }
}
```

把两张等尺寸的 PNG 放在该方块的资源目录里，游戏会自动拼图集，合成后的宽和高各最多 4096 像素。每张列入 `variants` 的贴图都参与抽选。权重是 1 到 65535 的整数，总和可以任意。同一世界格的六面使用同一种花色，放置预览、区块重建和读档都能复现。

做跨格瓷板时，把 `size` 改为 `[2, 3]`、`variant_scope` 改为 `"tile"`（默认）。在同一个平面上，每个对齐世界网格的 2×3 区域选一整张图，六个方块各取对应部分。只提供一张图时，直接放 `texture.png` 并省略 `variants` 即可。
