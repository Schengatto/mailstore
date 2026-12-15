use crate::catalog::search::MessageText;
use crate::message_ref::MessageRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountId(pub(crate) i64);

impl AccountId {
    pub fn new(value: i64) -> Self {
        Self(value)
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderId(pub(crate) i64);

impl FolderId {
    pub fn new(value: i64) -> Self {
        Self(value)
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewAccount<'a> {
    pub provider_id: &'a str,
    pub display_name: &'a str,
    pub kind: &'a str,
    pub host: &'a str,
    pub port: u16,
    pub use_tls: bool,
    pub username: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderMark {
    pub uid_validity: u32,
    pub uid_next: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderRecord {
    pub id: FolderId,
    pub mark: FolderMark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageRowId(pub(crate) i64);

impl MessageRowId {
    pub fn new(value: i64) -> Self {
        Self(value)
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageMetadata {
    pub message_id: Option<String>,
    pub to_addresses: Vec<String>,
    pub cc_addresses: Vec<String>,
    pub sent_at: Option<i64>,
    pub has_attachments: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct NewMessage<'a> {
    pub message_ref: &'a MessageRef,
    pub metadata: &'a MessageMetadata,
    pub text: &'a MessageText,
    pub indexed_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordedMessage {
    pub id: MessageRowId,
    pub added: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct NewPlacement<'a> {
    pub message: MessageRowId,
    pub folder: FolderId,
    pub uid: u32,
    pub uid_validity: u32,
    pub flags: &'a [String],
    pub fetched_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementOutcome {
    Added,
    Updated,
}
