use super::super::FolderMark;
use super::{new_catalog, sample_account, seed_account};

#[test]
fn add_account_returns_distinct_ids() {
    let (_root, catalog) = new_catalog();

    let first = catalog
        .add_account(&sample_account("a@example.test"))
        .unwrap();
    let second = catalog
        .add_account(&sample_account("b@example.test"))
        .unwrap();

    assert_ne!(first, second);
}

#[test]
fn folder_record_starts_unsynced() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);

    let record = catalog.folder_record(account, "INBOX", "/").unwrap();

    assert_eq!(
        record.mark,
        FolderMark {
            uid_validity: 0,
            uid_next: 1
        }
    );
}

#[test]
fn folder_record_is_idempotent() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);

    let first = catalog.folder_record(account, "INBOX", "/").unwrap();
    let second = catalog.folder_record(account, "INBOX", ".").unwrap();

    assert_eq!(first.id, second.id);
    let delimiter: String = catalog
        .connection()
        .query_row(
            "SELECT delimiter FROM folders WHERE id = ?1",
            [second.id.get()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(delimiter, ".");
}

#[test]
fn folder_record_keeps_path_verbatim() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);
    let paths = ["Sent Items", "INBOX/Archivio 2024", "Posta/Già letti"];

    for path in paths {
        let record = catalog.folder_record(account, path, "/").unwrap();
        let stored: String = catalog
            .connection()
            .query_row(
                "SELECT path FROM folders WHERE id = ?1",
                [record.id.get()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, path);
    }
}

#[test]
fn mark_account_synced_sets_last_sync_at() {
    let (_root, catalog) = new_catalog();
    let account = seed_account(&catalog);

    catalog.mark_account_synced(account, 1_700_000_000).unwrap();

    let last_sync_at: i64 = catalog
        .connection()
        .query_row(
            "SELECT last_sync_at FROM accounts WHERE id = ?1",
            [account.get()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(last_sync_at, 1_700_000_000);
}
