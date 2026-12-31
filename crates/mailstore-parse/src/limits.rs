pub const MAX_BODY_TEXT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_INLINED_BYTES: usize = 25 * 1024 * 1024;
pub const MAX_ATTACHMENT_BYTES: usize = 100 * 1024 * 1024;
pub(crate) const MAX_DOCX_XML_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const MAX_PDF_INFLATED_BYTES: u64 = 256 * 1024 * 1024;
pub(crate) const UNNAMED_ATTACHMENT: &str = "unnamed";

pub(crate) fn truncate_at_char_boundary(mut text: String, max_bytes: usize) -> String {
    if text.len() > max_bytes {
        text.truncate(text.floor_char_boundary(max_bytes));
    }
    text
}
