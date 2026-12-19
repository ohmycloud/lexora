//! Accessibility-only capture: never simulates Copy, changes selection or requests screen recording.

use super::{Captured, Origin, word_at_utf16, worker::Sample};
use axuielement::{AXPoint, AXRange, AXUIElement, AXValue};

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
        let _ = system.set_timeout(0.15);
        if !manual && readmouse::Mouse::Left.is_pressed() {
            return Ok(Sample::Ignore);
        }
        if let Ok(Some(element)) = system.focused_ui_element()
            && readable(&element)
            && let Some(text) = string(&element, "AXSelectedText").filter(|t| !t.trim().is_empty())
        {
            let range = element
                .range_attribute("AXSelectedTextRange")
                .ok()
                .flatten();
            let anchor = range
                .and_then(|range| {
                    let value = AXValue::from_range(range)?;
                    let bounds = element
                        .parameterized_attribute("AXBoundsForRange", &value)
                        .ok()??
                        .as_rect()?;
                    Some((
                        bounds.origin.x as f32,
                        (bounds.origin.y + bounds.size.height) as f32,
                    ))
                })
                .or_else(|| Some(mouse_position()));
            let identity = format!("{}:{range:?}:{text}", element.pid().unwrap_or_default());
            return Ok(Sample::Text(Captured {
                text,
                origin: Origin::Selection,
                anchor,
                identity,
            }));
        }
        if !manual {
            // Clicking our non-activating panel must not dismiss or re-open the last selection.
            if system
                .focused_application()
                .ok()
                .flatten()
                .and_then(|app| app.pid().ok())
                == Some(std::process::id() as i32)
            {
                return Ok(Sample::Ignore);
            }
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

fn string(element: &AXUIElement, attribute: &str) -> Option<String> {
    element.attribute(attribute).ok()??.as_string()
}

fn readable(element: &AXUIElement) -> bool {
    if element.pid().ok() == Some(std::process::id() as i32) {
        return false;
    }
    let mut current = Some(element.clone());
    for _ in 0..6 {
        let Some(element) = current else {
            break;
        };
        let _ = element.set_timeout(0.15);
        if string(&element, "AXSubrole").as_deref() == Some("AXSecureTextField")
            || element.bool_attribute("AXProtectedContent").ok().flatten() == Some(true)
        {
            return false;
        }
        current = element.element_attribute("AXParent").ok().flatten();
    }
    true
}

fn mouse_position() -> (f32, f32) {
    let (x, y) = readmouse::Mouse::location();
    (x as f32, y as f32)
}
