use mailstore_store::{
    Catalog, CatalogKey, FolderMark, MessageDigest, MessageMetadata, MessageRef, MessageRowId,
    MessageText, NewAccount, NewMessage, OAuthTokenRecord,
};
use rusqlite::Connection;
use secrecy::{ExposeSecret, SecretString};
use tempfile::TempDir;

const ACCOUNT: NewAccount<'static> = NewAccount {
    provider_id: "generic",
    display_name: "Work",
    kind: "imap",
    host: "imap.example.test",
    port: 993,
    use_tls: true,
    username: "user@example.test",
};

#[cfg(test)]
fn new_catalog() -> (TempDir, Catalog<'static>) {
    let root = tempfile::tempdir().unwrap();
    let catalog = Catalog::create(root.path(), CatalogKey::Plaintext).unwrap();
    (root, catalog)
}

fn tokens() -> OAuthTokenRecord {
    OAuthTokenRecord::new(
        SecretString::from("access".to_owned()),
        Some(SecretString::from("refresh".to_owned())),
        Some(100),
        "mail".to_owned(),
    )
}

#[cfg(test)]
fn account_count(root: &TempDir) -> i64 {
    let connection = Connection::open(root.path().join("catalog.db")).unwrap();
    connection
        .query_row("SELECT count(*) FROM accounts", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn credential_returns_password_or_none() {
    let (_root, catalog) = new_catalog();
    let with_password = catalog.create_account(&ACCOUNT, "pw").unwrap();
    let oauth = catalog.create_oauth_account(&ACCOUNT, &tokens()).unwrap();

    let found = catalog.credential(with_password).unwrap().unwrap();

    assert_eq!(found.expose_secret(), "pw");
    assert!(catalog.credential(oauth).unwrap().is_none());
    assert!(
        catalog
            .credential(mailstore_store::AccountId::new(999))
            .unwrap()
            .is_none()
    );
}

#[test]
fn message_ref_returns_digest_and_length() {
    let (_root, catalog) = new_catalog();
    let account = catalog.add_account(&ACCOUNT).unwrap();
    let folder = catalog.folder_record(account, "INBOX", "/").unwrap().id;
    let reference = MessageRef {
        digest: MessageDigest::from_bytes([4; 32]),
        length: 321,
    };
    let metadata = MessageMetadata::default();
    let text = MessageText::default();
    let batch = catalog.begin_batch().unwrap();
    let recorded = batch
        .record_message(&NewMessage {
            message_ref: &reference,
            metadata: &metadata,
            text: &text,
            indexed_at: 0,
        })
        .unwrap();
    batch
        .commit(
            folder,
            FolderMark {
                uid_validity: 1,
                uid_next: 2,
            },
        )
        .unwrap();

    assert_eq!(catalog.message_ref(recorded.id).unwrap(), Some(reference));
}

#[test]
fn message_ref_of_unknown_row_is_none() {
    let (_root, catalog) = new_catalog();

    assert_eq!(catalog.message_ref(MessageRowId::new(42)).unwrap(), None);
}

#[test]
fn create_oauth_account_writes_both_rows() {
    let (_root, catalog) = new_catalog();

    let id = catalog.create_oauth_account(&ACCOUNT, &tokens()).unwrap();

    assert!(catalog.account(id).unwrap().is_some());
    let stored = catalog.oauth_tokens(id).unwrap().unwrap();
    assert_eq!(stored.access_token.expose_secret(), "access");
}

#[test]
fn create_oauth_account_rolls_back_on_token_failure() {
    let (root, catalog) = new_catalog();
    let connection = Connection::open(root.path().join("catalog.db")).unwrap();
    connection.execute_batch("DROP TABLE oauth_tokens").unwrap();
    drop(connection);

    let result = catalog.create_oauth_account(&ACCOUNT, &tokens());

    assert!(result.is_err());
    assert_eq!(account_count(&root), 0);
}
