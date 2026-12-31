use pdf_extract::{Document, PlainTextOutput, output_doc};

use super::capped::CappedText;
use super::pdf_guard::is_within_limits;
use super::pdf_inflation::inflates_within;
use super::worker::CancelFlag;
use crate::limits::{MAX_BODY_TEXT_BYTES, MAX_PDF_INFLATED_BYTES};

pub(super) fn extract(bytes: &[u8], cancel: &CancelFlag) -> String {
    read_pages(bytes, cancel).unwrap_or_default()
}

fn read_pages(bytes: &[u8], cancel: &CancelFlag) -> Option<String> {
    if !inflates_within(bytes, MAX_PDF_INFLATED_BYTES, cancel) {
        return None;
    }
    let mut document = Document::load_mem(bytes).ok()?;
    if document.is_encrypted() {
        document.decrypt("").ok()?;
    }
    if !is_within_limits(&document, cancel) {
        return None;
    }
    let mut text = CappedText::new(MAX_BODY_TEXT_BYTES, cancel.clone());
    let outcome = output_doc(&document, &mut PlainTextOutput::new(&mut text));
    (outcome.is_ok() || text.is_full()).then(|| text.into_string())
}
