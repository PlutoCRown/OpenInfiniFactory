//! Web IndexedDB 后端，所有写入以事务提交为准。
use crate::shared::persistent_storage::PersistOp;
use js_sys::{Array, Promise, Uint8Array};
use std::collections::HashMap;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{IdbDatabase, IdbObjectStore, IdbRequest, IdbTransactionMode};

const DB_NAME: &str = "open_infinifactory";
const DB_VERSION: u32 = 1;
const STORE_NAME: &str = "kv";
const LEGACY_LS_PREFIX: &str = "open_infinifactory:";

/// 立即注册回调，允许同一事务中的多个请求在第一次等待前全部发出。
fn request_done(request: &IdbRequest) -> JsFuture {
    Promise::new(&mut |resolve, reject| {
        request.set_onsuccess(Some(&resolve));
        request.set_onerror(Some(&reject));
    })
    .into()
}

/// 只在升级事件中建表，打开完成就释放升级回调。
async fn open_db() -> Result<IdbDatabase, JsValue> {
    let factory = web_sys::window()
        .ok_or("window unavailable")?
        .indexed_db()?
        .ok_or("IndexedDB unavailable")?;
    let request = factory.open_with_u32(DB_NAME, DB_VERSION)?;
    let opening = request.clone();
    let upgrade = Closure::<dyn FnMut()>::new(move || {
        if let Ok(db) = opening.result().and_then(JsCast::dyn_into::<IdbDatabase>)
            && !db.object_store_names().contains(STORE_NAME)
        {
            let _ = db.create_object_store(STORE_NAME);
        }
    });
    request.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));
    let opened = request_done(&request).await;
    request.set_onupgradeneeded(None);
    opened?;
    request.result()?.dyn_into()
}

/// 启动读取失败时仍允许使用内建关卡。
pub async fn load_all() -> HashMap<String, Vec<u8>> {
    let result = async {
        let db = open_db().await?;
        if let Err(error) = migrate_local_storage(&db).await {
            bevy::log::warn!("localStorage migration failed: {error:?}");
        }
        let entries = read_all(&db).await;
        db.close();
        entries
    }
    .await;
    result.unwrap_or_else(|error| {
        bevy::log::warn!("IndexedDB read failed: {error:?}");
        HashMap::new()
    })
}

/// 同一个只读事务中键和值按相同主键顺序返回。
async fn read_all(db: &IdbDatabase) -> Result<HashMap<String, Vec<u8>>, JsValue> {
    let tx = db.transaction_with_str_and_mode(STORE_NAME, IdbTransactionMode::Readonly)?;
    let store = tx.object_store(STORE_NAME)?;
    let keys = store.get_all_keys()?;
    let values = store.get_all()?;
    let keys_done = request_done(&keys);
    let values_done = request_done(&values);
    keys_done.await?;
    values_done.await?;
    let keys = keys.result()?.dyn_into::<Array>()?;
    let values = values.result()?.dyn_into::<Array>()?;
    Ok(keys
        .iter()
        .zip(values.iter())
        .filter_map(|(key, value)| {
            if !value.is_instance_of::<Uint8Array>()
                && !value.is_instance_of::<js_sys::ArrayBuffer>()
            {
                return None;
            }
            Some((key.as_string()?, Uint8Array::new(&value).to_vec()))
        })
        .collect())
}

/// 打开独立连接提交整批变更，失败交还运行时重试。
pub async fn apply_ops(ops: Vec<PersistOp>) -> Result<(), String> {
    let db = open_db()
        .await
        .map_err(|error| format!("IndexedDB open: {error:?}"))?;
    let result = commit(&db, |store| enqueue_ops(store, ops)).await;
    db.close();
    result.map_err(|error| format!("IndexedDB write: {error:?}"))
}

/// 请求排队成功仍可能因配额等原因中止，仅在 oncomplete 后确认。
async fn commit(
    db: &IdbDatabase,
    enqueue: impl FnOnce(&IdbObjectStore) -> Result<(), JsValue>,
) -> Result<(), JsValue> {
    let tx = db.transaction_with_str_and_mode(STORE_NAME, IdbTransactionMode::Readwrite)?;
    if let Err(error) = tx
        .object_store(STORE_NAME)
        .and_then(|store| enqueue(&store))
    {
        let _ = tx.abort();
        return Err(error);
    }
    JsFuture::from(Promise::new(&mut |resolve, reject| {
        tx.set_oncomplete(Some(&resolve));
        tx.set_onabort(Some(&reject));
    }))
    .await
    .map(|_| ())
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

/// 仅补入 IndexedDB 缺失的历史键，失败重试保留玩家后来写入的内容。
async fn migrate_local_storage(db: &IdbDatabase) -> Result<(), JsValue> {
    let Some(storage) = web_sys::window()
        .ok_or("window unavailable")?
        .local_storage()?
    else {
        return Ok(());
    };
    let mut legacy = Vec::new();
    for index in 0..storage.length()? {
        let Some(key) = storage.key(index)? else {
            continue;
        };
        let Some(relative) = key.strip_prefix(LEGACY_LS_PREFIX) else {
            continue;
        };
        let Some(value) = storage.get_item(&key)? else {
            continue;
        };
        legacy.push((relative.to_owned(), value));
    }
    if legacy.is_empty() {
        return Ok(());
    }
    let keys = db
        .transaction_with_str(STORE_NAME)?
        .object_store(STORE_NAME)?
        .get_all_keys()?;
    request_done(&keys).await?;
    let existing = js_sys::Set::new(&keys.result()?);
    commit(db, |store| {
        for (relative, value) in &legacy {
            let key = JsValue::from_str(relative);
            if !existing.has(&key) {
                let bytes = decode_legacy_value(relative, value);
                // 其他标签页可能刚刚写入同名键，add 在冲突时中止整批迁移。
                store.add_with_key(&Uint8Array::from(bytes.as_slice()), &key)?;
            }
        }
        Ok(())
    })
    .await?;
    for (relative, value) in legacy {
        let key = format!("{LEGACY_LS_PREFIX}{relative}");
        if storage.get_item(&key)?.as_ref() == Some(&value) {
            let _ = storage.remove_item(&key);
        }
    }
    Ok(())
}

/// 二进制附件兼容旧版 Base64 字符串。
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
