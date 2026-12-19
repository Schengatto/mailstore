use std::fmt;

use mailstore_core::{AttachmentInfo, ContentView};
use serde::Serialize;
use specta::Type;
use specta_typescript::Number;

use super::Nullable;

#[derive(Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentView {
    #[specta(type = Number)]
    pub index: usize,
    pub file_name: String,
    pub content_type: String,
    #[specta(type = Number)]
    pub size: u64,
}

impl fmt::Debug for AttachmentView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttachmentView")
            .field("index", &self.index)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl From<AttachmentInfo> for AttachmentView {
    fn from(attachment: AttachmentInfo) -> Self {
        Self {
            index: attachment.index,
            file_name: attachment.file_name,
            content_type: attachment.content_type,
            size: attachment.size,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MessageContentView {
    pub body_text: String,
    pub text_truncated: bool,
    pub body_html: Nullable<String>,
    pub html_omitted: bool,
    pub attachments: Vec<AttachmentView>,
    pub attachments_omitted: u32,
}

impl fmt::Debug for MessageContentView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MessageContentView")
            .field("body_text_bytes", &self.body_text.len())
            .field("text_truncated", &self.text_truncated)
            .field("body_html_bytes", &self.body_html.as_ref().map(String::len))
            .field("html_omitted", &self.html_omitted)
            .field("attachments", &self.attachments.len())
            .field("attachments_omitted", &self.attachments_omitted)
            .finish()
    }
}

impl From<ContentView> for MessageContentView {
    fn from(content: ContentView) -> Self {
        Self {
            body_text: content.body_text,
            text_truncated: content.text_truncated,
            body_html: content.body_html,
            html_omitted: content.html_omitted,
            attachments: content
                .attachments
                .into_iter()
                .map(AttachmentView::from)
                .collect(),
            attachments_omitted: content.attachments_omitted,
        }
    }
}
