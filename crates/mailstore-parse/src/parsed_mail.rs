use std::borrow::Cow;
use std::fmt;

use mail_parser::{Message, MessageParser};

use crate::attachments::{self, AttachmentInfo, classify};
use crate::content::{self, MessageContent};
use crate::{body, headers};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct MailSummary {
    pub message_id: Option<String>,
    pub subject: String,
    pub from_address: String,
    pub to_addresses: Vec<String>,
    pub cc_addresses: Vec<String>,
    pub sent_at: Option<i64>,
    pub has_attachments: bool,
    pub body_text: String,
}

impl fmt::Debug for MailSummary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MailSummary")
            .field("has_message_id", &self.message_id.is_some())
            .field("has_attachments", &self.has_attachments)
            .field("sent_at", &self.sent_at)
            .field("body_text_bytes", &self.body_text.len())
            .finish_non_exhaustive()
    }
}

pub struct ParsedMail<'raw> {
    message: Option<Message<'raw>>,
}

impl<'raw> ParsedMail<'raw> {
    pub fn parse(raw: &'raw [u8]) -> Self {
        Self {
            message: MessageParser::new().parse(raw),
        }
    }

    pub fn summary(&self) -> MailSummary {
        let Some(message) = &self.message else {
            return MailSummary::default();
        };
        MailSummary {
            message_id: headers::message_id(message),
            subject: headers::subject(message),
            from_address: headers::from_address(message),
            to_addresses: headers::to_addresses(message),
            cc_addresses: headers::cc_addresses(message),
            sent_at: headers::sent_at(message),
            has_attachments: !classify(message).listed.is_empty(),
            body_text: body::body_text(message),
        }
    }

    pub fn content(&self) -> MessageContent {
        self.message
            .as_ref()
            .map(content::build)
            .unwrap_or_default()
    }

    pub fn attachments(&self) -> Vec<AttachmentInfo> {
        self.message
            .as_ref()
            .map(attachments::list)
            .unwrap_or_default()
    }

    pub fn attachment_bytes(&self, index: usize) -> Option<Cow<'_, [u8]>> {
        attachments::bytes(self.message.as_ref()?, index)
    }
}
