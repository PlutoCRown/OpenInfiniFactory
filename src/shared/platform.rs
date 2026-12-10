#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

const ASSET_DIR_NAME: &str = "assets";
pub const SAVE_DIR: &str = "saves";
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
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
    /// 按目标平台选择沙盒和文件系统能力。
    pub const fn current() -> Self {
        if cfg!(target_arch = "wasm32") {
            Self::Web
        } else if cfg!(target_os = "android") {
            Self::Android
        } else if cfg!(target_os = "ios") {
            Self::Ios
        } else {
            Self::Desktop
        }
    }
}

/// Web 和 Android 使用逻辑资源根，其余目标查找本地资源。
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

/// 环境覆盖优先，随后依次查找应用包、可执行文件附近和工作目录。
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn resolve_asset_path() -> PathBuf {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        #[cfg(target_os = "macos")]
        roots.push(dir.join("../Resources"));
        roots.extend([dir.to_owned(), dir.join(".."), dir.join("../..")]);
    }
    roots.extend(std::env::current_dir());
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    std::env::var_os(ASSET_DIR_ENV)
        .map(PathBuf::from)
        .into_iter()
        .chain(roots.into_iter().map(|base| base.join(ASSET_DIR_NAME)))
        .find(|path| path.is_dir())
        .unwrap_or_else(|| ASSET_DIR_NAME.into())
}

/// 存档根目录：发行桌面使用用户数据目录，开发和显式集合保留本地路径。
#[cfg(not(target_arch = "wasm32"))]
pub fn saves_directory() -> &'static Path {
    SAVES_DIRECTORY.get_or_init(|| {
        if let Some(path) = env_path("OPEN_INFINIFACTORY_SAVES_DIR") {
            return path.canonicalize().unwrap_or(path);
        }
        #[cfg(target_os = "android")]
        {
            let dir = bevy::android::ANDROID_APP
                .get()
                .and_then(|app| app.internal_data_path())
                .unwrap_or_else(|| {
                    PathBuf::from("/data/data/dev.openinfinifactory.prototype/files")
                })
                .join(SAVE_DIR);
            let _ = std::fs::create_dir_all(&dir);
            dir
        }
        #[cfg(not(target_os = "android"))]
        desktop_saves_directory()
    })
}

/// 只采用非空的路径环境变量。
#[cfg(not(target_arch = "wasm32"))]
fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// 发行版独立保存玩家数据，开发版优先使用工作目录，再向可执行文件上方查找。
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn desktop_saves_directory() -> PathBuf {
    if !cfg!(debug_assertions) {
        return desktop_user_saves_directory()
            .expect("无法定位用户存档目录，请使用 --saves-dir 指定可写的持久化目录");
    }
    let exe = std::env::current_exe().ok();
    let ancestors = exe
        .as_deref()
        .and_then(Path::parent)
        .into_iter()
        .flat_map(Path::ancestors)
        .take(6);
    std::iter::once(Path::new(""))
        .chain(ancestors)
        .map(|base| base.join(SAVE_DIR))
        .find(|path| path.is_dir())
        .map(|path| path.canonicalize().unwrap_or(path))
        .unwrap_or_else(|| SAVE_DIR.into())
}

/// 按桌面系统约定解析发行版的用户数据路径。
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn desktop_user_saves_directory() -> Option<PathBuf> {
    let home = || env_path("HOME").or_else(|| env_path("USERPROFILE"));
    let base = match std::env::consts::OS {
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
