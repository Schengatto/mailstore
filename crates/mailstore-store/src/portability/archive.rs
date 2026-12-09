use std::fs;
use std::path::Path;

use mailstore_vault::{
    Argon2idParams, RecoveryCode, VaultHeader, create_encrypted_vault, create_plaintext_vault,
    derive_subkeys,
};
use rusqlite::params;
use secrecy::SecretString;

use super::corpus::{
    ACCESS_TOKEN, ACCOUNT_PASSWORD, ACCOUNT_USERNAME, ARCHIVE_PASSWORD, CorpusMessage, MESSAGES,
    REFRESH_TOKEN, TOKEN_EXPIRES_AT, TOKEN_SCOPE, message_id, raw_message,
};
use crate::{
    AccountId, BlobSealing, BlobStore, Catalog, CatalogBatch, CatalogKey, MessageMetadata,
    MessageRef, MessageText, NewAccount, NewMessage, OAuthTokenRecord,
};

const SEEDED_TIMESTAMP: i64 = 1_795_687_200;

pub(super) const FIXTURE_PARAMS: Argon2idParams = Argon2idParams {
    memory_kib: 19_456,
    iterations: 1,
    parallelism: 1,
};

pub(super) fn write_encrypted_archive(root: &Path) -> RecoveryCode {
    let created =
        create_encrypted_vault(&SecretString::from(ARCHIVE_PASSWORD), FIXTURE_PARAMS).unwrap();
    let archive_id = created.header.archive_id();
    let subkeys = derive_subkeys(&created.dek, archive_id).unwrap();
    write_header(root, &created.header);
    fill_archive(
        root,
        CatalogKey::Encrypted(subkeys.db_key()),
        BlobSealing::Encrypted {
            subkeys: &subkeys,
            archive_id,
        },
    );
    created.recovery_code
}

pub(super) fn write_plaintext_archive(root: &Path) {
    let header = create_plaintext_vault().unwrap();
    write_header(root, &header);
    fill_archive(root, CatalogKey::Plaintext, BlobSealing::Plaintext);
}

fn write_header(root: &Path, header: &VaultHeader) {
    fs::write(root.join("vault.json"), header.to_json().unwrap()).unwrap();
}

fn fill_archive(root: &Path, catalog_key: CatalogKey<'_>, sealing: BlobSealing<'_>) {
    let catalog = Catalog::create(root, catalog_key).unwrap();
    let blobs = BlobStore::new(root, sealing);
    let account = seed_account(&catalog);
    let folder = catalog.folder_record(account, "INBOX", "/").unwrap();
    let batch = catalog.begin_batch().unwrap();
    for message in &MESSAGES {
        let raw = raw_message(message);
        let stored = blobs.put(raw.as_slice(), &catalog.tombstones()).unwrap();
        seed_message(&batch, message, stored.message_ref());
    }
    batch.commit(folder.id, folder.mark).unwrap();
    drop(catalog);
}

fn seed_account(catalog: &Catalog<'_>) -> AccountId {
    let account = catalog
        .add_account(&NewAccount {
            provider_id: "custom",
            display_name: "Portability",
            kind: "imap",
            host: "imap.example.org",
            port: 993,
            use_tls: true,
            username: ACCOUNT_USERNAME,
        })
        .unwrap();
    catalog
        .connection()
        .execute(
            "INSERT INTO credentials (account_id, password) VALUES (?1, ?2)",
            params![account.get(), ACCOUNT_PASSWORD],
        )
        .unwrap();
    let tokens = OAuthTokenRecord::new(
        SecretString::from(ACCESS_TOKEN),
        Some(SecretString::from(REFRESH_TOKEN)),
        Some(TOKEN_EXPIRES_AT),
        TOKEN_SCOPE.to_owned(),
    );
    catalog.save_oauth_tokens(account, &tokens).unwrap();
    account
}

fn seed_message(batch: &CatalogBatch<'_>, message: &CorpusMessage, message_ref: &MessageRef) {
    let metadata = MessageMetadata {
        message_id: Some(message_id(message)),
        to_addresses: vec![message.to_address.to_owned()],
        sent_at: Some(SEEDED_TIMESTAMP),
        ..MessageMetadata::default()
    };
    let text = MessageText {
        subject: message.subject.to_owned(),
        from_address: message.from_address.to_owned(),
        body_text: message.body.to_owned(),
        attachments_text: String::new(),
    };
    let recorded = batch
        .record_message(&NewMessage {
            message_ref,
            metadata: &metadata,
            text: &text,
            indexed_at: SEEDED_TIMESTAMP,
        })
        .unwrap();
    assert!(recorded.added);
}
