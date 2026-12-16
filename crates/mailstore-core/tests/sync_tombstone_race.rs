#[cfg(test)]
mod support;

use mailstore_imap::{ArchiveSink, FetchedMessage, Folder, FolderCursor};
use mailstore_store::{Catalog, MessageRowId, Tombstones};
use support::{Archive, digest_of, numbered_message, plaintext_session};

const UID_VALIDITY: u32 = 7;
const NEXT_UID: u32 = 3;

fn inbox_folder() -> Folder {
    Folder {
        name: "INBOX".to_owned(),
        delimiter: Some("/".to_owned()),
        selectable: true,
    }
}

fn fetched(uid: u32) -> FetchedMessage {
    FetchedMessage {
        uid,
        flags: Vec::new(),
        raw: numbered_message(1),
    }
}

fn advanced(cursor: FolderCursor) -> FolderCursor {
    FolderCursor {
        uid_validity: UID_VALIDITY,
        uid_next: NEXT_UID,
        ..cursor
    }
}

#[test]
fn tombstone_between_queue_and_flush_leaves_no_row_for_a_new_message() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let vault = session.unlocked().unwrap();
    let archive = Archive::create(root.path(), vault);
    let mut sink = archive.sink();
    let cursor = advanced(sink.folder_cursor(&inbox_folder()).unwrap());
    sink.archive_message(&cursor, &fetched(1)).unwrap();
    let other = Catalog::open(root.path(), vault.catalog_key()).unwrap();
    other
        .tombstones()
        .insert(digest_of(&numbered_message(1)))
        .unwrap();

    let committed = sink.commit_batch(&cursor);

    assert!(committed.is_ok());
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 0);
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 0);
    assert_eq!(
        archive.folder_mark("INBOX"),
        (i64::from(UID_VALIDITY), i64::from(NEXT_UID))
    );
}

#[test]
fn purge_between_queue_and_flush_of_a_known_message_adds_no_placement() {
    let scratch = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut session = plaintext_session(scratch.path());
    let vault = session.unlocked().unwrap();
    let archive = Archive::create(root.path(), vault);
    let mut sink = archive.sink();
    let cursor = advanced(sink.folder_cursor(&inbox_folder()).unwrap());
    sink.archive_message(&cursor, &fetched(1)).unwrap();
    sink.commit_batch(&cursor).unwrap();
    sink.archive_message(&cursor, &fetched(2)).unwrap();
    let row = MessageRowId::new(archive.count("SELECT id FROM messages"));
    let other = Catalog::open(root.path(), vault.catalog_key()).unwrap();
    other.purge_message(row).unwrap();

    let committed = sink.commit_batch(&cursor);

    assert!(committed.is_ok());
    assert_eq!(archive.count("SELECT count(*) FROM messages"), 0);
    assert_eq!(archive.count("SELECT count(*) FROM placements"), 0);
    assert_eq!(
        archive.folder_mark("INBOX"),
        (i64::from(UID_VALIDITY), i64::from(NEXT_UID))
    );
}
