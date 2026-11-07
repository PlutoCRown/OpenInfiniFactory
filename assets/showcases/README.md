# 启动界面工厂橱窗

每个子目录都是一份标准 Free 存档：

- `blocks.bin` 保存场景、系统块、工厂块和方块设置，不保存运行时材料。
- `meta.json` 可被普通 Free 存档读取，其中额外的 `showcase` 字段控制播放节奏和等轴相机构图。

## 可视化编辑

在仓库根目录执行：

```bash
scripts/showcase_author.sh edit welding
```

脚本直接以 `assets/showcases` 为存档集合打开 `welding`，不创建普通存档副本。
像编辑普通 Free 世界一样移动、增删并配置方块，完成后在游戏中保存并退出。
保存时会保留 `meta.json` 中的 `showcase` 配置。首页每次加载演示场景会优先读取运行时资源目录里的文件，无需重新编译或发布；Web 或资源文件不可读时使用内嵌版本。

直接打开整个演示存档列表：

```bash
cargo run -- --saves-dir=assets/showcases
```

也可以执行 `scripts/showcase_author.sh list`。该集合的窗口和界面配置默认位于 `assets/showcases/config.ron`；用 `--config=路径` 可单独指定配置位置。

可用场景 ID：`transport`、`conversion`、`welding`、`pusher`、`lifter`。

## 播放配置

可以直接修改对应目录的 `meta.json`：

- `turn_seconds`：每个模拟回合的展示间隔。
- `max_turns`：未完成时的最长回合数；材料成功验收会提前切换。
- `completion_hold_seconds`：成功验收后保持最终画面的时间，便于看清较短动作。
- `camera_position` / `camera_target`：等轴相机位置与观察点。
- `viewport_height`：正交视野的世界高度，越大看到的范围越广。

标题和副标题使用 `assets/i18n/*.json` 中同场景 ID 的 `showcase.*` 文案。
