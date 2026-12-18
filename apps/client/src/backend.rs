//! Platform adapters; search semantics live in the shared dictionary crate.

use lexora_dictionary::Dictionary;
use lexora_domain::{Lexeme, SavedWord, SearchHit};
use lexora_learning::{Backup, Collection, ReviewCard, ReviewEvent};
#[cfg(not(target_arch = "wasm32"))]
use lexora_storage::{DictionaryStore, Wordbook};
#[cfg(not(target_arch = "wasm32"))]
use nsh_core::storage::Storage;
#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;

#[derive(Debug)]
pub(crate) struct Backend {
    pub dictionary: Dictionary,
    #[cfg(not(target_arch = "wasm32"))]
    installed: Option<DictionaryStore>,
    #[cfg(not(target_arch = "wasm32"))]
    book: Wordbook,
    #[cfg(target_arch = "wasm32")]
    personal: RefCell<crate::web_storage::State>,
    #[cfg(target_arch = "wasm32")]
    database: std::rc::Rc<rexie::Rexie>,
}

impl Backend {
    pub async fn open() -> Result<Self, String> {
        let dictionary = Dictionary::bundled().map_err(|e| e.to_string())?;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (installed, book) = if let Some(dir) = nsh_core::data_dir() {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let path = std::env::var_os("LEXORA_DICTIONARY")
                    .map(std::path::PathBuf::from)
                    .or_else(|| {
                        Storage::get_item("lexora.dictionary.path").map(std::path::PathBuf::from)
                    })
                    .unwrap_or_else(|| dir.join("dictionary-bundled-20261201-multi.sqlite"));
                if !path.exists() {
                    if std::env::var_os("LEXORA_DICTIONARY").is_some()
                        || Storage::get_item("lexora.dictionary.path").is_some()
                    {
                        return Err(format!("找不到选定词库：{}", path.display()));
                    }
                    DictionaryStore::install(&path, &dictionary).map_err(|e| e.to_string())?;
                }
                (
                    Some(DictionaryStore::open(&path).map_err(|e| e.to_string())?),
                    Wordbook::open(
                        &Storage::get_item("lexora.personal.path")
                            .map(std::path::PathBuf::from)
                            .unwrap_or_else(|| dir.join("personal.sqlite")),
                    )
                    .map_err(|e| e.to_string())?,
                )
            } else {
                (
                    None,
                    Wordbook::open(std::path::Path::new(":memory:")).map_err(|e| e.to_string())?,
                )
            };
            Ok(Self {
                dictionary,
                installed,
                book,
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            let (database, personal) = crate::web_storage::open().await?;
            let dictionary = crate::web_storage::dictionary(&database)
                .await?
                .unwrap_or(dictionary);
            Ok(Self {
                dictionary,
                database,
                personal: RefCell::new(personal),
            })
        }
    }

    pub fn status(&self) -> &'static str {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.installed.is_some() {
                "离线可用 · 本机存储"
            } else {
                "临时会话 · 关闭后不保留"
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            "本地查词 · IndexedDB 保存"
        }
    }

    pub fn search(&self, query: &str) -> Result<Vec<SearchHit>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = &self.installed {
            return store.search(query, 30).map_err(|e| e.to_string());
        }
        Ok(self.dictionary.search(query, 30))
    }

    pub fn source(&self) -> lexora_domain::DictionarySource {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = &self.installed {
            return store.source().clone();
        }
        self.dictionary.package().source.clone()
    }

    pub fn count(&self) -> usize {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = &self.installed {
            return store.len();
        }
        self.dictionary.package().entries.len()
    }

    pub fn entry(&self, id: &str) -> Result<Option<Lexeme>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = &self.installed
            && let Some(entry) = store.entry(id).map_err(|e| e.to_string())?
        {
            return Ok(Some(entry));
        }
        let entry = self.dictionary.entry(id).cloned();
        if entry.is_none() && id.starts_with("demo:") {
            return Ok(Dictionary::demo()
                .map_err(|e| e.to_string())?
                .entry(id)
                .cloned());
        }
        Ok(entry)
    }

    pub fn saved(&self) -> Result<Vec<SavedWord>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book.list().map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            Ok(self.personal.borrow().collection.words.clone())
        }
    }

    pub fn collection(&self) -> Result<Collection, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book.collection().map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            Ok(self.personal.borrow().collection.clone())
        }
    }

    pub fn snapshot(&self, id: &str) -> Result<Option<Lexeme>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book.snapshot(id).map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            Ok(self.personal.borrow().collection.snapshots.get(id).cloned())
        }
    }

    pub fn due(&self, now: u64) -> Result<Vec<ReviewCard>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book.due(now, 200).map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut due = self
                .personal
                .borrow()
                .collection
                .cards
                .iter()
                .filter(|c| c.due_at <= now)
                .cloned()
                .collect::<Vec<_>>();
            due.sort_by_key(|c| c.due_at);
            due.truncate(200);
            Ok(due)
        }
    }

    pub async fn save(&self, word: &SavedWord) -> Result<(), String> {
        let snapshot = self.meaning(&word.lexeme_id, &word.sense_id)?;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book
                .save_attributed(
                    word,
                    snapshot.as_ref(),
                    snapshot.as_ref().map(|e| self.entry_source(e)).as_ref(),
                )
                .map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut personal = self.personal.borrow().clone();
            personal.collection.save(word.clone(), snapshot.clone());
            let source = snapshot
                .as_ref()
                .map(|entry| self.entry_source(entry))
                .unwrap_or_else(|| self.source());
            personal
                .collection
                .sources
                .insert(source.id.clone(), source.clone());
            personal
                .replica
                .enqueue(lexora_sync::Change::Save {
                    word: word.clone(),
                    snapshot: snapshot.map(Box::new),
                    source: Some(Box::new(source)),
                })
                .map_err(|e| e.to_string())?;
            self.commit_web(&mut personal).await?;
            *self.personal.borrow_mut() = personal;
            Ok(())
        }
    }

    pub async fn remove(&self, lexeme: &str, sense: &str) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book.remove(lexeme, sense).map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut personal = self.personal.borrow().clone();
            personal.collection.remove(lexeme, sense);
            personal
                .replica
                .enqueue(lexora_sync::Change::Remove {
                    lexeme_id: lexeme.into(),
                    sense_id: sense.into(),
                })
                .map_err(|e| e.to_string())?;
            self.commit_web(&mut personal).await?;
            *self.personal.borrow_mut() = personal;
            Ok(())
        }
    }

    pub async fn apply_review(&self, event: &ReviewEvent) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book.apply_review(event).map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut personal = self.personal.borrow().clone();
            personal
                .collection
                .apply_review(event.clone())
                .map_err(|e| e.to_string())?;
            personal
                .replica
                .enqueue(lexora_sync::Change::Review {
                    event: Box::new(event.clone()),
                })
                .map_err(|e| e.to_string())?;
            self.commit_web(&mut personal).await?;
            *self.personal.borrow_mut() = personal;
            Ok(())
        }
    }

    pub async fn restore(&self, backup: &Backup) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book.restore(backup).map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut personal = self.personal.borrow().clone();
            // Merge retains existing newer notes. Immutable review IDs are checked before committing.
            lexora_learning::merge(&mut personal.collection, &backup.collection)
                .map_err(|e| e.to_string())?;
            for word in &personal.collection.words {
                personal
                    .replica
                    .enqueue(lexora_sync::Change::Save {
                        word: word.clone(),
                        snapshot: personal
                            .collection
                            .snapshots
                            .get(&word.lexeme_id)
                            .cloned()
                            .map(Box::new),
                        source: personal
                            .collection
                            .snapshots
                            .get(&word.lexeme_id)
                            .and_then(|e| personal.collection.sources.get(&e.source_id))
                            .cloned()
                            .map(Box::new),
                    })
                    .map_err(|e| e.to_string())?;
            }
            for event in &personal.collection.reviews {
                personal
                    .replica
                    .enqueue(lexora_sync::Change::Review {
                        event: Box::new(event.clone()),
                    })
                    .map_err(|e| e.to_string())?;
            }
            self.commit_web(&mut personal).await?;
            *self.personal.borrow_mut() = personal;
            Ok(())
        }
    }
}

impl Backend {
    #[cfg(target_arch = "wasm32")]
    async fn commit_web(&self, state: &mut crate::web_storage::State) -> Result<(), String> {
        let expected = state.revision;
        state.revision = expected.checked_add(1).ok_or("数据修订号已耗尽")?;
        crate::web_storage::commit(&self.database, Some(expected), state).await
    }
    pub fn replica(&self) -> Result<lexora_sync::Replica, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book.replica().map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            Ok(self.personal.borrow().replica.clone())
        }
    }
    pub async fn commit_sync(
        &self,
        expected: &lexora_sync::Replica,
        replica: &lexora_sync::Replica,
        collection: &Collection,
        accepted: &[String],
    ) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.book
                .commit_sync(expected, replica, collection, accepted)
                .map_err(|e| e.to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut state = self.personal.borrow().clone();
            if state.replica != *expected {
                return Err("同步期间本地数据发生变化，请重试".into());
            }
            state.replica = replica.clone();
            state.collection = collection.clone();
            self.commit_web(&mut state).await?;
            *self.personal.borrow_mut() = state;
            let _ = accepted;
            Ok(())
        }
    }
    pub fn meaning(&self, id: &str, sense: &str) -> Result<Option<Lexeme>, String> {
        Ok(self
            .entry(id)?
            .filter(|e| e.senses.iter().any(|s| s.id == sense))
            .or(self.snapshot(id)?))
    }
}

#[cfg(target_arch = "wasm32")]
impl Backend {
    pub async fn install_dictionary(&self, json: &str) -> Result<usize, String> {
        crate::web_storage::install_dictionary(&self.database, json).await
    }
}

pub(crate) async fn recover(backup: &Backup) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dir = nsh_core::data_dir().ok_or("临时会话无法恢复持久数据")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!(
            "personal-recovered-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        let book = Wordbook::open(&path).map_err(|e| e.to_string())?;
        book.restore(backup).map_err(|e| e.to_string())?;
        book.collection().map_err(|e| e.to_string())?;
        drop(book);
        Storage::set_item("lexora.personal.path", path.to_string_lossy().to_string())
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::web_storage::recover(backup).await
    }
}

impl Backend {
    pub fn additional_sources(&self) -> Vec<lexora_domain::DictionarySource> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = &self.installed {
            return store.additional_sources().to_vec();
        }
        self.dictionary.package().additional_sources.clone()
    }

    pub fn entry_source(&self, entry: &Lexeme) -> lexora_domain::DictionarySource {
        if entry.source_id == "lexora-demo" {
            return Dictionary::demo()
                .expect("original fixture remains valid")
                .package()
                .source
                .clone();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = &self.installed
            && let Some(source) = store.source_for(&entry.source_id)
        {
            return source.clone();
        }
        if let Some(source) = self.dictionary.source_for(&entry.source_id) {
            return source.clone();
        }
        if entry.source_id == self.source().id {
            return self.source();
        }
        self.collection()
            .ok()
            .and_then(|c| c.sources.get(&entry.source_id).cloned())
            .unwrap_or_else(|| self.source())
    }
}
