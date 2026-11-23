use tempfile::TempDir;

use super::{MessageText, SearchPage, SearchResults};
use crate::catalog::{Catalog, CatalogKey};
use crate::digest::MessageDigest;

mod hostile_queries;
mod indexing;
mod ranking_and_paging;
mod rebuild;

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
