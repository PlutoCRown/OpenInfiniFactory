//! Bevy 桥：启动 hydrate、轮询就绪、异步刷盘。

use std::sync::{Mutex, OnceLock};

use bevy::platform::time::Instant;
use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use bevy::tasks::IoTaskPool;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use super::backend;
use super::vault::lock_vault;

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
            .init_resource::<StorageWriteError>()
            .add_systems(PreStartup, begin_storage_hydrate)
            .add_systems(PreUpdate, poll_storage_hydrate)
            .add_systems(
                Last,
                flush_persist_queue.in_set(bevy::app::OnAppExitSystems),
            );
    }
}

/// 最近一次写入失败时通知表现层，后续成功会清除提示状态。
#[derive(Resource, Default, PartialEq, Eq)]
pub struct StorageWriteError(pub bool);

/// 当前后台刷盘任务，退出前等待其完成以保证写入顺序。
#[derive(Resource, Default)]
pub(crate) struct PersistFlushState {
    batch: Option<(usize, Mutex<Receiver<Result<(), String>>>)>,
    retry_after: Option<Instant>,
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
    mut error: ResMut<StorageWriteError>,
    #[cfg(not(target_arch = "wasm32"))] mut exit: MessageReader<AppExit>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let exiting = exit.read().next().is_some();
    #[cfg(target_arch = "wasm32")]
    let exiting = false;
    if let Some((count, receiver)) = &mut state.batch {
        let rx = receiver.get_mut().expect("exclusive storage receiver");
        let result = if exiting {
            rx.recv().unwrap_or_else(|e| Err(e.to_string()))
        } else {
            match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(error) => Err(error.to_string()),
            }
        };
        let count = *count;
        state.batch = None;
        error.set_if_neq(StorageWriteError(result.is_err()));
        record_write_result(&mut state, count, result);
    }

    if !exiting
        && state
            .retry_after
            .is_some_and(|deadline| Instant::now() < deadline)
    {
        return;
    }
    let vault = lock_vault();
    if !vault.ready || vault.persist_queue.is_empty() {
        return;
    }
    let ops: Vec<_> = vault.persist_queue.iter().cloned().collect();
    drop(vault);
    let count = ops.len();
    #[cfg(not(target_arch = "wasm32"))]
    if exiting {
        record_write_result(&mut state, count, backend::native_fs::apply_ops(&ops));
        return;
    }
    let (sender, receiver) = mpsc::channel();
    state.batch = Some((count, Mutex::new(receiver)));
    #[cfg(target_arch = "wasm32")]
    backend::web_idb::begin_apply_ops(ops, sender);
    #[cfg(not(target_arch = "wasm32"))]
    IoTaskPool::get()
        .spawn(async move {
            let _ = sender.send(backend::native_fs::apply_ops(&ops));
        })
        .detach();
}

/// 成功才从队首移除；失败时延后重试，保持新旧编辑顺序。
fn record_write_result(state: &mut PersistFlushState, count: usize, result: Result<(), String>) {
    let mut vault = lock_vault();
    match result {
        Ok(()) => {
            vault.confirm(count);
            state.retry_after = None;
        }
        Err(error) => {
            if !vault.write_failed {
                bevy::log::error!("storage write failed, retrying: {error}");
            }
            vault.write_failed = true;
            state.retry_after = Some(Instant::now() + std::time::Duration::from_secs(2));
        }
    }
}
