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

/// The toolbar never owns the source application's keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Surface {
    Hidden,
    Toolbar,
    Preview,
    Pinned,
    Editor,
}
impl Surface {
    pub fn toolbar(self) -> bool {
        matches!(self, Self::Toolbar | Self::Preview)
    }
    pub fn detail(self) -> bool {
        matches!(self, Self::Preview | Self::Pinned | Self::Editor)
    }
}

#[derive(Clone)]
pub(crate) struct Lookup {
    pub surface: Signal<Surface>,
    pub hovering: Signal<bool>,
    pub selection_cleared: Signal<bool>,
    pub menu_open: Signal<bool>,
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
    pub toolbar: Rc<RefCell<Option<WindowRef>>>,
    hover_epoch: Rc<std::cell::Cell<u64>>,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub capture: Rc<RefCell<Option<capture::CaptureClient>>>,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    last_change: Rc<std::cell::Cell<std::time::Instant>>,
}

impl Lookup {
    pub fn new() -> Self {
        Self {
            surface: signal(Surface::Hidden),
            hovering: signal(false),
            selection_cleared: signal(false),
            menu_open: signal(false),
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
            toolbar: Rc::new(RefCell::new(None)),
            hover_epoch: Rc::new(std::cell::Cell::new(0)),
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

    pub fn expand(&self) {
        if self.surface.get() == Surface::Toolbar {
            self.surface.set(Surface::Preview);
        }
    }

    pub fn pointer_enter(&self) {
        self.hover_epoch.set(self.hover_epoch.get().wrapping_add(1));
        self.hovering.set(true);
    }

    pub fn pointer_leave(&self) {
        self.hovering.set(false);
        let ticket = self.hover_epoch.get().wrapping_add(1);
        self.hover_epoch.set(ticket);
        let lookup = self.clone();
        set_timeout(std::time::Duration::from_millis(350), move || {
            if lookup.hover_epoch.get() == ticket
                && !lookup.hovering.get()
                && !lookup.menu_open.get()
                && lookup.surface.get() != Surface::Pinned
            {
                if lookup.selection_cleared.get() {
                    lookup.close();
                } else if lookup.surface.get() == Surface::Preview {
                    lookup.surface.set(Surface::Toolbar);
                }
            }
        });
    }

    pub fn toggle_pin(&self) {
        self.surface.set(if self.surface.get() == Surface::Pinned {
            Surface::Preview
        } else {
            Surface::Pinned
        });
    }

    pub fn close(&self) {
        self.invalidate();
        self.surface.set(Surface::Hidden);
        self.hovering.set(false);
        self.menu_open.set(false);
        self.hover_epoch.set(self.hover_epoch.get().wrapping_add(1));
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
        self.lookup.surface.set(Surface::Editor);
        self.lookup.selection_cleared.set(false);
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
            if model.lookup.surface.get() == Surface::Hidden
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
        self.capture_settings.set(false);
        self.page.set(Page::Settings);
        self.show_main_window();
    }

    pub fn open_capture_settings(&self) {
        self.lookup.close();
        self.capture_settings.set(true);
        self.page.set(Page::Settings);
        self.show_main_window();
    }

    /// Automatic selection only offers the toolbar; expanding it is a local action.
    pub fn offer_selection(&self, text: &str, origin: Origin, anchor: Option<(f32, f32)>) {
        if self.lookup.surface.get() == Surface::Pinned {
            return;
        }
        self.lookup.anchor.set(anchor);
        self.show_lookup(text, origin);
        self.lookup.surface.set(Surface::Toolbar);
        self.position_lookup_window();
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
        if self.lookup.surface.get() == Surface::Pinned {
            return;
        }
        let ticket = self.lookup.invalidate();
        if selected.trim().is_empty() {
            self.lookup.selection_cleared.set(true);
            if !self.lookup.hovering.get() && !self.lookup.menu_open.get() {
                self.lookup.close();
            }
        } else {
            let model = self.clone();
            let selected = selected.to_owned();
            set_timeout(std::time::Duration::from_millis(250), move || {
                if model.lookup.epoch.get() == ticket {
                    model.offer_selection(&selected, Origin::Reading, None);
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
        if self.lookup.surface.get() != Surface::Pinned {
            self.lookup.close();
        }
        self.message.set(
            if enabled {
                "已开启系统划词：选中文字后显示工具条，悬停搜索图标查看释义。"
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
        if event.ticket.is_none() && self.lookup.surface.get() == Surface::Pinned {
            return;
        }
        match event.result {
            Ok(Some(text)) => {
                self.message.set(format!(
                    "已读取系统文字 · {} 字符",
                    text.text.chars().count()
                ));
                if event.ticket.is_none() {
                    self.offer_selection(&text.text, text.origin, text.anchor);
                } else {
                    self.lookup.anchor.set(text.anchor);
                    self.show_lookup(&text.text, text.origin);
                }
                self.lookup.result.update(|r| {
                    if let Some(r) = r {
                        r.from_automatic = event.ticket.is_none();
                    }
                });
                self.position_lookup_window();
            }
            Ok(None) => {
                self.lookup.selection_cleared.set(true);
                if !self.lookup.hovering.get()
                    && !self.lookup.menu_open.get()
                    && self.lookup.result.get().is_some_and(|r| r.from_automatic)
                {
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
        // Pinned windows retain their position even when the source selection changes.
        if self.lookup.surface.get() == Surface::Pinned {
            return;
        }
        let anchor = self.lookup.anchor.get().or_else(|| {
            if self.lookup.surface.get() == Surface::Editor {
                return None;
            }
            let main = self.lookup.main.borrow();
            let bounds = main.as_ref()?.state()?.bounds;
            Some((
                bounds.origin.x.0 + bounds.size.width.0 * 0.6,
                bounds.origin.y.0 + bounds.size.height.0 * 0.5,
            ))
        });
        let Some(anchor) = anchor else {
            return;
        };
        let visible = desktop::displays()
            .into_iter()
            .find(|d| {
                let b = d.bounds;
                anchor.0 >= b.origin.x.0
                    && anchor.0 < b.origin.x.0 + b.size.width.0
                    && anchor.1 >= b.origin.y.0
                    && anchor.1 < b.origin.y.0 + b.size.height.0
            })
            .map(|d| {
                let b = d.visible_bounds;
                (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
            })
            .unwrap_or((0.0, 0.0, 1440.0, 900.0));
        let (toolbar, mut detail) = popup_positions(anchor, visible);
        if self.lookup.surface.get() == Surface::Editor {
            detail.1 = detail.1.clamp(
                visible.1 + 8.0,
                (visible.1 + visible.3 - 628.0).max(visible.1 + 8.0),
            );
        }
        for (window, (x, y)) in [
            (&self.lookup.toolbar, toolbar),
            (&self.lookup.popup, detail),
        ] {
            if let Some(window) = window.borrow().as_ref() {
                window.set_bounds(WindowFrame {
                    x: Some(px(x)),
                    y: Some(px(y)),
                    ..Default::default()
                });
            }
        }
    }
}

/// Place the card above the toolbar when possible, otherwise below it; never overlap it.
fn popup_positions(anchor: (f32, f32), display: (f32, f32, f32, f32)) -> ((f32, f32), (f32, f32)) {
    let (left, top, width, height) = display;
    let clamp = |v: f32, min: f32, max: f32| v.clamp(min, max.max(min));
    let tx = clamp(anchor.0, left + 8.0, left + width - 96.0);
    let ty = clamp(anchor.1 + 8.0, top + 8.0, top + height - 54.0);
    let x = clamp(tx, left + 8.0, left + width - 428.0);
    let above = ty - top >= top + height - ty - 46.0;
    let y = if above { ty - 468.0 } else { ty + 54.0 };
    // At middle screen heights, move the toolbar to keep a traversable gap to the card.
    let y = clamp(y, top + 8.0, top + height - 468.0);
    let ty = if above {
        ty.max(y + 468.0)
    } else {
        ty.min(y - 54.0)
    };
    ((tx, ty), (x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn popups_fit_negative_origin_displays_and_do_not_cover_each_other() {
        for anchor in [
            (-1599.0, -199.0),
            (-800.0, 100.0),
            (-800.0, 250.0),
            (-1.0, 699.0),
        ] {
            let (t, d) = popup_positions(anchor, (-1600.0, -200.0, 1600.0, 900.0));
            assert!(t.0 >= -1592.0 && t.0 + 88.0 <= -8.0);
            assert!(d.0 >= -1592.0 && d.0 + 420.0 <= -8.0);
            assert!(t.1 >= -192.0 && t.1 + 46.0 <= 692.0);
            assert!(d.1 >= -192.0 && d.1 + 460.0 <= 692.0);
            assert!(d.1 + 460.0 <= t.1 || t.1 + 46.0 <= d.1);
        }
    }
    #[test]
    fn translation_direction_is_automatic_for_english_and_chinese() {
        assert_eq!(Target::for_text("chip"), Target::Chinese);
        assert_eq!(Target::for_text("芯片"), Target::English);
    }
}
