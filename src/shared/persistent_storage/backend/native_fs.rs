//! 原生文件系统后端（桌面 / iOS / Android 共用；沙盒根目录由 platform 解析）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::shared::persistent_storage::{CONFIG_KEY, PersistOp, SAVE_PREFIX, config_path_resolved};
use crate::shared::platform::saves_directory;

/// 把 saves 目录与 config 灌进内存镜像
pub fn load_all() -> HashMap<String, Vec<u8>> {
    let root = saves_directory();
    let mut entries = HashMap::new();
    if let Err(error) = fs::create_dir_all(root) {
        bevy::log::warn!(
            "Failed to create saves directory {}: {error}",
            root.display()
        );
    }

    if let Ok(bytes) = fs::read(config_path_resolved()) {
        entries.insert(CONFIG_KEY.to_string(), bytes);
    }

    if root.is_dir() {
        collect_tree(root, root, &mut entries);
    }
    entries
}

/// 异步落盘一批变更
pub fn apply_ops(ops: &[PersistOp]) -> Result<(), String> {
    for op in ops {
        let path = match op {
            PersistOp::Put { key, .. } | PersistOp::Remove { key } => key_to_path(key),
            PersistOp::RemovePrefix { prefix } => saves_directory().join(
                prefix
                    .strip_prefix(SAVE_PREFIX)
                    .ok_or_else(|| format!("invalid save prefix: {prefix}"))?,
            ),
        };
        let result = match op {
            PersistOp::Put { value, .. } => path
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&path, value)),
            PersistOp::Remove { .. } => allow_missing(fs::remove_file(&path)),
            PersistOp::RemovePrefix { .. } => allow_missing(fs::remove_dir_all(&path)),
        };
        result.map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

/// 重试删除操作时，已删除的文件或目录也算成功。
fn allow_missing(result: std::io::Result<()>) -> std::io::Result<()> {
    match result {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// 将逻辑键映射到所选集合，配置覆盖保持独立。
fn key_to_path(key: &str) -> PathBuf {
    if key == CONFIG_KEY {
        return config_path_resolved();
    }
    saves_directory().join(key.strip_prefix(SAVE_PREFIX).unwrap_or(key))
}

/// 递归收集标准存档及其附件，保持根目录内的相对层级。
fn collect_tree(path: &Path, root: &Path, out: &mut HashMap<String, Vec<u8>>) {
    if path.is_dir() {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            collect_tree(&entry.path(), root, out);
        }
        return;
    }
    if !path.is_file() {
        return;
    }
    let Ok(relative) = path.strip_prefix(root) else {
        return;
    };
    let relative = relative.to_string_lossy().replace('\\', "/");
    // 跳过顶层非存档文件里除 config 外的杂项；config 不在 save 树里
    if relative == "config.ron" {
        return;
    }
    let Ok(bytes) = fs::read(path) else {
        return;
    };
    out.insert(format!("{SAVE_PREFIX}{relative}"), bytes);
}
