//! Web IndexedDB 后端（异步 hydrate / 落盘；兼容从 localStorage 迁移）。

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use js_sys::Uint8Array;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{IdbDatabase, IdbObjectStore, IdbOpenDbRequest, IdbRequest, IdbTransactionMode};

use crate::shared::persistent_storage::vault::PersistOp;

const DB_NAME: &str = "open_infinifactory";
const DB_VERSION: u32 = 1;
const STORE_NAME: &str = "kv";
const LEGACY_LS_PREFIX: &str = "open_infinifactory:";

/// 打开 DB、迁移旧 localStorage，并把全部 KV 回调给调用方
pub fn begin_hydrate(on_done: impl FnOnce(HashMap<String, Vec<u8>>) + 'static) {
    let on_done = Rc::new(RefCell::new(Some(on_done)));
    open_db({
        let on_done = Rc::clone(&on_done);
        move |db| match db {
            None => {
                if let Some(cb) = on_done.borrow_mut().take() {
                    cb(HashMap::new());
                }
            }
            Some(db) => {
                migrate_local_storage(&db, {
                    let on_done = Rc::clone(&on_done);
                    move |db| {
                        read_all(&db, move |entries| {
                            if let Some(cb) = on_done.borrow_mut().take() {
                                cb(entries);
                            }
                        });
                    }
                });
            }
        }
    });
}

/// 仅在 IndexedDB 事务完整提交后向会话确认这一批操作。
pub fn begin_apply_ops(ops: Vec<PersistOp>, result: std::sync::mpsc::Sender<Result<(), String>>) {
    open_db(move |db| {
        let Some(db) = db else {
            let _ = result.send(Err("IndexedDB unavailable".into()));
            return;
        };
        let transaction =
            db.transaction_with_str_and_mode(STORE_NAME, IdbTransactionMode::Readwrite);
        let Ok(tx) = transaction else {
            let _ = result.send(Err("IndexedDB write transaction unavailable".into()));
            return;
        };
        if let Err(error) = tx
            .object_store(STORE_NAME)
            .and_then(|store| enqueue_ops(&store, ops))
        {
            let _ = tx.abort();
            let _ = result.send(Err(format!("IndexedDB write: {error:?}")));
        } else {
            let completion = js_sys::Promise::new(&mut |resolve, reject| {
                tx.set_oncomplete(Some(&resolve));
                tx.set_onabort(Some(&reject));
            });
            wasm_bindgen_futures::spawn_local(async move {
                let committed = wasm_bindgen_futures::JsFuture::from(completion)
                    .await
                    .map(|_| ())
                    .map_err(|_| "IndexedDB transaction aborted".to_string());
                let _ = result.send(committed);
            });
        }
        db.close();
    });
}

/// 同一事务按队列顺序提交所有写入，目录前缀以斜线结尾。
fn enqueue_ops(store: &IdbObjectStore, ops: Vec<PersistOp>) -> Result<(), JsValue> {
    for op in ops {
        match op {
            PersistOp::Put { key, value } => {
                store.put_with_key(&Uint8Array::from(value.as_ref()), &key.into())?;
            }
            PersistOp::Remove { key } => {
                store.delete(&key.into())?;
            }
            PersistOp::RemovePrefix { prefix } => {
                let directory = prefix
                    .strip_suffix('/')
                    .ok_or(JsValue::from_str("invalid save prefix"))?;
                let upper = format!("{directory}0");
                let range = web_sys::IdbKeyRange::bound_with_lower_open_and_upper_open(
                    &prefix.into(),
                    &upper.into(),
                    false,
                    true,
                )?;
                store.delete(&range)?;
            }
        }
    }
    Ok(())
}

fn open_db(on_open: impl FnOnce(Option<IdbDatabase>) + 'static) {
    let on_open = Rc::new(RefCell::new(Some(on_open)));
    let Some(window) = web_sys::window() else {
        if let Some(cb) = on_open.borrow_mut().take() {
            cb(None);
        }
        return;
    };
    let Ok(Some(factory)) = window.indexed_db() else {
        bevy::log::warn!("IndexedDB unavailable");
        if let Some(cb) = on_open.borrow_mut().take() {
            cb(None);
        }
        return;
    };
    let Ok(request) = factory.open_with_u32(DB_NAME, DB_VERSION) else {
        if let Some(cb) = on_open.borrow_mut().take() {
            cb(None);
        }
        return;
    };

    let upgrade = Closure::wrap(Box::new(move |event: web_sys::Event| {
        let Some(target) = event.target() else {
            return;
        };
        let Ok(req) = target.dyn_into::<IdbOpenDbRequest>() else {
            return;
        };
        let Ok(db) = req
            .result()
            .map_err(|_| ())
            .and_then(|v| v.dyn_into::<IdbDatabase>().map_err(|_| ()))
        else {
            return;
        };
        if db.object_store_names().contains(STORE_NAME) {
            return;
        }
        let _ = db.create_object_store(STORE_NAME);
    }) as Box<dyn FnMut(_)>);
    request.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));
    upgrade.forget();

    let success_open = Rc::clone(&on_open);
    let success = Closure::once(Box::new(move |event: web_sys::Event| {
        let db = event
            .target()
            .and_then(|t| t.dyn_into::<IdbOpenDbRequest>().ok())
            .and_then(|req| req.result().ok())
            .and_then(|v| v.dyn_into::<IdbDatabase>().ok());
        if let Some(cb) = success_open.borrow_mut().take() {
            cb(db);
        }
    }) as Box<dyn FnMut(_)>);
    request.set_onsuccess(Some(success.as_ref().unchecked_ref()));
    success.forget();

    let error_cb = Rc::clone(&on_open);
    let error = Closure::once(Box::new(move |_event: web_sys::Event| {
        bevy::log::warn!("IndexedDB open failed");
        if let Some(cb) = error_cb.borrow_mut().take() {
            cb(None);
        }
    }) as Box<dyn FnMut(_)>);
    request.set_onerror(Some(error.as_ref().unchecked_ref()));
    error.forget();
}

fn read_all(db: &IdbDatabase, on_done: impl FnOnce(HashMap<String, Vec<u8>>) + 'static) {
    let on_done = Rc::new(RefCell::new(Some(on_done)));
    let Ok(tx) = db.transaction_with_str_and_mode(STORE_NAME, IdbTransactionMode::Readonly) else {
        if let Some(cb) = on_done.borrow_mut().take() {
            cb(HashMap::new());
        }
        return;
    };
    let Ok(store) = tx.object_store(STORE_NAME) else {
        if let Some(cb) = on_done.borrow_mut().take() {
            cb(HashMap::new());
        }
        return;
    };
    let Ok(request) = store.open_cursor() else {
        if let Some(cb) = on_done.borrow_mut().take() {
            cb(HashMap::new());
        }
        return;
    };

    let entries = Rc::new(RefCell::new(HashMap::new()));
    let entries_cb = Rc::clone(&entries);
    let on_done_cb = Rc::clone(&on_done);
    let success = Closure::wrap(Box::new(move |event: web_sys::Event| {
        let Some(req) = event.target().and_then(|t| t.dyn_into::<IdbRequest>().ok()) else {
            return;
        };
        let Ok(result) = req.result() else {
            return;
        };
        if result.is_null() {
            if let Some(cb) = on_done_cb.borrow_mut().take() {
                cb(entries_cb.borrow().clone());
            }
            return;
        }
        let Ok(cursor) = result.dyn_into::<web_sys::IdbCursorWithValue>() else {
            return;
        };
        let key = cursor.key().ok().and_then(|k| k.as_string());
        let value = cursor.value().ok().and_then(js_value_to_bytes);
        if let (Some(key), Some(value)) = (key, value) {
            entries_cb.borrow_mut().insert(key, value);
        }
        let _ = cursor.continue_();
    }) as Box<dyn FnMut(_)>);
    request.set_onsuccess(Some(success.as_ref().unchecked_ref()));
    success.forget();

    let err_done = Rc::clone(&on_done);
    let error = Closure::once(Box::new(move |_event: web_sys::Event| {
        bevy::log::warn!("IndexedDB cursor failed");
        if let Some(cb) = err_done.borrow_mut().take() {
            cb(HashMap::new());
        }
    }) as Box<dyn FnMut(_)>);
    request.set_onerror(Some(error.as_ref().unchecked_ref()));
    error.forget();
}

fn migrate_local_storage(db: &IdbDatabase, then: impl FnOnce(IdbDatabase) + 'static) {
    let Some(window) = web_sys::window() else {
        then(db.clone());
        return;
    };
    let Ok(Some(storage)) = window.local_storage() else {
        then(db.clone());
        return;
    };
    let Ok(length) = storage.length() else {
        then(db.clone());
        return;
    };

    let mut migrated = Vec::new();
    for index in 0..length {
        let Ok(Some(key)) = storage.key(index) else {
            continue;
        };
        let Some(relative) = key.strip_prefix(LEGACY_LS_PREFIX) else {
            continue;
        };
        let Ok(Some(value)) = storage.get_item(&key) else {
            continue;
        };
        migrated.push((relative.to_string(), value, key));
    }
    if migrated.is_empty() {
        then(db.clone());
        return;
    }

    let Ok(tx) = db.transaction_with_str_and_mode(STORE_NAME, IdbTransactionMode::Readwrite) else {
        then(db.clone());
        return;
    };
    let Ok(store) = tx.object_store(STORE_NAME) else {
        then(db.clone());
        return;
    };

    for (relative, value, ls_key) in &migrated {
        let bytes = decode_legacy_value(relative, value);
        let uint8 = Uint8Array::new_with_length(bytes.len() as u32);
        uint8.copy_from(&bytes);
        let _ = store.put_with_key(&uint8, &JsValue::from_str(relative));
        let _ = storage.remove_item(ls_key);
    }
    bevy::log::info!(
        "Migrated {} localStorage entries into IndexedDB",
        migrated.len()
    );
    then(db.clone());
}

fn decode_legacy_value(relative: &str, value: &str) -> Vec<u8> {
    if relative.ends_with(".bin") || relative.ends_with(".png") {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD
            .decode(value)
            .unwrap_or_else(|_| value.as_bytes().to_vec())
    } else {
        value.as_bytes().to_vec()
    }
}

fn js_value_to_bytes(value: JsValue) -> Option<Vec<u8>> {
    if let Ok(array) = value.clone().dyn_into::<Uint8Array>() {
        let mut bytes = vec![0u8; array.length() as usize];
        array.copy_to(&mut bytes);
        return Some(bytes);
    }
    if let Ok(buffer) = value.dyn_into::<js_sys::ArrayBuffer>() {
        let array = Uint8Array::new(&buffer);
        let mut bytes = vec![0u8; array.length() as usize];
        array.copy_to(&mut bytes);
        return Some(bytes);
    }
    None
}
