"""生成工作甲板、结构墙板和封底格栅的场景模型和材质图标。"""

from io import BytesIO
import json
from math import sin, tau
from pathlib import Path
import random
import sys

from PIL import Image, ImageDraw, ImageEnhance

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from common.glb_embed import replace_glb_texture
from common.paths import SCENE_BLOCKS

# 同一尺寸的纹理保留接缝尺度，使用不同粗糙度表现涂层和钢材。
SIZE = 128
SURFACES = {
    "industrial_deck": ((92, 103, 109), 0.16, 0.72),
    "industrial_cladding": ((61, 74, 86), 0.24, 0.58),
    "industrial_grate": ((51, 58, 64), 0.42, 0.48),
}


def generate_surface(kind, color):
    """烘焙低对比度表面变化、面板边缘和凹槽，适合大面积铺设。"""
    rng = random.Random(kind)
    oxide = Image.new("RGB", (SIZE, SIZE))
    oxide.putdata([
        tuple(round(channel + 1.6 * sin(tau * (x + y * 0.30) / SIZE)
                    + 1.2 * sin(tau * (x * 0.22 - y) / SIZE)
                    + 1.0 * rng.uniform(-1, 1))
              for channel in color)
        for y in range(SIZE) for x in range(SIZE)
    ])
    draw = ImageDraw.Draw(oxide)

    def shade(offset):
        return tuple(channel + offset for channel in color)

    draw.rectangle((0, 0, 127, 127), outline=shade(-27), width=2)
    draw.line((3, 124, 3, 3, 124, 3), fill=shade(10), width=1)
    draw.line((124, 3, 124, 124, 3, 124), fill=shade(-12), width=1)
    if kind == "industrial_deck":
        draw.rounded_rectangle((11, 11, 116, 116), radius=8, outline=shade(-7), width=1)
        for x in (8, 119):
            for y in (8, 119):
                draw.ellipse((x - 2, y - 2, x + 2, y + 2), fill=shade(-16))
                draw.line((x - 1, y, x + 1, y), fill=shade(5))
    elif kind == "industrial_cladding":
        draw.rectangle((13, 13, 114, 114), outline=shade(-11), width=2)
        draw.line((16, 111, 16, 16, 111, 16), fill=shade(8))
        draw.line((23, 97, 104, 97), fill=shade(-6))
        draw.line((23, 99, 104, 99), fill=shade(4))
    else:
        draw.rounded_rectangle((10, 10, 117, 117), radius=4, fill=shade(-23))
        for y in range(17, 113, 9):
            draw.rectangle((15, y, 112, y + 4), fill=shade(8))
            draw.line((15, y, 112, y), fill=shade(19))
        for x in (17, 63, 110):
            draw.line((x, 13, x, 114), fill=shade(3), width=3)
    return oxide


def render_icon(texture):
    """用纹理投影出三面等轴视图，沿用资源本身的接缝和凹槽。"""
    image = Image.new("RGBA", (256, 256))
    faces = (
        ((128, 20), (230, 73), (26, 73), 1.12),
        ((26, 73), (128, 126), (26, 181), 0.76),
        ((128, 126), (230, 73), (128, 234), 0.93),
    )
    for (x, y), a, b, light in faces:
        ux, uy = a[0] - x, a[1] - y
        vx, vy = b[0] - x, b[1] - y
        det = ux * vy - uy * vx
        dux, duy = SIZE * vy / det, -SIZE * vx / det
        dvx, dvy = -SIZE * uy / det, SIZE * ux / det
        face = ImageEnhance.Brightness(texture).enhance(light).convert("RGBA")
        face = face.transform(image.size, Image.Transform.AFFINE, (
            dux, duy, -x * dux - y * duy,
            dvx, dvy, -x * dvx - y * dvy,
        ), Image.Resampling.BILINEAR)
        image.alpha_composite(face)
    return image.resize((128, 128), Image.Resampling.LANCZOS)


def main():
    """把共享的满格场景网格写成各自的 PBR GLB，并输出元数据和图标。"""
    for name, (color, metallic, roughness) in SURFACES.items():
        directory = SCENE_BLOCKS / name
        texture = generate_surface(name, color)
        encoded = BytesIO()
        texture.save(encoded, format="PNG", optimize=True)
        replace_glb_texture(Path(__file__).resolve().parents[1] / "templates" / "cube.glb", encoded.getvalue(),
                            directory / "model.glb", name, metallic=metallic, roughness=roughness)
        render_icon(texture).save(directory / "icon.png")
        (directory / "meta.json").write_text(json.dumps({
            "$schema": "../../../schemas/scene_block.meta.schema.json",
            "id": name, "collision": True,
        }, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
