use std::borrow::Cow;
use std::time::{Duration, Instant};

use mailstore_parse::{
    AttachmentInfo, MAX_ATTACHMENT_BYTES, MAX_BODY_TEXT_BYTES, ParsedMail,
    extract_attachment_text_within, is_extractable,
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
    collect_text(
        mail.attachments(),
        LIMITS,
        |index| mail.attachment_bytes(index).map(Cow::into_owned),
        |info, bytes, time_left| {
            extract_attachment_text_within(time_left, &info.file_name, &info.content_type, bytes)
        },
    )
}

fn collect_text(
    attachments: Vec<AttachmentInfo>,
    limits: Limits,
    mut decode: impl FnMut(usize) -> Option<Vec<u8>>,
    mut extract: impl FnMut(&AttachmentInfo, Vec<u8>, Duration) -> String,
) -> String {
    let started = Instant::now();
    let mut remaining_bytes = limits.input_bytes;
    let mut text = String::new();
    let candidates = attachments
        .into_iter()
        .filter(|info| is_extractable(&info.file_name, &info.content_type))
        .take(limits.attachments);
    for info in candidates {
        let time_left = limits.time.saturating_sub(started.elapsed());
        if text.len() >= limits.text_bytes || time_left.is_zero() {
            break;
        }
        let Some(bytes) = decode_fitting(&info, remaining_bytes, &mut decode) else {
            continue;
        };
        remaining_bytes -= bytes.len();
        let extracted = extract(&info, bytes, time_left);
        append_line(&mut text, &extracted, limits.text_bytes);
    }
    text
}

fn decode_fitting(
    info: &AttachmentInfo,
    max_bytes: usize,
    decode: &mut impl FnMut(usize) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    if !usize::try_from(info.size).is_ok_and(|size| size <= max_bytes) {
        return None;
    }
    decode(info.index).filter(|bytes| bytes.len() <= max_bytes)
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
