use std::borrow::Cow;
use std::fmt;

use mailstore_parse::{MAX_ATTACHMENT_BYTES, ParsedMail, safe_file_name};

use crate::contained::contained;
use crate::error::CoreError;

const MAX_CONTENT_TYPE_BYTES: usize = 255;
const FALLBACK_CONTENT_TYPE: &str = "application/octet-stream";
const MIME_SPECIALS: &[u8] = b"()<>@,;:\\\"/[]?=";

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
    let bytes = decode_within(max_bytes, info.size, || {
        mail.attachment_bytes(index).map(Cow::into_owned)
    })?;
    Ok(AttachmentFile {
        file_name: safe_file_name(&info.file_name),
        content_type: safe_content_type(info.content_type),
        bytes,
    })
}

fn decode_within(
    max_bytes: usize,
    declared_bytes: u64,
    decode: impl FnOnce() -> Option<Vec<u8>>,
) -> Result<Vec<u8>, CoreError> {
    if !usize::try_from(declared_bytes).is_ok_and(|size| size <= max_bytes) {
        return Err(CoreError::AttachmentTooLarge);
    }
    let bytes = decode().ok_or(CoreError::AttachmentNotFound)?;
    if bytes.len() > max_bytes {
        return Err(CoreError::AttachmentTooLarge);
    }
    Ok(bytes)
}

fn safe_content_type(content_type: String) -> String {
    if is_media_type(&content_type) {
        content_type
    } else {
        FALLBACK_CONTENT_TYPE.to_owned()
    }
}

fn is_media_type(value: &str) -> bool {
    value.len() <= MAX_CONTENT_TYPE_BYTES
        && value
            .split_once('/')
            .is_some_and(|(kind, subtype)| is_token(kind) && is_token(subtype))
}

fn is_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !MIME_SPECIALS.contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::{attachment_within, decode_within, safe_content_type};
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

    #[test]
    fn an_oversized_declaration_is_refused_before_decoding() {
        let mut decoded = false;

        let outcome = decode_within(4, 5, || {
            decoded = true;
            Some(Vec::new())
        });

        assert!(matches!(outcome, Err(CoreError::AttachmentTooLarge)));
        assert!(!decoded);
    }

    #[test]
    fn decoded_bytes_above_the_limit_are_refused_whatever_was_declared() {
        let outcome = decode_within(4, 1, || Some(vec![0; 5]));

        assert!(matches!(outcome, Err(CoreError::AttachmentTooLarge)));
    }

    #[test]
    fn a_well_formed_content_type_is_kept() {
        let kept = safe_content_type("application/vnd.ms-excel+xml".to_owned());

        assert_eq!(kept, "application/vnd.ms-excel+xml");
    }

    #[test]
    fn a_hostile_content_type_becomes_octet_stream() {
        let too_long = format!("text/{}", "a".repeat(251));
        let hostile = [
            "text",
            "text/",
            "/plain",
            "text/pl ain",
            "text/plain\r\nx: y",
            "text/plain;a=b",
            "a/b/c",
            "text/pl\u{e9}in",
            &too_long,
        ];

        for value in hostile {
            let kept = safe_content_type(value.to_owned());

            assert_eq!(kept, "application/octet-stream", "{value:?}");
        }
    }
}
