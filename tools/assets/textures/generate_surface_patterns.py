"""生成印花工业标识与可平铺滚刷纹样；保留旧编号并同步中英文菜单名称。"""

from __future__ import annotations

import json
import math
from pathlib import Path
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

# 资源工具路径与印刷配色；标识不强制使用机器壳体色。
_TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(_TOOLS))
from common.paths import PAINT_MATERIALS, REPO_ROOT, STAMP_MATERIALS

# 每种旧编号对应一个可辨认的工业图案，名称不暗示额外游戏功能。
PATTERNS = {
    "red": ((174, 65, 51), "HAZARD", "H-01", "危险警示", "Hazard Label", "耐热砖纹", "Ceramic Brick"),
    "green": ((59, 111, 85), "CHECKED", "Q-02", "检验合格", "Inspection Mark", "导电网格", "Circuit Grid"),
    "blue": ((58, 103, 134), "FLOW", "F-03", "流向箭头", "Flow Direction", "蓝灰护板", "Blue-gray Cladding"),
    "yellow": ((210, 162, 56), "HIGH VOLTAGE", "E-04", "高压标识", "High Voltage", "黄黑警戒纹", "Hazard Stripes"),
}
# 米白油墨、深灰底墨与印花纹理尺寸。
INK = (38, 46, 48)
PAPER = (218, 215, 197)
STAMP_SIZE = (520, 480)
PAINT_SIZE = 512


def font(size: int) -> ImageFont.FreeTypeFont:
    """优先使用本机等宽字体，缺失时回退到 Pillow 字体。"""
    for candidate in ("/System/Library/Fonts/Menlo.ttc", "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"):
        if Path(candidate).is_file():
            return ImageFont.truetype(candidate, size)
    return ImageFont.load_default(size=size)


def polygon(cx: float, cy: float, radius: float, count: int, angle: float) -> list:
    """给警示符号生成规则多边形顶点。"""
    return [(cx + radius * math.cos(angle + i * math.tau / count), cy + radius * math.sin(angle + i * math.tau / count)) for i in range(count)]


def stamp_texture(kind: str) -> Image.Image:
    """以大符号、留白和细小铭牌信息绘制完整印花正面。"""
    accent, title, serial, *_ = PATTERNS[kind]
    image = Image.new("RGB", STAMP_SIZE, PAPER)
    draw = ImageDraw.Draw(image)
    draw.rectangle((0, 0, 519, 479), outline=INK, width=8)
    draw.rectangle((15, 15, 504, 464), outline=(122, 130, 119), width=2)
    draw.rectangle((28, 30, 37, 66), fill=accent)
    draw.text((52, 35), "OIF / PROCESS", font=font(20), fill=INK)
    draw.text((484, 35), serial, anchor="ra", font=font(20), fill=INK)
    draw.line((29, 80, 490, 80), fill=INK, width=2)
    if kind == "red":
        draw.polygon(polygon(260, 224, 124, 8, math.pi / 8), fill=accent)
        draw.rounded_rectangle((246, 143, 274, 240), radius=4, fill=PAPER)
        draw.ellipse((245, 264, 275, 294), fill=PAPER)
    elif kind == "green":
        draw.polygon(polygon(260, 224, 124, 6, -math.pi / 2), fill=accent)
        draw.line((195, 227, 241, 272, 327, 181), fill=PAPER, width=27, joint="curve")
    elif kind == "blue":
        draw.polygon([(144, 193), (284, 193), (284, 141), (384, 224), (284, 307), (284, 255), (144, 255)], fill=accent)
        draw.rectangle((109, 193, 125, 255), fill=accent)
    else:
        draw.polygon([(260, 103), (402, 337), (118, 337)], fill=INK)
        draw.polygon([(260, 124), (383, 325), (137, 325)], fill=accent)
        draw.polygon([(267, 160), (224, 240), (254, 240), (241, 297), (303, 213), (271, 213), (291, 160)], fill=INK)
    draw.text((260, 356), title, anchor="mt", font=font(32 if kind == "yellow" else 39), fill=INK)
    draw.line((29, 413, 490, 413), fill=INK, width=2)
    draw.text((30, 435), "FACTORY / " + serial, anchor="lm", font=font(16), fill=INK)
    for index in range(36):
        if (index * 7 + 3) % 11 > 3:
            draw.rectangle((360 + index * 3, 429, 361 + index * 3, 447), fill=INK)
    # 轻微油墨与底材颗粒保持为平面颜色，不绘制高光或阴影。
    pixels = np.asarray(image).astype(float)
    rng = np.random.default_rng(710 + list(PATTERNS).index(kind))
    pixels += rng.normal(0, 0.65, (*pixels.shape[:2], 1))
    return Image.fromarray(np.clip(pixels, 0, 255).astype("uint8"))


def paint_texture(kind: str, size: int = PAINT_SIZE) -> Image.Image:
    """用周期坐标绘制完整不透明涂层，所有细节在相邻面上连续重复。"""
    y, x = np.mgrid[:size, :size].astype(float)
    x, y = x % PAINT_SIZE, y % PAINT_SIZE
    # 统一以 512 为周期，可输出双倍范围来验证拼接。
    grain = 0.8 * np.sin(math.tau * (x * 73 + y * 37) / 512) + 0.45 * np.cos(math.tau * (x * 139 - y * 91) / 512)
    if kind == "red":
        row = np.floor(y / 128)
        u, v = (x + (row % 2) * 128) % 256, y % 128
        tile = (np.floor((x + (row % 2) * 128) / 256) % 2)
        variation = 5 * np.cos(row * math.pi / 2 + tile * math.pi)
        rgb = np.stack((146 + variation, 77 + variation * .6, 57 + variation * .5), axis=-1)
        seam = (np.minimum(u, 256 - u) < 3) | (np.minimum(v, 128 - v) < 3)
        rgb[seam] = (55, 57, 54)
        edge = (~seam) & ((np.minimum(u, 256 - u) < 5) | (np.minimum(v, 128 - v) < 5))
        rgb[edge] *= .86
    elif kind == "green":
        rgb = np.zeros((*x.shape, 3)) + (37, 66, 60)
        u, v = x % 256, y % 256
        # 四条转折走线跨越纹样边界，节点是图案而非真实电路功能。
        trace = (np.abs(v - 64) < 3) | (np.abs(u - 192) < 3)
        trace |= ((u > 32) & (u < 130) & (np.abs(v - 168) < 3))
        trace |= ((v > 64) & (v < 171) & (np.abs(u - 128) < 3))
        trace |= ((u > 62) & (u < 192) & (np.abs(v - 224) < 3))
        trace |= ((v > 168) & (v < 227) & (np.abs(u - 64) < 3))
        rgb[trace] = (119, 143, 109)
        for cx, cy in ((64, 168), (192, 64), (128, 64), (64, 224)):
            radius = np.hypot(u - cx, v - cy)
            rgb[radius < 12] = (140, 156, 117)
            rgb[radius < 5] = (37, 66, 60)
    elif kind == "blue":
        u, v = x % 256, y % 256
        checker = (np.floor(x / 256) + np.floor(y / 256)) % 2
        rgb = np.zeros((*x.shape, 3)) + np.stack((89 + checker * 3, 112 + checker * 3, 130 + checker * 3), axis=-1)
        edge = np.minimum.reduce((u, 256 - u, v, 256 - v))
        rgb[edge < 3] = (40, 54, 63)
        rgb[(edge >= 9) & (edge < 11)] = (70, 92, 107)
        for cx, cy in ((24, 24), (232, 24), (24, 232), (232, 232)):
            radius = np.hypot(u - cx, v - cy)
            rgb[radius < 5] = (151, 162, 165)
            rgb[(radius < 3) & (np.abs(v - cy) < 1)] = (46, 60, 68)
    else:
        stripe = ((x + y) % 128) < 64
        rgb = np.where(stripe[..., None], (196., 150., 52.), (43., 49., 49.))
    return Image.fromarray(np.clip(rgb + grain[..., None], 0, 255).astype("uint8"))


def update_locales() -> None:
    """替换颜色占位名称，使图案选择菜单与新资源一致。"""
    for locale in ("zh-CN", "en"):
        path = REPO_ROOT / "assets/i18n" / f"{locale}.json"
        data = json.loads(path.read_text())
        chinese = locale == "zh-CN"
        for kind, (_, _, _, stamp_zh, stamp_en, paint_zh, paint_en) in PATTERNS.items():
            for group, title in (("stamp", stamp_zh if chinese else stamp_en), ("paint", paint_zh if chinese else paint_en)):
                data[f"{group}.{kind}"] = title
                short_en = {"stamp": {"red": "Hazard", "green": "Checked", "blue": "Flow", "yellow": "Voltage"}, "paint": {"red": "Brick", "green": "Circuit", "blue": "Cladding", "yellow": "Stripes"}}
                data[f"short.{group}.{kind}"] = title if chinese else short_en[group][kind]
                data[f"desc.{group}.{kind}"] = (f"{title}图案的" + ("工业印花薄片" if group == "stamp" else "滚刷涂层")) if chinese else f"{title}: {'an industrial marking stamp' if group == 'stamp' else 'a repeating roller coating'}."
        data["panel.pattern"] = "图案" if chinese else "Pattern"
        data["button.next_color"] = "+" if chinese else "Pattern +"
        data["desc.roller"] = "在材料表面滚刷连续图案" if chinese else "Rolls a repeating pattern onto material faces."
        data["desc.stamper"] = "在材料表面盖上工业标识印花" if chinese else "Applies industrial marking stamps to material faces."
        path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")


def main() -> None:
    """生成八种纹理，并检查周期纹样在两个重复范围内逐像素相同。"""
    for kind in PATTERNS:
        stamp_texture(kind).save(STAMP_MATERIALS / kind / "texture.png")
        paint = paint_texture(kind)
        repeated = np.asarray(paint_texture(kind, PAINT_SIZE * 2))
        expected = np.tile(np.asarray(paint), (2, 2, 1))
        assert np.array_equal(repeated, expected), f"图案不满足周期平铺: {kind}"
        paint.save(PAINT_MATERIALS / kind / "texture.png")
        print(f"{kind}: stamp {STAMP_SIZE}, paint {paint.size}, seamless OK")
    update_locales()


if __name__ == "__main__":
    main()
