//! Accessibility-only capture: never simulates Copy, changes selection or requests screen recording.

use super::{
    Captured, MAX_CHARS, Origin,
    selection::{self, SelectionNode},
    word_at_utf16,
    worker::Sample,
};
use axuielement::{AXPoint, AXRange, AXUIElement, AXValue};
use std::time::{Duration, Instant};

// Individual IPC calls and the fallback tree walk must not stall the capture thread.
const AX_TIMEOUT: f32 = 0.025;
const SEARCH_BUDGET: Duration = Duration::from_millis(180);
const MAX_ANCESTORS: usize = 10;

pub(super) struct Reader;

impl Reader {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }

    pub fn read(&mut self, manual: bool) -> Result<Sample, String> {
        if !axuielement::is_process_trusted() {
            return Err("需要辅助功能权限。请在设置的「取词与划词翻译」中查看授权说明。".into());
        }
        let system = axuielement::system_wide().ok_or("无法连接系统取词接口。")?;
        let _ = system.set_timeout(AX_TIMEOUT);
        if !manual && readmouse::Mouse::Left.is_pressed() {
            return Ok(Sample::Ignore);
        }
        let pid = system
            .focused_application()
            .ok()
            .flatten()
            .and_then(|app| app.pid().ok());
        if pid == Some(std::process::id() as i32) {
            // Interacting with our non-activating panel must not re-open the last selection.
            return Ok(Sample::Ignore);
        }
        let started = Instant::now();
        let (x, y) = mouse_position();
        // WebKit may put keyboard focus on a container and expose the selection on its
        // web area or a hit-tested text node, using text markers instead of integer ranges.
        let focused = system.focused_ui_element().ok().flatten();
        let hit = system.element_at_position(x, y).ok().flatten();
        for root in [focused, hit].into_iter().flatten() {
            if root.pid().ok() != pid || !readable(&root) {
                continue;
            }
            let mut current = Some(root);
            for _ in 0..MAX_ANCESTORS {
                if started.elapsed() >= SEARCH_BUDGET {
                    break;
                }
                let Some(element) = current else { break };
                let node = Element { element, pid };
                if !node.readable() {
                    break;
                }
                if let Some(captured) = node.selection() {
                    return Ok(Sample::Text(captured));
                }
                current = node.element.element_attribute("AXParent").ok().flatten();
            }
        }
        if started.elapsed() < SEARCH_BUDGET
            && let Some(window) = system.focused_window().ok().flatten()
            && window.pid().ok() == pid
            && readable(&window)
            && let Some(captured) = selection::find_selection(
                Element {
                    element: window,
                    pid,
                },
                || started.elapsed() < SEARCH_BUDGET,
            )
        {
            return Ok(Sample::Text(captured));
        }
        if !manual {
            return Ok(Sample::Clear);
        }
        let (x, y) = mouse_position();
        let Some(element) = system.element_at_position(x, y).ok().flatten() else {
            return Ok(Sample::Clear);
        };
        if !readable(&element) {
            return Ok(Sample::Ignore);
        }
        let point = AXValue::from_point(AXPoint {
            x: x as f64,
            y: y as f64,
        })
        .ok_or("无法定位鼠标文字。")?;
        let index = element
            .parameterized_attribute("AXRangeForPosition", &point)
            .ok()
            .flatten()
            .and_then(|v| v.as_range())
            .map(|r| r.location)
            .or_else(|| {
                element
                    .parameterized_attribute("AXIndexForPosition", &point)
                    .ok()
                    .flatten()
                    .and_then(|v| v.as_i64())
                    .and_then(|i| isize::try_from(i).ok())
            });
        let text = index
            .and_then(|index| {
                let start = index.saturating_sub(64).max(0);
                let count = element
                    .i64_attribute("AXNumberOfCharacters")
                    .ok()
                    .flatten()?;
                let length = (count as isize - start).min(128);
                if length <= 0 {
                    return None;
                }
                let range = AXValue::from_range(AXRange {
                    location: start,
                    length,
                })?;
                let fragment = element
                    .parameterized_attribute("AXStringForRange", &range)
                    .ok()??
                    .as_string()?;
                word_at_utf16(&fragment, (index - start) as usize).map(str::to_owned)
            })
            .or_else(|| {
                // Some apps expose a single text label but no position-to-range API. Never guess
                // a word from a paragraph, a text input's full value or a secure element.
                if string(&element, "AXRole").as_deref() != Some("AXStaticText") {
                    return None;
                }
                let value = string(&element, "AXValue")?;
                (value.chars().count() <= 80 && !value.trim().contains(char::is_whitespace))
                    .then(|| value.trim().to_owned())
            });
        Ok(match text {
            Some(text) => Sample::Text(Captured {
                identity: format!("hover:{text}"),
                text,
                origin: Origin::Hover,
                anchor: Some((x, y)),
            }),
            None => Sample::Clear,
        })
    }
}

struct Element {
    element: AXUIElement,
    pid: Option<i32>,
}

impl SelectionNode for Element {
    type Selection = Captured;

    fn readable(&self) -> bool {
        let _ = self.element.set_timeout(AX_TIMEOUT);
        self.pid.is_some() && self.element.pid().ok() == self.pid && !protected(&self.element)
    }

    fn selection(&self) -> Option<Captured> {
        let element = &self.element;
        let range = element
            .range_attribute("AXSelectedTextRange")
            .ok()
            .flatten()
            .filter(|r| r.location >= 0 && r.length > 0 && r.length <= (MAX_CHARS * 2) as isize);
        let numeric = range.and_then(AXValue::from_range);
        let plain = string(element, "AXSelectedText")
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                element
                    .parameterized_attribute("AXStringForRange", numeric.as_ref()?)
                    .ok()??
                    .as_string()
            });
        let (text, identity, bounds) = if let Some(text) = plain.filter(|s| !s.trim().is_empty()) {
            let bounds = numeric.as_ref().and_then(|value| {
                element
                    .parameterized_attribute("AXBoundsForRange", value)
                    .ok()
                    .flatten()
            });
            (text, format!("{range:?}"), bounds)
        } else {
            let markers = element
                .text_marker_range_attribute("AXSelectedTextMarkerRange")
                .ok()??;
            let value = AXValue::from_text_marker_range(&markers)?;
            let length = element
                .parameterized_attribute("AXLengthForTextMarkerRange", &value)
                .ok()
                .flatten()
                .and_then(|v| v.as_i64());
            if length.is_some_and(|n| n <= 0 || n > (MAX_CHARS * 2) as i64) {
                return None;
            }
            let text = element
                .parameterized_attribute("AXStringForTextMarkerRange", &value)
                .ok()??
                .as_string()?;
            if text.trim().is_empty() {
                return None;
            }
            let identity = format!(
                "{:?}:{:?}",
                markers.start_marker().bytes(),
                markers.end_marker().bytes()
            );
            let bounds = element
                .parameterized_attribute("AXBoundsForTextMarkerRange", &value)
                .ok()
                .flatten();
            (text, identity, bounds)
        };
        let anchor = bounds
            .and_then(|v| v.as_rect())
            .map(|bounds| {
                (
                    bounds.origin.x as f32,
                    (bounds.origin.y + bounds.size.height) as f32,
                )
            })
            .unwrap_or_else(mouse_position);
        Some(Captured {
            identity: format!("{:?}:{identity}:{text}", self.pid),
            text,
            origin: Origin::Selection,
            anchor: Some(anchor),
        })
    }

    fn children(&self, limit: usize) -> Vec<Self> {
        self.element
            .element_array_attribute_range("AXChildren", 0, limit)
            .unwrap_or_default()
            .into_iter()
            .map(|element| Self {
                element,
                pid: self.pid,
            })
            .collect()
    }
}

fn string(element: &AXUIElement, attribute: &str) -> Option<String> {
    element.attribute(attribute).ok()??.as_string()
}

fn readable(element: &AXUIElement) -> bool {
    if element.pid().ok() == Some(std::process::id() as i32) {
        return false;
    }
    let mut current = Some(element.clone());
    for _ in 0..MAX_ANCESTORS {
        let Some(element) = current else {
            break;
        };
        let _ = element.set_timeout(AX_TIMEOUT);
        if protected(&element) {
            return false;
        }
        current = element.element_attribute("AXParent").ok().flatten();
    }
    true
}

fn protected(element: &AXUIElement) -> bool {
    string(element, "AXSubrole").as_deref() == Some("AXSecureTextField")
        || element.bool_attribute("AXProtectedContent").ok().flatten() == Some(true)
}

fn mouse_position() -> (f32, f32) {
    let (x, y) = readmouse::Mouse::location();
    (x as f32, y as f32)
}
