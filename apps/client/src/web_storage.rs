//! IndexedDB is the browser's authoritative personal store; localStorage is read only for migration.
use lexora_learning::{Backup, Collection};
use rexie::{ObjectStore, Rexie, TransactionMode, TransactionResult};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

#[derive(Debug, Clone)]
pub(crate) struct State {
    pub revision: u64,
    pub collection: Collection,
    pub replica: lexora_sync::Replica,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Envelope {
    revision: u64,
    backup: Backup,
    replica: lexora_sync::Replica,
}
fn decode(json: &str) -> Result<State, String> {
    if let Ok(envelope) = serde_json::from_str::<Envelope>(json) {
        let backup = Backup::from_json(
            &serde_json::to_string(&envelope.backup).map_err(|e| format!("浏览器存储：{e:?}"))?,
        )
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
        return Ok(State {
            revision: envelope.revision,
            collection: backup.collection,
            replica: envelope.replica,
        });
    }
    let collection = Backup::from_json(json)
        .map_err(|e| format!("浏览器存储：{e:?}"))?
        .collection;
    let mut state = State {
        revision: 0,
        collection,
        replica: lexora_sync::Replica::default(),
    };
    bootstrap(&mut state)?;
    Ok(state)
}
fn bootstrap(state: &mut State) -> Result<(), String> {
    for word in &state.collection.words {
        state
            .replica
            .enqueue(lexora_sync::Change::Save {
                word: word.clone(),
                snapshot: state
                    .collection
                    .snapshots
                    .get(&word.lexeme_id)
                    .cloned()
                    .map(Box::new),
                source: state
                    .collection
                    .snapshots
                    .get(&word.lexeme_id)
                    .and_then(|e| state.collection.sources.get(&e.source_id))
                    .cloned()
                    .map(Box::new),
            })
            .map_err(|e| format!("浏览器存储：{e:?}"))?;
    }
    for event in &state.collection.reviews {
        state
            .replica
            .enqueue(lexora_sync::Change::Review {
                event: Box::new(event.clone()),
            })
            .map_err(|e| format!("浏览器存储：{e:?}"))?;
    }
    Ok(())
}
async fn open_inner(legacy: Option<String>) -> Result<(std::rc::Rc<Rexie>, State), String> {
    let db = std::rc::Rc::new(
        Rexie::builder("lexora-personal")
            .version(2)
            .add_object_store(ObjectStore::new("collections"))
            .add_object_store(ObjectStore::new("packages"))
            .build()
            .await
            .map_err(|e| format!("浏览器存储：{e:?}"))?,
    );
    let tx = db
        .transaction(&["collections"], TransactionMode::ReadOnly)
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let value = tx
        .store("collections")
        .map_err(|e| format!("浏览器存储：{e:?}"))?
        .get(JsValue::from_str("main"))
        .await
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    tx.done().await.map_err(|e| format!("浏览器存储：{e:?}"))?;
    let state = if let Some(value) = value {
        decode(
            &value
                .as_string()
                .ok_or("浏览器个人数据格式不正确，原数据已保留")?,
        )?
    } else {
        let mut state = State {
            revision: 0,
            collection: Collection::default(),
            replica: lexora_sync::Replica::default(),
        };
        if let Some(json) = legacy {
            let words: Vec<lexora_domain::SavedWord> = serde_json::from_str(&json)
                .map_err(|e| format!("旧版迁移失败，原数据已保留：{e}"))?;
            for word in words {
                state.collection.save(word, None);
            }
        }
        bootstrap(&mut state)?;
        commit_inner(&db, None, &state).await?;
        state
    };
    state
        .collection
        .validate()
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    Ok((db, state))
}
/// Compare and commit in one IndexedDB transaction: another tab cannot silently replace these edits.
async fn commit_inner(db: &Rexie, expected: Option<u64>, state: &State) -> Result<(), String> {
    let backup = Backup::new(
        state.collection.clone(),
        js_sys::Date::now().max(0.0) as u64,
    )
    .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let json = serde_json::to_string(&Envelope {
        revision: state.revision,
        backup,
        replica: state.replica.clone(),
    })
    .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let tx = db
        .transaction(&["collections"], TransactionMode::ReadWrite)
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let store = tx
        .store("collections")
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let current = store
        .get(JsValue::from_str("main"))
        .await
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let revision = current
        .map(|v| {
            v.as_string()
                .ok_or_else(|| "无法读取浏览器数据".to_owned())
                .and_then(|s| decode(&s).map(|s| s.revision))
        })
        .transpose()?;
    if revision != expected {
        return Err("另一个标签页已更新数据。请先复制当前草稿，刷新此页后重试。".into());
    }
    store
        .put(&JsValue::from_str(&json), Some(&JsValue::from_str("main")))
        .await
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    if tx.done().await.map_err(|e| format!("浏览器存储：{e:?}"))? != TransactionResult::Committed
    {
        return Err("浏览器没有提交保存，请重试或导出备份".into());
    }
    Ok(())
}

pub(crate) fn download(name: &str, json: &str) -> Result<(), String> {
    let parts = js_sys::Array::new();
    parts.push(&JsValue::from_str(json));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/json;charset=utf-8");
    let blob =
        web_sys::Blob::new_with_str_sequence_and_options(&parts, &options).map_err(js_error)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js_error)?;
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("没有可用的浏览器文档")?;
    let anchor = document
        .create_element("a")
        .map_err(js_error)?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(js_error)?;
    anchor.set_href(&url);
    anchor.set_download(name);
    anchor.click();
    web_sys::Url::revoke_object_url(&url).map_err(js_error)?;
    Ok(())
}

pub(crate) async fn pick_backup() -> Result<Option<String>, String> {
    pick_json(64 * 1024 * 1024).await
}

pub(crate) async fn pick_json(max_bytes: u32) -> Result<Option<String>, String> {
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("没有可用的浏览器文档")?;
    let input = document
        .create_element("input")
        .map_err(js_error)?
        .dyn_into::<web_sys::HtmlInputElement>()
        .map_err(js_error)?;
    input.set_type("file");
    input.set_accept("application/json,.json");
    let (sender, receiver) = futures_channel::oneshot::channel();
    let shared = std::rc::Rc::new(std::cell::RefCell::new(Some(sender)));
    let changed = shared.clone();
    let picked = input.clone();
    let on_change = Closure::<dyn FnMut(web_sys::Event)>::once(move |_| {
        if let Some(sender) = changed.borrow_mut().take() {
            let _ = sender.send(picked.files().and_then(|f| f.get(0)));
        }
    });
    let cancelled = shared.clone();
    let on_cancel = Closure::<dyn FnMut(web_sys::Event)>::once(move |_| {
        if let Some(sender) = cancelled.borrow_mut().take() {
            let _ = sender.send(None);
        }
    });
    input
        .add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref())
        .map_err(js_error)?;
    input
        .add_event_listener_with_callback("cancel", on_cancel.as_ref().unchecked_ref())
        .map_err(js_error)?;
    input.click();
    let file = receiver.await.map_err(|_| "文件选择中断")?;
    input
        .remove_event_listener_with_callback("change", on_change.as_ref().unchecked_ref())
        .map_err(js_error)?;
    input
        .remove_event_listener_with_callback("cancel", on_cancel.as_ref().unchecked_ref())
        .map_err(js_error)?;
    let Some(file) = file else {
        return Ok(None);
    };
    if file.size() > f64::from(max_bytes) {
        return Err("文件超过允许大小".into());
    }
    wasm_bindgen_futures::JsFuture::from(file.text())
        .await
        .map_err(js_error)?
        .as_string()
        .map(Some)
        .ok_or_else(|| "无法读取备份文件".into())
}

pub(crate) async fn persist_storage() -> Result<bool, String> {
    let storage = web_sys::window()
        .ok_or("浏览器窗口不可用")?
        .navigator()
        .storage();
    let result = wasm_bindgen_futures::JsFuture::from(storage.persist().map_err(js_error)?)
        .await
        .map_err(js_error)?;
    Ok(result.as_bool().unwrap_or(false))
}
fn js_error(value: impl Into<JsValue>) -> String {
    let value = value.into();
    value.as_string().unwrap_or_else(|| format!("{value:?}"))
}

async fn dictionary_inner(db: &Rexie) -> Result<Option<lexora_dictionary::Dictionary>, String> {
    let tx = db
        .transaction(&["packages"], TransactionMode::ReadOnly)
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let value = tx
        .store("packages")
        .map_err(|e| format!("浏览器存储：{e:?}"))?
        .get(JsValue::from_str("active"))
        .await
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    tx.done().await.map_err(|e| format!("浏览器存储：{e:?}"))?;
    value
        .map(|v| {
            lexora_dictionary::Dictionary::from_json(&v.as_string().ok_or("词库格式无效")?)
                .map_err(|e| e.to_string())
        })
        .transpose()
}
async fn install_dictionary_inner(db: &Rexie, json: &str) -> Result<usize, String> {
    let dictionary =
        lexora_dictionary::Dictionary::from_json(json).map_err(|e| format!("浏览器存储：{e:?}"))?;
    let tx = db
        .transaction(&["packages"], TransactionMode::ReadWrite)
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    tx.store("packages")
        .map_err(|e| format!("浏览器存储：{e:?}"))?
        .put(&JsValue::from_str(json), Some(&JsValue::from_str("active")))
        .await
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    if tx.done().await.map_err(|e| format!("浏览器存储：{e:?}"))? != TransactionResult::Committed
    {
        return Err("词库未提交，原词库保留".into());
    }
    Ok(dictionary.package().entries.len())
}

async fn recover_inner(backup: &Backup) -> Result<(), String> {
    let backup = Backup::from_json(
        &serde_json::to_string(backup).map_err(|e| format!("浏览器存储：{e:?}"))?,
    )
    .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let db = Rexie::builder("lexora-personal")
        .version(2)
        .add_object_store(ObjectStore::new("collections"))
        .add_object_store(ObjectStore::new("packages"))
        .build()
        .await
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let mut state = State {
        revision: js_sys::Date::now().max(1.0) as u64,
        collection: backup.collection,
        replica: lexora_sync::Replica::default(),
    };
    bootstrap(&mut state)?;
    let backup =
        Backup::new(state.collection, state.revision).map_err(|e| format!("浏览器存储：{e:?}"))?;
    let json = serde_json::to_string(&Envelope {
        revision: state.revision,
        backup,
        replica: state.replica,
    })
    .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let tx = db
        .transaction(&["collections"], TransactionMode::ReadWrite)
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    let store = tx
        .store("collections")
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    if let Some(raw) = store
        .get(JsValue::from_str("main"))
        .await
        .map_err(|e| format!("浏览器存储：{e:?}"))?
    {
        store
            .put(
                &raw,
                Some(&JsValue::from_str(&format!(
                    "quarantine-{}",
                    uuid::Uuid::new_v4()
                ))),
            )
            .await
            .map_err(|e| format!("浏览器存储：{e:?}"))?;
    }
    store
        .put(&JsValue::from_str(&json), Some(&JsValue::from_str("main")))
        .await
        .map_err(|e| format!("浏览器存储：{e:?}"))?;
    if tx.done().await.map_err(|e| format!("浏览器存储：{e:?}"))? != TransactionResult::Committed
    {
        return Err("恢复未提交，原数据保留".into());
    }
    Ok(())
}

// NSH tasks may resume on an animation frame, after IndexedDB has auto-committed.
// Drive the complete transaction on the browser microtask executor instead.
async fn browser_task<T: 'static>(
    future: impl std::future::Future<Output = Result<T, String>> + 'static,
) -> Result<T, String> {
    let (sender, receiver) = futures_channel::oneshot::channel();
    wasm_bindgen_futures::spawn_local(async move {
        let _ = sender.send(future.await);
    });
    receiver
        .await
        .map_err(|_| "浏览器存储任务中断".to_owned())?
}
pub(crate) async fn open() -> Result<(std::rc::Rc<Rexie>, State), String> {
    let legacy = nsh_core::storage::Storage::get_item("lexora.wordbook.v1");
    browser_task(open_inner(legacy)).await
}
pub(crate) async fn commit(
    db: &std::rc::Rc<Rexie>,
    expected: Option<u64>,
    state: &State,
) -> Result<(), String> {
    let db = db.clone();
    let state = state.clone();
    browser_task(async move { commit_inner(&db, expected, &state).await }).await
}
pub(crate) async fn dictionary(
    db: &std::rc::Rc<Rexie>,
) -> Result<Option<lexora_dictionary::Dictionary>, String> {
    let db = db.clone();
    browser_task(async move { dictionary_inner(&db).await }).await
}
pub(crate) async fn install_dictionary(
    db: &std::rc::Rc<Rexie>,
    json: &str,
) -> Result<usize, String> {
    let db = db.clone();
    let json = json.to_owned();
    browser_task(async move { install_dictionary_inner(&db, &json).await }).await
}
pub(crate) async fn recover(backup: &Backup) -> Result<(), String> {
    let backup = backup.clone();
    browser_task(async move { recover_inner(&backup).await }).await
}
