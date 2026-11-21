"""生成可游玩的白瓷反射室及其天空背景。"""

import json
import math
from pathlib import Path
import random
import struct
import sys

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "e2e"))
from author import block, encode_section

ROOM = ROOT / "tools/levels/render_scenes/reflection_room"


def make_sky():
    """制作带有淡云带和稀疏星点的蓝灰色十字天空盒。"""
    side = 256
    sky = Image.new("RGB", (4*side, 3*side))
    rng = random.Random(314)
    for col, row in [(1,0), (0,1), (1,1), (2,1), (3,1), (1,2)]:
        face = Image.new("RGB", (side, side))
        for y in range(side):
            for x in range(side):
                h = 1 - y/(side-1) if row == 1 else float(row == 0)
                band = math.exp(-((h-.54-.09*math.sin(2*math.pi*x/side))/.09)**2)
                lum = .87+.19*h+.075*band
                face.putpixel((x,y),tuple(round(c*lum) for c in (111,139,150)))
        draw = ImageDraw.Draw(face)
        for _ in range(75):
            draw.point((rng.randrange(side),rng.randrange(side)), fill=(157,180,186))
        sky.paste(face, (col*side,row*side))
    sky.save(ROOM / "skybox.png")


def main():
    """摆放跨越世界原点的地板、墙角、窗框与红色压力台，并固定出生机位。"""
    cells = {}
    def put(kind, x, y, z):
        cells[x,y,z] = block(kind, x,y+2,z)
    for x in range(-6, 9):
        for z in range(-1, 9):
            put("porcelain_panel", x,0,z)
    for y in range(1, 8):
        for x in range(-6, 0):
            put("lab_glazed_wall", x,y,-2)
        for z in range(-1, 9):
            put("lab_glazed_wall", -1,y,z)
        put("lab_mullion", 0,y,-2)
    put("lab_window_foot", 0,1,-2)
    put("lab_vent", 0,1,-1)
    for x in range(1,8):
        put("lab_sill", x,1,-2)
    put("lab_pressure_pad", 1,1,-1)
    data = b"OIF\x00\x01\x00" + encode_section(cells.values(), scene=True) + struct.pack("<III",0,0,0)
    (ROOM / "blocks.bin").write_bytes(data)
    meta = {
        "version": 1, "kind": "free", "name": "白瓷反射室 · Porcelain Lab",
        "player": {"x":2.04,"y":4.11,"z":.82,"yaw":.66,"pitch":-.44,"flying":True},
        "sun":{"direction":[.44,.87,.31],"illuminance":5800,"color":[1,.985,.965],
               "skybox_brightness":920},
        "ambient":{"brightness":90,"color":[.94,.97,1]},
    }
    (ROOM/"meta.json").write_text(json.dumps(meta, ensure_ascii=False, indent=2)+"\n")
    make_sky()


if __name__ == "__main__":
    main()
