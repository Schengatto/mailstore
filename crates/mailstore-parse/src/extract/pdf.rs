use pdf_extract::{Document, PlainTextOutput, output_doc};

use super::capped::CappedText;
use super::pdf_guard::has_bounded_recursion;
use super::pdf_inflation::inflates_within;
use crate::limits::{MAX_BODY_TEXT_BYTES, MAX_PDF_INFLATED_BYTES};

pub(super) fn extract(bytes: &[u8]) -> String {
    read_pages(bytes).unwrap_or_default()
}

fn read_pages(bytes: &[u8]) -> Option<String> {
    if !inflates_within(bytes, MAX_PDF_INFLATED_BYTES) {
        return None;
    }
    let mut document = Document::load_mem(bytes).ok()?;
    if document.is_encrypted() {
        document.decrypt("").ok()?;
    }
    if !has_bounded_recursion(&document) {
        return None;
    }
    let mut text = CappedText::new(MAX_BODY_TEXT_BYTES);
    let outcome = output_doc(&document, &mut PlainTextOutput::new(&mut text));
    (outcome.is_ok() || text.is_full()).then(|| text.into_string())
}
