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
    classify(message)
        .listed
        .into_iter()
        .filter_map(|part_id| message.part(part_id))
        .enumerate()
        .map(|(index, part)| describe(index, &part))
        .collect()
}

pub(crate) fn bytes<'a>(message: &'a Message<'_>, index: usize) -> Option<Cow<'a, [u8]>> {
    let part_id = *classify(message).listed.get(index)?;
    Some(message.part(part_id)?.decoded())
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

    #[test]
    fn related_image_is_mapped_by_lowercase_content_id() {
        let raw = include_bytes!("../tests/fixtures/inline_image_related.eml");
        let message = MessageParser::new().parse(raw.as_slice()).unwrap();
        let classification = classify(&message);
        assert!(classification.listed.is_empty());
        assert_eq!(classification.inline_by_content_id.len(), 1);
        assert!(classification.inline_by_content_id.contains_key("logo@x"));
    }
}
