//! Read-only UI Automation selection and word-at-pointer capture.

use super::{Captured, MAX_CHARS, Origin, worker::Sample};
use uiautomation::{
    UIAutomation, UIElement, inputs::Mouse, patterns::UITextPattern, types::TextUnit,
};

pub(super) struct Reader {
    automation: UIAutomation,
}

impl Reader {
    pub fn new() -> Result<Self, String> {
        UIAutomation::new()
            .map(|automation| Self { automation })
            .map_err(|_| "无法连接 Windows 文字接口。".into())
    }

    pub fn read(&mut self, manual: bool) -> Result<Sample, String> {
        let pointer = Mouse::get_cursor_pos().ok();
        let anchor = pointer
            .as_ref()
            .map(|p| (p.get_x() as f32, p.get_y() as f32));
        if let Ok(element) = self.automation.get_focused_element()
            && readable(&element)
        {
            if let Ok(pattern) = element.get_pattern::<UITextPattern>()
                && let Ok(ranges) = pattern.get_selection()
            {
                for range in ranges {
                    if let Ok(text) = range.get_text(MAX_CHARS as i32 + 1)
                        && !text.trim().is_empty()
                    {
                        return Ok(Sample::Text(Captured {
                            identity: format!(
                                "{}:{text}",
                                element.get_process_id().unwrap_or_default()
                            ),
                            text,
                            origin: Origin::Selection,
                            anchor,
                        }));
                    }
                }
            }
        } else if !manual {
            return Ok(Sample::Ignore);
        }
        if manual
            && let Some(pointer) = pointer
            && let Ok(element) = self.automation.element_from_point(pointer)
            && readable(&element)
            && let Ok(pattern) = element.get_pattern::<UITextPattern>()
            && let Ok(range) = pattern.get_range_from_point(pointer)
            && range.expand_to_enclosing_unit(TextUnit::Word).is_ok()
            && let Ok(text) = range.get_text(MAX_CHARS as i32 + 1)
            && !text.trim().is_empty()
        {
            return Ok(Sample::Text(Captured {
                identity: format!("hover:{text}"),
                text,
                origin: Origin::Hover,
                anchor,
            }));
        }
        Ok(Sample::Clear)
    }
}

fn readable(element: &UIElement) -> bool {
    element
        .get_process_id()
        .ok()
        .is_some_and(|id| id != std::process::id())
        && element.is_password().ok() == Some(false)
}
