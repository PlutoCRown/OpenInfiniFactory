//! 跨平台持久化：内存镜像 + 异步落盘（桌面/移动 FS，Web IndexedDB）。

mod backend;
mod keys;
mod runtime;
mod vault;

pub use keys::CONFIG_KEY;
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub(crate) use runtime::flush_persist_queue;
pub use runtime::{StoragePlugin, StorageReady, StorageWriteError};
pub use vault::is_ready;

use std::path::PathBuf;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

use keys::{META_FILE, SAVE_PREFIX, save_file_key, save_folder_prefix};
use vault::lock_vault;

#[cfg(not(target_arch = "wasm32"))]
static CONFIG_PATH_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

/// 启动参数 `--config` 覆盖默认配置路径（须在首次读写前调用）
pub fn set_config_path_override(path: impl Into<PathBuf>) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = CONFIG_PATH_OVERRIDE.set(path.into());
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path.into();
    }
}

/// 解析后的 config.ron 路径（仅原生）
#[cfg(not(target_arch = "wasm32"))]
pub fn config_path_resolved() -> PathBuf {
    CONFIG_PATH_OVERRIDE
        .get()
        .cloned()
        .unwrap_or_else(|| crate::shared::platform::saves_directory().join("config.ron"))
}

pub fn config_key() -> &'static str {
    CONFIG_KEY
}

pub fn read(key: &str) -> Option<String> {
    lock_vault().get_text(key)
}

/// 将配置变更加入有序写入队列。
pub fn write(key: &str, value: &str) {
    lock_vault().put_text(key.to_string(), value);
}

/// 会话等待此序号及之前的全部写入完成。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaveCheckpoint(u64);

/// 提交在持久化后端的当前状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStatus {
    Pending,
    Committed,
    Failed,
}

impl SaveCheckpoint {
    /// 获取当前入队位置，后续编辑不影响此存档的确认。
    pub fn current() -> Self {
        Self(lock_vault().checkpoint())
    }

    /// 返回是否已落盘；失败的操作仍留在队列中重试。
    pub fn status(self) -> WriteStatus {
        if self.0 == 0 {
            return WriteStatus::Committed;
        }
        let vault = lock_vault();
        if self.0 <= vault.confirmed {
            WriteStatus::Committed
        } else if vault.write_failed {
            WriteStatus::Failed
        } else {
            WriteStatus::Pending
        }
    }
}

pub fn read_save_bytes(save_name: &str, file: &str) -> Option<Vec<u8>> {
    read_save_asset(save_name, file).map(|bytes| bytes.to_vec())
}

/// 借用不可变存储条目；同一内容保持身份，资源消费者无需复制或每帧哈希
pub fn read_save_asset(save_name: &str, file: &str) -> Option<Arc<[u8]>> {
    lock_vault()
        .entries
        .get(&save_file_key(save_name, file))
        .cloned()
}

/// 查找已载入存档中某个资源目录是否存在。
pub(crate) fn has_save_asset_directory(save_name: &str, directory: &str) -> bool {
    let prefix = format!("{}/", save_file_key(save_name, directory));
    lock_vault()
        .entries
        .keys()
        .any(|key| key.starts_with(&prefix))
}

/// 从同一份存档快照列出资源包的直接子目录。
pub(crate) fn save_asset_subdirectories(save_name: &str, directory: &str) -> Vec<String> {
    let prefix = format!("{}/", save_file_key(save_name, directory));
    lock_vault()
        .entries
        .keys()
        .filter_map(|key| {
            let (child, _) = key.strip_prefix(&prefix)?.split_once('/')?;
            Some(child.to_owned())
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// 写入存档附件，内建谜题仅允许更新收藏和游玩时间。
pub fn write_save_bytes(save_name: &str, file: &str, value: &[u8]) -> bool {
    let mut vault = lock_vault();
    if crate::shared::levels::is_builtin(save_name)
        && (file != META_FILE
            || !vault
                .get(&save_file_key(save_name, file))
                .is_some_and(|previous| crate::shared::levels::allows_meta_update(previous, value)))
    {
        return false;
    }
    vault.put(save_file_key(save_name, file), value.to_vec());
    true
}

/// 删除单个存档附件；内存镜像和各平台落盘队列同步更新。
pub fn remove_save_file(save_name: &str, file: &str) {
    if crate::shared::levels::is_builtin(save_name) {
        return;
    }
    let key = save_file_key(save_name, file);
    let mut vault = lock_vault();
    if vault.entries.remove(&key).is_some() {
        vault
            .persist_queue
            .push_back(vault::PersistOp::Remove { key });
    }
}

pub fn read_save_text(save_name: &str, file: &str) -> Option<String> {
    lock_vault().get_text(&save_file_key(save_name, file))
}

/// 通过同一只读检查写入文本，避免绕过内建谜题保护。
pub fn write_save_text(save_name: &str, file: &str, value: &str) -> bool {
    write_save_bytes(save_name, file, value.as_bytes())
}
/// 写入仅供当前进程使用的测试存档，不进入持久化队列
pub(crate) fn write_ephemeral_save(save_name: &str, file: &str, value: &[u8]) -> bool {
    lock_vault()
        .entries
        .insert(save_file_key(save_name, file), Arc::from(value));
    true
}

pub fn save_exists(save_name: &str) -> bool {
    lock_vault()
        .get(&save_file_key(save_name, META_FILE))
        .is_some()
}

/// 删除玩家存档目录，保留官方关卡本体。
pub fn remove_save_folder(save_name: &str) -> bool {
    if crate::shared::levels::is_builtin(save_name) {
        return false;
    }
    lock_vault().remove_prefix(&save_folder_prefix(save_name))
}

/// 移动玩家存档目录，禁止覆盖或移走官方关卡。
pub fn rename_save_folder(old_name: &str, new_name: &str) -> bool {
    if crate::shared::levels::is_builtin(old_name) || crate::shared::levels::is_builtin(new_name) {
        return false;
    }
    if save_exists(new_name) {
        return false;
    }
    lock_vault().rename_prefix(&save_folder_prefix(old_name), &save_folder_prefix(new_name))
}

pub fn list_saves() -> Vec<String> {
    list_top_level_names()
}

/// 顶层 Puzzle + Free 存档名（共享命名空间）
pub fn list_top_level_names() -> Vec<String> {
    let mut names = list_puzzles();
    for name in list_frees() {
        if !names.iter().any(|existing| existing == &name) {
            names.push(name);
        }
    }
    names.sort();
    names
}

/// 顶层 Puzzle 存档名
pub fn list_puzzles() -> Vec<String> {
    list_top_level_by_kind("puzzle")
}

/// 顶层 Free 存档名
pub fn list_frees() -> Vec<String> {
    list_top_level_by_kind("free")
}

fn list_top_level_by_kind(kind: &str) -> Vec<String> {
    let vault = lock_vault();
    let prefix = SAVE_PREFIX;
    let mut names = Vec::new();
    for key in vault.keys_with_prefix(prefix) {
        let Some(relative) = key.strip_prefix(prefix) else {
            continue;
        };
        let Some((save_name, file)) = relative.split_once('/') else {
            continue;
        };
        if save_name.contains('/') || file != META_FILE {
            continue;
        }
        if save_meta_kind_in_vault(&vault, save_name) == Some(kind)
            && !names.iter().any(|name| name == save_name)
        {
            names.push(save_name.to_string());
        }
    }
    names.sort();
    names
}

/// 读存档 meta.kind（puzzle / free / solution）
pub fn save_meta_kind(storage_path: &str) -> Option<&'static str> {
    save_meta_kind_in_vault(&lock_vault(), storage_path)
}

/// 某 Puzzle 下 Solution 名
pub fn list_solution_names(puzzle: &str) -> Vec<String> {
    let vault = lock_vault();
    let prefix = format!("{SAVE_PREFIX}{puzzle}/solutions/");
    let mut names = Vec::new();
    for key in vault.keys_with_prefix(&prefix) {
        let Some(relative) = key.strip_prefix(&prefix) else {
            continue;
        };
        let Some((solution_name, file)) = relative.split_once('/') else {
            continue;
        };
        if solution_name.contains('/') || file != META_FILE {
            continue;
        }
        let storage_path = format!("{puzzle}/solutions/{solution_name}");
        if save_meta_kind_in_vault(&vault, &storage_path) == Some("solution")
            && !names.iter().any(|name| name == solution_name)
        {
            names.push(solution_name.to_string());
        }
    }
    names.sort();
    names
}

fn save_meta_kind_in_vault(vault: &vault::MemoryVault, storage_path: &str) -> Option<&'static str> {
    let text = vault.get_text(&save_file_key(storage_path, META_FILE))?;
    let meta: serde_json::Value = serde_json::from_str(&text).ok()?;
    match meta.get("kind")?.as_str()? {
        "puzzle" => Some("puzzle"),
        "free" => Some("free"),
        "solution" => Some("solution"),
        _ => None,
    }
}
