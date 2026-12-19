use super::{
    NewPlacement, PlacementOutcome, count_rows, message_ref, new_catalog, place, record,
    seed_account, seed_folder, text_with_body,
};
use crate::catalog::{FolderMark, SearchPage};
use crate::digest::MessageDigest;
use crate::tombstones::Tombstones;

#[test]
fn record_message_dedups_by_digest() {
    let (_root, catalog) = new_catalog();
    let reference = message_ref(1, 10);
    let batch = catalog.begin_batch().unwrap();

    let first = record(&batch, &reference, &text_with_body("alpha"));
    let second = record(&batch, &reference, &text_with_body("alpha"));

    assert_eq!(first.id, second.id);
    assert!(first.added);
    assert!(!second.added);
    assert_eq!(count_rows(&catalog, "messages"), 1);
}

#[test]
fn message_id_finds_a_recorded_digest() {
    let (_root, catalog) = new_catalog();
    let reference = message_ref(2, 10);
    let batch = catalog.begin_batch().unwrap();

    let before = batch.message_id(&reference.digest).unwrap();
    let recorded = record(&batch, &reference, &text_with_body("alpha"));
    let after = batch.message_id(&reference.digest).unwrap();

    assert_eq!(before, None);
    assert_eq!(after, Some(recorded.id));
}

#[test]
fn record_message_indexes_text() {
    let (_root, catalog) = new_catalog();
    let folder = seed_folder(&catalog, "INBOX");
    let reference = message_ref(3, 10);
    let batch = catalog.begin_batch().unwrap();
    record(&batch, &reference, &text_with_body("zeppelin"));
    batch
        .commit(
            folder,
            FolderMark {
                uid_validity: 1,
                uid_next: 2,
            },
        )
        .unwrap();

    let found = catalog
        .search()
        .search(
            "zeppelin",
            SearchPage {
                offset: 0,
                limit: 10,
            },
        )
        .unwrap();

    assert_eq!(found.messages, [reference]);
}

#[test]
fn zero_length_message_is_recorded() {
    let (_root, catalog) = new_catalog();
    let folder = seed_folder(&catalog, "INBOX");
    let batch = catalog.begin_batch().unwrap();

    let recorded = record(&batch, &message_ref(4, 0), &text_with_body(""));
    let outcome = place(&batch, recorded.id, folder, (1, 1));

    assert_eq!(outcome, PlacementOutcome::Added);
    let length: i64 = catalog
        .connection()
        .query_row("SELECT length FROM messages", [], |row| row.get(0))
        .unwrap();
    assert_eq!(length, 0);
    assert_eq!(count_rows(&catalog, "messages"), 1);
    assert_eq!(count_rows(&catalog, "placements"), 1);
}

#[test]
fn same_message_two_uids_gives_two_placements() {
    let (_root, catalog) = new_catalog();
    let folder = seed_folder(&catalog, "INBOX");
    let batch = catalog.begin_batch().unwrap();
    let recorded = record(&batch, &message_ref(5, 10), &text_with_body("alpha"));

    let first = place(&batch, recorded.id, folder, (1, 1));
    let second = place(&batch, recorded.id, folder, (2, 1));

    assert_eq!(first, PlacementOutcome::Added);
    assert_eq!(second, PlacementOutcome::Added);
    assert_eq!(count_rows(&catalog, "placements"), 2);
}

#[test]
fn same_message_two_folders_gives_one_row_and_two_placements() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);
    let inbox = catalog.folder_record(account, "INBOX", "/").unwrap().id;
    let archive = catalog.folder_record(account, "Archive", "/").unwrap().id;
    let reference = message_ref(6, 10);
    let batch = catalog.begin_batch().unwrap();

    let in_inbox = record(&batch, &reference, &text_with_body("alpha"));
    let in_archive = record(&batch, &reference, &text_with_body("alpha"));
    place(&batch, in_inbox.id, inbox, (1, 1));
    place(&batch, in_archive.id, archive, (1, 1));

    assert_eq!(in_inbox.id, in_archive.id);
    assert_eq!(count_rows(&catalog, "messages"), 1);
    assert_eq!(count_rows(&catalog, "placements"), 2);
}

#[test]
fn placement_upsert_reports_updated() {
    let (_root, catalog) = new_catalog();
    let folder = seed_folder(&catalog, "INBOX");
    let batch = catalog.begin_batch().unwrap();
    let recorded = record(&batch, &message_ref(7, 10), &text_with_body("alpha"));
    place(&batch, recorded.id, folder, (1, 1));
    let flags = [String::from("\\Seen")];

    let outcome = batch
        .record_placement(&NewPlacement {
            message: recorded.id,
            folder,
            uid: 1,
            uid_validity: 1,
            flags: &flags,
            fetched_at: 5,
        })
        .unwrap();

    assert_eq!(outcome, PlacementOutcome::Updated);
    assert_eq!(count_rows(&catalog, "placements"), 1);
    let stored_flags: String = catalog
        .connection()
        .query_row("SELECT flags FROM placements", [], |row| row.get(0))
        .unwrap();
    assert_eq!(stored_flags, "[\"\\\\Seen\"]");
}

#[test]
fn dropped_batch_rolls_back() {
    let (_root, catalog) = new_catalog();
    let account = super::seed_account(&catalog);
    let folder = catalog.folder_record(account, "INBOX", "/").unwrap();
    let batch = catalog.begin_batch().unwrap();
    record(&batch, &message_ref(8, 10), &text_with_body("alpha"));

    drop(batch);

    assert_eq!(count_rows(&catalog, "messages"), 0);
    let reread = catalog.folder_record(account, "INBOX", "/").unwrap();
    assert_eq!(reread.mark, folder.mark);
}

#[test]
fn commit_writes_mark_with_rows() {
    let (_root, catalog) = new_catalog();
    let account = super::seed_account(&catalog);
    let folder = catalog.folder_record(account, "INBOX", "/").unwrap().id;
    let batch = catalog.begin_batch().unwrap();
    let recorded = record(&batch, &message_ref(9, 10), &text_with_body("alpha"));
    place(&batch, recorded.id, folder, (1, 7));
    let mark = FolderMark {
        uid_validity: 7,
        uid_next: 51,
    };

    batch.commit(folder, mark).unwrap();

    assert_eq!(
        catalog.folder_record(account, "INBOX", "/").unwrap().mark,
        mark
    );
    assert_eq!(count_rows(&catalog, "messages"), 1);
    assert_eq!(count_rows(&catalog, "placements"), 1);
}

#[test]
fn batch_tombstones_see_catalog_tombstones() {
    let (_root, catalog) = new_catalog();
    let digest = MessageDigest::from_bytes([10; 32]);
    catalog.tombstones().insert(digest).unwrap();

    let batch = catalog.begin_batch().unwrap();

    assert!(batch.tombstones().contains(&digest).unwrap());
}

#[test]
fn tombstoned_message_gets_no_placement_and_mark_still_commits() {
    let (_root, catalog) = new_catalog();
    let account = super::seed_account(&catalog);
    let folder = catalog.folder_record(account, "INBOX", "/").unwrap().id;
    let tombstoned = MessageDigest::from_bytes([11; 32]);
    catalog.tombstones().insert(tombstoned).unwrap();
    let batch = catalog.begin_batch().unwrap();
    let mark = FolderMark {
        uid_validity: 1,
        uid_next: 3,
    };

    assert!(batch.tombstones().contains(&tombstoned).unwrap());
    batch.commit(folder, mark).unwrap();

    assert_eq!(count_rows(&catalog, "placements"), 0);
    assert_eq!(
        catalog.folder_record(account, "INBOX", "/").unwrap().mark,
        mark
    );
}

#[test]
fn busy_timeout_is_5000() {
    let (_root, catalog) = new_catalog();

    let timeout: i64 = catalog
        .connection()
        .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
        .unwrap();

    assert_eq!(timeout, 5000);
}
