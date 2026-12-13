use tempfile::TempDir;

use super::{MessageText, SearchPage, SearchResults};
use crate::catalog::{Catalog, CatalogKey};
use crate::digest::MessageDigest;

mod encrypted_catalog;
mod hostile_queries;
mod indexing;
mod ranking_and_paging;
mod rebuild;
mod summaries;

fn new_catalog() -> (TempDir, Catalog<'static>) {
    let root = tempfile::tempdir().expect("temp dir");
    let catalog = Catalog::create(root.path(), CatalogKey::Plaintext).expect("create catalog");
    (root, catalog)
}

fn seed_message(catalog: &Catalog<'_>, number: u32, length: u32) -> MessageDigest {
    let mut bytes = [0u8; 32];
    bytes[..4].copy_from_slice(&number.to_be_bytes());
    catalog
        .connection()
        .execute(
            "INSERT INTO messages (digest, length, indexed_at) VALUES (?1, ?2, 0)",
            rusqlite::params![bytes.as_slice(), length],
        )
        .expect("seed message");
    MessageDigest::from_bytes(bytes)
}

fn set_catalog_headers(catalog: &Catalog<'_>, digest: &MessageDigest, subject: &str, sender: &str) {
    catalog
        .connection()
        .execute(
            "UPDATE messages SET subject = ?2, from_address = ?3 WHERE digest = ?1",
            rusqlite::params![digest.as_bytes().as_slice(), subject, sender],
        )
        .expect("set catalog headers");
}

fn text(subject: &str, body_text: &str) -> MessageText {
    MessageText {
        subject: subject.to_owned(),
        body_text: body_text.to_owned(),
        ..MessageText::default()
    }
}

fn first_page(limit: u32) -> SearchPage {
    SearchPage { offset: 0, limit }
}

fn digests(results: &SearchResults) -> Vec<MessageDigest> {
    results.messages.iter().map(|found| found.digest).collect()
}

fn fts_integrity_check(catalog: &Catalog<'_>) -> rusqlite::Result<usize> {
    catalog.connection().execute(
        "INSERT INTO message_fts (message_fts, rank) VALUES ('integrity-check', 1)",
        [],
    )
}

fn assert_fts_integrity(catalog: &Catalog<'_>) {
    fts_integrity_check(catalog).expect("fts integrity check");
}
