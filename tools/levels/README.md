# 教学关卡作者工具

玩家关卡与设计说明见 [assets/levels/README.md](../../assets/levels/README.md)。

- `generate.py`：按“场景 → 谜题 → 白名单参数”声明并生成四关标准 Puzzle，同时生成开发者专用的参考 Free 存档。
- `validate.py`：复用 `e2e/run.py` 的客户端，在临时集合执行四个正例和五个缺设备反例。
- `reference_saves/reference-<关卡 ID>/solution.json`：参考工厂的明确坐标、朝向与设备设置，供作者审阅；`blocks.bin` 是叠加固定谜题后的标准 Free 存档，`test.json` 是回合断言。

参考验收节拍：

| 关卡 | 首次验收 | 第二次验收 | 第十次验收 |
| --- | --- | --- | --- |
| 传送带 | 6 | 18 | 114 |
| 焊接器 | 7 | 19 | 115 |
| 传感器 | 1 | 9 | 73 |
| 滚刷机 | 6 | 18 | 114 |

参考存档使用 `reference-campaign-*` 独立 ID，避免被内建关卡挂载过程识别为官方 `campaign-*` 模板并覆盖。

这些作者资源位于 `assets` 外，不会随玩家资源目录被打包。生成与验证脚本不执行 `cargo`。
