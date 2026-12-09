use std::collections::HashSet;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::*;
use crate::blob_store::{BLOBS_DIR, BlobStore};
use crate::catalog::search::TextExtractor;
use crate::error::StoreError;
use crate::message_ref::MessageRef;
use crate::sealing::BlobSealing;
use crate::tombstones::MemoryTombstones;

const MESSAGE_BYTES: &str = "Hello quarterly body\nATTACHMENT:spreadsheet totals\nmore words";

struct LineExtractor;

impl TextExtractor for LineExtractor {
    fn extract(&self, message: &mut dyn Read) -> io::Result<MessageText> {
        let mut content = String::new();
        message.read_to_string(&mut content)?;
        let mut extracted = MessageText::default();
        for line in content.lines() {
            match line.strip_prefix("ATTACHMENT:") {
                Some(attachment) => extracted
                    .attachments_text
                    .push_str(&format!("{attachment}\n")),
                None => extracted.body_text.push_str(&format!("{line}\n")),
            }
        }
        Ok(extracted)
    }
}

struct SilentExtractor;

impl TextExtractor for SilentExtractor {
    fn extract(&self, _message: &mut dyn Read) -> io::Result<MessageText> {
        Ok(MessageText::default())
    }
}

struct SwallowingExtractor;

impl TextExtractor for SwallowingExtractor {
    fn extract(&self, message: &mut dyn Read) -> io::Result<MessageText> {
        let mut buffer = [0u8; 8];
        let _ = message.read(&mut buffer);
        Ok(MessageText::default())
    }
}

fn blob_files(archive_root: &Path) -> HashSet<PathBuf> {
    let mut found = HashSet::new();
    let mut pending = vec![archive_root.join(BLOBS_DIR)];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for path in entries.map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "msb") {
                found.insert(path);
            }
        }
    }
    found
}

struct StoredBlob {
    message: MessageRef,
    path: PathBuf,
}

struct Archive {
    root: TempDir,
    catalog: Catalog<'static>,
    blobs: BlobStore<'static>,
}

fn archive() -> Archive {
    let (root, catalog) = new_catalog();
    let blobs = BlobStore::new(root.path(), BlobSealing::Plaintext);
    Archive {
        root,
        catalog,
        blobs,
    }
}

fn store_message(archive: &Archive, content: &str, subject: &str, sender: &str) -> StoredBlob {
    let before = blob_files(archive.root.path());
    let stored = archive
        .blobs
        .put(content.as_bytes(), &MemoryTombstones::default())
        .unwrap();
    let message = *stored.message_ref();
    let path = blob_files(archive.root.path())
        .difference(&before)
        .next()
        .unwrap()
        .clone();
    archive
        .catalog
        .connection()
        .execute(
            "INSERT INTO messages (digest, length, subject, from_address, indexed_at)
             VALUES (?1, ?2, ?3, ?4, 0)",
            rusqlite::params![
                message.digest.as_bytes().as_slice(),
                message.length as i64,
                subject,
                sender
            ],
        )
        .unwrap();
    StoredBlob { message, path }
}

fn corrupt(blob: &StoredBlob) {
    let mut bytes = std::fs::read(&blob.path).unwrap();
    bytes[0] ^= 0xFF;
    std::fs::write(&blob.path, bytes).unwrap();
}

fn found(archive: &Archive, query: &str) -> Vec<MessageRef> {
    archive
        .catalog
        .search()
        .search(query, first_page(10))
        .unwrap()
        .messages
}

#[test]
fn body_and_attachment_text_are_searchable_after_rebuild() {
    let archive = archive();
    let blob = store_message(&archive, MESSAGE_BYTES, "Greeting", "bob@example.org");

    let report = archive
        .catalog
        .search()
        .rebuild(&archive.blobs, &LineExtractor)
        .unwrap();

    assert_eq!((report.indexed, report.fallbacks), (1, 0));
    assert!(report.failures.is_empty());
    assert_eq!(found(&archive, "quarterly"), [blob.message]);
    assert_eq!(found(&archive, "spreadsheet"), [blob.message]);
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn rebuild_through_a_trait_object_keeps_the_catalog_subject_and_sender() {
    let archive = archive();
    let blob = store_message(&archive, MESSAGE_BYTES, "Greeting", "bob@example.org");
    let extractor: &dyn TextExtractor = &LineExtractor;

    let report = archive
        .catalog
        .search()
        .rebuild(&archive.blobs, extractor)
        .unwrap();

    assert_eq!(report.indexed, 1);
    assert_eq!(found(&archive, "greeting"), [blob.message]);
    assert_eq!(found(&archive, "bob"), [blob.message]);
    assert_eq!(found(&archive, "quarterly"), [blob.message]);
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn rebuild_of_an_empty_catalog_reports_nothing() {
    let archive = archive();

    let report = archive
        .catalog
        .search()
        .rebuild(&archive.blobs, &LineExtractor)
        .unwrap();

    assert_eq!((report.indexed, report.fallbacks), (0, 0));
    assert!(report.failures.is_empty());
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn rebuild_restores_the_text_of_a_removed_message() {
    let archive = archive();
    let blob = store_message(&archive, MESSAGE_BYTES, "Greeting", "bob@example.org");
    let search = archive.catalog.search();
    search.rebuild(&archive.blobs, &LineExtractor).unwrap();
    search.remove(&blob.message.digest).unwrap();
    assert!(found(&archive, "quarterly").is_empty());

    search.rebuild(&archive.blobs, &LineExtractor).unwrap();

    assert_eq!(found(&archive, "quarterly"), [blob.message]);
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn rebuild_twice_gives_the_same_results() {
    let archive = archive();
    store_message(&archive, MESSAGE_BYTES, "Greeting", "bob@example.org");
    store_message(&archive, "second quarterly note", "Note", "eve@example.org");
    let search = archive.catalog.search();

    search.rebuild(&archive.blobs, &LineExtractor).unwrap();
    let after_first = found(&archive, "quarterly");
    let second = search.rebuild(&archive.blobs, &LineExtractor).unwrap();

    assert_eq!(second.indexed, 2);
    assert_eq!(found(&archive, "quarterly"), after_first);
    assert_eq!(after_first.len(), 2);
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn corrupt_blob_is_reported_and_old_text_stays_searchable() {
    let archive = archive();
    let blob = store_message(&archive, MESSAGE_BYTES, "Greeting", "bob@example.org");
    let search = archive.catalog.search();
    search
        .index(&blob.message.digest, &text("oldsubject", ""))
        .unwrap();
    corrupt(&blob);

    let report = search.rebuild(&archive.blobs, &LineExtractor).unwrap();

    assert_eq!((report.indexed, report.fallbacks), (0, 0));
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].message, blob.message);
    assert_eq!(found(&archive, "oldsubject"), [blob.message]);
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn missing_blob_is_reported_and_old_text_stays_searchable() {
    let archive = archive();
    let blob = store_message(&archive, MESSAGE_BYTES, "Greeting", "bob@example.org");
    let search = archive.catalog.search();
    search
        .index(&blob.message.digest, &text("oldsubject", ""))
        .unwrap();
    std::fs::remove_file(&blob.path).unwrap();

    let report = search.rebuild(&archive.blobs, &LineExtractor).unwrap();

    assert_eq!(report.failures.len(), 1);
    assert!(matches!(report.failures[0].error, StoreError::Io(_)));
    assert_eq!(found(&archive, "oldsubject"), [blob.message]);
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn failed_message_without_a_text_row_gets_the_fallback_row() {
    let archive = archive();
    let blob = store_message(
        &archive,
        MESSAGE_BYTES,
        "Budget review",
        "alice@example.org",
    );
    archive
        .catalog
        .connection()
        .execute("DELETE FROM message_text", [])
        .unwrap();
    corrupt(&blob);

    let report = archive
        .catalog
        .search()
        .rebuild(&archive.blobs, &LineExtractor)
        .unwrap();

    assert_eq!((report.indexed, report.fallbacks), (0, 1));
    assert_eq!(found(&archive, "budget"), [blob.message]);
    assert_eq!(found(&archive, "alice"), [blob.message]);
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn failed_message_with_a_text_row_gets_no_fallback() {
    let archive = archive();
    let blob = store_message(
        &archive,
        MESSAGE_BYTES,
        "Budget review",
        "alice@example.org",
    );
    let search = archive.catalog.search();
    search
        .index(&blob.message.digest, &text("oldsubject", ""))
        .unwrap();
    std::fs::remove_file(&blob.path).unwrap();

    let report = search.rebuild(&archive.blobs, &LineExtractor).unwrap();

    assert_eq!(report.fallbacks, 0);
    assert!(found(&archive, "budget").is_empty());
}

#[test]
fn extractor_that_reads_nothing_still_verifies_the_blob() {
    let archive = archive();
    let healthy = store_message(&archive, "healthy message", "Healthy", "a@example.org");
    let damaged = store_message(&archive, MESSAGE_BYTES, "Damaged", "b@example.org");
    corrupt(&damaged);

    let report = archive
        .catalog
        .search()
        .rebuild(&archive.blobs, &SilentExtractor)
        .unwrap();

    assert_eq!(report.indexed, 1);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].message, damaged.message);
    assert_ne!(report.failures[0].message, healthy.message);
}

#[test]
fn catalog_failure_aborts_the_rebuild_and_rolls_back() {
    let archive = archive();
    let unindexed = store_message(&archive, MESSAGE_BYTES, "Greeting", "bob@example.org");
    let indexed = store_message(&archive, "other words", "Other", "eve@example.org");
    let connection = archive.catalog.connection();
    connection.execute("DELETE FROM message_text", []).unwrap();
    let search = archive.catalog.search();
    search
        .index(&indexed.message.digest, &text("oldsubject", ""))
        .unwrap();
    connection
        .execute_batch(
            "DROP TRIGGER message_text_after_update;
             CREATE TRIGGER message_text_after_update AFTER UPDATE ON message_text
             BEGIN SELECT raise(ABORT, 'boom'); END",
        )
        .unwrap();

    let outcome = search.rebuild(&archive.blobs, &LineExtractor);

    assert!(matches!(outcome, Err(StoreError::Catalog(_))));
    assert!(found(&archive, "quarterly").is_empty());
    assert_eq!(found(&archive, "oldsubject"), [indexed.message]);
    let unindexed_text_rows: i64 = connection
        .query_row(
            "SELECT count(*) FROM message_text
             JOIN messages ON messages.id = message_text.message_id
             WHERE messages.digest = ?1",
            [unindexed.message.digest.as_bytes().as_slice()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(unindexed_text_rows, 0);
}

#[test]
fn rebuild_removes_index_entries_that_bypassed_message_text() {
    let archive = archive();
    let blob = store_message(&archive, MESSAGE_BYTES, "Greeting", "bob@example.org");
    let search = archive.catalog.search();
    search.rebuild(&archive.blobs, &LineExtractor).unwrap();
    archive
        .catalog
        .connection()
        .execute(
            "INSERT INTO message_fts (rowid, subject)
             SELECT id, 'ghost' FROM messages WHERE digest = ?1",
            [blob.message.digest.as_bytes().as_slice()],
        )
        .unwrap();
    assert_eq!(found(&archive, "ghost"), [blob.message]);
    assert!(fts_integrity_check(&archive.catalog).is_err());

    search.rebuild(&archive.blobs, &LineExtractor).unwrap();

    assert!(found(&archive, "ghost").is_empty());
    assert_eq!(found(&archive, "quarterly"), [blob.message]);
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn valid_blob_with_foreign_content_is_reported_as_a_digest_mismatch() {
    let archive = archive();
    let donor = store_message(&archive, "donor message", "Donor", "a@example.org");
    let target = store_message(&archive, MESSAGE_BYTES, "Target", "b@example.org");
    let search = archive.catalog.search();
    search
        .index(&target.message.digest, &text("oldsubject", ""))
        .unwrap();
    std::fs::copy(&donor.path, &target.path).unwrap();

    let report = search.rebuild(&archive.blobs, &SilentExtractor).unwrap();

    assert_eq!(report.indexed, 1);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].message, target.message);
    assert!(matches!(
        report.failures[0].error,
        StoreError::DigestMismatch
    ));
    assert_eq!(found(&archive, "oldsubject"), [target.message]);
    assert_fts_integrity(&archive.catalog);
}

#[test]
fn extractor_that_swallows_read_errors_cannot_hide_a_corrupt_blob() {
    let archive = archive();
    let blob = store_message(&archive, MESSAGE_BYTES, "Greeting", "bob@example.org");
    let search = archive.catalog.search();
    search
        .index(&blob.message.digest, &text("oldsubject", ""))
        .unwrap();
    corrupt(&blob);

    let report = search
        .rebuild(&archive.blobs, &SwallowingExtractor)
        .unwrap();

    assert_eq!(report.indexed, 0);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(found(&archive, "oldsubject"), [blob.message]);
}

#[test]
fn extractor_that_swallows_a_digest_mismatch_cannot_hide_it() {
    let archive = archive();
    let donor = store_message(&archive, "donor message", "Donor", "a@example.org");
    let target = store_message(&archive, MESSAGE_BYTES, "Target", "b@example.org");
    std::fs::copy(&donor.path, &target.path).unwrap();

    let report = archive
        .catalog
        .search()
        .rebuild(&archive.blobs, &SwallowingExtractor)
        .unwrap();

    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].message, target.message);
}
