//! 游戏资源读写：桌面/存档用文件系统；Android 打包资源走 AssetManager

use super::persistent_storage as storage;
use std::path::{Path, PathBuf};

// APK 内随程序打包的资源目录，用于 Android 运行时枚举资源包。
#[cfg(target_os = "android")]
const PACKAGED_ASSET_DIRS: &str = include_str!("packaged_asset_dirs.txt");

/// 使用存档的逻辑路径加载关卡资产，原生文件系统和 Web 共享此入口。
pub(crate) fn save_directory(save_name: &str) -> PathBuf {
    Path::new("@save").join(save_name)
}

/// 将资源逻辑路径拆成存档名和相对于该存档的路径。
fn save_asset_location(path: &Path) -> Option<(&str, String)> {
    let mut parts = path.strip_prefix("@save").ok()?.iter();
    let save = parts.next()?.to_str()?;
    let file = parts
        .map(|part| part.to_str())
        .collect::<Option<Vec<_>>>()?
        .join("/");
    Some((save, file))
}

/// 读资源文件全部字节
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    if let Some((save, file)) = save_asset_location(path) {
        return storage::read_save_bytes(save, &file)
            .ok_or_else(|| format!("missing save resource {}", path.display()));
    }
    #[cfg(target_os = "android")]
    if let Some(key) = android_asset_key(path) {
        return android_read_bytes(&key)
            .map_err(|e| format!("read asset `{}` ({}): {e}", path.display(), key));
    }
    std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))
}

/// 读资源文件为 UTF-8 文本
pub fn read_to_string(path: &Path) -> Result<String, String> {
    let bytes = read_bytes(path)?;
    String::from_utf8(bytes).map_err(|e| format!("utf8 {}: {e}", path.display()))
}

/// 是否为可读文件
pub fn is_file(path: &Path) -> bool {
    if let Some((save, file)) = save_asset_location(path) {
        return storage::read_save_asset(save, &file).is_some();
    }
    #[cfg(target_os = "android")]
    if let Some(key) = android_asset_key(path) {
        return android_is_file(&key);
    }
    path.is_file()
}

/// 是否为可列目录
pub fn is_dir(path: &Path) -> bool {
    if let Some((save, file)) = save_asset_location(path) {
        return storage::has_save_asset_directory(save, &file);
    }
    #[cfg(target_os = "android")]
    if let Some(key) = android_asset_key(path) {
        return android_is_dir(&key);
    }
    path.is_dir()
}

/// 列出子目录（按目录名排序）；根不存在则空列表
pub fn list_subdirs(path: &Path) -> Result<Vec<PathBuf>, String> {
    if let Some((save, file)) = save_asset_location(path) {
        return Ok(storage::save_asset_subdirectories(save, &file)
            .into_iter()
            .map(|child| path.join(child))
            .collect());
    }
    if !is_dir(path) {
        return Ok(Vec::new());
    }
    let mut dirs = asset_subdirs(path)?;
    dirs.sort_by(|a, b| directory_name(a).cmp(directory_name(b)));
    Ok(dirs)
}

/// APK 使用打包清单，绝对路径和其他平台直接枚举本地目录。
fn asset_subdirs(path: &Path) -> Result<Vec<PathBuf>, String> {
    #[cfg(target_os = "android")]
    if let Some(key) = android_asset_key(path) {
        let root = Path::new(&key);
        return Ok(PACKAGED_ASSET_DIRS
            .lines()
            .map(Path::new)
            .filter(|entry| entry.parent() == Some(root))
            .filter_map(Path::file_name)
            .map(|name| path.join(name))
            .collect());
    }
    Ok(std::fs::read_dir(path)
        .map_err(|e| format!("read {}: {e}", path.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|child| child.is_dir())
        .collect())
}

/// 本地文件系统与 APK 中的目录使用相同的 UTF-8 文件名排序规则。
fn directory_name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
}

/// 若路径指向 APK 内打包资源，返回 AssetManager 相对键；绝对路径（如存档）返回 None
#[cfg(target_os = "android")]
fn android_asset_key(path: &Path) -> Option<String> {
    if path.is_absolute() {
        return None;
    }
    let raw = path.to_string_lossy().replace('\\', "/");
    let trimmed = raw
        .strip_prefix("assets/")
        .or_else(|| raw.strip_prefix("./assets/"))
        .unwrap_or(raw.as_str())
        .trim_start_matches('/');
    // `assets` 自身 → 根目录键为空串
    if trimmed == "assets" || trimmed == "." {
        return Some(String::new());
    }
    Some(trimmed.to_string())
}

/// 获取 Bevy 注册的 Android 应用。
#[cfg(target_os = "android")]
fn android_app() -> Result<&'static bevy::android::android_activity::AndroidApp, String> {
    bevy::android::ANDROID_APP
        .get()
        .ok_or_else(|| "ANDROID_APP not set".to_string())
}

/// 优先读取映射缓冲，压缩资源回退到流式读取。
#[cfg(target_os = "android")]
fn android_read_bytes(key: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;

    let manager = android_app()?.asset_manager();
    let c_key = std::ffi::CString::new(key).map_err(|e| e.to_string())?;
    let mut asset = manager
        .open(&c_key)
        .ok_or_else(|| "AssetManager.open failed".to_string())?;
    if let Ok(buf) = asset.buffer() {
        return Ok(buf.to_vec());
    }
    let mut bytes = Vec::new();
    asset
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Asset read: {e}"))?;
    Ok(bytes)
}

/// 用 AssetManager 打开资源以确认文件存在。
#[cfg(target_os = "android")]
fn android_is_file(key: &str) -> bool {
    let Ok(app) = android_app() else {
        return false;
    };
    let Ok(c_key) = std::ffi::CString::new(key) else {
        return false;
    };
    app.asset_manager().open(&c_key).is_some()
}

/// 在打包时生成的目录清单中查找 APK 目录。
#[cfg(target_os = "android")]
fn android_is_dir(key: &str) -> bool {
    key.is_empty() || PACKAGED_ASSET_DIRS.lines().any(|dir| dir == key)
}
