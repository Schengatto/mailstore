use std::borrow::Cow;
use std::collections::HashMap;

use mail_parser::{Message, MessagePart, PartId};

use crate::limits::UNNAMED_ATTACHMENT;

const DEFAULT_CONTENT_TYPE: &str = "application/octet-stream";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentInfo {
    pub index: usize,
    pub file_name: String,
    pub content_type: String,
    pub size: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Classification {
    pub(crate) listed: Vec<PartId>,
    pub(crate) inline_by_content_id: HashMap<String, PartId>,
}

pub(crate) fn classify(message: &Message<'_>) -> Classification {
    let mut classification = Classification::default();
    for part in message.attachments() {
        match inline_content_id(&part) {
            Some(content_id) => {
                classification
                    .inline_by_content_id
                    .entry(content_id)
                    .or_insert(part.id());
            }
            None => classification.listed.push(part.id()),
        }
    }
    classification
}

pub(crate) fn list(message: &Message<'_>) -> Vec<AttachmentInfo> {
    describe_listed(message, &classify(message).listed)
}

pub(crate) fn describe_listed(message: &Message<'_>, listed: &[PartId]) -> Vec<AttachmentInfo> {
    listed_parts(message, listed)
        .enumerate()
        .map(|(index, part)| describe(index, &part))
        .collect()
}

pub(crate) fn bytes<'a>(message: &'a Message<'_>, index: usize) -> Option<Cow<'a, [u8]>> {
    let classification = classify(message);
    let part = listed_parts(message, &classification.listed).nth(index)?;
    Some(part.decoded())
}

fn listed_parts<'a, 'list>(
    message: &'a Message<'_>,
    listed: &'list [PartId],
) -> impl Iterator<Item = MessagePart<'a>> + use<'a, 'list> {
    listed.iter().filter_map(|&part_id| message.part(part_id))
}

fn inline_content_id(part: &MessagePart<'_>) -> Option<String> {
    let content_id = part.content_id().filter(|id| !id.is_empty())?;
    let is_attachment = part
        .content_disposition()
        .is_some_and(|disposition| disposition.is_attachment());
    (!is_attachment).then(|| content_id.to_ascii_lowercase())
}

fn describe(index: usize, part: &MessagePart<'_>) -> AttachmentInfo {
    AttachmentInfo {
        index,
        file_name: part
            .attachment_name()
            .unwrap_or(UNNAMED_ATTACHMENT)
            .to_owned(),
        content_type: content_type_of(part),
        size: u64::try_from(part.decoded_len()).unwrap_or(u64::MAX),
    }
}

fn content_type_of(part: &MessagePart<'_>) -> String {
    let Some(content_type) = part.content_type() else {
        return DEFAULT_CONTENT_TYPE.to_owned();
    };
    match content_type.subtype() {
        Some(subtype) => format!("{}/{}", content_type.ctype(), subtype).to_ascii_lowercase(),
        None => DEFAULT_CONTENT_TYPE.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use mail_parser::MessageParser;

    use super::classify;

    fn related_message(inline_parts: &str) -> Vec<u8> {
        format!(
            "From: a@test.com\r\nMIME-Version: 1.0\r\n\
             Content-Type: multipart/related; boundary=\"b\"\r\n\r\n\
             --b\r\nContent-Type: text/html\r\n\r\n<img src=\"cid:logo@x\">\r\n{inline_parts}--b--\r\n"
        )
        .into_bytes()
    }

    fn image_part(content_id: &str, payload: &str) -> String {
        format!(
            "--b\r\nContent-Type: image/png\r\nContent-ID: {content_id}\r\n\
             Content-Disposition: inline\r\n\r\n{payload}\r\n"
        )
    }

    #[test]
    fn related_image_is_mapped_by_lowercase_content_id() {
        let raw = include_bytes!("../tests/fixtures/inline_image_related.eml");
        let message = MessageParser::new().parse(raw.as_slice()).unwrap();
        let classification = classify(&message);
        assert!(classification.listed.is_empty());
        assert_eq!(classification.inline_by_content_id.len(), 1);
        assert!(classification.inline_by_content_id.contains_key("logo@x"));
    }

    #[test]
    fn mixed_case_content_id_maps_to_first_part_in_document_order() {
        let parts = format!(
            "{}{}",
            image_part("<Logo@X>", "first"),
            image_part("<LOGO@x>", "second")
        );
        let raw = related_message(&parts);
        let message = MessageParser::new().parse(raw.as_slice()).unwrap();
        let classification = classify(&message);
        let first_part_id = message.attachments().next().unwrap().id();
        assert_eq!(classification.inline_by_content_id.len(), 1);
        assert_eq!(
            classification.inline_by_content_id.get("logo@x"),
            Some(&first_part_id)
        );
    }
}
