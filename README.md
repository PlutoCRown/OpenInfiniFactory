# OpenInfiniFactory
[![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/PlutoCRown/OpenInfiniFactory)

一款受 [Infinifactory](https://store.steampowered.com/app/221638/) 启发的 3D 方块工厂解谜游戏。



---

## 方块

下面是目前最核心的两类可放置方块。**工厂方块**是解题时用的机关与产线；**系统方块**是出题时定义「从哪来、要到哪去、中间怎么加工」的规则。有些工厂方块会在运转时自动长出焊接点、钻头之类你看不见的附属部件。

同一种方块往往有变体（比如活塞和阻拦器），按 `C` 可以切换。

### 工厂方块

造好后会跟着工厂一起受力；很多机关通电了才会动。

| 方块 | 功能 |
|------|------|
| **平台方块** | 最基础的工厂方块用于连接结构 |
| **传送带 / 反向传送带** | 可以运输皮带上的结构。有时也会让自己移动 |
| **活塞 / 阻拦器** | 通电后会推出其前面的方块！ |
| **抬升器** | 使其上方的结构获得悬浮效果 |
| **旋转器 / 逆向旋转器** | 能将结构进行旋转 |
| **焊接器 / 向下焊接器** | 将材料们焊接为一体！ |
| **电线** | 用于连接电信号。 |
| **方块识别器 / 向下方块识别器** | 朝向面看到平台、材料或激光时，发出信号 |
| **钻头** | 给结构做雕刻 |
| **激光** | 通电时射出激光摧毁方块，也可用于激活方块识别器 |
| **镜子** | 可以反射激光 |
| **吸盘** | 通电时可牢牢吸住结构 |


#### 和 InfiniFactory 不一样的地方。
1. 方块传感器现在只会检测为平台方块和材料方块，而非所有方块。
2. 新增吸盘、折射镜、面板灯等功能。方块传感器还会检测激光。
3. 方块检测器不会给相邻的用电器供电。方块的可用连接面与模型更匹配。
4. 没有计数器。
5. 更自由的关卡自定义编辑器

### 系统方块
用于制造谜题

| 方块 | 功能 |
|------|------|
| **生成块** | 按设定定时吐出材料 |
| **验收块** | 规定这一关要交什么货才算过 |
| **印花器 / 滚刷器** | 在材料表面盖章，后面的机关能认 |
| **转换器** | 根据面上的标记，把材料变成另一种 |
| **传送入口块 / 传送出口块** | 成对使用，把材料从入口送到出口 |

东西焊在一起之后，材料会跟着一整坨走；工厂机关铺好的连通关系在运行过程中一般不会再变。

---

## 系统架构

模拟核心在独立 crate `oif-sim`；主 crate 负责表现桥接、UI、场景与 HTTP 调试。回合逻辑收敛到 `simulate_turn()`（四阶段），输出 `TurnOutput`；入口不得复制回合逻辑。

```mermaid
flowchart TB
    subgraph runtime["主 crate"]
        UI["UI 与输入<br/>game/ui · game/systems"]
        Render["场景渲染<br/>scene/ · game/world"]
        Bridge["表现桥接<br/>sim_bridge/"]
        HTTP["HTTP 调试<br/>debug_http/"]
    end

    subgraph core["crates/oif-sim"]
        SimTurn["simulate_turn()<br/>四阶段回合"]
        Session["SimSession"]
        State["WorldBlocks · StructureState · …"]
    end

    UI --> Bridge
    Render --> Bridge
    Bridge --> SimTurn
    HTTP --> Session
    SimTurn --> State
    Session --> State
```

| 模块 | 职责 |
|------|------|
| `crates/oif-sim` | 世界、方块 Meta/Behavior、`simulate_turn`、无头会话；`TurnOutput` 含运动 / 激光等纯数据 DTO |
| `sim_bridge/` | 原地推进权威模拟 Resource，并把 `TurnOutput` 增量应用到场景、动画与音效 |

| 运行时 | 入口 | 窗口 | 用途 |
|--------|------|------|------|
| 游戏客户端 | `cargo run` | 有 | 游玩、编辑；权威状态原地推进 + 增量渲染 |
| 无头模拟 | `cargo run --bin oif-debug-http` | 无 | CI、脚本 |

HTTP 调试可嵌入（`--debug-http`）或独立无头；共用 `debug_http/protocol.rs`。详见 [`docs/report/architecture.md`](docs/report/architecture.md)。

---

## 构建与运行

```bash
# 游戏客户端
cargo run

# 附带 HTTP 调试（默认 127.0.0.1:8765）
cargo run -- --debug-http

# 无头模拟 + HTTP（CI / 脚本）
cargo run --bin oif-debug-http
```

`cargo run` 后的参数写在 `--` 后面。完整列表也可 `cargo run -- --help`。

| 参数 | 说明 |
|------|------|
| `--debug-http` | 游戏内嵌 HTTP 调试，监听 `127.0.0.1:8765` |
| `--debug-http=PORT` / `--debug-http-port PORT` | 同上，指定端口 |
| `--benchmark-render` | 性能测量时保持连续更新，排除窗口失焦后的后台限帧；普通启动保持后台节能策略 |
| `--load-save=PATH` | 启动后直接加载存档并进入世界（客户端与无头均可用；支持 Puzzle / Solution / Free） |
| `--saves-dir=PATH` | 使用指定的存档集合目录，并直接打开该集合的存档列表；也支持 `--saves-dir PATH` |
| `--config=PATH` | 独立指定配置文件；默认使用所选集合里的 `config.ron` |
| `--language=en` / `--language=zh-CN` | 本次启动覆盖 UI 语言（也接受 `zh`、`chinese` 等别名） |
| `--touch` / `--virtual-remote` | 强制开启虚拟遥感（桌面调试触摸布局） |
| `-h` / `--help` | 打印启动帮助并退出 |

`--load-save` 路径示例：

```bash
cargo run -- --load-save=Important_Test
cargo run -- --load-save=Important_Test/solutions/Solution1
cargo run -- --load-save=free_sandbox
```

`--load-save` 的相对路径以当前选中的存档根目录为基准；也可传该目录内部的绝对路径。解法仍使用 `谜题/solutions/解法` 层级。

三个集合使用相同的存档结构和读写流程：

```bash
# 无参数：使用普通 saves 集合，进入正常主菜单
cargo run

# 直接打开首页背景动画的 Free 存档列表
cargo run -- --saves-dir=assets/showcases

# 直接打开外部自动化测试的 Free 存档列表
cargo run -- --saves-dir=e2e/saves

# 从指定集合直接进入某个世界，跳过存档选择
cargo run -- --saves-dir=assets/showcases --load-save=welding
```

集合路径可以是绝对路径，也可以相对进程工作目录。命令行优先于 `OPEN_INFINIFACTORY_SAVES_DIR`，读写、封面和天空盒附件都跟随所选集合。原生平台使用文件系统，Web 保持 IndexedDB 存储，不接受本地目录参数。

e2e 用例是普通 Free 存档，额外的 `test.json` 记录指定回合的预期状态。游戏保存初始场景时保留该文件，外部脚本加载同一份场景检查断言；使用方法见 [`e2e/README.md`](e2e/README.md)。

常用组合：

```bash
# 桌面强制触摸遥感 + 直接进解法
cargo run -- --touch --load-save=Important_Test/solutions/Solution1

# 游戏内嵌调试 HTTP，自定义端口
cargo run -- --debug-http=9000

# 无头服务加载存档
cargo run --bin oif-debug-http -- --load-save=Important_Test --debug-http=8765
```

环境变量（桌面端）：

| 变量 | 说明 |
|------|------|
| `OPEN_INFINIFACTORY_ASSET_DIR` | 覆盖资源目录 |
| `OPEN_INFINIFACTORY_SAVES_DIR` | 覆盖存档目录 |

### 渲染性能基准

`scripts/perf_baseline.py` 使用临时的标准 Free 存档，依次测量首页、空世界、8192 方块混合静态场景，以及带生成与验收的 4224 方块产线。默认请求 3840×2160 物理分辨率，并校验实际窗口尺寸；测试配置关闭垂直同步并让 3D 刷新跟随 UI，保持正常阴影、SSAO 和天空质量。

```bash
cargo build --bin oif
python3 scripts/perf_baseline.py --binary target/debug/oif --output /tmp/oif-dev-4k.json

cargo build --release --bin oif
python3 scripts/perf_baseline.py --binary target/release/oif --label release --output /tmp/oif-release-4k.json

# 1080p 对照；非高 DPI 屏幕可显式传 --scale-factor=1
python3 scripts/perf_baseline.py --width 1920 --height 1080 --output /tmp/oif-dev-1080p.json

# 活塞专项：256 个独立活塞持续伸缩，64 对活塞交替推动 16 格焊接材料
python3 scripts/perf_baseline.py --suite=pistons --binary target/release/oif --label release --output /tmp/oif-pistons-4k.json

# 只测空世界，分别关闭 TAA、泛光做成本归因；可与 --profile=no_sky 或 no_ssao 组合
python3 scripts/perf_baseline.py --case empty --disable-taa --output /tmp/oif-empty-no-taa.json
python3 scripts/perf_baseline.py --case empty --disable-bloom --output /tmp/oif-empty-no-bloom.json
python3 scripts/perf_baseline.py --case empty --disable-taa --disable-bloom --profile=no_sky --output /tmp/oif-empty-effects-off.json
```

`--case NAME` 可重复，未指定时仍测完整套件，并按套件原定顺序执行。渲染套件接受 `home`、`empty`、`many_static`、`many_simulated`；活塞套件接受 `pistons_independent_256`、`pistons_welded_128x16`。不属于所选套件的名称会直接报错，例如 `--case empty --case many_static` 只测这两组，不测首页。

`--disable-taa` 和 `--disable-bloom` 分别转发 `--benchmark-no-taa`、`--benchmark-no-bloom`；游戏仅在同时传入 `--benchmark-render` 时应用这两个开关，普通启动不会受影响。结果 JSON 明确保存 `selected_cases`、`render_overrides` 和 `quality_mode`：默认正常全画质为 `full_quality`，关闭效果或采用其它画质 profile 的归因测试为 `attribution`，比较时应使用同一组开关。

默认 `--suite=render` 保留上述四组场景。`--suite=pistons` 使用两个相同远景相机的标准 Free 存档：一组有 256 个独立活塞；另一组有 64 对对向活塞，共 128 个，每对交替推动一条由相邻生成器同回合生成并自动焊接的 16 格材料。各工位通过生成器、传送带、传感器和电线构成四回合周期脉冲；两个方向错开两回合，材料条持续来回移动。材料条只在开始时生成，脉冲材料送入验收器后清除。焊接材料不是预先放置的工厂平台。

活塞专项在计时前完整单步八回合，核对两周期的全部活塞伸缩；对向组在第 1、5 回合向东推，第 3、7 回合向西推，偶数回合全部收回，并检查材料结构实际包含 16 块且存在焊缝。随后连续模拟并预热，采样至少覆盖一个真实脉冲周期，避免把停止工作的活塞计作压力负载。JSON 同时记录实际存档方块总数及种类计数、运行时方块/实体数、采样前后回合数，以及功能校验结果。可用 `--screenshots=/tmp/oif-piston-images` 在各组计时结束后保存窗口截图。

脚本自动添加 `--benchmark-render`，固定测试视角并保持连续更新；测试不置顶、不捕获鼠标，按 ESC 可立即退出。每个帧采样还会核对玩家位置与存档固定视点一致，位置漂移则报错并丢弃该组结果。脚本只操作本轮启动的测试进程和临时存档，不修改普通存档或个人配置。`--profile=cpu` 是关闭天空、阴影和 SSAO 的归因对照，不作为正常画质的性能结果。JSON 保存每次原始采样、实际分辨率、帧时间、主线程阶段和模拟回合耗时；报告使用稳定预热后的采样中位数。

同时修改模型时可用 `--assets=固定的资源目录` 让前后构建使用同一份模型和贴图。macOS/Linux 的 `--reject-background-work` 会等待并行的 Blender 烘焙或 Rust 编译结束，受干扰的场景重新预热和采样。`--screenshots=目录` 在计时结束后保存真实窗口，供核对场景与画面。

活塞与结构算法另用无头压力测试，排除 GPU、窗口和输入干扰：

```bash
cargo build --bin oif-debug-http
python3 scripts/perf_simulation.py --binary target/debug/oif-debug-http --sizes 32 128 512 --output /tmp/oif-simulation.json
```

它比较独立多活塞、单活塞推大焊接载荷、同样生成但不推动的对照、独立结构连续推挤、远处有告示附着的推挤链，以及串联活塞。每种规模先核验真实运动与结构大小，再分别记录加载、启动、动作首回合和后续回合；`--binary` 可重复传入两个构建做对照。

### 多平台打包

所有平台打包脚本默认使用**快速构建**；加 `--optimized` 使用**最优化构建**，也可用 `--fast` 显式选择快速构建。`--help` 查看用法，未知参数或同时指定两种模式会报错。

| 平台 | 快速构建（默认） | 最优化构建 | 产物 |
|------|------|------|------|
| macOS | `./scripts/package_macos_app.sh` | `./scripts/package_macos_app.sh --optimized` | `dist/OpenInfiniFactory.app` |
| Linux | `./scripts/package_linux.sh` | `./scripts/package_linux.sh --optimized` | `dist/open-infinifactory-linux/` |
| Windows（PowerShell） | `./scripts/package_windows.ps1` | `./scripts/package_windows.ps1 --optimized` | `dist/open-infinifactory-windows/` |
| Android | `./scripts/package_android.sh` | `./scripts/package_android.sh --optimized` | `dist/android/OpenInfiniFactory-dev.apk` / `OpenInfiniFactory.apk` |
| Web | `./scripts/package_web.sh` | `./scripts/package_web.sh --optimized` | `dist/web/` |

| 设置 | 快速构建：`package-fast` | 最优化构建：`release` |
|------|------|------|
| Rust 优化级别 | `1`，包含依赖与模拟核心 | `3` |
| 链接时优化（LTO） | 关闭 | 完整优化（`fat`） |
| 代码生成单元 | `256` | `1` |
| 增量编译 | 开启 | 关闭 |
| Web 后处理 | 跳过 `wasm-opt` | `wasm-opt -O4` |
| Android APK | 可调试开发包 | 签名发布包 |

两档均关闭调试断言、去除调试信息并使用 `panic=abort`。快速打包使用独立 Cargo profile，不受日常 `dev` 配置中逐包高优化的影响；首次仍需编译依赖，后续可复用增量缓存。`cargo run` 和 `cargo dev` 继续使用原有开发配置，`cargo build --release` 使用最优化配置。最优化设置增加编译时间和峰值内存，具体帧率收益仍需在目标设备上测量。

桌面未指定目标时，两档的 Cargo 编译产物分别位于 `target/package-fast` 和 `target/release`；指定目标（包括 Web、Android）时位于 `target/<target>/<profile>`。同一平台的最终打包目录会被本次打包替换；Android 两种 APK 使用不同名称，可以并存。桌面脚本支持 `TARGET` / `CARGO_BUILD_TARGET` 和 `CARGO_TARGET_DIR`；跨平台目标仍需对应工具链与系统依赖，macOS `.app` 打包需要在 macOS 执行。Linux 的构建依赖参见 [Bevy 官方说明](https://docs.rs/crate/bevy/latest/source/docs/linux_dependencies.md)。`src/shared/platform.rs` 统一资源与存档路径解析（见上方环境变量）。

Android 环境与签名准备见 [Android 构建](docs/android-build.md)。Web 需要 Rust 的 `wasm32-unknown-unknown` 目标与 Trunk，脚本会检查目标是否安装；Trunk 会按需准备 `wasm-bindgen` 和 `wasm-opt`。`index.html` 为 `wasm-opt` 显式启用现代 Rust 默认使用的 bulk-memory 与 nontrapping-fptoint 指令，避免优化器校验失败，见 [Rust Wasm 目标说明](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html)。预览已构建网页可运行 `python3 -m http.server 8080 --directory dist/web`。直接运行 Trunk 时，快速模式使用 `trunk serve --release=false --cargo-profile package-fast --no-default-features --features webgpu`，最优化模式使用 `trunk serve --release --cargo-profile release --no-default-features --features webgpu`；`wasm-opt` 仅在 Trunk release 模式执行，参见 [Trunk 资源配置说明](https://trunk-rs.github.io/trunk/guide/assets/index.html)。

### 云端构建

[Build Optimized Packages](.github/workflows/build-packages.yml) **仅支持手动触发**，推送、PR 或定时任务都不会自动运行。在 GitHub 仓库的 Actions 中选择该工作流，点击 **Run workflow** 并选择构建分支。

每次运行并行构建以下最优化产物，全部调用对应脚本的 `--optimized` 模式：

| 平台 | 架构 | Actions 下载产物 |
|------|------|------|
| macOS | Apple Silicon ARM64 | `OpenInfiniFactory-macos-arm64`，内含 `.app` ZIP |
| Windows | x86_64 | `OpenInfiniFactory-windows-x86_64`，内含程序与资源 ZIP |
| Linux | x86_64 | `OpenInfiniFactory-linux-x86_64`，内含程序与资源 `.tar.gz` |
| Android | ARM64 | `OpenInfiniFactory-android-arm64`，内含 APK |
| Web | Wasm / WebGPU | `OpenInfiniFactory-web`，内含网页与资源 |

Web 构建成功后会继续部署到 GitHub Pages，不必等待其他平台完成；仓库 Pages 应使用 GitHub Actions 作为部署来源，`github-pages` 环境需允许所选分支部署。工作流会准备各平台依赖并缓存 Cargo / Gradle。桌面包未配置应用签名或 macOS 公证；Android 可通过仓库 Secrets 使用固定签名密钥，未配置时生成临时测试密钥，详见 [Android 云构建签名](docs/android-build.md#云构建签名)。目前没有 iOS 打包工程，因此此次云构建覆盖已有的五个平台。

---

## 项目状态

核心玩法、工厂与系统方块、增量渲染与 HTTP 调试已贯通；关卡工具和跨平台体验仍在打磨中。

---

## 借物表

- UI 字体使用 [MiSans](https://hyperos.mi.com/font/zh/details/sc/)
