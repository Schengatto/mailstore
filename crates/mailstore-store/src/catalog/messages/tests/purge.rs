use super::{Seed, add_message, folder_with_account, single_folder_catalog};
use crate::catalog::writes::tests::{count_rows, new_catalog, sample_account};
use crate::catalog::{Catalog, FolderId};
use crate::digest::MessageDigest;
use crate::tombstones::Tombstones;

fn count_where(catalog: &Catalog<'_>, sql: &str) -> i64 {
    catalog
        .connection()
        .query_row(sql, [], |row| row.get(0))
        .expect("count query")
}

fn placements_in(catalog: &Catalog<'_>, folder: FolderId) -> i64 {
    count_where(
        catalog,
        &format!(
            "SELECT count(*) FROM placements WHERE folder_id = {}",
            folder.get()
        ),
    )
}

fn digest_of(number: u8) -> MessageDigest {
    MessageDigest::from_bytes([number; 32])
}

#[test]
fn purging_a_message_tombstones_it_and_drops_its_index_entry() {
    let (_root, catalog, folder) = single_folder_catalog();
    let message = add_message(&catalog, &[(folder, 1)], &Seed::dated(1, Some(10)));
    assert_eq!(
        count_where(
            &catalog,
            "SELECT count(*) FROM message_fts WHERE message_fts MATCH 'body'"
        ),
        1
    );

    let purged = catalog.purge_message(message).unwrap();

    assert_eq!(purged, Some(digest_of(1)));
    assert!(catalog.tombstones().contains(&digest_of(1)).unwrap());
    assert_eq!(count_rows(&catalog, "messages"), 0);
    assert_eq!(count_rows(&catalog, "message_text"), 0);
    assert_eq!(count_rows(&catalog, "placements"), 0);
    assert_eq!(
        count_where(
            &catalog,
            "SELECT count(*) FROM message_fts WHERE message_fts MATCH 'body'"
        ),
        0
    );
}

#[test]
fn purging_a_missing_message_returns_none() {
    let (_root, catalog, folder) = single_folder_catalog();
    let message = add_message(&catalog, &[(folder, 1)], &Seed::dated(1, Some(10)));
    catalog.purge_message(message).unwrap();

    assert_eq!(catalog.purge_message(message).unwrap(), None);
    assert_eq!(count_rows(&catalog, "tombstones"), 1);
}

#[test]
fn purging_a_folder_keeps_messages_placed_elsewhere() {
    let (_root, catalog) = new_catalog();
    let folders = folder_with_account(&catalog, &["INBOX", "Archive"]);
    add_message(&catalog, &[(folders[0], 1)], &Seed::dated(1, Some(10)));
    add_message(
        &catalog,
        &[(folders[0], 2), (folders[1], 1)],
        &Seed::dated(2, Some(20)),
    );

    let purged = catalog.purge_folders(folders[0], false).unwrap();

    assert_eq!(purged, vec![digest_of(1)]);
    assert!(catalog.tombstones().contains(&digest_of(1)).unwrap());
    assert!(!catalog.tombstones().contains(&digest_of(2)).unwrap());
    assert_eq!(count_rows(&catalog, "tombstones"), 1);
    assert_eq!(count_rows(&catalog, "messages"), 1);
    assert_eq!(placements_in(&catalog, folders[0]), 0);
    assert_eq!(placements_in(&catalog, folders[1]), 1);
}

#[test]
fn purging_a_folder_covers_descendants_but_not_prefix_siblings() {
    let (_root, catalog) = new_catalog();
    let folders = folder_with_account(&catalog, &["Work", "Work/a", "Workshop"]);
    add_message(&catalog, &[(folders[0], 1)], &Seed::dated(1, Some(10)));
    add_message(&catalog, &[(folders[1], 1)], &Seed::dated(2, Some(20)));
    add_message(&catalog, &[(folders[2], 1)], &Seed::dated(3, Some(30)));

    let purged = catalog.purge_folders(folders[0], false).unwrap();

    assert_eq!(purged.len(), 2);
    assert!(purged.contains(&digest_of(1)) && purged.contains(&digest_of(2)));
    assert_eq!(placements_in(&catalog, folders[1]), 0);
    assert_eq!(placements_in(&catalog, folders[2]), 1);
    assert_eq!(count_rows(&catalog, "messages"), 1);
    assert_eq!(count_rows(&catalog, "tombstones"), 2);
}

#[test]
fn purging_contents_keeps_folder_rows() {
    let (_root, catalog) = new_catalog();
    let folders = folder_with_account(&catalog, &["Work", "Work/a"]);
    add_message(&catalog, &[(folders[0], 1)], &Seed::dated(1, Some(10)));
    add_message(&catalog, &[(folders[1], 4)], &Seed::dated(2, Some(20)));

    catalog.purge_folders(folders[0], false).unwrap();

    assert_eq!(count_rows(&catalog, "folders"), 2);
    assert_eq!(count_rows(&catalog, "placements"), 0);
    assert_eq!(
        count_where(&catalog, "SELECT min(uid_next) FROM folders"),
        2
    );
}

#[test]
fn deleting_folder_rows_removes_the_subtree_and_keeps_siblings() {
    let (_root, catalog) = new_catalog();
    let folders = folder_with_account(&catalog, &["Work", "Work/a", "Workshop"]);
    add_message(&catalog, &[(folders[1], 1)], &Seed::dated(1, Some(10)));
    add_message(&catalog, &[(folders[2], 1)], &Seed::dated(2, Some(20)));

    let purged = catalog.purge_folders(folders[0], true).unwrap();

    assert_eq!(purged, vec![digest_of(1)]);
    assert_eq!(count_rows(&catalog, "folders"), 1);
    assert_eq!(
        count_where(
            &catalog,
            &format!(
                "SELECT count(*) FROM folders WHERE id = {}",
                folders[2].get()
            )
        ),
        1
    );
    assert_eq!(placements_in(&catalog, folders[2]), 1);
}

#[test]
fn purging_an_unknown_folder_returns_nothing() {
    let (_root, catalog, folder) = single_folder_catalog();
    add_message(&catalog, &[(folder, 1)], &Seed::dated(1, Some(10)));

    let purged = catalog.purge_folders(FolderId::new(9_999), true).unwrap();

    assert!(purged.is_empty());
    assert_eq!(count_rows(&catalog, "messages"), 1);
    assert_eq!(count_rows(&catalog, "tombstones"), 0);
}

#[test]
fn purging_a_folder_leaves_the_same_path_of_another_account_untouched() {
    let (_root, catalog) = new_catalog();
    let first = folder_with_account(&catalog, &["Work"])[0];
    let other_account = catalog
        .add_account(&sample_account("other@example.test"))
        .unwrap();
    let other_root = catalog
        .folder_record(other_account, "Work", "/")
        .unwrap()
        .id;
    let other_child = catalog
        .folder_record(other_account, "Work/a", "/")
        .unwrap()
        .id;
    add_message(&catalog, &[(first, 1)], &Seed::dated(1, Some(10)));
    add_message(&catalog, &[(other_root, 1)], &Seed::dated(2, Some(20)));
    add_message(&catalog, &[(other_child, 1)], &Seed::dated(3, Some(30)));

    let purged = catalog.purge_folders(first, true).unwrap();

    assert_eq!(purged, vec![digest_of(1)]);
    assert!(!catalog.tombstones().contains(&digest_of(2)).unwrap());
    assert!(!catalog.tombstones().contains(&digest_of(3)).unwrap());
    assert_eq!(count_rows(&catalog, "tombstones"), 1);
    assert_eq!(count_rows(&catalog, "messages"), 2);
    assert_eq!(placements_in(&catalog, other_root), 1);
    assert_eq!(placements_in(&catalog, other_child), 1);
    assert_eq!(count_rows(&catalog, "folders"), 2);
    assert_eq!(
        count_where(
            &catalog,
            &format!(
                "SELECT count(*) FROM folders WHERE id IN ({}, {})",
                other_root.get(),
                other_child.get()
            )
        ),
        2
    );
}
