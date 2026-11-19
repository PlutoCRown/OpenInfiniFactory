# Android 构建

使用 **cargo-ndk + Gradle** 打包 APK，这是 [Bevy 官方推荐](https://github.com/bevyengine/bevy/blob/main/examples/README.md#android)的方案。

## 工具链准备（新电脑）

### 1. Android Studio

安装 [Android Studio](https://developer.android.com/studio)，安装时勾选：

- Android SDK
- Android SDK Platform 30 / 34
- NDK (Side by side) → 选 **27.x**

安装后确认以下路径存在：

```
~/Library/Android/sdk          # macOS
~/Library/Android/sdk/ndk/27.0.12077973
~/Library/Android/sdk/platforms/android-30
~/Library/Android/sdk/platforms/android-34
```

### 2. Java (JBR)

Gradle 需要 JDK 17+。Android Studio 自带 JBR，无需额外安装：

```
/Applications/Android Studio.app/Contents/jbr/Contents/Home
```

### 3. Rust 工具链

```bash
# Android target
rustup target add aarch64-linux-android

# cargo-ndk
cargo install cargo-ndk
```

### 4. 环境变量

构建脚本在未设置时使用以下 macOS 默认路径，也可在 `~/.zshrc` / `~/.bashrc` 中持久配置：

```bash
export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.0.12077973"
export JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
```

Linux 默认 SDK 路径为 `$ANDROID_SDK_ROOT` 或 `~/Android/Sdk`，沿用已配置的 `JAVA_HOME` 或 PATH 中的 Java。云构建会显式安装并配置 JDK 17、SDK 34 和 NDK `27.0.12077973`。

## 构建命令

```bash
# 默认快速打包（编译 .so + Gradle 打包可调试 APK）
./scripts/package_android.sh

# 产物
# dist/android/OpenInfiniFactory-dev.apk

# 最优化发布包（需要准备下文的签名密钥）
./scripts/package_android.sh --optimized

# 产物
# dist/android/OpenInfiniFactory.apk

# 显式选择快速模式，或使用保留的开发包快捷入口
./scripts/package_android.sh --fast
./scripts/package_android_dev.sh

# 查看统一参数
./scripts/package_android.sh --help
```

快速包使用独立的 `package-fast` profile：整个依赖图为 `opt-level=1`、关闭 LTO、开启增量编译；默认跳过重复图标生成并复用 Gradle daemon，适合频繁装机验证。最优化包使用 `release` profile：`opt-level=3`、完整 LTO、单个代码生成单元、关闭增量编译，并刷新图标。两档都不保留 Rust 调试信息；快速 APK 可调试，首次构建仍需建立编译缓存。

两种 APK 会并存，不再清空 `dist/android`。旧的 `DEBUG=1` 选择方式已由统一命令参数取代。可用 `SKIP_ANDROID_ICONS=0/1`、`USE_GRADLE_DAEMON=0/1` 覆盖图标与 daemon 行为，`ANDROID_APK_NAME` 覆盖 APK 名称。`package_android_dev.sh` 会转发参数，也支持 `--optimized`。

### 分步执行

```bash
# 1. 编译最优化 .so，cargo-ndk 会自动追加 arm64-v8a 子目录
cargo ndk -t aarch64-linux-android -P 26 \
  -o mobile/android/app/src/main/jniLibs \
  build --locked --profile release -p open_infinifactory --lib --no-default-features

# 2. Gradle 打包 APK
cd mobile/android
./gradlew assembleRelease --no-daemon
```

分步构建快速包时，将 `--profile release` 换成 `--profile package-fast`，Gradle 任务换成 `assembleDebug`。完整打包脚本还会刷新 Android 资源目录清单，通常应优先使用脚本。

## 项目结构

```
mobile/android/                  # Android Gradle 项目
├── settings.gradle
├── gradle.properties
├── gradle/
│   ├── libs.versions.toml       # 依赖版本目录
│   └── wrapper/
├── gradlew / gradlew.bat
├── local.properties             # 本地 SDK 路径（gitignore）
└── app/
    ├── build.gradle             # APK 配置 + 签名
    ├── release.keystore         # 签名密钥（gitignore）
    └── src/main/
        ├── AndroidManifest.xml
        ├── java/.../MainActivity.java
        └── jniLibs/arm64-v8a/   # cargo-ndk 输出的 .so（gitignore）
```

## 签名

最优化 APK 使用 `mobile/android/app/release.keystore` 签名，默认仓库密码与密钥密码均为 `openinfinifactory`，别名为 `release`。可通过 `ANDROID_KEYSTORE_PASSWORD`、`ANDROID_KEY_PASSWORD`、`ANDROID_KEY_ALIAS` 环境变量覆盖。快速 APK 使用 Android 默认 debug 签名，无需准备 release 密钥。

生成新密钥：

```bash
keytool -genkeypair -v \
  -storetype JKS \
  -keystore mobile/android/app/release.keystore \
  -alias release -keyalg RSA -keysize 2048 \
  -validity 10000 \
  -storepass openinfinifactory -keypass openinfinifactory \
  -dname "CN=OpenInfiniFactory, O=OpenInfiniFactory, C=CN"
```

### 云构建签名

手动运行 [Build Optimized Packages](../.github/workflows/build-packages.yml) 会构建 ARM64 最优化 APK。可在 GitHub 仓库的 Actions Secrets 中配置：

| Secret | 内容 |
|------|------|
| `ANDROID_KEYSTORE_BASE64` | 签名仓库文件的 Base64 文本 |
| `ANDROID_KEYSTORE_PASSWORD` | 仓库密码；未设置则使用上述默认值 |
| `ANDROID_KEY_ALIAS` | 密钥别名；未设置则为 `release` |
| `ANDROID_KEY_PASSWORD` | 密钥密码；未设置则使用上述默认值 |

未提供 `ANDROID_KEYSTORE_BASE64` 时，工作流生成仅用于本次构建的测试密钥，仍输出已签名、经过最优化的 APK。不同运行的临时密钥不同，APK 不能直接覆盖安装到使用另一密钥的已有版本；需要持续覆盖安装时，应配置固定密钥。签名文件不会上传为构建产物。

## 安装到设备

```bash
adb install dist/android/OpenInfiniFactory.apk

# 或安装默认快速包
adb install dist/android/OpenInfiniFactory-dev.apk

# 查看日志
adb logcat | grep 'RustStdoutStderr\|bevy\|wgpu'
```

## 常见问题

**`unable to find library -laaudio`** — minSdkVersion 低于 26，需在 `app/build.gradle` 中设置 `minSdk 26`。

**`Android SDK has no platforms installed`** — 通过 `sdkmanager` 安装对应 platform：`sdkmanager "platforms;android-30"`。

**`Did not expect a [workspace]`** — 使用了旧的 cargo-apk，本项目已迁移到 cargo-ndk，不会出现此问题。
