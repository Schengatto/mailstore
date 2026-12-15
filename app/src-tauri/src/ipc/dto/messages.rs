use mailstore_core::search::SearchCursor as CoreSearchCursor;
use mailstore_core::{
    MessageCursor as CoreMessageCursor, MessageDetail as CoreMessageDetail, MessageRowId,
    MessageSummary as CoreMessageSummary,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use super::{FolderKey, Nullable};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct MessageKey(#[specta(type = Number)] i64);

impl MessageKey {
    pub fn message_id(&self) -> MessageRowId {
        MessageRowId::new(self.0)
    }
}

impl From<MessageRowId> for MessageKey {
    fn from(message: MessageRowId) -> Self {
        Self(message.get())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MessageCursor {
    #[specta(type = Nullable<Number>)]
    pub sent_at: Nullable<i64>,
    pub id: MessageKey,
}

impl From<MessageCursor> for CoreMessageCursor {
    fn from(cursor: MessageCursor) -> Self {
        Self {
            sent_at: cursor.sent_at,
            id: cursor.id.message_id(),
        }
    }
}

impl From<CoreMessageCursor> for MessageCursor {
    fn from(cursor: CoreMessageCursor) -> Self {
        Self {
            sent_at: cursor.sent_at,
            id: cursor.id.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SearchCursor {
    pub offset: u32,
}

impl From<SearchCursor> for CoreSearchCursor {
    fn from(cursor: SearchCursor) -> Self {
        Self {
            offset: cursor.offset,
        }
    }
}

impl From<CoreSearchCursor> for SearchCursor {
    fn from(cursor: CoreSearchCursor) -> Self {
        Self {
            offset: cursor.offset,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MessageSummary {
    pub id: MessageKey,
    pub subject: Nullable<String>,
    pub from_address: Nullable<String>,
    #[specta(type = Nullable<Number>)]
    pub sent_at: Nullable<i64>,
    #[specta(type = Number)]
    pub length: u64,
    pub has_attachments: bool,
}

impl From<CoreMessageSummary> for MessageSummary {
    fn from(summary: CoreMessageSummary) -> Self {
        Self {
            id: summary.id.into(),
            subject: summary.subject,
            from_address: summary.from_address,
            sent_at: summary.sent_at,
            length: summary.length,
            has_attachments: summary.has_attachments,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MessageDetail {
    pub id: MessageKey,
    pub subject: Nullable<String>,
    pub from_address: Nullable<String>,
    #[specta(type = Nullable<Number>)]
    pub sent_at: Nullable<i64>,
    #[specta(type = Number)]
    pub length: u64,
    pub has_attachments: bool,
    pub message_id: Nullable<String>,
    pub to_addresses: Vec<String>,
    pub cc_addresses: Vec<String>,
    #[specta(type = Number)]
    pub indexed_at: i64,
    pub folder_ids: Vec<FolderKey>,
}

impl From<CoreMessageDetail> for MessageDetail {
    fn from(detail: CoreMessageDetail) -> Self {
        let summary = MessageSummary::from(detail.summary);
        Self {
            id: summary.id,
            subject: summary.subject,
            from_address: summary.from_address,
            sent_at: summary.sent_at,
            length: summary.length,
            has_attachments: summary.has_attachments,
            message_id: detail.message_id,
            to_addresses: detail.to_addresses,
            cc_addresses: detail.cc_addresses,
            indexed_at: detail.indexed_at,
            folder_ids: detail.folders.into_iter().map(FolderKey::from).collect(),
        }
    }
}
