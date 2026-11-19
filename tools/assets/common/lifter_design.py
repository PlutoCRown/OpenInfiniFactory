"""抬升器模型与贴图共用的轮廓、凹槽和工作盘尺寸。"""

# 底座与外扩顶环都为切短斜角的正方形。
Z_BOT = -0.5
Z_TOP = 0.48
BASE_HALF = 0.34
BASE_CHAMFER = 0.0825
TOP_HALF = 0.46
TOP_CHAMFER = 0.0975
# 橙色环内的八角凹槽与圆形工作盘。
WALL_T = (TOP_HALF - 0.30) / 3
GROOVE_HALF = TOP_HALF - WALL_T
GROOVE_CHAMFER = 0.075
GROOVE_DEPTH = 0.11
DISK_H = 0.028
DISK_R = GROOVE_HALF - 0.01
# 柱身、外扩斜面和顶环的高度分段。
SHAFT_Z1 = 0.12
FLARE_Z1 = SHAFT_Z1 + TOP_HALF - BASE_HALF
RING_Z1 = Z_TOP


def chamfer_square_xy(half: float, chamfer: float) -> list[tuple[float, float]]:
    """返回切四角的方形轮廓，逆时针排列，用于 loft 与贴图对齐。"""
    c = min(chamfer, half * 0.45)
    return [(half, half - c), (half - c, half), (c - half, half), (-half, half - c), (-half, c - half), (c - half, -half), (half - c, -half), (half, c - half)]
