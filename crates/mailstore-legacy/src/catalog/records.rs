use crate::content_hash::ContentHash;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyAccount {
    pub id: i64,
    pub provider_id: String,
    pub display_name: String,
    pub kind: String,
    pub host: String,
    pub port: u16,
    pub use_ssl: bool,
    pub username: String,
    pub last_sync_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyFolder {
    pub id: i64,
    pub account_id: i64,
    pub path: String,
    pub delimiter: String,
    pub uidvalidity: u32,
    pub uidnext: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyMessage {
    pub id: i64,
    pub content_hash: ContentHash,
    pub message_id: Option<String>,
    pub subject: Option<String>,
    pub from_addr: Option<String>,
    pub to_addrs: Vec<String>,
    pub cc_addrs: Vec<String>,
    pub date_sent: Option<i64>,
    pub size_bytes: u64,
    pub has_attachments: bool,
    pub blob_path: String,
    pub indexed_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyPlacement {
    pub id: i64,
    pub message_id: i64,
    pub folder_id: i64,
    pub imap_uid: u32,
    pub imap_uidvalidity: u32,
    pub flags: Vec<String>,
    pub fetched_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyTombstone {
    pub content_hash: ContentHash,
    pub deleted_at: i64,
}
