use std::io::{self, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};

use mailstore_parse::{MailSummary, ParsedMail};
use mailstore_store::{MessageAnalyzer, MessageMetadata, MessageText, TextExtractor};

use crate::attachment_text::attachment_text;

#[derive(Clone, Copy, Debug, Default)]
pub struct MimeAnalyzer;

impl MessageAnalyzer for MimeAnalyzer {
    fn analyze(&self, raw: &[u8]) -> (MessageMetadata, MessageText) {
        catch_unwind(AssertUnwindSafe(|| analyze_parsed(&ParsedMail::parse(raw))))
            .unwrap_or_default()
    }
}

impl TextExtractor for MimeAnalyzer {
    fn extract(&self, message: &mut dyn Read) -> io::Result<MessageText> {
        let mut raw = Vec::new();
        message.read_to_end(&mut raw)?;
        Ok(self.analyze(&raw).1)
    }
}

fn analyze_parsed(mail: &ParsedMail<'_>) -> (MessageMetadata, MessageText) {
    let (metadata, mut text) = split(mail.summary());
    text.attachments_text = attachment_text(mail);
    (metadata, text)
}

fn split(summary: MailSummary) -> (MessageMetadata, MessageText) {
    let metadata = MessageMetadata {
        message_id: summary.message_id,
        to_addresses: summary.to_addresses,
        cc_addresses: summary.cc_addresses,
        sent_at: summary.sent_at,
        has_attachments: summary.has_attachments,
    };
    let text = MessageText {
        subject: summary.subject,
        from_address: summary.from_address,
        body_text: summary.body_text,
        attachments_text: String::new(),
    };
    (metadata, text)
}
