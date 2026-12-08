use tempfile::TempDir;

use super::{
    AccountId, CatalogBatch, FolderId, MessageMetadata, MessageRowId, NewAccount, NewMessage,
    NewPlacement, PlacementOutcome, RecordedMessage,
};
use crate::catalog::{Catalog, CatalogKey, MessageText};
use crate::digest::MessageDigest;
use crate::message_ref::MessageRef;

mod accounts;
mod batch;
mod uid_validity;

pub(in crate::catalog) fn new_catalog() -> (TempDir, Catalog<'static>) {
    let root = tempfile::tempdir().expect("temp dir");
    let catalog = Catalog::create(root.path(), CatalogKey::Plaintext).expect("create catalog");
    (root, catalog)
}

pub(in crate::catalog) fn sample_account(username: &str) -> NewAccount<'_> {
    NewAccount {
        provider_id: "generic",
        display_name: "Work",
        kind: "imap",
        host: "imap.example.test",
        port: 993,
        use_tls: true,
        username,
    }
}

pub(in crate::catalog) fn seed_account(catalog: &Catalog<'_>) -> AccountId {
    catalog
        .add_account(&sample_account("user@example.test"))
        .expect("add account")
}

pub(in crate::catalog) fn seed_folder(catalog: &Catalog<'_>, path: &str) -> FolderId {
    let account = seed_account(catalog);
    catalog
        .folder_record(account, path, "/")
        .expect("folder record")
        .id
}

pub(in crate::catalog) fn message_ref(number: u8, length: u64) -> MessageRef {
    MessageRef {
        digest: MessageDigest::from_bytes([number; 32]),
        length,
    }
}

pub(in crate::catalog) fn text_with_body(body: &str) -> MessageText {
    MessageText {
        subject: "Subject".to_owned(),
        from_address: "sender@example.test".to_owned(),
        body_text: body.to_owned(),
        attachments_text: String::new(),
    }
}

pub(in crate::catalog) fn record(
    batch: &CatalogBatch<'_>,
    message_ref: &MessageRef,
    text: &MessageText,
) -> RecordedMessage {
    batch
        .record_message(&NewMessage {
            message_ref,
            metadata: &MessageMetadata::default(),
            text,
            indexed_at: 0,
        })
        .expect("record message")
}

pub(in crate::catalog) fn place(
    batch: &CatalogBatch<'_>,
    message: MessageRowId,
    folder: FolderId,
    uid: (u32, u32),
) -> PlacementOutcome {
    batch
        .record_placement(&NewPlacement {
            message,
            folder,
            uid: uid.0,
            uid_validity: uid.1,
            flags: &[],
            fetched_at: 0,
        })
        .expect("record placement")
}

pub(in crate::catalog) fn count_rows(catalog: &Catalog<'_>, table: &str) -> i64 {
    catalog
        .connection()
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .expect("count rows")
}
