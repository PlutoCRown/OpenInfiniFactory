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

/// 存档根目录。桌面优先 `./saves`；Android 使用 app 内部数据目录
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
fn desktop_saves_directory() -> PathBuf {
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
