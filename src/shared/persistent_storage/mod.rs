//! 跨平台持久化：内存镜像 + 异步落盘（桌面/移动 FS，Web IndexedDB）。

mod backend;
mod runtime;

use super::save_format::META_FILE;
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub(crate) use runtime::flush_persist_queue;
pub use runtime::{StoragePlugin, StorageReady, StorageWriteError};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;
use std::sync::{Arc, LazyLock, Mutex};

/// 配置使用独立键，不进入存档子树。
pub const CONFIG_KEY: &str = "config";
/// 存档镜像和平台后端共用的路径前缀。
pub(super) const SAVE_PREFIX: &str = "save/";

/// 生成存档文件的逻辑键。
fn save_file_key(save_name: &str, file: &str) -> String {
    format!("{SAVE_PREFIX}{save_name}/{file}")
}

/// 保留目录分隔符，避免误删同前缀的其他槽位。
fn save_folder_prefix(save_name: &str) -> String {
    save_file_key(save_name, "")
}

/// 原生配置路径在首次加载前由命令行设置。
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

/// 按逻辑键读取 UTF-8 文本。
pub fn read(key: &str) -> Option<String> {
    String::from_utf8(lock_vault().get(key)?.to_vec()).ok()
}

/// 将配置变更加入有序写入队列。
pub fn write(key: &str, value: &str) {
    lock_vault().put(key.to_owned(), value.as_bytes());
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
        let vault = lock_vault();
        Self(vault.confirmed + vault.persist_queue.len() as u64)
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

/// 复制存档文件供调用方修改。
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
    let key = save_file_key(save_name, file);
    let mut vault = lock_vault();
    if crate::shared::levels::is_builtin(save_name)
        && (file != META_FILE
            || !vault
                .get(&key)
                .is_some_and(|previous| crate::shared::levels::allows_meta_update(previous, value)))
    {
        return false;
    }
    vault.put(key, value);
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
        vault.persist_queue.push_back(PersistOp::Remove { key });
    }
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

/// 根据元数据文件是否存在判断存档槽位占用。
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
    lock_vault().rename_prefix(&save_folder_prefix(old_name), &save_folder_prefix(new_name))
}

/// 顶层存档名与公共命名空间使用同一份列表。
pub use list_top_level_names as list_saves;

/// 只列出当前目录下带有效元数据的直接子槽位，完整键已经唯一。
fn list_slots(prefix: &str, kinds: &[&str]) -> Vec<String> {
    let vault = lock_vault();
    let mut names: Vec<_> = vault
        .entries
        .iter()
        .filter_map(|(key, bytes)| {
            let (name, file) = key.strip_prefix(prefix)?.split_once('/')?;
            (file == META_FILE && kinds.contains(&meta_kind(bytes)?)).then(|| name.to_owned())
        })
        .collect();
    names.sort();
    names
}

/// Puzzle 与 Free 共用顶层命名空间。
pub fn list_top_level_names() -> Vec<String> {
    list_slots(SAVE_PREFIX, &["puzzle", "free"])
}

/// 列出顶层谜题。
pub fn list_puzzles() -> Vec<String> {
    list_slots(SAVE_PREFIX, &["puzzle"])
}

/// 列出顶层自由世界。
pub fn list_frees() -> Vec<String> {
    list_slots(SAVE_PREFIX, &["free"])
}

/// 列出指定谜题下的方案。
pub fn list_solution_names(puzzle: &str) -> Vec<String> {
    list_slots(&format!("{SAVE_PREFIX}{puzzle}/solutions/"), &["solution"])
}

/// 从镜像直接读取存档类型，无需克隆文件内容。
pub fn save_meta_kind(storage_path: &str) -> Option<&'static str> {
    meta_kind(lock_vault().get(&save_file_key(storage_path, META_FILE))?)
}

/// 仅接受三种已知类型。
fn meta_kind(bytes: &[u8]) -> Option<&'static str> {
    let meta: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    match meta.get("kind")?.as_str()? {
        "puzzle" => Some("puzzle"),
        "free" => Some("free"),
        "solution" => Some("solution"),
        _ => None,
    }
}

/// 待写入/删除的持久化任务
#[derive(Clone, Debug)]
enum PersistOp {
    Put { key: String, value: Arc<[u8]> },
    Remove { key: String },
    RemovePrefix { prefix: String },
}

/// 进程内 KV 镜像与落盘队列
#[derive(Default)]
struct MemoryVault {
    entries: HashMap<String, Arc<[u8]>>,
    ready: bool,
    /// 后端已经确认的操作序号，用于判断某次存档是否完成。
    confirmed: u64,
    /// 最近一次失败的批次尚未成功重试。
    write_failed: bool,
    persist_queue: VecDeque<PersistOp>,
}

impl MemoryVault {
    /// 直接借用镜像中的文件内容。
    fn get(&self, key: &str) -> Option<&[u8]> {
        self.entries.get(key).map(|v| v.as_ref())
    }

    /// 仅在内容变化时更新镜像并排队写入。
    fn put(&mut self, key: String, value: &[u8]) {
        if self.get(&key) != Some(value) {
            self.queue_put(key, Arc::from(value));
        }
    }

    /// 镜像和队列共用不可变字节，移动存档时可直接复用原文件。
    fn queue_put(&mut self, key: String, value: Arc<[u8]>) {
        self.entries.insert(key.clone(), value.clone());
        self.persist_queue.push_back(PersistOp::Put { key, value });
    }

    /// 删除目录下的全部文件并排队一次目录删除。
    fn remove_prefix(&mut self, prefix: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|key, _| !key.starts_with(prefix));
        if self.entries.len() == before {
            return false;
        }
        self.persist_queue.push_back(PersistOp::RemovePrefix {
            prefix: prefix.to_string(),
        });
        true
    }

    /// 先复制新目录的文件，再删除原目录。
    fn rename_prefix(&mut self, old_prefix: &str, new_prefix: &str) -> bool {
        let pairs: Vec<(String, Arc<[u8]>)> = self
            .entries
            .iter()
            .filter_map(|(key, value)| {
                key.strip_prefix(old_prefix)
                    .map(|rest| (format!("{new_prefix}{rest}"), value.clone()))
            })
            .collect();
        if pairs.is_empty() || new_prefix.starts_with(old_prefix) {
            return false;
        }
        if self.entries.keys().any(|key| key.starts_with(new_prefix)) {
            return false;
        }
        // 先写目标再删源，原生端写新目录失败时仍可读取原存档。
        for (key, value) in pairs {
            self.queue_put(key, value);
        }
        self.remove_prefix(old_prefix)
    }

    /// 平台后端只提供原始文件，挂载关卡后一次性发布完整镜像。
    fn loaded(mut entries: HashMap<String, Vec<u8>>) -> Self {
        crate::shared::levels::mount(&mut entries);
        Self {
            entries: entries
                .into_iter()
                .map(|(key, bytes)| (key, Arc::from(bytes)))
                .collect(),
            ready: true,
            ..Self::default()
        }
    }

    /// 仅移除后端已确认的队首批次；期间追加的编辑留给下一批。
    fn confirm(&mut self, count: usize) {
        self.persist_queue.drain(..count);
        self.confirmed += count as u64;
        self.write_failed = false;
    }
}

/// 进程共享镜像，原生端只在首次访问时从文件系统灌入。
static VAULT: LazyLock<Mutex<MemoryVault>> = LazyLock::new(|| {
    #[cfg(not(target_arch = "wasm32"))]
    let vault = MemoryVault::loaded(backend::native_fs::load_all());
    #[cfg(target_arch = "wasm32")]
    let vault = MemoryVault::default();
    Mutex::new(vault)
});

/// 锁中恢复镜像，后端 I/O 始终在释放锁后执行。
fn lock_vault() -> std::sync::MutexGuard<'static, MemoryVault> {
    VAULT.lock().unwrap_or_else(|p| p.into_inner())
}

/// 存储是否已对游戏可读（Web 需等 IndexedDB hydrate）
pub fn is_ready() -> bool {
    lock_vault().ready
}
