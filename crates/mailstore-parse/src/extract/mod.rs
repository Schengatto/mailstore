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
const MAX_WORKERS: usize = 16;

static SANDBOX: Sandbox = Sandbox::new(EXTRACTION_TIMEOUT, MAX_WORKERS);

pub fn is_extractable(file_name: &str, content_type: &str) -> bool {
    Format::detect(file_name, content_type).is_some()
}

pub fn extract_attachment_text(file_name: &str, content_type: &str, bytes: Vec<u8>) -> String {
    extract_attachment_text_within(EXTRACTION_TIMEOUT, file_name, content_type, bytes)
}

pub fn extract_attachment_text_within(
    time_limit: Duration,
    file_name: &str,
    content_type: &str,
    bytes: Vec<u8>,
) -> String {
    let budget = Budget {
        input_bytes: MAX_ATTACHMENT_BYTES,
        time: time_limit,
    };
    extract_within(budget, file_name, content_type, bytes)
}

#[derive(Clone, Copy)]
struct Budget {
    input_bytes: usize,
    time: Duration,
}

fn extract_within(budget: Budget, file_name: &str, content_type: &str, bytes: Vec<u8>) -> String {
    if bytes.len() > budget.input_bytes {
        return String::new();
    }
    let Some(format) = Format::detect(file_name, content_type) else {
        return String::new();
    };
    let text = match format {
        Format::PlainText => decode_text(&bytes, charset_of(content_type)),
        Format::Html => extract_html(budget.time, content_type, bytes),
        Format::Docx => {
            SANDBOX.run_within(budget.time, move |cancel| docx::extract(&bytes, &cancel))
        }
        Format::Pdf => SANDBOX.run_within(budget.time, move |cancel| pdf::extract(&bytes, &cancel)),
    };
    truncate_at_char_boundary(text, MAX_BODY_TEXT_BYTES)
}

fn extract_html(time_limit: Duration, content_type: &str, bytes: Vec<u8>) -> String {
    let charset = charset_of(content_type).map(str::to_owned);
    SANDBOX.run_within(time_limit, move |_| {
        html_to_text(&decode_text(&bytes, charset.as_deref()))
    })
}

#[cfg(test)]
mod tests {
    use super::{Budget, EXTRACTION_TIMEOUT, extract_within, is_extractable};

    fn extract_up_to(max_input_bytes: usize) -> String {
        let bytes = b"words".to_vec();
        let budget = Budget {
            input_bytes: max_input_bytes,
            time: EXTRACTION_TIMEOUT,
        };
        extract_within(budget, "note.txt", "text/plain", bytes)
    }

    #[test]
    fn only_known_types_are_extractable() {
        assert!(is_extractable("note", "text/plain"));
        assert!(is_extractable("scan.pdf", "application/octet-stream"));
        assert!(!is_extractable("photo.png", "image/png"));
    }

    #[test]
    fn input_above_the_limit_is_skipped() {
        assert_eq!(extract_up_to(4), "");
    }

    #[test]
    fn input_at_the_limit_is_extracted() {
        assert_eq!(extract_up_to(5), "words");
    }
}
