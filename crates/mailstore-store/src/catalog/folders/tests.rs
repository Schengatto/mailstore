use crate::catalog::writes::tests::{
    message_ref, new_catalog, place, record, seed_account, text_with_body,
};
use crate::catalog::{AccountId, Catalog, FolderEntry, FolderId, FolderMark};

fn seed_tree(catalog: &Catalog<'_>, delimiter: &str, paths: &[&str]) -> (AccountId, Vec<FolderId>) {
    let account = seed_account(catalog);
    let ids = paths
        .iter()
        .map(|path| catalog.folder_record(account, path, delimiter).unwrap().id)
        .collect();
    (account, ids)
}

fn place_new_message(catalog: &Catalog<'_>, folder: FolderId, number: u8) {
    let batch = catalog.begin_batch().unwrap();
    let recorded = record(&batch, &message_ref(number, 10), &text_with_body("body"));
    place(&batch, recorded.id, folder, (u32::from(number), 1));
    batch
        .commit(
            folder,
            FolderMark {
                uid_validity: 1,
                uid_next: u32::from(number) + 1,
            },
        )
        .unwrap();
}

#[test]
fn folders_are_listed_by_path_with_display_names() {
    let (_root, catalog) = new_catalog();
    let (account, ids) = seed_tree(&catalog, "/", &["Sent", "Archive", "INBOX"]);
    catalog
        .set_folder_display_name(ids[0], Some("Posta inviata"))
        .unwrap();

    let folders = catalog.folders(account).unwrap();

    let summary: Vec<(&str, Option<&str>)> = folders
        .iter()
        .map(|folder| (folder.path.as_str(), folder.display_name.as_deref()))
        .collect();
    assert_eq!(
        summary,
        [
            ("Archive", None),
            ("INBOX", None),
            ("Sent", Some("Posta inviata"))
        ]
    );
    assert!(folders.iter().all(|folder| folder.delimiter == "/"));
    assert!(folders.iter().all(|folder| folder.account == account));
}

#[test]
fn unknown_folder_reads_as_none() {
    let (_root, catalog) = new_catalog();

    assert_eq!(catalog.folder(FolderId::new(99)).unwrap(), None);
    assert!(
        !catalog
            .set_folder_display_name(FolderId::new(99), Some("x"))
            .unwrap()
    );
}

#[test]
fn display_name_is_set_cleared_and_kept_by_a_sync_upsert() {
    let (_root, catalog) = new_catalog();
    let (account, ids) = seed_tree(&catalog, "/", &["INBOX"]);
    let id = ids[0];

    assert!(
        catalog
            .set_folder_display_name(id, Some("Inbox label"))
            .unwrap()
    );
    catalog.folder_record(account, "INBOX", "/").unwrap();
    let kept: FolderEntry = catalog.folder(id).unwrap().unwrap();
    assert_eq!(kept.display_name.as_deref(), Some("Inbox label"));

    assert!(catalog.set_folder_display_name(id, None).unwrap());
    assert_eq!(catalog.folder(id).unwrap().unwrap().display_name, None);
}

#[test]
fn recursive_count_includes_descendants_for_slash_and_dot_delimiters() {
    for (delimiter, paths) in [
        ("/", ["Work", "Work/2024", "Work/2024/Q1"]),
        (".", ["Work", "Work.2024", "Work.2024.Q1"]),
    ] {
        let (_root, catalog) = new_catalog();
        let (_account, ids) = seed_tree(&catalog, delimiter, &paths);
        for (index, folder) in ids.iter().enumerate() {
            place_new_message(&catalog, *folder, u8::try_from(index).unwrap() + 1);
        }

        assert_eq!(catalog.count_messages(ids[0], true).unwrap(), 3);
        assert_eq!(catalog.count_messages(ids[0], false).unwrap(), 1);
        assert_eq!(catalog.count_messages(ids[1], true).unwrap(), 2);
        assert_eq!(catalog.count_messages(ids[2], true).unwrap(), 1);
    }
}

#[test]
fn descendant_match_ignores_prefix_siblings_and_like_wildcards() {
    let (_root, catalog) = new_catalog();
    let paths = ["Work", "Work/2024", "Workshop", "100%", "100%/a", "100_x"];
    let (_account, ids) = seed_tree(&catalog, "/", &paths);
    for (index, folder) in ids.iter().enumerate() {
        place_new_message(&catalog, *folder, u8::try_from(index).unwrap() + 1);
    }

    assert_eq!(catalog.count_messages(ids[0], true).unwrap(), 2);
    assert_eq!(catalog.count_messages(ids[3], true).unwrap(), 2);
    assert_eq!(catalog.count_messages(ids[5], true).unwrap(), 1);
}

#[test]
fn empty_delimiter_has_no_descendants() {
    let (_root, catalog) = new_catalog();
    let (_account, ids) = seed_tree(&catalog, "", &["Work", "Work/2024", "Work2"]);
    for (index, folder) in ids.iter().enumerate() {
        place_new_message(&catalog, *folder, u8::try_from(index).unwrap() + 1);
    }

    assert_eq!(catalog.count_messages(ids[0], true).unwrap(), 1);
}

#[test]
fn count_is_distinct_across_duplicate_placements() {
    let (_root, catalog) = new_catalog();
    let (_account, ids) = seed_tree(&catalog, "/", &["INBOX"]);
    let batch = catalog.begin_batch().unwrap();
    let recorded = record(&batch, &message_ref(1, 10), &text_with_body("body"));
    place(&batch, recorded.id, ids[0], (1, 1));
    place(&batch, recorded.id, ids[0], (2, 1));
    batch
        .commit(
            ids[0],
            FolderMark {
                uid_validity: 1,
                uid_next: 3,
            },
        )
        .unwrap();

    assert_eq!(catalog.count_messages(ids[0], false).unwrap(), 1);
    assert_eq!(catalog.count_messages(ids[0], true).unwrap(), 1);
}
