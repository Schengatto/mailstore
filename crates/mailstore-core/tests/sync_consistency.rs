#[cfg(test)]
mod support;

use std::io::Read;
use std::time::{Duration, Instant};

use mailstore_imap::{ArchiveSink, FetchedMessage, Folder, FolderCursor, FolderKey, SyncOutcome};
use mailstore_imap_fake::read_only_violations;
use mailstore_store::{Catalog, FolderId, FolderMark};
use support::{
    Archive, account_with, inbox_with_messages, numbered_message, plaintext_session,
    run_cancelling_at, run_sync, start_server,
};

const MESSAGE_COUNT: u32 = 120;
const CANCEL_AT: usize = 60;

const DUPLICATE_DIGESTS_SQL: &str =
    "SELECT count(*) FROM (SELECT digest FROM messages GROUP BY digest HAVING count(*) > 1)";
const MULTI_PLACED_SQL: &str = "SELECT count(*) FROM (SELECT message_id FROM placements GROUP BY message_id HAVING count(*) > 1)";
const ORPHAN_PLACEMENTS_SQL: &str =
    "SELECT count(*) FROM placements WHERE message_id NOT IN (SELECT id FROM messages)";

fn inbox_folder() -> Folder {
    Folder {
        name: "INBOX".to_owned(),
        delimiter: Some("/".to_owned()),
        selectable: true,
    }
}

#[tokio::test]
async fn uid_validity_change_adds_no_blobs_and_one_placement_per_message() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let mut sink = archive.sink();
    let before = start_server(account_with([inbox_with_messages(7, 1..=3)])).await;
    run_sync(&before, &mut sink).await;
    let blobs_before = archive.blob_count();
    let renumbered = start_server(account_with([inbox_with_messages(8, 1..=3)])).await;

    let report = run_sync(&renumbered, &mut sink).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(report.messages_added, 0);
    assert_eq!(archive.blob_count(), blobs_before);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 3);
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 3);
    assert_eq!(archive.count(MULTI_PLACED_SQL), 0);
    assert_eq!(
        archive.count("SELECT count(*) FROM placements WHERE uid_validity = 8"),
        3
    );
    assert_eq!(archive.folder_mark("INBOX"), (8, 4));
}

#[tokio::test]
async fn empty_folder_with_changed_uid_validity_saves_the_new_mark() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let mut sink = archive.sink();
    let before = start_server(account_with([inbox_with_messages(7, 1..=2)])).await;
    run_sync(&before, &mut sink).await;
    let emptied = start_server(account_with([inbox_with_messages(9, [])])).await;

    let report = run_sync(&emptied, &mut sink).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(archive.folder_mark("INBOX").0, 9);
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 2);
}

#[tokio::test]
async fn cancel_mid_folder_leaves_consistent_catalog() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let mut sink = archive.sink();
    let account = account_with([inbox_with_messages(7, 1..=MESSAGE_COUNT)]);

    let cancelled =
        run_cancelling_at(&start_server(account.clone()).await, &mut sink, CANCEL_AT).await;

    assert_eq!(cancelled.outcome, SyncOutcome::Cancelled);
    assert_eq!(archive.count(ORPHAN_PLACEMENTS_SQL), 0);
    for message_ref in archive.message_refs() {
        let mut content = Vec::new();
        archive
            .blobs
            .open(&message_ref)
            .unwrap()
            .read_to_end(&mut content)
            .unwrap();
        assert_eq!(content.len() as u64, message_ref.length);
    }
    assert_eq!(archive.folder_mark("INBOX").1, 61);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 60);

    let resumed = run_sync(&start_server(account).await, &mut sink).await;

    assert_eq!(resumed.outcome, SyncOutcome::Completed);
    assert_eq!(resumed.messages_added, 60);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 120);
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 120);
    assert_eq!(archive.count(DUPLICATE_DIGESTS_SQL), 0);
    assert_eq!(archive.folder_mark("INBOX"), (7, 121));
}

#[tokio::test]
async fn read_only_invariant_through_catalog_sink() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let server = start_server(account_with([inbox_with_messages(7, 1..=3)])).await;

    let report = run_sync(&server, &mut archive.sink()).await;

    assert_eq!(report.outcome, SyncOutcome::Completed);
    assert_eq!(
        read_only_violations(&server.commands()),
        Vec::<String>::new()
    );
}

#[test]
fn cursor_of_another_folder_is_rejected_and_drops_the_open_batch() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let mut sink = archive.sink();
    let cursor = sink.folder_cursor(&inbox_folder()).unwrap();
    let message = FetchedMessage {
        uid: 1,
        flags: Vec::new(),
        raw: numbered_message(1),
    };
    sink.archive_message(&cursor, &message).unwrap();
    let foreign = FolderCursor {
        folder: FolderKey(cursor.folder.0 + 1),
        ..cursor
    };

    let rejected = sink.archive_message(&foreign, &message);
    let committed = sink.commit_batch(&cursor);

    assert!(rejected.is_err());
    assert!(committed.is_ok());
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 0);
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 0);
}

#[test]
fn no_write_lock_held_between_batches() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let vault = session.unlocked().unwrap();
    let archive = Archive::create(root.path(), vault);
    let mut sink = archive.sink();
    let cursor = sink.folder_cursor(&inbox_folder()).unwrap();
    let message = FetchedMessage {
        uid: 1,
        flags: Vec::new(),
        raw: numbered_message(1),
    };
    sink.archive_message(&cursor, &message).unwrap();
    let other_connection = Catalog::open(root.path(), vault.catalog_key()).unwrap();

    let started = Instant::now();
    let batch = other_connection.begin_batch().unwrap();
    batch
        .commit(
            FolderId::new(cursor.folder.0),
            FolderMark {
                uid_validity: 9,
                uid_next: 9,
            },
        )
        .unwrap();

    assert!(started.elapsed() < Duration::from_millis(100));
    sink.commit_batch(&cursor).unwrap();
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 1);
}

#[test]
fn archiving_before_any_folder_is_opened_is_rejected() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let archive = Archive::create(root.path(), session.unlocked().unwrap());
    let mut sink = archive.sink();
    let cursor = FolderCursor {
        folder: FolderKey(1),
        uid_validity: 7,
        uid_next: 1,
    };
    let message = FetchedMessage {
        uid: 1,
        flags: Vec::new(),
        raw: numbered_message(1),
    };

    assert!(sink.archive_message(&cursor, &message).is_err());
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 0);
}
