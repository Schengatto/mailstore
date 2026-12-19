use std::fmt;

use mail_parser::Message;

use crate::attachments::{AttachmentInfo, classify, describe_listed};
use crate::{body, cid};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct MessageContent {
    pub body_text: String,
    pub body_html: Option<String>,
    pub attachments: Vec<AttachmentInfo>,
}

impl fmt::Debug for MessageContent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MessageContent")
            .field("body_text_bytes", &self.body_text.len())
            .field("body_html_bytes", &self.body_html.as_ref().map(String::len))
            .field("attachments", &self.attachments.len())
            .finish()
    }
}

pub(crate) fn build(message: &Message<'_>) -> MessageContent {
    let classification = classify(message);
    let body_html = body::html_source(message)
        .map(|html| cid::inline_images(&html, message, classification.inline_by_content_id));
    MessageContent {
        body_text: body::body_text(message),
        body_html,
        attachments: describe_listed(message, &classification.listed),
    }
}
