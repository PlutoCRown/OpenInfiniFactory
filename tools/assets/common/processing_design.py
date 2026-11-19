"""三种加工设备的图格角色布局，供普通 Python 与 Blender 共同读取。"""

# 每个设备只使用自身的六种图格，避免模型嵌入其他机器的工作材料。
LAYOUTS = {
    "laser": ("vented", "body", "orange", "steel", "dark", "lens"),
    "roller": ("body", "clean", "orange", "steel", "fiber", "dark"),
    "stamper": ("body", "clean", "frame", "steel", "rubber", "dark"),
}
