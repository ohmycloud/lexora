//! UI state and explicit user actions shared by all NSH hosts.

use crate::backend::Backend;
use lexora_domain::{Context, Lexeme, SavedWord, SearchHit};
use lexora_learning::{Backup, Rating, ReviewCard};
use nsh_core::{prelude::*, storage::Storage};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Dictionary,
    Wordbook,
    Review,
    Settings,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Draft {
    pub note: String,
    pub sentence: String,
    pub source: String,
}

#[derive(Clone)]
pub(crate) struct Model {
    pub lookup: crate::lookup::Lookup,
    pub backend: Rc<Backend>,
    pub server: Signal<String>,
    pub username: Signal<String>,
    pub password: Signal<String>,
    pub session: Signal<Option<crate::cloud::Session>>,
    pub delete_confirmation: Signal<bool>,
    pub ai: Signal<String>,
    pub provider: Signal<String>,
    pub reading: Signal<String>,
    pub reading_word: Signal<String>,
    pub query: Signal<String>,
    pub hits: Signal<Vec<SearchHit>>,
    pub selected: Signal<Option<Lexeme>>,
    pub sense: Signal<String>,
    pub saved: Signal<Vec<SavedWord>>,
    pub drafts: Signal<BTreeMap<String, Draft>>,
    pub page: Signal<Page>,
    pub capture_settings: Signal<bool>,
    pub message: Signal<String>,
    pub night: Signal<bool>,
    pub mobile_detail: Signal<bool>,
    pub busy: Signal<bool>,
    pub due: Signal<Vec<ReviewCard>>,
    pub review_count: Signal<usize>,
    pub revealed: Signal<bool>,
    pub pending_backup: Signal<Option<Backup>>,
}

impl Model {
    pub fn new(backend: Backend) -> Result<Self, String> {
        let saved = backend.saved()?;
        let hits = backend.search("")?;
        let selected = hits
            .first()
            .map(|hit| backend.entry(&hit.lexeme_id))
            .transpose()?
            .flatten();
        let sense = selected
            .as_ref()
            .and_then(|e| e.senses.first())
            .map(|s| s.id.clone())
            .unwrap_or_default();
        let due = backend.due(now())?;
        let review_count = backend.collection()?.reviews.len();
        Ok(Self {
            lookup: crate::lookup::Lookup::new(),
            backend: Rc::new(backend),
            server: signal(Storage::get_item("lexora.server").unwrap_or_default()),
            username: signal(String::new()),
            password: signal(String::new()),
            session: signal(None),
            delete_confirmation: signal(false),
            ai: signal(String::new()),
            provider: signal(String::new()),
            reading: signal(String::new()),
            reading_word: signal(String::new()),
            query: signal(String::new()),
            hits: signal(hits),
            selected: signal(selected),
            sense: signal(sense),
            saved: signal(saved),
            drafts: signal(BTreeMap::new()),
            page: signal(Page::Dictionary),
            capture_settings: signal(false),
            message: signal(String::new()),
            night: signal(Storage::get_item("lexora.theme").as_deref() == Some("night")),
            mobile_detail: signal(false),
            busy: signal(false),
            due: signal(due),
            review_count: signal(review_count),
            revealed: signal(false),
            pending_backup: signal(None),
        })
    }

    pub fn search(&self, query: &str) {
        self.query.set(query.chars().take(256).collect());
        match self.backend.search(&self.query.get()) {
            Ok(hits) => self.hits.set(hits),
            Err(error) => self.message.set(format!("搜索失败：{error}")),
        }
    }

    pub fn select(&self, id: &str) {
        match self.backend.entry(id).and_then(|entry| {
            let snapshot = self.backend.snapshot(id)?;
            Ok(entry.or(snapshot))
        }) {
            Ok(Some(entry)) => {
                self.sense.set(entry.senses[0].id.clone());
                self.selected.set(Some(entry));
                self.mobile_detail.set(true);
                self.message.set(String::new());
            }
            Ok(None) => self.message.set("未找到这个词条。".into()),
            Err(error) => self.message.set(format!("读取词条失败：{error}")),
        }
    }

    pub fn is_saved(&self, sense: &str) -> bool {
        self.saved.get().iter().any(|w| w.sense_id == sense)
    }

    pub fn draft(&self) -> Draft {
        let sense = self.sense.get();
        if let Some(draft) = self.drafts.get().get(&sense) {
            return draft.clone();
        }
        if let Some(word) = self.saved.get().iter().find(|w| w.sense_id == sense) {
            return Draft {
                note: word.note.clone(),
                sentence: word
                    .context
                    .as_ref()
                    .map(|c| c.sentence.clone())
                    .unwrap_or_default(),
                source: word
                    .context
                    .as_ref()
                    .and_then(|c| c.source.clone())
                    .unwrap_or_default(),
            };
        }
        Draft {
            sentence: self
                .selected
                .get()
                .and_then(|e| e.senses.into_iter().find(|s| s.id == sense))
                .and_then(|s| s.examples.into_iter().next())
                .map(|e| e.en)
                .unwrap_or_default(),
            ..Draft::default()
        }
    }

    pub fn edit(&self, update: impl FnOnce(&mut Draft)) {
        let mut draft = self.draft();
        update(&mut draft);
        self.drafts.update(|drafts| {
            drafts.insert(self.sense.get(), draft);
        });
    }

    pub fn save(&self) {
        if self.busy.get() {
            return;
        }
        self.busy.set(true);
        let model = self.clone();
        spawn(async move {
            model.save_inner().await;
            model.busy.set(false);
        });
    }

    async fn save_inner(&self) {
        let Some(entry) = self.selected.get() else {
            return;
        };
        let sense = self.sense.get();
        if !entry.senses.iter().any(|s| s.id == sense) {
            return;
        }
        let draft = self.draft();
        let now = nsh_core::time::unix_ms().max(0.0) as u64;
        let word = SavedWord {
            lexeme_id: entry.id,
            sense_id: sense.clone(),
            note: draft.note,
            context: (!draft.sentence.trim().is_empty()).then_some(Context {
                sentence: draft.sentence,
                source: (!draft.source.trim().is_empty()).then_some(draft.source),
            }),
            created_at: now,
            updated_at: now,
        };
        match self
            .backend
            .save(&word)
            .await
            .and_then(|()| self.backend.saved())
        {
            Ok(saved) => {
                self.saved.set(saved);
                self.drafts.update(|drafts| {
                    drafts.remove(&sense);
                });
                self.refresh_learning();
                self.message.set("已保存在本地生词本。".into());
            }
            Err(error) => self.message.set(format!("保存失败，草稿仍保留：{error}")),
        }
    }

    pub fn remove(&self) {
        if self.busy.get() {
            return;
        }
        let Some(entry) = self.selected.get() else {
            return;
        };
        self.busy.set(true);
        let model = self.clone();
        let sense = self.sense.get();
        spawn(async move {
            match model
                .backend
                .remove(&entry.id, &sense)
                .await
                .and_then(|()| model.backend.saved())
            {
                Ok(saved) => {
                    model.saved.set(saved);
                    model.refresh_learning();
                    model.message.set("已移出生词本。".into());
                }
                Err(e) => model.message.set(format!("移除失败：{e}")),
            }
            model.busy.set(false);
        });
    }

    pub fn refresh_learning(&self) {
        match self.backend.due(now()) {
            Ok(due) => self.due.set(due),
            Err(e) => self.message.set(e),
        }
        if let Ok(collection) = self.backend.collection() {
            self.review_count.set(collection.reviews.len());
        }
    }

    pub fn rate(&self, rating: Rating) {
        if self.busy.get() || !self.revealed.get() {
            return;
        }
        let Some(card) = self.due.get().first().cloned() else {
            return;
        };
        let event = match lexora_learning::review(
            &card,
            rating,
            now(),
            &uuid::Uuid::new_v4().to_string(),
        ) {
            Ok(event) => event,
            Err(e) => {
                self.message.set(e.to_string());
                return;
            }
        };
        self.busy.set(true);
        let model = self.clone();
        spawn(async move {
            match model.backend.apply_review(&event).await {
                Ok(()) => {
                    model.revealed.set(false);
                    model.refresh_learning();
                    model.message.set("评分已保存，下次复习时间已更新。".into());
                }
                Err(e) => model.message.set(format!("复习保存失败：{e}")),
            }
            model.busy.set(false);
        });
    }

    pub fn export_backup(&self) {
        let model = self.clone();
        spawn(async move {
            let result = async {
                let backup =
                    Backup::new(model.backend.collection()?, now()).map_err(|e| e.to_string())?;
                crate::files::export(
                    "lexora-backup.json",
                    &serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?,
                )
                .await
            }
            .await;
            model.message.set(match result {
                Ok(true) => "备份已导出，包含私人笔记，请妥善保存。".into(),
                Ok(false) => "已取消导出。".into(),
                Err(e) => format!("导出失败：{e}"),
            });
        });
    }

    pub fn choose_backup(&self) {
        let model = self.clone();
        spawn(async move {
            match crate::files::pick_backup().await {
                Ok(Some(json)) => match Backup::from_json(&json) {
                    Ok(backup) => {
                        model.pending_backup.set(Some(backup));
                        model.message.set("备份校验通过，请核对后合并恢复。".into());
                    }
                    Err(e) => model.message.set(format!("备份无效，现有数据未改变：{e}")),
                },
                Ok(None) => {}
                Err(e) => model.message.set(format!("读取失败：{e}")),
            }
        });
    }

    pub fn restore_backup(&self) {
        if self.busy.get() {
            return;
        }
        let Some(backup) = self.pending_backup.get() else {
            return;
        };
        self.busy.set(true);
        let model = self.clone();
        spawn(async move {
            match model
                .backend
                .restore(&backup)
                .await
                .and_then(|()| model.backend.saved())
            {
                Ok(saved) => {
                    model.saved.set(saved);
                    model.refresh_learning();
                    model.pending_backup.set(None);
                    model.message.set("备份已合并，较新的本机笔记保留。".into());
                }
                Err(e) => model.message.set(format!("恢复失败：{e}")),
            }
            model.busy.set(false);
        });
    }

    pub fn toggle_theme(&self) {
        let next = !self.night.get();
        match Storage::set_item("lexora.theme", if next { "night" } else { "paper" }) {
            Ok(()) => self.night.set(next),
            Err(error) => self.message.set(format!("主题保存失败：{error}")),
        }
    }
}

pub(crate) fn now() -> u64 {
    nsh_core::time::unix_ms().max(0.0) as u64
}

#[cfg(not(target_arch = "wasm32"))]
impl Model {
    pub fn choose_dictionary(&self) {
        let message = self.message;
        spawn(async move {
            use nsh_core::file_dialog::{FileFilter, OpenDialog};
            let result = async {
                let Some(paths) = pick_paths(
                    OpenDialog::files().filter(FileFilter::new("Lexora 词库", ["sqlite", "db"])),
                )
                .await?
                else {
                    return Ok::<_, String>(None);
                };
                let Some(path) = paths.first() else {
                    return Ok(None);
                };
                let store =
                    lexora_storage::DictionaryStore::open(path).map_err(|e| e.to_string())?;
                store.verify().map_err(|e| e.to_string())?;
                let Some(dir) = nsh_core::data_dir() else {
                    return Err("临时会话无法安装词库".into());
                };
                let destination = dir.join(format!("dictionary-{}.sqlite", uuid::Uuid::new_v4()));
                // Install an immutable copy: an interrupted copy cannot replace the active package.
                std::fs::copy(path, &destination).map_err(|e| e.to_string())?;
                lexora_storage::DictionaryStore::open(&destination)
                    .and_then(|s| s.verify())
                    .map_err(|e| e.to_string())?;
                Storage::set_item(
                    "lexora.dictionary.path",
                    destination.to_string_lossy().to_string(),
                )
                .map_err(|e| e.to_string())?;
                Ok(Some(format!(
                    "已安装 {} · {} 词。重新打开应用后启用，个人记录保留。",
                    store.source().name,
                    store.len()
                )))
            }
            .await;
            message.set(match result {
                Ok(Some(m)) => m,
                Ok(None) => "已取消安装。".into(),
                Err(e) => format!("词库安装失败：{e}"),
            });
        });
    }
}

impl Model {
    pub fn login(&self, register: bool) {
        if self.busy.get() {
            return;
        }
        let server = match crate::cloud::server_url(&self.server.get()) {
            Ok(s) => s,
            Err(e) => {
                self.message.set(e);
                return;
            }
        };
        let username = self.username.get();
        let password = self.password.get();
        self.password.set(String::new());
        self.busy.set(true);
        let model = self.clone();
        spawn(async move {
            match crate::cloud::authenticate(&server, &username, &password, register).await {
                Ok(session) => {
                    let provider = crate::cloud::request::<serde_json::Value>(
                        &server,
                        "ai/provider",
                        Some(&session.token),
                        None,
                    )
                    .await;
                    model.provider.set(
                        provider
                            .ok()
                            .and_then(|v| {
                                Some(format!(
                                    "{} · {} · {}",
                                    v.get("provider")?.as_str()?,
                                    v.get("model")?.as_str()?,
                                    v.get("host")?.as_str()?
                                ))
                            })
                            .unwrap_or_else(|| "服务器未配置 AI Provider".into()),
                    );
                    model.session.set(Some(session));
                    model.server.set(server.clone());
                    let _ = Storage::set_item("lexora.server", &server);
                    model
                        .message
                        .set("已登录。点击同步才会上传本机学习资料。".into());
                }
                Err(e) => model.message.set(e),
            }
            model.busy.set(false);
        });
    }
    pub fn logout(&self) {
        if self.busy.get() {
            return;
        }
        let Some(session) = self.session.get() else {
            return;
        };
        let server = session.server.clone();
        self.session.set(None);
        self.password.set(String::new());
        let message = self.message;
        spawn(async move {
            message.set(
                match crate::cloud::request::<serde_json::Value>(
                    &server,
                    "auth/logout",
                    Some(&session.token),
                    Some(b"{}".to_vec()),
                )
                .await
                {
                    Ok(_) => "已退出登录，本机学习资料保留。".into(),
                    Err(_) => "已清除本机会话；服务器登出未成功，令牌会自动过期。".into(),
                },
            );
        });
    }
    pub fn sync(&self) {
        if self.busy.get() {
            return;
        }
        let Some(session) = self.session.get() else {
            self.message.set("请先登录".into());
            return;
        };
        self.busy.set(true);
        let model = self.clone();
        spawn(async move {
            let result = async {
                let server = crate::cloud::server_url(&model.server.get())?;
                let expected = model.backend.replica()?;
                let collection = model.backend.collection()?;
                let (next, collection, accepted) =
                    crate::cloud::synchronize(&server, &session, &expected, &collection).await?;
                model
                    .backend
                    .commit_sync(&expected, &next, &collection, &accepted)
                    .await?;
                model.saved.set(model.backend.saved()?);
                model.refresh_learning();
                Ok::<_, String>(format!(
                    "同步已提交：上传 {} 条，游标 {}，本批待上传 {} 条；保留 {} 份冲突笔记。",
                    accepted.len(),
                    next.cursor,
                    next.outbox.len(),
                    collection.conflicts.len()
                ))
            }
            .await;
            model.message.set(
                result.unwrap_or_else(|e| format!("同步未完成，本机数据和待上传记录仍保留：{e}")),
            );
            model.busy.set(false);
        });
    }
    pub fn lookup_reading(&self) {
        let word = self.reading_word.get();
        self.search(&word);
        let Some(hit) = self.hits.get().first().cloned() else {
            return;
        };
        self.select(&hit.lexeme_id);
        let reading = self.reading.get();
        let key = word.to_lowercase();
        let sentence = reading
            .split_inclusive(['.', '!', '?', '。', '！', '？', '\n'])
            .find(|s| s.to_lowercase().contains(&key))
            .unwrap_or(&reading)
            .trim()
            .to_owned();
        self.edit(|draft| {
            draft.sentence = sentence;
            draft.source = "阅读器摘录".into();
        });
        self.page.set(Page::Dictionary);
    }
    pub fn select_meaning(&self, id: &str, sense: &str) {
        match self.backend.meaning(id, sense) {
            Ok(Some(entry)) => {
                self.selected.set(Some(entry));
                self.sense.set(sense.into());
                self.mobile_detail.set(true);
            }
            Ok(None) => self
                .message
                .set("此义项暂无可用词库或快照，请恢复备份。".into()),
            Err(e) => self.message.set(e),
        }
    }
}

impl Model {
    pub fn play(&self, url: String) {
        let message = self.message;
        spawn(async move {
            let mut player = nsh_core::element::audio_player(&url, Default::default());
            player.play();
            while let Some(event) = player.next().await {
                match event {
                    nsh_core::audio::AudioEvent::Ended => {
                        message.set("发音播放完毕。".into());
                        break;
                    }
                    nsh_core::audio::AudioEvent::Failed { message: error, .. } => {
                        message.set(format!("发音暂时无法播放：{error}"));
                        break;
                    }
                    _ => {}
                }
            }
        });
    }
}

impl Model {
    pub fn explain(&self) {
        if self.busy.get() {
            return;
        }
        let Some(session) = self.session.get() else {
            self.message
                .set("请在设置中登录已配置 AI 的服务器。".into());
            return;
        };
        let Some(entry) = self.selected.get() else {
            return;
        };
        let Some(sense) = entry.senses.iter().find(|s| s.id == self.sense.get()) else {
            return;
        };
        let draft = self.draft();
        if draft.sentence.trim().is_empty() {
            self.message.set("请先填写要发送的语境。".into());
            return;
        }
        let body = serde_json::json!({"word":entry.headword,"definition":format!("{} {}",lexora_dictionary::definition_for_display(&sense.definition_zh),lexora_dictionary::definition_for_display(&sense.definition_en)),"context":draft.sentence});
        self.busy.set(true);
        let model = self.clone();
        model.ai.set(String::new());
        spawn(async move {
            let result = async {
                let value: serde_json::Value = crate::cloud::request(
                    &session.server,
                    "ai/explain",
                    Some(&session.token),
                    Some(serde_json::to_vec(&body).map_err(|e| e.to_string())?),
                )
                .await?;
                if value["generated"] != true {
                    return Err("AI 响应缺少生成标识".into());
                }
                Ok::<_, String>(format!(
                    "AI 生成 · {} · {}\n{}",
                    value["provider"].as_str().unwrap_or(""),
                    value["model"].as_str().unwrap_or(""),
                    value["text"].as_str().ok_or("AI 响应无效")?
                ))
            }
            .await;
            match result {
                Ok(text) => model.ai.set(text),
                Err(e) => model
                    .message
                    .set(format!("AI 服务不可用，词典与笔记仍可继续使用：{e}")),
            }
            model.busy.set(false);
        });
    }
}

impl Model {
    pub fn delete_account(&self) {
        if self.busy.get() || !self.delete_confirmation.get() {
            return;
        }
        let Some(session) = self.session.get() else {
            return;
        };
        let password = self.password.get();
        self.password.set(String::new());
        if password.is_empty() {
            self.message.set("请重新输入密码以确认删除".into());
            return;
        }
        self.busy.set(true);
        let model = self.clone();
        spawn(async move {
            let result = async {
                let body = serde_json::to_vec(
                    &serde_json::json!({"username":session.account.username,"password":password}),
                )
                .map_err(|e| e.to_string())?;
                crate::cloud::request::<serde_json::Value>(
                    &session.server,
                    "account/delete",
                    Some(&session.token),
                    Some(body),
                )
                .await
            }
            .await;
            match result {
                Ok(_) => {
                    model.session.set(None);
                    model.delete_confirmation.set(false);
                    model
                        .message
                        .set("云端账号、令牌与同步资料已删除。本地资料保留。".into());
                }
                Err(e) => model.message.set(format!("删除未完成：{e}")),
            }
            model.busy.set(false);
        });
    }
}

impl Model {
    pub fn lookup_clipboard(&self) {
        let ticket = self.lookup.invalidate();
        let model = self.clone();
        spawn(async move {
            let value = nsh_core::element::clipboard_text().await;
            if model.lookup.epoch.get() != ticket {
                return;
            }
            model.lookup.anchor.set(None);
            model.show_lookup(&value, crate::capture::Origin::Clipboard);
        });
    }
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub fn enable_shortcut(&self) {
        let model = self.clone();
        let state = self.clone();
        let answer =
            nsh_core::element::desktop::register_global_shortcut("ctrl+alt+d", move || {
                model.capture_shortcut()
            });
        spawn(async move {
            let enabled = answer.await;
            state.lookup.shortcut.set(enabled);
            state.message.set(
                if enabled {
                    "已启用 Ctrl+Alt+D：读取当前选区；没有选区时尝试鼠标下的单词。"
                } else {
                    "系统未允许快捷键，或已被其他应用占用；可使用按钮查词。"
                }
                .into(),
            );
        });
    }
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub fn disable_shortcut(&self) {
        nsh_core::element::desktop::unregister_global_shortcut("ctrl+alt+d");
        self.lookup.shortcut.set(false);
        self.lookup.close();
        self.message.set("已停用取词快捷键。".into());
    }
}
