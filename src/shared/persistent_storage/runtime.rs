//! Bevy 桥：启动 hydrate、轮询就绪、异步刷盘。

use std::sync::{Mutex, OnceLock};

use bevy::prelude::*;
use bevy::tasks::{IoTaskPool, Task};

use super::backend;
use super::vault::{is_ready, lock_vault};

/// 存储层已完成首次加载，可读配置/存档列表
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageReady(pub bool);

/// 异步 hydrate 完成时的条目（Web / 可选原生后台加载）
static HYDRATE_RESULT: OnceLock<Mutex<Option<std::collections::HashMap<String, Vec<u8>>>>> =
    OnceLock::new();

/// 注册存储 runtime：Web 异步灌 IndexedDB；原生亦可后台重灌
pub struct StoragePlugin;

impl Plugin for StoragePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StorageReady>()
            .init_resource::<PersistFlushState>()
            .add_systems(PreStartup, begin_storage_hydrate)
            .add_systems(PreUpdate, poll_storage_hydrate)
            .add_systems(
                Last,
                flush_persist_queue.in_set(bevy::app::OnAppExitSystems),
            );
    }
}

/// 当前后台刷盘任务，退出前等待其完成以保证写入顺序。
#[derive(Resource, Default)]
pub(crate) struct PersistFlushState {
    task: Option<Task<()>>,
}

#[cfg(target_arch = "wasm32")]
fn begin_storage_hydrate() {
    backend::web_idb::begin_hydrate(|entries| {
        *HYDRATE_RESULT
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = Some(entries);
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn begin_storage_hydrate(mut ready: ResMut<StorageReady>) {
    drop(lock_vault());
    ready.0 = true;
    bevy::log::info!("storage ready ({:?})", backend::backend_kind());
}

fn poll_storage_hydrate(mut ready: ResMut<StorageReady>) {
    if ready.0 {
        return;
    }
    let Some(slot) = HYDRATE_RESULT.get() else {
        return;
    };
    let mut guard = slot.lock().unwrap_or_else(|p| p.into_inner());
    let Some(mut entries) = guard.take() else {
        return;
    };
    crate::shared::levels::mount(&mut entries);
    lock_vault().replace_all(entries);
    ready.0 = true;
    bevy::log::info!("storage ready ({:?})", backend::backend_kind());
}

/// 平时异步刷盘，正常退出时等待已有任务并同步写完剩余变更。
pub(crate) fn flush_persist_queue(
    mut state: ResMut<PersistFlushState>,
    #[cfg(not(target_arch = "wasm32"))] mut exit: MessageReader<AppExit>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let exiting = exit.read().next().is_some();
    #[cfg(not(target_arch = "wasm32"))]
    if exiting && let Some(task) = state.task.take() {
        bevy::tasks::block_on(task);
    }
    if let Some(task) = state.task.as_mut() {
        if !task.is_finished() {
            return;
        }
        state.task = None;
    }

    if !is_ready() {
        return;
    }
    let ops = lock_vault().drain_persist();
    if ops.is_empty() {
        return;
    }

    #[cfg(target_arch = "wasm32")]
    {
        backend::web_idb::begin_apply_ops(ops);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if exiting {
            backend::native_fs::apply_ops(&ops);
        } else {
            state.task = Some(IoTaskPool::get().spawn(async move {
                backend::native_fs::apply_ops(&ops);
            }));
        }
    }
}
