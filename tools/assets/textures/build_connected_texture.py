#!/usr/bin/env python3
"""从底纹与可选手绘边框生成场景块、材料块共用的 47 格连接纹理。"""

import argparse
import json
import math
from pathlib import Path

from PIL import Image

COLUMNS = 8
PADDING = 8
TOP_INDEX = 47
BOTTOM_INDEX = 48
CORNER_EDGES = ((0, 3), (0, 1), (2, 1), (2, 3))
CLOCKWISE = (
    None, Image.Transpose.ROTATE_270, Image.Transpose.ROTATE_180, Image.Transpose.ROTATE_90,
)


def rotate(image, turns):
    """复用上边或左上角素材，按顺时针转到目标方向。"""
    return image if turns == 0 else image.transpose(CLOCKWISE[turns])


def canonical_mask(mask):
    """对角只在连接了它相邻的两条边时参与图案选择。"""
    for i, (a, b) in enumerate(CORNER_EDGES):
        if not (mask & (1 << a) and mask & (1 << b)):
            mask &= ~(1 << (4 + i))
    return mask


def open_png(path):
    """统一以 RGBA 读取 PNG，保留手绘边框的透明度。"""
    with Image.open(path) as image:
        if image.format != "PNG":
            raise ValueError(f"{path}: expected a PNG image")
        return image.convert("RGBA")


def png_in_pack(pack, filename):
    """按运行时同样的约定，只读取方块包内的 PNG 文件。"""
    if not isinstance(filename, str) or Path(filename).suffix != ".png" or any(
        char in filename for char in "/\\:"
    ):
        raise ValueError(f"{pack}: invalid PNG filename {filename!r}")
    return pack / filename


def default_edge(size):
    """默认金属收边，由一条跨接缝一致的颜色剖面构成。"""
    width = max(2, round(size / 7))
    edge = Image.new("RGBA", (size, width))
    bands = (
        (0.12, (34, 46, 51, 255)),
        (0.44, (131, 151, 159, 255)),
        (0.57, (54, 76, 85, 255)),
        (0.71, (31, 46, 51, 65)),
        (1.00, (0, 0, 0, 0)),
    )
    for y in range(width):
        color = next(color for end, color in bands if y / width < end)
        edge.paste(color, (0, y, size, y + 1))
    return edge


def default_corners(edge):
    """从直边生成 45 度外角和圆弧内角，匹配原素材的边缘剖面。"""
    size, width = edge.size
    outer = Image.new("RGBA", (width, width))
    inner = Image.new("RGBA", (width, width))
    for y in range(width):
        for x in range(width):
            outer.putpixel((x, y), edge.getpixel((x, y) if y <= x else (size - 1 - y, x)))
            distance = int(math.hypot(x, y))
            if distance < width:
                inner.putpixel((x, y), edge.getpixel((x, distance)))
    return outer, inner


def compose_face(base, mask, edges, outer, inner):
    """对底纹叠加露出的边及角，连接处露出底纹。"""
    size = base.width
    width = edges[0].height
    layer = Image.new("RGBA", base.size)
    coords = ((0, 0), (size - width, 0), (0, size - width), (0, 0))
    for i, (edge, pos) in enumerate(zip(edges, coords)):
        if not mask & (1 << i):
            layer.paste(edge, pos)

    corners = ((0, 0), (size - width, 0), (size - width, size - width), (0, size - width))
    for i, (a, b) in enumerate(CORNER_EDGES):
        connected = ((mask >> a) & 1) + ((mask >> b) & 1)
        if connected == 0:
            layer.paste(outer[i], corners[i])
        elif connected == 2 and not mask & (1 << (4 + i)):
            layer.paste(inner[i], corners[i])

    return Image.alpha_composite(base, layer)


def padded_tile(tile):
    """复制四条边上的像素，避免远距离过滤从相邻面片采色。"""
    size = tile.width
    padded = Image.new("RGB", (size + 2 * PADDING, size + 2 * PADDING))
    padded.paste(tile, (PADDING, PADDING))
    for side in range(4):
        working = rotate(padded, side)
        row = working.crop((PADDING, PADDING, PADDING + size, PADDING + 1))
        working.paste(row.resize((size, PADDING)), (PADDING, 0))
        working.paste(row.crop((0, 0, 1, 1)).resize((PADDING, PADDING)), (0, 0))
        padded = rotate(working, (-side) % 4)
    return padded


def make_icon(side, top):
    """从生成的贴图绘制单块资源包预览图标。"""
    canvas = Image.new("RGBA", (256, 256))
    edges = (
        ((128, 15), (232, 68), (24, 68), top, 1.12),
        ((24, 68), (128, 121), (24, 186), side, 0.72),
        ((128, 121), (232, 68), (128, 239), side, 0.93),
    )
    for origin, x_end, y_end, tile, light in edges:
        ux, uy = (a - b for a, b in zip(x_end, origin))
        vx, vy = (a - b for a, b in zip(y_end, origin))
        inv = tile.width / (ux * vy - uy * vx)
        a, b, d, e = inv * vy, -inv * vx, -inv * uy, inv * ux
        face = Image.blend(Image.new("RGB", tile.size), tile.convert("RGB"), light).convert("RGBA")
        projection = face.transform(
            canvas.size, Image.Transform.AFFINE,
            (a, b, -a * origin[0] - b * origin[1], d, e, -d * origin[0] - e * origin[1]),
            Image.Resampling.BILINEAR,
        )
        canvas.alpha_composite(projection)
    return canvas.resize((128, 128), Image.Resampling.LANCZOS)


def build(pack, icon):
    """读取资源包的配置，保存固定布局图集和普通单块贴图。"""
    config = json.loads((pack / "meta.json").read_text(encoding="utf-8"))["connected_texture"]
    out = png_in_pack(pack, config["atlas"])
    base = open_png(pack / "base.png")
    size = base.width
    if base.height != size or size < 8 or (size + 2 * PADDING) * COLUMNS > 4096:
        raise ValueError("base.png must be square, between 8 and 496 pixels wide")
    if base.getchannel("A").getextrema() != (255, 255):
        raise ValueError("base.png must be opaque")
    edge_path = pack / "edge.png"
    edge = open_png(edge_path) if edge_path.is_file() else default_edge(size)
    width = edge.height
    if edge.width != size or not 1 <= width <= size // 2:
        raise ValueError("edge.png must span the tile width and cover at most half its height")
    default_outer, default_inner = default_corners(edge)

    def corner(name, fallback):
        path = pack / name
        image = open_png(path) if path.is_file() else fallback
        if image.size != (width, width):
            raise ValueError(f"{name} must be {width} × {width} pixels")
        return tuple(rotate(image, turn) for turn in range(4))

    edges = tuple(rotate(edge, turn) for turn in range(4))
    outer = corner("outer_corner.png", default_outer)
    inner = corner("inner_corner.png", default_inner)
    masks = sorted({canonical_mask(mask) for mask in range(256)})
    assert len(masks) == TOP_INDEX
    tiles = {i: compose_face(base, mask, edges, outer, inner) for i, mask in enumerate(masks)}

    sources = {"base.png", "edge.png", "outer_corner.png", "inner_corner.png", "texture.png", "icon.png"}
    for key, index in (("top", TOP_INDEX), ("bottom", BOTTOM_INDEX)):
        if key not in config:
            continue
        path = png_in_pack(pack, config[key])
        sources.add(path.name)
        tiles[index] = open_png(path)
        if tiles[index].size != base.size or tiles[index].getchannel("A").getextrema() != (255, 255):
            raise ValueError(f"{key} must be opaque and match the size of base.png")
    if out.name in sources or any(config.get(key) in ("texture.png", "icon.png") for key in ("top", "bottom")):
        raise ValueError("atlas, optional face sources, and generated texture/icon need distinct filenames")

    stride = size + 2 * PADDING
    atlas = Image.new("RGB", (stride * COLUMNS, stride * COLUMNS))
    for index, tile in tiles.items():
        atlas.paste(padded_tile(tile), ((index % COLUMNS) * stride, (index // COLUMNS) * stride))
    atlas.save(out, optimize=True)
    tiles[0].convert("RGB").save(pack / "texture.png", optimize=True)
    if icon:
        make_icon(tiles[0], tiles.get(TOP_INDEX, tiles[0])).save(pack / "icon.png", optimize=True)
    return out


def main():
    """给资源作者提供直接对方块目录生成图集的入口。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pack", type=Path, help="包含 meta.json 和底纹的方块目录")
    parser.add_argument("--icon", action="store_true", help="同时生成单块的预览图标")
    args = parser.parse_args()
    try:
        print(build(args.pack, args.icon))
    except (KeyError, OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
