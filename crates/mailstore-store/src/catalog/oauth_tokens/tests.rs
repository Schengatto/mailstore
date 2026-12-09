use std::fs;

use secrecy::{ExposeSecret, SecretBox, SecretString};
use tempfile::TempDir;

use super::OAuthTokenRecord;
use crate::catalog::{AccountId, CATALOG_FILE, Catalog, CatalogKey, NewAccount};

const ACCESS_CANARY: &str = "access-canary-8f3a91c27d4e";
const REFRESH_CANARY: &str = "refresh-canary-5b72e0a96c1d";

fn new_catalog() -> (TempDir, Catalog<'static>) {
    let root = tempfile::tempdir().unwrap();
    let catalog = Catalog::create(root.path(), CatalogKey::Plaintext).unwrap();
    (root, catalog)
}

fn seed_account(catalog: &Catalog<'_>) -> AccountId {
    catalog
        .add_account(&NewAccount {
            provider_id: "outlook",
            display_name: "Work",
            kind: "imap",
            host: "outlook.office365.com",
            port: 993,
            use_tls: true,
            username: "user@example.test",
        })
        .unwrap()
}

fn record(access: &str, refresh: Option<&str>, expires_at: Option<i64>) -> OAuthTokenRecord {
    OAuthTokenRecord::new(
        SecretString::from(access),
        refresh.map(SecretString::from),
        expires_at,
        "mail offline_access".to_owned(),
    )
}

fn refresh_of(tokens: &OAuthTokenRecord) -> Option<&str> {
    tokens.refresh_token.as_ref().map(|token| token.expose_secret())
}

#[test]
fn saves_and_loads_tokens() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);

    catalog
        .save_oauth_tokens(account, &record("access-1", Some("refresh-1"), Some(1_800_000_000)))
        .unwrap();
    let loaded = catalog.oauth_tokens(account).unwrap().unwrap();

    assert_eq!(loaded.access_token.expose_secret(), "access-1");
    assert_eq!(refresh_of(&loaded), Some("refresh-1"));
    assert_eq!(loaded.expires_at, Some(1_800_000_000));
    assert_eq!(loaded.scope, "mail offline_access");
}

#[test]
fn replaces_tokens_on_rotation() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);
    catalog
        .save_oauth_tokens(account, &record("access-1", Some("refresh-1"), Some(10)))
        .unwrap();

    catalog
        .save_oauth_tokens(account, &record("access-2", Some("refresh-2"), Some(20)))
        .unwrap();
    let loaded = catalog.oauth_tokens(account).unwrap().unwrap();

    assert_eq!(loaded.access_token.expose_secret(), "access-2");
    assert_eq!(refresh_of(&loaded), Some("refresh-2"));
    assert_eq!(loaded.expires_at, Some(20));
    let rows: i64 = catalog
        .connection()
        .query_row("SELECT count(*) FROM oauth_tokens", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1);
}

#[test]
fn stores_missing_refresh_token_and_expiry_as_null() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);

    catalog
        .save_oauth_tokens(account, &record("access-1", None, None))
        .unwrap();
    let loaded = catalog.oauth_tokens(account).unwrap().unwrap();

    assert_eq!(refresh_of(&loaded), None);
    assert_eq!(loaded.expires_at, None);
    let nulls: i64 = catalog
        .connection()
        .query_row(
            "SELECT count(*) FROM oauth_tokens WHERE refresh_token IS NULL AND expires_at IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(nulls, 1);
}

#[test]
fn returns_none_without_tokens() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);

    assert!(catalog.oauth_tokens(account).unwrap().is_none());
}

#[test]
fn delete_reports_whether_a_row_existed() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);
    catalog
        .save_oauth_tokens(account, &record("access-1", None, None))
        .unwrap();

    assert!(catalog.delete_oauth_tokens(account).unwrap());
    assert!(!catalog.delete_oauth_tokens(account).unwrap());
    assert!(catalog.oauth_tokens(account).unwrap().is_none());
}

#[test]
fn deleting_the_account_deletes_its_tokens() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);
    catalog
        .save_oauth_tokens(account, &record("access-1", Some("refresh-1"), None))
        .unwrap();

    catalog
        .connection()
        .execute("DELETE FROM accounts WHERE id = ?1", [account.get()])
        .unwrap();

    assert!(catalog.oauth_tokens(account).unwrap().is_none());
}

#[test]
fn encrypted_catalog_file_has_no_token_bytes() {
    let root = tempfile::tempdir().unwrap();
    let key = SecretBox::new(Box::new([7_u8; 32]));
    let catalog = Catalog::create(root.path(), CatalogKey::Encrypted(&key)).unwrap();
    let account = seed_account(&catalog);
    catalog
        .save_oauth_tokens(account, &record(ACCESS_CANARY, Some(REFRESH_CANARY), Some(1)))
        .unwrap();
    assert!(catalog.oauth_tokens(account).unwrap().is_some());
    drop(catalog);

    let mut scanned = 0;
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let path = root.path().join(format!("{CATALOG_FILE}{suffix}"));
        let Ok(bytes) = fs::read(path) else { continue };
        scanned += 1;
        assert!(!contains(&bytes, ACCESS_CANARY.as_bytes()));
        assert!(!contains(&bytes, REFRESH_CANARY.as_bytes()));
    }
    assert!(scanned >= 1);
}

#[test]
fn record_debug_hides_tokens() {
    let rendered = format!("{:?}", record(ACCESS_CANARY, Some(REFRESH_CANARY), Some(1)));

    assert!(!rendered.contains(ACCESS_CANARY));
    assert!(!rendered.contains(REFRESH_CANARY));
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}
