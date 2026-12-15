use std::io::{self, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};

use mailstore_parse::{MessageSummary, ParsedMail};
use mailstore_store::{MessageAnalyzer, MessageMetadata, MessageText, TextExtractor};

#[derive(Clone, Copy, Debug, Default)]
pub struct MimeAnalyzer;

impl MessageAnalyzer for MimeAnalyzer {
    fn analyze(&self, raw: &[u8]) -> (MessageMetadata, MessageText) {
        catch_unwind(AssertUnwindSafe(|| split(ParsedMail::parse(raw).summary())))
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

fn split(summary: MessageSummary) -> (MessageMetadata, MessageText) {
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
