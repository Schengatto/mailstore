mod capped;
mod docx;
mod format;
mod pdf;
mod pdf_guard;
mod pdf_inflation;
mod worker;

use std::time::Duration;

use mail_parser::html_to_text;

use self::format::{Format, charset_of};
use self::worker::Sandbox;
use crate::charset::decode_text;
use crate::limits::{MAX_ATTACHMENT_BYTES, MAX_BODY_TEXT_BYTES, truncate_at_char_boundary};

const EXTRACTION_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ABANDONED_WORKERS: usize = 4;

static SANDBOX: Sandbox = Sandbox::new(EXTRACTION_TIMEOUT, MAX_ABANDONED_WORKERS);

pub fn extract_attachment_text(file_name: &str, content_type: &str, bytes: &[u8]) -> String {
    extract_within(MAX_ATTACHMENT_BYTES, file_name, content_type, bytes)
}

fn extract_within(
    max_input_bytes: usize,
    file_name: &str,
    content_type: &str,
    bytes: &[u8],
) -> String {
    if bytes.len() > max_input_bytes {
        return String::new();
    }
    let Some(format) = Format::detect(file_name, content_type) else {
        return String::new();
    };
    let text = match format {
        Format::PlainText => decode_text(bytes, charset_of(content_type)),
        Format::Html => extract_html(content_type, bytes),
        Format::Docx => isolate(bytes, docx::extract),
        Format::Pdf => isolate(bytes, pdf::extract),
    };
    truncate_at_char_boundary(text, MAX_BODY_TEXT_BYTES)
}

fn extract_html(content_type: &str, bytes: &[u8]) -> String {
    let charset = charset_of(content_type).map(str::to_owned);
    isolate(bytes, move |content| {
        html_to_text(&decode_text(content, charset.as_deref()))
    })
}

fn isolate(bytes: &[u8], read: impl FnOnce(&[u8]) -> String + Send + 'static) -> String {
    let owned = bytes.to_vec();
    SANDBOX.run(move || read(&owned))
}

#[cfg(test)]
mod tests {
    use super::extract_within;

    #[test]
    fn input_above_the_limit_is_skipped() {
        assert_eq!(extract_within(4, "note.txt", "text/plain", b"words"), "");
    }

    #[test]
    fn input_at_the_limit_is_extracted() {
        assert_eq!(
            extract_within(5, "note.txt", "text/plain", b"words"),
            "words"
        );
    }
}
