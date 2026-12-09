use std::fs;
use std::path::Path;

use secrecy::SecretBox;

use super::{ACCESS_CANARY, REFRESH_CANARY, record, seed_account};
use crate::catalog::{CATALOG_FILE, Catalog, CatalogKey};

const CATALOG_FILE_SUFFIXES: [&str; 4] = ["", "-journal", "-wal", "-shm"];

struct Scan {
    files_read: usize,
    access_found: bool,
    refresh_found: bool,
}

fn store_canaries_then_scan(key: CatalogKey<'_>) -> Scan {
    let root = tempfile::tempdir().unwrap();
    let catalog = Catalog::create(root.path(), key).unwrap();
    let account = seed_account(&catalog);
    catalog
        .save_oauth_tokens(
            account,
            &record(ACCESS_CANARY, Some(REFRESH_CANARY), Some(1)),
        )
        .unwrap();
    assert!(catalog.oauth_tokens(account).unwrap().is_some());
    drop(catalog);
    scan_catalog_files(root.path())
}

fn scan_catalog_files(directory: &Path) -> Scan {
    let mut scan = Scan {
        files_read: 0,
        access_found: false,
        refresh_found: false,
    };
    for suffix in CATALOG_FILE_SUFFIXES {
        let Ok(bytes) = fs::read(directory.join(format!("{CATALOG_FILE}{suffix}"))) else {
            continue;
        };
        scan.files_read += 1;
        scan.access_found |= contains(&bytes, ACCESS_CANARY.as_bytes());
        scan.refresh_found |= contains(&bytes, REFRESH_CANARY.as_bytes());
    }
    scan
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn encrypted_catalog_file_has_no_token_bytes() {
    let key = SecretBox::new(Box::new([7_u8; 32]));

    let scan = store_canaries_then_scan(CatalogKey::Encrypted(&key));

    assert!(scan.files_read >= 1);
    assert!(!scan.access_found);
    assert!(!scan.refresh_found);
}

#[test]
fn plaintext_catalog_file_exposes_token_bytes() {
    let scan = store_canaries_then_scan(CatalogKey::Plaintext);

    assert!(scan.files_read >= 1);
    assert!(scan.access_found);
    assert!(scan.refresh_found);
}
