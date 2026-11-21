//! 原生文件系统后端（桌面 / iOS / Android 共用；沙盒根目录由 platform 解析）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::shared::persistent_storage::keys::{CONFIG_KEY, SAVE_PREFIX};
use crate::shared::persistent_storage::vault::PersistOp;
use crate::shared::platform::saves_directory;

/// 把 saves 目录与 config 灌进内存镜像
pub fn load_all() -> HashMap<String, Vec<u8>> {
    let root = saves_directory();
    let mut entries = load_directory(root, &config_path());
    crate::shared::levels::mount(&mut entries);
    entries
}

/// 将选定集合的配置和存档读取为逻辑键，便于验证目录隔离。
fn load_directory(root: &Path, config_path: &Path) -> HashMap<String, Vec<u8>> {
    let mut entries = HashMap::new();
    if let Err(error) = fs::create_dir_all(root) {
        bevy::log::warn!(
            "Failed to create saves directory {}: {error}",
            root.display()
        );
    }

    if let Ok(bytes) = fs::read(config_path) {
        entries.insert(CONFIG_KEY.to_string(), bytes);
    }

    if let Ok(walker) = fs::read_dir(root) {
        for entry in walker.filter_map(Result::ok) {
            collect_tree(&entry.path(), root, &mut entries);
        }
    }
    entries
}

/// 异步落盘一批变更
pub fn apply_ops(ops: &[PersistOp]) -> Result<(), String> {
    for op in ops {
        let (path, result) = match op {
            PersistOp::Put { key, value } => {
                let path = key_to_path(key);
                let result = path
                    .parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| fs::write(&path, value));
                (path, result)
            }
            PersistOp::Remove { key } => {
                let path = key_to_path(key);
                let result = allow_missing(fs::remove_file(&path));
                (path, result)
            }
            PersistOp::RemovePrefix { prefix } => {
                let relative = prefix
                    .strip_prefix(SAVE_PREFIX)
                    .ok_or_else(|| format!("invalid save prefix: {prefix}"))?;
                let path = saves_directory().join(relative);
                let result = allow_missing(fs::remove_dir_all(&path));
                (path, result)
            }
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

/// 取得本次启动的配置文件位置。
fn config_path() -> PathBuf {
    crate::shared::persistent_storage::config_path_resolved()
}

/// 将逻辑键映射到所选集合，配置覆盖保持独立。
fn key_to_path(key: &str) -> PathBuf {
    if key == CONFIG_KEY {
        return config_path();
    }
    if let Some(rest) = key.strip_prefix(SAVE_PREFIX) {
        return saves_directory().join(rest);
    }
    saves_directory().join(key)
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

/// 原生附件删除只影响目标文件，确保天空盒清空真正落盘。
#[cfg(test)]
mod tests {
    use super::*;

    /// 普通集合、嵌套解法和测试附件使用同样的目录映射，集合之间不混入。
    #[test]
    fn selected_collection_keeps_saves_solutions_and_test_configuration_together() {
        let base = std::env::temp_dir().join(format!("oif-collection-test-{}", std::process::id()));
        let ordinary = base.join("ordinary");
        let tests = base.join("tests");
        fs::create_dir_all(ordinary.join("personal")).unwrap();
        fs::write(ordinary.join("personal/meta.json"), b"personal").unwrap();
        fs::create_dir_all(tests.join("case/solutions/answer")).unwrap();
        fs::write(tests.join("case/meta.json"), b"case").unwrap();
        fs::write(tests.join("case/test.json"), b"expectations").unwrap();
        fs::write(tests.join("case/solutions/answer/meta.json"), b"solution").unwrap();
        let config = base.join("isolated.ron");
        fs::write(&config, b"settings").unwrap();
        let entries = load_directory(&tests, &config);
        assert_eq!(entries["save/case/test.json"], b"expectations");
        assert_eq!(entries["save/case/solutions/answer/meta.json"], b"solution");
        assert_eq!(entries[CONFIG_KEY], b"settings");
        assert!(!entries.contains_key("save/personal/meta.json"));
        fs::remove_dir_all(base).unwrap();
    }

    /// 模拟文件阻挡目标目录，失败批次和随后提交的修改必须按原顺序恢复。
    #[test]
    fn retry_keeps_failed_writes_and_later_edits_in_order() {
        use crate::shared::persistent_storage::vault::MemoryVault;
        let root = std::env::temp_dir().join(format!("oif-storage-retry-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let blocker = root.join("slot");
        fs::write(&blocker, b"blocking file").unwrap();
        let key = blocker.join("world").to_string_lossy().into_owned();
        let mut vault = MemoryVault::default();
        vault.put_text(key.clone(), "first");
        let first = vault.checkpoint();
        let ops = vault.persist_queue.iter().cloned().collect::<Vec<_>>();
        assert!(apply_ops(&ops).is_err());
        vault.put_text(key.clone(), "second");
        let second = vault.checkpoint();
        assert_eq!(vault.confirmed, 0);
        fs::remove_file(&blocker).unwrap();
        apply_ops(&ops).unwrap();
        vault.confirm(ops.len());
        assert_eq!(vault.confirmed, first);
        assert_eq!(fs::read_to_string(&key).unwrap(), "first");
        let ops = vault.persist_queue.iter().cloned().collect::<Vec<_>>();
        apply_ops(&ops).unwrap();
        vault.confirm(ops.len());
        assert_eq!(vault.confirmed, second);
        assert_eq!(fs::read_to_string(&key).unwrap(), "second");
        fs::remove_dir_all(root).unwrap();
    }

    /// 写入后删除单个附件，保留同目录的其他文件和目录本身。
    #[test]
    fn remove_attachment_preserves_other_files() {
        let directory =
            std::env::temp_dir().join(format!("oif-attachment-test-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let sky = directory.join("skybox.png");
        let meta = directory.join("meta.json");
        fs::write(&meta, b"metadata").unwrap();
        let key = sky.to_string_lossy().into_owned();
        apply_ops(&[PersistOp::Put {
            key: key.clone(),
            value: vec![1, 2, 3].into(),
        }])
        .unwrap();
        assert!(sky.exists());
        apply_ops(&[PersistOp::Remove { key }]).unwrap();
        assert!(!sky.exists());
        assert_eq!(fs::read(&meta).unwrap(), b"metadata");
        fs::remove_dir_all(directory).unwrap();
    }
}
