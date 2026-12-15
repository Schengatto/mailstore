use mailstore_parse::{AttachmentInfo, MessageContent, MessageSummary, ParsedMail};

pub struct Observation {
    pub summary: MessageSummary,
    pub content: MessageContent,
    pub attachments: Vec<AttachmentInfo>,
    pub first_attachment_bytes: Option<Vec<u8>>,
    pub last_attachment_bytes: Option<Vec<u8>>,
}

pub fn exercise(raw: &[u8]) -> Observation {
    let parsed = ParsedMail::parse(raw);
    let attachments = parsed.attachments();
    let last_index = attachments.len().saturating_sub(1);
    Observation {
        summary: parsed.summary(),
        content: parsed.content(),
        first_attachment_bytes: parsed.attachment_bytes(0).map(|bytes| bytes.into_owned()),
        last_attachment_bytes: parsed
            .attachment_bytes(last_index)
            .map(|bytes| bytes.into_owned()),
        attachments,
    }
}
