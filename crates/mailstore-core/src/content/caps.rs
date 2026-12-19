use mailstore_parse::MessageContent;

use super::ContentView;

pub const MAX_VIEW_TEXT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_VIEW_HTML_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_VIEW_ATTACHMENTS: usize = 1_000;

pub(super) fn apply_caps(content: MessageContent) -> ContentView {
    let MessageContent {
        mut body_text,
        body_html,
        mut attachments,
    } = content;
    let text_truncated = truncate_on_char_boundary(&mut body_text, MAX_VIEW_TEXT_BYTES);
    let html_omitted = body_html
        .as_ref()
        .is_some_and(|html| html.len() > MAX_VIEW_HTML_BYTES);
    let attachments_omitted = attachments.len().saturating_sub(MAX_VIEW_ATTACHMENTS);
    attachments.truncate(MAX_VIEW_ATTACHMENTS);
    ContentView {
        body_text,
        text_truncated,
        body_html: body_html.filter(|_| !html_omitted),
        html_omitted,
        attachments,
        attachments_omitted: u32::try_from(attachments_omitted).unwrap_or(u32::MAX),
    }
}

fn truncate_on_char_boundary(text: &mut String, limit: usize) -> bool {
    if text.len() <= limit {
        return false;
    }
    let cut = (0..=limit)
        .rev()
        .find(|&index| text.is_char_boundary(index))
        .unwrap_or(0);
    text.truncate(cut);
    true
}
