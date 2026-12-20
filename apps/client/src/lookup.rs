//! Selection lookup state, optional explicit translation and stale-response suppression.

use crate::{
    capture::{self, Origin},
    model::{Model, Page},
};
use lexora_domain::{Lexeme, MatchKind};
use nsh_core::{
    element::desktop::{self, WindowRef},
    prelude::*,
};
use serde::Deserialize;
use std::{cell::RefCell, rc::Rc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Chinese,
    English,
}
impl Target {
    pub fn code(self) -> &'static str {
        match self {
            Self::Chinese => "zh-CN",
            Self::English => "en",
        }
    }
    pub fn for_text(text: &str) -> Self {
        if text.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c)) {
            Self::English
        } else {
            Self::Chinese
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Translated {
    pub generated: bool,
    pub provider: String,
    pub model: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Translation {
    Idle,
    Loading,
    Ready(Translated),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResultView {
    pub text: String,
    pub origin: Origin,
    pub entries: Vec<Lexeme>,
    pub local_error: Option<String>,
    pub target: Target,
    pub translation: Translation,
    pub from_automatic: bool,
}

#[derive(Clone)]
pub(crate) struct Lookup {
    pub open: Signal<bool>,
    pub query: Signal<String>,
    pub result: Signal<Option<ResultView>>,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub automatic: Signal<bool>,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub shortcut: Signal<bool>,
    pub epoch: Signal<u64>,
    pub anchor: Signal<Option<(f32, f32)>>,
    pub selected_reading: Signal<String>,
    pub main: Rc<RefCell<Option<WindowRef>>>,
    pub popup: Rc<RefCell<Option<WindowRef>>>,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub capture: Rc<RefCell<Option<capture::CaptureClient>>>,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    last_change: Rc<std::cell::Cell<std::time::Instant>>,
}

impl Lookup {
    pub fn new() -> Self {
        Self {
            open: signal(false),
            query: signal(String::new()),
            result: signal(None),
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            automatic: signal(false),
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            shortcut: signal(false),
            epoch: signal(0),
            anchor: signal(None),
            selected_reading: signal(String::new()),
            main: Rc::new(RefCell::new(None)),
            popup: Rc::new(RefCell::new(None)),
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            capture: Rc::new(RefCell::new(None)),
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            last_change: Rc::new(std::cell::Cell::new(std::time::Instant::now())),
        }
    }

    pub fn invalidate(&self) -> u64 {
        let next = self.epoch.get().wrapping_add(1);
        self.epoch.set(next);
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        self.last_change.set(std::time::Instant::now());
        next
    }

    pub fn close(&self) {
        self.invalidate();
        self.open.set(false);
    }
}

pub(crate) fn mount(model: &Model) {
    *model.lookup.main.borrow_mut() = Some(desktop::current_window());
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        let poll = model.clone();
        set_interval(std::time::Duration::from_millis(120), move || {
            poll.poll_capture()
        });
        let worker = model.lookup.capture.clone();
        cleanup(move || {
            worker.borrow_mut().take();
        });
    }
}

impl Model {
    pub fn open_lookup(&self) {
        self.message
            .set("取词窗口已打开，可输入文字或读取选区。".into());
        self.lookup.anchor.set(None);
        let text = self.lookup.query.get();
        self.show_lookup(&text, Origin::Manual);
        if text.trim().is_empty() {
            self.lookup.result.update(|result| {
                if let Some(result) = result {
                    result.local_error =
                        Some("输入单词、短语或句子，也可在阅读区划选文字。".into());
                }
            });
        }
    }

    pub fn show_lookup(&self, raw: &str, origin: Origin) {
        self.lookup.invalidate();
        self.lookup.open.set(true);
        self.lookup
            .query
            .set(raw.chars().take(capture::MAX_CHARS + 1).collect());
        let text = match capture::normalize_text(raw) {
            Ok(text) => text,
            Err(error) => {
                self.lookup.result.set(Some(ResultView {
                    text: String::new(),
                    origin,
                    entries: Vec::new(),
                    local_error: Some(error),
                    target: Target::Chinese,
                    translation: Translation::Idle,
                    from_automatic: false,
                }));
                return;
            }
        };
        self.lookup.query.set(text.clone());
        let query = capture::dictionary_query(&text);
        let local = if query.chars().count() <= 256 {
            self.backend.search(query)
        } else {
            Ok(Vec::new())
        };
        let (entries, local_error) = match local {
            Ok(hits) => {
                let entries = hits
                    .into_iter()
                    .filter(|hit| {
                        matches!(
                            hit.kind,
                            MatchKind::Exact | MatchKind::Inflection | MatchKind::Translation
                        )
                    })
                    .take(3)
                    .filter_map(|hit| self.backend.entry(&hit.lexeme_id).transpose())
                    .collect::<Result<Vec<_>, _>>();
                match entries {
                    Ok(entries) => (entries, None),
                    Err(e) => (Vec::new(), Some(e)),
                }
            }
            Err(error) => (Vec::new(), Some(error)),
        };
        self.lookup.result.set(Some(ResultView {
            target: Target::for_text(&text),
            text,
            origin,
            entries,
            local_error,
            translation: Translation::Idle,
            from_automatic: false,
        }));
    }

    pub fn change_translation_target(&self, target: Target) {
        if self.lookup.result.get().is_none() {
            self.show_lookup(&self.lookup.query.get(), Origin::Manual);
        }
        self.lookup.invalidate();
        self.lookup.result.update(|result| {
            if let Some(result) = result {
                result.target = target;
                result.translation = Translation::Idle;
            }
        });
    }

    pub fn translate_selection(&self) {
        let raw = self.lookup.query.get();
        if self
            .lookup
            .result
            .get()
            .as_ref()
            .is_none_or(|r| r.text != raw)
        {
            self.show_lookup(&raw, Origin::Manual);
        }
        let Some(result) = self.lookup.result.get().filter(|r| !r.text.is_empty()) else {
            return;
        };
        let Some(session) = self.session.get() else {
            self.lookup.result.update(|r| {
                if let Some(r) = r {
                    r.translation = Translation::Failed(
                        "整句翻译需要登录已配置翻译服务的服务器。可在设置中登录后重试。".into(),
                    );
                }
            });
            return;
        };
        if result.translation == Translation::Loading {
            return;
        }
        let ticket = self.lookup.invalidate();
        self.lookup.result.update(|r| {
            if let Some(r) = r {
                r.translation = Translation::Loading;
            }
        });
        let model = self.clone();
        spawn(async move {
            let response = async {
                let body = serde_json::to_vec(
                    &serde_json::json!({"text":result.text,"target_language":result.target.code()}),
                )
                .map_err(|e| e.to_string())?;
                let translated: Translated = crate::cloud::request(
                    &session.server,
                    "ai/translate",
                    Some(&session.token),
                    Some(body),
                )
                .await?;
                if !translated.generated
                    || translated.text.trim().is_empty()
                    || translated.text.len() > 32768
                {
                    return Err("翻译服务返回了无效结果，请重试。".to_owned());
                }
                Ok(translated)
            }
            .await;
            if !model.lookup.open.get()
                || model.lookup.epoch.get() != ticket
                || model.session.get().as_ref() != Some(&session)
            {
                return;
            }
            model.lookup.result.update(|r| {
                if let Some(r) = r {
                    r.translation = match response {
                        Ok(value) => Translation::Ready(value),
                        Err(error) => Translation::Failed(error),
                    };
                }
            });
        });
    }

    pub fn use_lookup_entry(&self, id: &str) {
        let captured = self.lookup.result.get();
        self.search(capture::dictionary_query(&self.lookup.query.get()));
        self.select(id);
        if let Some(captured) = captured {
            self.edit(|draft| {
                draft.sentence = captured.text;
                draft.source = captured.origin.label().into();
            });
        }
        self.page.set(Page::Dictionary);
        self.lookup.close();
        self.show_main_window();
    }

    pub fn lookup_settings(&self) {
        self.lookup.close();
        self.page.set(Page::Settings);
        self.show_main_window();
    }

    fn show_main_window(&self) {
        if let Some(window) = self.lookup.main.borrow().as_ref() {
            window.restore();
            window.show();
            window.focus();
        }
    }

    pub fn reading_selection(&self, start: u32, end: u32) {
        let reading = self.reading.get();
        let selected = capture::utf16_slice(&reading, start, end).unwrap_or_default();
        self.lookup.selected_reading.set(selected.to_owned());
        let ticket = self.lookup.invalidate();
        if !selected.trim().is_empty() {
            let model = self.clone();
            let selected = selected.to_owned();
            set_timeout(std::time::Duration::from_millis(250), move || {
                if model.lookup.epoch.get() == ticket {
                    model.lookup.anchor.set(None);
                    model.show_lookup(&selected, Origin::Reading);
                }
            });
        }
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    fn ensure_capture(&self) -> Result<(), String> {
        if !capture::permission_ready() {
            return Err("请先在系统设置中授予词间系统取词权限，然后重新启用取词。更新后开关已开却仍提示时，请关闭再开启该授权，并重启应用。".into());
        }
        let mut worker = self.lookup.capture.borrow_mut();
        if worker.is_none() {
            *worker = Some(capture::CaptureClient::start()?);
        }
        Ok(())
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub fn capture_shortcut(&self) {
        let ticket = self.lookup.invalidate();
        let result = self.ensure_capture().and_then(|()| {
            self.lookup
                .capture
                .borrow()
                .as_ref()
                .ok_or_else(|| "取词未就绪".to_owned())?
                .capture(ticket)
        });
        if let Err(error) = result {
            self.show_lookup("", Origin::Selection);
            self.lookup.result.update(|r| {
                if let Some(r) = r {
                    r.local_error = Some(error);
                }
            });
        }
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub fn toggle_automatic_capture(&self) {
        if !self.lookup.automatic.get()
            && let Err(error) = self.ensure_capture()
        {
            self.message.set(error);
            return;
        }
        let enabled = !self.lookup.automatic.get();
        self.lookup.automatic.set(enabled);
        if let Some(worker) = self.lookup.capture.borrow().as_ref() {
            worker
                .automatic
                .store(enabled, std::sync::atomic::Ordering::Relaxed);
        }
        self.lookup.close();
        self.message.set(
            if enabled {
                "已开启系统划词：选中文字后显示本地释义。联网翻译仍需点击。"
            } else {
                "已关闭系统划词。"
            }
            .into(),
        );
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub fn poll_capture(&self) {
        let event = self
            .lookup
            .capture
            .borrow()
            .as_ref()
            .and_then(|worker| worker.take());
        let Some(event) = event else {
            return;
        };
        if event.started < self.lookup.last_change.get()
            || event
                .ticket
                .is_some_and(|ticket| ticket != self.lookup.epoch.get())
        {
            return;
        }
        if event.ticket.is_none() && !self.lookup.automatic.get() {
            return;
        }
        match event.result {
            Ok(Some(text)) => {
                self.message.set(format!(
                    "已读取系统文字 · {} 字符",
                    text.text.chars().count()
                ));
                self.lookup.anchor.set(text.anchor);
                self.show_lookup(&text.text, text.origin);
                self.lookup.result.update(|r| {
                    if let Some(r) = r {
                        r.from_automatic = event.ticket.is_none();
                    }
                });
                self.position_lookup_window();
            }
            Ok(None) => {
                if self.lookup.result.get().is_some_and(|r| r.from_automatic) {
                    self.lookup.close();
                }
            }
            Err(error) => {
                self.lookup.automatic.set(false);
                self.message.set(error.clone());
                if event.ticket.is_some() {
                    self.show_lookup("", Origin::Selection);
                    self.lookup.result.update(|r| {
                        if let Some(r) = r {
                            r.local_error = Some(error);
                        }
                    });
                }
            }
        }
    }

    pub fn position_lookup_window(&self) {
        use nsh_core::desktop::WindowFrame;
        let Some((mut x, mut y)) = self.lookup.anchor.get() else {
            return;
        };
        x += 12.0;
        y += 14.0;
        if let Some(display) = desktop::displays().into_iter().find(|d| {
            let b = d.bounds;
            x >= b.origin.x.0
                && x < b.origin.x.0 + b.size.width.0
                && y >= b.origin.y.0
                && y < b.origin.y.0 + b.size.height.0
        }) {
            let b = display.visible_bounds;
            x = x.clamp(
                b.origin.x.0 + 8.0,
                (b.origin.x.0 + b.size.width.0 - 428.0).max(b.origin.x.0 + 8.0),
            );
            y = y.clamp(
                b.origin.y.0 + 8.0,
                (b.origin.y.0 + b.size.height.0 - 628.0).max(b.origin.y.0 + 8.0),
            );
        }
        if let Some(window) = self.lookup.popup.borrow().as_ref() {
            window.set_bounds(WindowFrame {
                x: Some(px(x)),
                y: Some(px(y)),
                ..Default::default()
            });
        }
    }
}
