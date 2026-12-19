//! Native capture lives off the render thread; a one-item mailbox prevents stale backlogs.

use super::{Captured, normalize_text};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

#[cfg(target_os = "linux")]
use super::linux::Reader;
#[cfg(target_os = "macos")]
use super::macos::Reader;
#[cfg(target_os = "windows")]
use super::windows::Reader;

#[derive(Debug)]
pub(crate) enum Sample {
    Text(Captured),
    Clear,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    Ignore,
}

#[derive(Debug)]
pub(crate) struct CaptureEvent {
    pub started: std::time::Instant,
    pub ticket: Option<u64>,
    pub result: Result<Option<Captured>, String>,
}

pub(crate) struct CaptureClient {
    pub automatic: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    request: mpsc::SyncSender<u64>,
    latest: Arc<Mutex<Option<CaptureEvent>>>,
}

impl CaptureClient {
    pub fn start() -> Result<Self, String> {
        let automatic = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(None));
        let (request, receive) = mpsc::sync_channel(1);
        let (enabled, stopped, output) = (automatic.clone(), stop.clone(), latest.clone());
        std::thread::Builder::new()
            .name("lexora-selection".into())
            .spawn(move || {
                let mut reader = None;
                let mut stable = StableSelection::default();
                while !stopped.load(Ordering::Relaxed) {
                    let ticket = match receive.recv_timeout(Duration::from_millis(300)) {
                        Ok(ticket) => Some(ticket),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                    };
                    if stopped.load(Ordering::Relaxed) {
                        break;
                    }
                    if ticket.is_none() && !enabled.load(Ordering::Relaxed) {
                        stable = StableSelection::default();
                        continue;
                    }
                    let started = std::time::Instant::now();
                    let sample = (|| {
                        if reader.is_none() {
                            reader = Some(Reader::new()?);
                        }
                        reader.as_mut().ok_or("取词未就绪")?.read(ticket.is_some())
                    })();
                    let result = match sample {
                        Ok(Sample::Text(mut text)) => match normalize_text(&text.text) {
                            Ok(normalized) => {
                                text.text = normalized;
                                if ticket.is_some() {
                                    stable.remember(&text);
                                    Some(Ok(Some(text)))
                                } else {
                                    stable.observe(Some(text)).map(Ok)
                                }
                            }
                            Err(error) => {
                                if ticket.is_some() {
                                    Some(Err(error))
                                } else {
                                    stable.observe(None).map(Ok)
                                }
                            }
                        },
                        Ok(Sample::Clear) => {
                            if ticket.is_some() {
                                Some(Err(
                                    "未能读取文字。请先选中文字；该应用也可能未开放取词接口。"
                                        .into(),
                                ))
                            } else {
                                stable.observe(None).map(Ok)
                            }
                        }
                        #[cfg(any(target_os = "macos", target_os = "windows"))]
                        Ok(Sample::Ignore) => ticket.map(|_| {
                            Err("请在其他应用中选中文字，或将鼠标移到可读取的单词上。".into())
                        }),
                        Err(error) => {
                            enabled.store(false, Ordering::Relaxed);
                            Some(Err(error))
                        }
                    };
                    if let Some(result) = result
                        && let Ok(mut slot) = output.lock()
                    {
                        *slot = Some(CaptureEvent {
                            started,
                            ticket,
                            result,
                        });
                    }
                }
            })
            .map_err(|_| "无法启动系统取词，请重试。")?;
        Ok(Self {
            automatic,
            stop,
            request,
            latest,
        })
    }

    pub fn capture(&self, ticket: u64) -> Result<(), String> {
        self.request
            .try_send(ticket)
            .map_err(|_| "正在取词，请稍后再试。".into())
    }

    pub fn take(&self) -> Option<CaptureEvent> {
        self.latest.lock().ok()?.take()
    }
}

impl Drop for CaptureClient {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct StableSelection {
    candidate: Option<String>,
    ticks: u8,
    emitted: Option<String>,
}

impl StableSelection {
    fn remember(&mut self, text: &Captured) {
        self.emitted = Some(text.identity.clone());
        self.candidate = self.emitted.clone();
        self.ticks = 2;
    }

    fn observe(&mut self, text: Option<Captured>) -> Option<Option<Captured>> {
        let identity = text.as_ref().map(|t| t.identity.clone());
        if self.candidate != identity {
            self.candidate = identity.clone();
            self.ticks = 1;
        } else {
            self.ticks = self.ticks.saturating_add(1);
        }
        if self.ticks < 2 || self.emitted == identity {
            return None;
        }
        self.emitted = identity;
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::Origin;

    fn selection(id: &str) -> Captured {
        Captured {
            text: "running".into(),
            origin: Origin::Selection,
            anchor: None,
            identity: id.into(),
        }
    }

    #[test]
    fn rapid_selection_changes_settle_and_dismissed_words_do_not_reopen() {
        let mut stable = StableSelection::default();
        assert!(stable.observe(Some(selection("first"))).is_none());
        assert!(stable.observe(Some(selection("second"))).is_none());
        assert!(stable.observe(Some(selection("second"))).unwrap().is_some());
        assert!(stable.observe(Some(selection("second"))).is_none());
        assert!(stable.observe(None).is_none());
        assert_eq!(stable.observe(None), Some(None));
        assert!(stable.observe(Some(selection("second"))).is_none());
        assert!(stable.observe(Some(selection("second"))).unwrap().is_some());
    }
}
