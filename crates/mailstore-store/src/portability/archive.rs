use std::fs;
use std::path::Path;

use mailstore_vault::{
    Argon2idParams, RecoveryCode, VaultHeader, create_encrypted_vault, create_plaintext_vault,
    derive_subkeys,
};
use rusqlite::{Connection, params};
use secrecy::SecretString;

use super::corpus::{
    ACCOUNT_PASSWORD, ACCOUNT_USERNAME, ARCHIVE_PASSWORD, CorpusMessage, MESSAGES, message_id,
    raw_message,
};
use crate::{BlobSealing, BlobStore, Catalog, CatalogKey, MessageRef, MessageText};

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
    seed_account(catalog.connection());
    for message in &MESSAGES {
        let raw = raw_message(message);
        let stored = blobs.put(raw.as_slice(), &catalog.tombstones()).unwrap();
        let message_ref = *stored.message_ref();
        seed_message(catalog.connection(), message, &message_ref);
        let text = MessageText {
            subject: message.subject.to_owned(),
            from_address: message.from_address.to_owned(),
            body_text: message.body.to_owned(),
            attachments_text: String::new(),
        };
        assert!(catalog.search().index(&message_ref.digest, &text).unwrap());
    }
    drop(catalog);
}

fn seed_account(connection: &Connection) {
    connection
        .execute(
            "INSERT INTO accounts (provider_id, display_name, kind, host, port, username)
             VALUES ('custom', 'Portability', 'imap', 'imap.example.org', 993, ?1)",
            params![ACCOUNT_USERNAME],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO credentials (account_id, password) VALUES (last_insert_rowid(), ?1)",
            params![ACCOUNT_PASSWORD],
        )
        .unwrap();
}

fn seed_message(connection: &Connection, message: &CorpusMessage, message_ref: &MessageRef) {
    connection
        .execute(
            "INSERT INTO messages
                 (digest, length, message_id, subject, from_address, to_addresses, sent_at, indexed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, json_array(?6), ?7, ?7)",
            params![
                message_ref.digest.as_bytes().as_slice(),
                i64::try_from(message_ref.length).unwrap(),
                message_id(message),
                message.subject,
                message.from_address,
                message.to_address,
                SEEDED_TIMESTAMP,
            ],
        )
        .unwrap();
}
