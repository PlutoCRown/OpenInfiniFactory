#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

const ASSET_DIR_NAME: &str = "assets";
pub const SAVE_DIR: &str = "saves";
#[cfg(not(target_arch = "wasm32"))]
const ASSET_DIR_ENV: &str = "OPEN_INFINIFACTORY_ASSET_DIR";

/// 本进程固定的存档根目录，启动参数必须在首次读取配置前设置。
#[cfg(not(target_arch = "wasm32"))]
static SAVES_DIRECTORY: OnceLock<PathBuf> = OnceLock::new();

/// 设置本次启动的存档根目录，并在启动阶段报告不可用路径。
#[cfg(not(target_arch = "wasm32"))]
pub fn set_saves_directory(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("--saves-dir requires a non-empty directory path".into());
    }
    std::fs::create_dir_all(path)
        .map_err(|error| format!("cannot create saves directory {}: {error}", path.display()))?;
    let path = path
        .canonicalize()
        .map_err(|error| format!("cannot resolve saves directory {}: {error}", path.display()))?;
    if let Some(current) = SAVES_DIRECTORY.get() {
        return if current == &path {
            Ok(())
        } else {
            Err(format!(
                "saves directory was already initialized as {}",
                current.display()
            ))
        };
    }
    SAVES_DIRECTORY
        .set(path)
        .map_err(|_| "saves directory was initialized concurrently".into())
}

/// 运行时平台类别（存储 / 沙盒路径分流）
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StoragePlatform {
    Desktop,
    Android,
    Ios,
    Web,
}

impl StoragePlatform {
    pub fn current() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            Self::Web
        }
        #[cfg(all(not(target_arch = "wasm32"), target_os = "android"))]
        {
            Self::Android
        }
        #[cfg(all(not(target_arch = "wasm32"), target_os = "ios"))]
        {
            Self::Ios
        }
        #[cfg(all(
            not(target_arch = "wasm32"),
            not(target_os = "android"),
            not(target_os = "ios")
        ))]
        {
            Self::Desktop
        }
    }
}

pub fn asset_path() -> String {
    // Android：返回相对键前缀 `assets`，由 asset_io 剥掉后走 AssetManager
    // wasm：资源不在本地盘，目录扫描不可用；Bevy AssetServer 仍用此名作逻辑根
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        ASSET_DIR_NAME.to_string()
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    resolve_asset_path().to_string_lossy().into_owned()
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_asset_path() -> PathBuf {
    if let Some(path) = asset_path_from_env() {
        return path;
    }

    for candidate in asset_path_candidates() {
        if candidate.is_dir() {
            return candidate;
        }
    }

    PathBuf::from(ASSET_DIR_NAME)
}

#[cfg(not(target_arch = "wasm32"))]
fn asset_path_from_env() -> Option<PathBuf> {
    let path = std::env::var_os(ASSET_DIR_ENV)?;
    let path = PathBuf::from(path);
    path.is_dir().then_some(path)
}

#[cfg(not(target_arch = "wasm32"))]
fn asset_path_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            candidates.push(app_bundle_resource_path(exe_dir));
            candidates.push(exe_dir.join(ASSET_DIR_NAME));
            candidates.push(exe_dir.join("..").join(ASSET_DIR_NAME));
            candidates.push(exe_dir.join("..").join("..").join(ASSET_DIR_NAME));
        }
    }

    if let Ok(current_dir) = std::env::current_dir() {
        candidates.push(current_dir.join(ASSET_DIR_NAME));
    }

    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(ASSET_DIR_NAME));
    candidates
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
fn app_bundle_resource_path(exe_dir: &std::path::Path) -> PathBuf {
    exe_dir.join("..").join("Resources").join(ASSET_DIR_NAME)
}

#[cfg(all(not(target_os = "macos"), not(target_arch = "wasm32")))]
fn app_bundle_resource_path(exe_dir: &std::path::Path) -> PathBuf {
    exe_dir.join(ASSET_DIR_NAME)
}

/// 存档根目录：发行桌面使用用户数据目录，开发和显式集合保留本地路径。
#[cfg(not(target_arch = "wasm32"))]
pub fn saves_directory() -> &'static Path {
    SAVES_DIRECTORY.get_or_init(|| {
        if let Some(path) = std::env::var_os("OPEN_INFINIFACTORY_SAVES_DIR") {
            if !path.is_empty() {
                let path = PathBuf::from(path);
                return path.canonicalize().unwrap_or(path);
            }
        }
        match StoragePlatform::current() {
            StoragePlatform::Android | StoragePlatform::Ios => mobile_saves_directory(),
            StoragePlatform::Desktop => desktop_saves_directory(),
            StoragePlatform::Web => PathBuf::from(SAVE_DIR),
        }
    })
}

#[cfg(not(target_arch = "wasm32"))]
/// 发行版独立保存玩家数据，开发版继续使用仓库附近的存档集合。
fn desktop_saves_directory() -> PathBuf {
    if !cfg!(debug_assertions) {
        return desktop_user_saves_directory(std::env::consts::OS, |name| std::env::var_os(name))
            .expect("无法定位用户存档目录，请使用 --saves-dir 指定可写的持久化目录");
    }
    let cwd_dir = PathBuf::from(SAVE_DIR);
    if cwd_dir.is_dir() {
        return cwd_dir.canonicalize().unwrap_or(cwd_dir);
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            for ancestor in exe_dir.ancestors().take(6) {
                let candidate = ancestor.join(SAVE_DIR);
                if candidate.is_dir() {
                    return candidate.canonicalize().unwrap_or(candidate);
                }
            }
        }
    }

    cwd_dir
}

/// 按桌面系统约定解析用户数据路径，参数化环境读取以验证各平台。
#[cfg(not(target_arch = "wasm32"))]
fn desktop_user_saves_directory(
    os: &str,
    lookup: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let env_path = |name| {
        lookup(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let home = || env_path("HOME").or_else(|| env_path("USERPROFILE"));
    let base = match os {
        "windows" => env_path("LOCALAPPDATA")
            .or_else(|| env_path("APPDATA"))
            .or_else(|| home().map(|path| path.join("AppData").join("Local"))),
        "macos" => home().map(|path| path.join("Library").join("Application Support")),
        _ => env_path("XDG_DATA_HOME")
            .filter(|path| path.is_absolute())
            .or_else(|| home().map(|path| path.join(".local").join("share"))),
    }?;
    Some(base.join("OpenInfiniFactory").join(SAVE_DIR))
}

/// 移动端沙盒存档根：Android 使用 app 内部数据目录，其他平台回退到桌面逻辑
#[cfg(not(target_arch = "wasm32"))]
fn mobile_saves_directory() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        if let Some(app) = bevy::android::ANDROID_APP.get() {
            if let Some(base) = app.internal_data_path() {
                let dir = base.join(SAVE_DIR);
                let _ = std::fs::create_dir_all(&dir);
                return dir;
            }
        }
        // ANDROID_APP 尚未就绪时的兜底（应极少走到）
        let dir = PathBuf::from("/data/data/dev.openinfinifactory.prototype/files").join(SAVE_DIR);
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }
    #[cfg(not(target_os = "android"))]
    {
        desktop_saves_directory()
    }
}

/// 验证发行版玩家存档始终脱离安装目录，各桌面平台使用各自用户目录。
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// 用独立环境快照解析路径，不更改进程环境或玩家存档。
    fn resolve(os: &str, values: &[(&str, &str)]) -> Option<PathBuf> {
        desktop_user_saves_directory(os, |name| {
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.into())
        })
    }

    /// 桌面用户数据目录不依赖当前启动目录或程序安装目录。
    #[test]
    fn released_games_store_solutions_in_platform_user_directories() {
        assert_eq!(
            resolve("macos", &[("HOME", "/users/player")]),
            Some(PathBuf::from(
                "/users/player/Library/Application Support/OpenInfiniFactory/saves"
            ))
        );
        assert_eq!(
            resolve("windows", &[("LOCALAPPDATA", "/profile/local")]),
            Some(PathBuf::from("/profile/local/OpenInfiniFactory/saves"))
        );
        assert_eq!(
            resolve("windows", &[("USERPROFILE", "/profile")]),
            Some(PathBuf::from(
                "/profile/AppData/Local/OpenInfiniFactory/saves"
            ))
        );
        assert_eq!(
            resolve(
                "linux",
                &[("XDG_DATA_HOME", "/data/player"), ("HOME", "/users/player")]
            ),
            Some(PathBuf::from("/data/player/OpenInfiniFactory/saves"))
        );
        assert_eq!(
            resolve(
                "linux",
                &[("XDG_DATA_HOME", "relative"), ("HOME", "/users/player")]
            ),
            Some(PathBuf::from(
                "/users/player/.local/share/OpenInfiniFactory/saves"
            ))
        );
        assert_eq!(resolve("macos", &[]), None);
    }

    /// 发行构建的默认入口确实使用用户目录，而不是仅提供未接入的路径函数。
    #[test]
    fn release_default_uses_the_user_data_resolver() {
        if !cfg!(debug_assertions) {
            let expected =
                desktop_user_saves_directory(std::env::consts::OS, |name| std::env::var_os(name))
                    .unwrap();
            assert_eq!(desktop_saves_directory(), expected);
        }
    }
}
