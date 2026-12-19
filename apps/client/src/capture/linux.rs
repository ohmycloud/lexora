//! X11 PRIMARY is the user's selection, independent of the ordinary clipboard.

use super::{Captured, Origin, worker::Sample};
use arboard::{Clipboard, GetExtLinux, LinuxClipboardKind};

pub(super) struct Reader {
    clipboard: Clipboard,
}

impl Reader {
    pub fn new() -> Result<Self, String> {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return Err(
                "当前 Wayland 会话不支持跨应用取词；请使用阅读器划词或显式剪贴板取词。".into(),
            );
        }
        Clipboard::new()
            .map(|clipboard| Self { clipboard })
            .map_err(|_| "无法读取 X11 选区；可使用显式剪贴板取词。".into())
    }

    pub fn read(&mut self, _manual: bool) -> Result<Sample, String> {
        match self
            .clipboard
            .get()
            .clipboard(LinuxClipboardKind::Primary)
            .text()
        {
            Ok(text) if !text.trim().is_empty() => Ok(Sample::Text(Captured {
                identity: text.clone(),
                text,
                origin: Origin::Selection,
                anchor: None,
            })),
            _ => Ok(Sample::Clear),
        }
    }
}
