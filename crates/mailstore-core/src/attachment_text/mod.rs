use std::time::{Duration, Instant};

use mailstore_parse::{
    AttachmentInfo, MAX_ATTACHMENT_BYTES, MAX_BODY_TEXT_BYTES, ParsedMail, extract_attachment_text,
    is_extractable,
};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct Limits {
    attachments: usize,
    input_bytes: usize,
    text_bytes: usize,
    time: Duration,
}

const LIMITS: Limits = Limits {
    attachments: 20,
    input_bytes: MAX_ATTACHMENT_BYTES,
    text_bytes: MAX_BODY_TEXT_BYTES,
    time: Duration::from_secs(30),
};

pub(crate) fn attachment_text(mail: &ParsedMail<'_>) -> String {
    collect_text(mail, LIMITS, |info, bytes| {
        extract_attachment_text(&info.file_name, &info.content_type, bytes)
    })
}

fn collect_text(
    mail: &ParsedMail<'_>,
    limits: Limits,
    mut extract: impl FnMut(&AttachmentInfo, Vec<u8>) -> String,
) -> String {
    let started = Instant::now();
    let mut remaining_bytes = limits.input_bytes;
    let mut text = String::new();
    let candidates = mail
        .attachments()
        .into_iter()
        .filter(|info| is_extractable(&info.file_name, &info.content_type))
        .take(limits.attachments);
    for info in candidates {
        if text.len() >= limits.text_bytes || started.elapsed() >= limits.time {
            break;
        }
        let Some(bytes) = mail
            .attachment_bytes(info.index)
            .filter(|bytes| bytes.len() <= remaining_bytes)
        else {
            continue;
        };
        remaining_bytes -= bytes.len();
        append_line(
            &mut text,
            &extract(&info, bytes.into_owned()),
            limits.text_bytes,
        );
    }
    text
}

fn append_line(text: &mut String, addition: &str, max_bytes: usize) {
    if addition.is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(addition);
    text.truncate(text.floor_char_boundary(max_bytes));
}
