"""把最终模型渲染与原始涂层纹理排成审阅图，不生成资源包图标。"""

import argparse
from pathlib import Path

from PIL import Image, ImageDraw, ImageOps

from generate_surface_patterns import PATTERNS, PAINT_MATERIALS, font


def compose(root: Path, *, samples: bool) -> None:
    """分两行展示四种印花与四种滚刷，保留清楚的名称与类型。"""
    image = Image.new("RGB", (1600, 1100), (25, 34, 42))
    draw = ImageDraw.Draw(image)
    draw.text((36, 25), "OIF / SURFACE PATTERNS", font=font(30), fill=(230, 224, 206))
    draw.text((36, 69), "APPLIED TO MATERIAL FACES" if samples else "INDUSTRIAL MARKINGS + REPEATING COATINGS", font=font(17), fill=(154, 174, 185))
    for row, category in enumerate(("stamp", "paint")):
        top = 115 + row * 480
        draw.text((36, top), "01 / STAMP LABELS" if row == 0 else "02 / ROLLER PATTERNS", font=font(23), fill=(224, 161, 75))
        for column, (kind, values) in enumerate(PATTERNS.items()):
            left = 24 + column * 394
            if samples:
                source = root / "samples" / f"{category}_{kind}.png"
            elif category == "stamp":
                source = root / "stamps" / f"{kind}_front.png"
            else:
                source = PAINT_MATERIALS / kind / "texture.png"
            thumb = ImageOps.contain(Image.open(source).convert("RGB"), (370, 370), Image.Resampling.LANCZOS)
            image.paste(thumb, (left + (370 - thumb.width) // 2, top + 43 + (370 - thumb.height) // 2))
            title = values[4] if category == "stamp" else values[6]
            draw.text((left + 185, top + 429), title.upper(), anchor="mm", font=font(19), fill=(230, 224, 206))
    target = root / ("surface_samples.png" if samples else "surface_patterns.png")
    image.save(target)
    print(target)


def main() -> None:
    """从既有模型烘焙结果生成两张完整审阅图。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--preview-dir", type=Path, required=True)
    args = parser.parse_args()
    compose(args.preview_dir, samples=False)
    compose(args.preview_dir, samples=True)


if __name__ == "__main__":
    main()
