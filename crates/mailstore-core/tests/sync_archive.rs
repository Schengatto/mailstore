#[cfg(test)]
mod support;

use std::fs;

use mailstore_imap::SyncOutcome;
use mailstore_imap_fake::FakeFolder;
use mailstore_store::{MemoryTombstones, Tombstones};
use support::{
    Archive, account_with, digest_of, encrypted_session, files_under, inbox_with_messages,
    numbered_message, plaintext_session, run_sync, start_server,
};

const SHARED_MESSAGE: &[u8] = b"Subject: shared\r\n\r\nsame bytes everywhere\r\n";
const SECRET_SUBJECT: &str = "Quarterly secret plan";

fn sent_items() -> FakeFolder {
    (11..=12).fold(FakeFolder::new("Sent Items", 9), |folder, uid| {
        folder.with_message(uid, &numbered_message(uid))
    })
}

#[tokio::test]
async fn second_run_adds_no_blobs_or_rows() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let account = account_with([inbox_with_messages(7, 1..=3), sent_items()]);
    let mut sink = archive.sink();

    let first = run_sync(&start_server(account.clone()).await, &mut sink).await;
    let blobs_before = archive.blob_count();
    let messages_before = archive.count("SELECT count(*) FROM messages");
    let placements_before = archive.count("SELECT count(*) FROM placements");
    let second = run_sync(&start_server(account).await, &mut sink).await;

    assert_eq!(first.outcome, SyncOutcome::Completed);
    assert_eq!(first.messages_added, 5);
    assert_eq!(
        (blobs_before, messages_before, placements_before),
        (5, 5, 5)
    );
    assert_eq!(second.outcome, SyncOutcome::Completed);
    assert_eq!(second.messages_added, 0);
    assert_eq!(second.placements_added, 0);
    assert_eq!(archive.blob_count(), 5);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 5);
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 5);
}

#[tokio::test]
async fn same_bytes_in_two_folders_share_one_message() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let inbox = FakeFolder::new("INBOX", 7)
        .with_message(1, SHARED_MESSAGE)
        .with_message(2, SHARED_MESSAGE);
    let nested = FakeFolder::new("INBOX/Archivio 2024", 8).with_message(5, SHARED_MESSAGE);
    let server = start_server(account_with([inbox, nested])).await;

    let report = run_sync(&server, &mut archive.sink()).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(report.messages_added, 1);
    assert_eq!(report.placements_added, 3);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 1);
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 3);
    assert_eq!(archive.blob_count(), 1);
    assert_eq!(archive.folder_paths(), ["INBOX", "INBOX/Archivio 2024"]);
}

#[tokio::test]
async fn analyzer_runs_once_per_new_digest() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let inbox = FakeFolder::new("INBOX", 7)
        .with_message(1, SHARED_MESSAGE)
        .with_message(2, SHARED_MESSAGE)
        .with_message(3, &numbered_message(3));
    let nested = FakeFolder::new("INBOX/Archivio 2024", 8)
        .with_message(5, SHARED_MESSAGE)
        .with_message(6, &numbered_message(3));
    let account = account_with([inbox, nested]);
    let mut sink = archive.sink();

    run_sync(&start_server(account.clone()).await, &mut sink).await;

    assert_eq!(archive.count("SELECT count(*) FROM placements"), 5);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 2);
    assert_eq!(archive.analyzer.calls(), 2);

    run_sync(&start_server(account).await, &mut sink).await;

    assert_eq!(archive.analyzer.calls(), 2);
}

#[tokio::test]
async fn zero_byte_message_is_archived() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let inbox = FakeFolder::new("INBOX", 7)
        .with_message(1, b"")
        .with_message(2, &numbered_message(2));
    let server = start_server(account_with([inbox])).await;

    let report = run_sync(&server, &mut archive.sink()).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert!(report.skipped_messages.is_empty());
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 2);
    assert_eq!(
        archive.count("SELECT count(*) FROM messages WHERE length = 0"),
        1
    );
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 2);
    assert_eq!(archive.blob_count(), 2);
}

#[tokio::test]
async fn tombstoned_message_gets_no_placement() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let tombstoned = numbered_message(2);
    archive
        .catalog
        .tombstones()
        .insert(digest_of(&tombstoned))
        .unwrap();
    let server = start_server(account_with([inbox_with_messages(7, 1..=3)])).await;

    let first = run_sync(&server, &mut archive.sink()).await;
    let second = run_sync(
        &start_server(account_with([inbox_with_messages(7, 1..=3)])).await,
        &mut archive.sink(),
    )
    .await;

    assert_eq!(first.outcome, SyncOutcome::Completed);
    assert_eq!(first.messages_added, 2);
    assert_eq!(second.messages_added, 0);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 2);
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 2);
    assert_eq!(
        archive.count("SELECT count(*) FROM placements WHERE uid = 2"),
        0
    );
    assert_eq!(archive.blob_count(), 2);
    assert_eq!(archive.folder_mark("INBOX"), (7, 4));
}

fn secret_message() -> Vec<u8> {
    format!("Subject: {SECRET_SUBJECT}\r\n\r\nthe {SECRET_SUBJECT} body\r\n").into_bytes()
}

fn archive_holds_secret_bytes(root: &std::path::Path) -> bool {
    files_under(root).iter().any(|path| {
        let content = fs::read(path).unwrap();
        content
            .windows(SECRET_SUBJECT.len())
            .any(|window| window == SECRET_SUBJECT.as_bytes())
    })
}

#[tokio::test]
async fn encrypted_archive_holds_no_plaintext() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = encrypted_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let inbox = FakeFolder::new("INBOX", 7).with_message(1, &secret_message());
    let server = start_server(account_with([inbox])).await;

    let report = run_sync(&server, &mut archive.sink()).await;

    assert_eq!(report.messages_added, 1);
    assert_eq!(archive.blob_count(), 1);
    assert!(!files_under(root.path()).is_empty());
    assert!(!archive_holds_secret_bytes(root.path()));
}

#[tokio::test]
async fn plaintext_archive_holds_the_subject_bytes() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let inbox = FakeFolder::new("INBOX", 7).with_message(1, &secret_message());
    let server = start_server(account_with([inbox])).await;

    run_sync(&server, &mut archive.sink()).await;

    assert!(archive_holds_secret_bytes(root.path()));
}

#[tokio::test]
async fn completed_run_stamps_the_account_as_synced() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let server = start_server(account_with([inbox_with_messages(7, 1..=2)])).await;
    assert_eq!(
        archive.count("SELECT count(*) FROM accounts WHERE last_sync_at IS NOT NULL"),
        0
    );

    run_sync(&server, &mut archive.sink()).await;

    assert_eq!(
        archive.count("SELECT count(*) FROM accounts WHERE last_sync_at IS NOT NULL"),
        1
    );
}

#[tokio::test]
async fn orphan_blob_gets_its_catalog_row_without_a_second_blob() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let orphan = numbered_message(1);
    archive
        .blobs
        .put(orphan.as_slice(), &MemoryTombstones::default())
        .unwrap();
    assert_eq!(archive.blob_count(), 1);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 0);
    let server = start_server(account_with([inbox_with_messages(7, 1..=1)])).await;

    let report = run_sync(&server, &mut archive.sink()).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(report.messages_added, 1);
    assert_eq!(archive.blob_count(), 1);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 1);
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 1);
    let refs = archive.message_refs();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].digest, digest_of(&orphan));
}
