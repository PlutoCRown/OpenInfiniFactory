"""旋转器底座的形状参数，供模型与贴图脚本共用。"""

# 底座尺寸与四个竖直削角共同决定八角形轮廓。
CELL = 0.5
BASE_H = 0.72
BASE_Z0 = -CELL
BASE_Z1 = BASE_Z0 + BASE_H
CORNER_CHAMFER = 0.12
# 四个主侧面的名义宽度，斜角各占去一段边长。
SIDE_WIDTH = CELL * 2 - CORNER_CHAMFER * 2
