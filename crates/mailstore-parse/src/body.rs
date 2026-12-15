use mail_parser::{Message, MessagePart, PartKind, html_to_text};

use crate::charset::{decode_text, part_charset};
use crate::limits::MAX_BODY_TEXT_BYTES;

pub(crate) fn body_text(message: &Message<'_>) -> String {
    let parts: Vec<String> = message
        .text_body()
        .filter_map(|part| part_text(&part))
        .collect();
    truncate_at_char_boundary(parts.join("\n"), MAX_BODY_TEXT_BYTES)
}

pub(crate) fn html_source(message: &Message<'_>) -> Option<String> {
    let parts: Vec<String> = message
        .html_body()
        .filter(|part| matches!(part.kind(), PartKind::Html))
        .map(|part| decode_text(&part.decoded(), part_charset(&part)))
        .collect();
    (!parts.is_empty()).then(|| parts.concat())
}

fn part_text(part: &MessagePart<'_>) -> Option<String> {
    let kind = part.kind();
    if !matches!(kind, PartKind::Text | PartKind::Html) {
        return None;
    }
    let text = decode_text(&part.decoded(), part_charset(part));
    match kind {
        PartKind::Html => Some(html_to_text(&text)),
        _ => Some(text),
    }
}

fn truncate_at_char_boundary(mut text: String, max_bytes: usize) -> String {
    if text.len() > max_bytes {
        text.truncate(text.floor_char_boundary(max_bytes));
    }
    text
}
