use mailstore_core::accounts::{self, AccountInput, Security, ServerInput};
use mailstore_core::{AccountId, ArchiveAccess, FolderId, MessageDigest};
use mailstore_providers::ProviderCatalog;
use mailstore_store::{
    CatalogBatch, FolderMark, MessageMetadata, MessageRef, MessageText, NewMessage, NewPlacement,
};
use secrecy::SecretString;
use std::path::PathBuf;
use tempfile::TempDir;

use super::archive::{FakeClock, installed_session};
use mailstore_core::{Protection, VaultSession};

pub struct Fixture {
    root: TempDir,
    _scratch: TempDir,
    pub session: VaultSession<FakeClock>,
}

pub fn fixture() -> Fixture {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
    Fixture {
        root,
        _scratch: scratch,
        session,
    }
}

impl Fixture {
    pub fn blobs_dir(&self) -> PathBuf {
        self.root.path().join("blobs")
    }
}

pub fn create_account(access: &ArchiveAccess<'_>) -> AccountId {
    let password = SecretString::from("app password");
    let input = AccountInput {
        provider_id: "generic",
        display_name: "Work",
        username: "user@example.test",
        password: &password,
        server: Some(ServerInput {
            host: "mail.example.test",
            port: 993,
            security: Security::Tls,
        }),
    };
    let providers = ProviderCatalog::embedded().unwrap();
    accounts::create(access, &providers, &input).unwrap().id
}

pub fn digest_for_index(index: u32) -> MessageDigest {
    let mut bytes = [0u8; 32];
    bytes[..4].copy_from_slice(&index.to_le_bytes());
    MessageDigest::from_bytes(bytes)
}

fn record_numbered_message(
    batch: &CatalogBatch<'_>,
    folder: FolderId,
    index: u32,
    subject_prefix: &str,
) {
    let message_ref = MessageRef {
        digest: digest_for_index(index),
        length: 1,
    };
    let metadata = MessageMetadata {
        sent_at: (!index.is_multiple_of(10)).then_some(i64::from(index / 3)),
        ..MessageMetadata::default()
    };
    let text = MessageText {
        subject: format!("{subject_prefix} {index}"),
        ..MessageText::default()
    };
    let recorded = batch
        .record_message(&NewMessage {
            message_ref: &message_ref,
            metadata: &metadata,
            text: &text,
            indexed_at: 0,
        })
        .unwrap();
    batch
        .record_placement(&NewPlacement {
            message: recorded.id,
            folder,
            uid: index + 1,
            uid_validity: 1,
            flags: &[],
            fetched_at: 0,
        })
        .unwrap();
}

pub fn seed_folder_messages(
    access: &ArchiveAccess<'_>,
    count: u32,
    subject_prefix: &str,
) -> (AccountId, FolderId) {
    let account = create_account(access);
    let catalog = access.catalog().unwrap();
    let folder = catalog.folder_record(account, "INBOX", "/").unwrap().id;
    let batch = catalog.begin_batch().unwrap();
    for index in 0..count {
        record_numbered_message(&batch, folder, index, subject_prefix);
    }
    let mark = FolderMark {
        uid_validity: 1,
        uid_next: count + 1,
    };
    batch.commit(folder, mark).unwrap();
    (account, folder)
}
