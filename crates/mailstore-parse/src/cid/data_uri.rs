use std::collections::HashMap;

use base64::{Engine, engine::general_purpose::STANDARD};
use mail_parser::{Message, PartId};

use crate::limits::MAX_INLINED_BYTES;

const ALLOWED_MEDIA_TYPES: [&str; 10] = [
    "image/png",
    "image/jpeg",
    "image/jpg",
    "image/pjpeg",
    "image/gif",
    "image/webp",
    "image/bmp",
    "image/avif",
    "image/x-icon",
    "image/vnd.microsoft.icon",
];

struct EncodedImage {
    media_type: String,
    decoded_length: usize,
    payload: String,
}

pub(super) struct ImageStore<'a, 'raw> {
    message: &'a Message<'raw>,
    part_by_content_id: HashMap<String, PartId>,
    encoded: HashMap<PartId, Option<EncodedImage>>,
    remaining_bytes: usize,
}

impl<'a, 'raw> ImageStore<'a, 'raw> {
    pub(super) fn new(
        message: &'a Message<'raw>,
        part_by_content_id: HashMap<String, PartId>,
    ) -> Self {
        Self {
            message,
            part_by_content_id,
            encoded: HashMap::new(),
            remaining_bytes: MAX_INLINED_BYTES,
        }
    }

    pub(super) fn write_data_uri(&mut self, content_id: &str, output: &mut String) -> bool {
        let Some(&part_id) = self.part_by_content_id.get(content_id) else {
            return false;
        };
        let message = self.message;
        let remaining_bytes = self.remaining_bytes;
        let Some(image) = self
            .encoded
            .entry(part_id)
            .or_insert_with(|| encode_part(message, part_id, remaining_bytes))
        else {
            return false;
        };
        let Some(remaining) = self.remaining_bytes.checked_sub(image.decoded_length) else {
            return false;
        };
        self.remaining_bytes = remaining;
        output.push_str("data:");
        output.push_str(&image.media_type);
        output.push_str(";base64,");
        output.push_str(&image.payload);
        true
    }
}

fn encode_part(
    message: &Message<'_>,
    part_id: PartId,
    remaining_bytes: usize,
) -> Option<EncodedImage> {
    let part = message.part(part_id)?;
    let media_type = allowed_media_type(&part)?;
    if part.decoded_len() > remaining_bytes {
        return None;
    }
    let bytes = part.decoded();
    if bytes.len() > remaining_bytes {
        return None;
    }
    Some(EncodedImage {
        media_type,
        decoded_length: bytes.len(),
        payload: STANDARD.encode(&bytes),
    })
}

fn allowed_media_type(part: &mail_parser::MessagePart<'_>) -> Option<String> {
    let content_type = part.content_type()?;
    let media_type =
        format!("{}/{}", content_type.ctype(), content_type.subtype()?).to_ascii_lowercase();
    ALLOWED_MEDIA_TYPES
        .contains(&media_type.as_str())
        .then_some(media_type)
}
