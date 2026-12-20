//! Bounded, read-only text capture. Nothing here writes the clipboard or sends text online.

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
mod worker;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
pub(crate) use worker::CaptureClient;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(test, target_os = "macos"))]
mod selection;
#[cfg(target_os = "windows")]
mod windows;

pub(crate) const MAX_CHARS: usize = 2_000;
pub(crate) const MAX_BYTES: usize = 8_192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    Reading,
    Clipboard,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    Selection,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    Hover,
    Manual,
}

impl Origin {
    pub fn label(self) -> &'static str {
        match self {
            Self::Reading => "阅读器划词",
            Self::Clipboard => "剪贴板取词",
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            Self::Selection => "系统划词",
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            Self::Hover => "鼠标取词",
            Self::Manual => "手动输入",
        }
    }
}

#[cfg(any(test, target_os = "macos", target_os = "windows", target_os = "linux"))]
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Captured {
    pub text: String,
    pub origin: Origin,
    pub anchor: Option<(f32, f32)>,
    pub identity: String,
}

pub(crate) fn normalize_text(raw: &str) -> Result<String, String> {
    if raw.len() > MAX_BYTES || raw.chars().count() > MAX_CHARS {
        return Err(format!("一次最多翻译 {MAX_CHARS} 个字符，请缩小选区。"));
    }
    if raw.chars().any(|c| c.is_control() && !c.is_whitespace()) {
        return Err("选区包含无法处理的控制字符，请重新选择文字。".into());
    }
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err("没有选中文字。请先划选文字，或将鼠标移到单词上再按快捷键。".into());
    }
    Ok(text)
}

pub(crate) fn dictionary_query(text: &str) -> &str {
    text.trim_matches([
        '“', '”', '"', '「', '」', '(', ')', '（', '）', ',', '，', ';', '；', ':', '：', '!',
        '！', '?', '？', '。',
    ])
    .trim_end_matches('.')
}

/// NSH and accessibility text offsets are UTF-16, not Rust byte offsets.
pub(crate) fn utf16_slice(text: &str, start: u32, end: u32) -> Option<&str> {
    if start >= end {
        return None;
    }
    let mut units = 0;
    let mut begin = None;
    for (byte, c) in text.char_indices() {
        if units == start {
            begin = Some(byte);
        }
        if units == end {
            return Some(&text[begin?..byte]);
        }
        units += c.len_utf16() as u32;
    }
    (units == end).then_some(begin?).map(|begin| &text[begin..])
}

#[cfg(target_os = "macos")]
pub(crate) fn permission_ready() -> bool {
    axuielement::is_process_trusted()
}
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn permission_ready() -> bool {
    true
}

#[cfg(target_os = "macos")]
pub(crate) fn request_permission() -> bool {
    axuielement::is_process_trusted_with_prompt()
}

#[cfg(any(test, target_os = "macos"))]
pub(crate) fn word_at_utf16(text: &str, offset: usize) -> Option<&str> {
    let mut units = 0;
    let mut index = text.len();
    for (byte, c) in text.char_indices() {
        if offset < units + c.len_utf16() {
            index = byte;
            break;
        }
        units += c.len_utf16();
    }
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-' | '+');
    if !text[index..].chars().next().is_some_and(is_word) {
        return None;
    }
    let start = text[..index]
        .char_indices()
        .rev()
        .find(|(_, c)| !is_word(*c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    let end = text[index..]
        .char_indices()
        .find(|(_, c)| !is_word(*c))
        .map_or(text.len(), |(i, _)| index + i);
    Some(&text[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_preserve_case_and_punctuation_but_bound_provider_input() {
        assert_eq!(
            normalize_text("  Run\n this\tprogram.  ").unwrap(),
            "Run this program."
        );
        assert!(normalize_text(" \n ").is_err());
        assert!(normalize_text("abc\0def").is_err());
        assert!(normalize_text(&"鸟".repeat(MAX_CHARS + 1)).is_err());
        assert_eq!(dictionary_query("“running,”"), "running");
        assert_eq!(dictionary_query(".NET"), ".NET");
        assert_eq!(dictionary_query("running."), "running");
    }

    #[test]
    fn utf16_selection_and_hover_handle_non_bmp_text_and_word_boundaries() {
        let text = "😀 I’m running, bird-like.";
        assert_eq!(utf16_slice(text, 7, 14), Some("running"));
        assert_eq!(utf16_slice(text, 1, 2), None);
        assert_eq!(utf16_slice(text, 2, 1), None);
        assert_eq!(word_at_utf16(text, 8), Some("running"));
        assert_eq!(word_at_utf16(text, 20), Some("bird-like"));
        assert_eq!(word_at_utf16(text, 14), None);
    }
}
