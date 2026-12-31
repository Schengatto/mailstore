use std::fmt;

use mailstore_parse::{MAX_ATTACHMENT_BYTES, ParsedMail, safe_file_name};

use crate::contained::contained;
use crate::error::CoreError;

#[derive(Clone, PartialEq, Eq)]
pub struct AttachmentFile {
    pub file_name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for AttachmentFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttachmentFile")
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

pub async fn message_attachment(raw: Vec<u8>, index: usize) -> Result<AttachmentFile, CoreError> {
    contained(move || attachment_within(MAX_ATTACHMENT_BYTES, &raw, index)).await?
}

fn attachment_within(
    max_bytes: usize,
    raw: &[u8],
    index: usize,
) -> Result<AttachmentFile, CoreError> {
    let mail = ParsedMail::parse(raw);
    let info = mail
        .attachments()
        .into_iter()
        .nth(index)
        .ok_or(CoreError::AttachmentNotFound)?;
    let bytes = mail
        .attachment_bytes(index)
        .ok_or(CoreError::AttachmentNotFound)?;
    if bytes.len() > max_bytes {
        return Err(CoreError::AttachmentTooLarge);
    }
    Ok(AttachmentFile {
        file_name: safe_file_name(&info.file_name),
        content_type: info.content_type,
        bytes: bytes.into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::attachment_within;
    use crate::error::CoreError;

    const RAW: &[u8] = b"Subject: s\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
--b\r\nContent-Type: application/octet-stream\r\n\
Content-Disposition: attachment; filename=\"secret-name.bin\"\r\n\r\n12345\r\n--b--\r\n";

    #[test]
    fn attachment_above_the_limit_is_too_large() {
        let outcome = attachment_within(4, RAW, 0);

        assert!(matches!(outcome, Err(CoreError::AttachmentTooLarge)));
    }

    #[test]
    fn attachment_at_the_limit_is_returned_without_leaking_in_debug_output() {
        let attachment = attachment_within(5, RAW, 0).unwrap();

        assert_eq!(attachment.bytes, b"12345");
        assert!(!format!("{attachment:?}").contains("secret-name"));
    }
}
