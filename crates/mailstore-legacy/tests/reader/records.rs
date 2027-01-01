use std::fs;

use mailstore_legacy::{LegacyAccount, LegacyDataDir, LegacyError, LegacyFolder};

use crate::support::{copy_of, default_archive_dir, fixture, open_default};

#[test]
fn accounts_are_read_with_every_column() {
    let accounts = open_default(&fixture("clean")).accounts().unwrap();
    assert_eq!(accounts.len(), 2);
    let expected = LegacyAccount {
        id: 1,
        provider_id: "gmail".into(),
        display_name: "Personal Mail".into(),
        kind: "imap".into(),
        host: "imap.example.com".into(),
        port: 993,
        use_ssl: true,
        username: "alice@example.com".into(),
        last_sync_at: Some(1_790_000_000),
    };
    assert_eq!(accounts[0], expected);
    assert_eq!((accounts[1].port, accounts[1].use_ssl), (143, false));
    assert_eq!(accounts[1].last_sync_at, None);
}

#[test]
fn folders_are_read_with_every_column() {
    let folders = open_default(&fixture("clean")).folders().unwrap();
    assert_eq!(folders.len(), 3);
    let expected = LegacyFolder {
        id: 2,
        account_id: 1,
        path: "Archive/2026".into(),
        delimiter: "/".into(),
        uidvalidity: 2222,
        uidnext: 2,
    };
    assert_eq!(folders[1], expected);
    assert_eq!(folders[2].uidvalidity, u32::MAX);
}

#[test]
fn messages_are_read_with_addresses_and_attachment_flag() {
    let messages = open_default(&fixture("clean")).messages().unwrap();
    assert_eq!(messages.len(), 4);
    let report = &messages[1];
    assert_eq!(report.message_id.as_deref(), Some("<2@example.com>"));
    assert_eq!(report.subject.as_deref(), Some("Report"));
    assert_eq!(
        report.from_addr.as_deref(),
        Some("Alice <alice@example.com>")
    );
    assert_eq!(report.date_sent, Some(1_789_990_100));
}

#[test]
fn messages_keep_recipients_attachment_flag_and_blob_path() {
    let messages = open_default(&fixture("clean")).messages().unwrap();
    let report = &messages[1];
    assert_eq!(report.to_addrs, ["bob@example.org", "carol@example.net"]);
    assert_eq!(report.cc_addrs, ["dave@example.net"]);
    assert!(report.has_attachments);
    assert_eq!(report.indexed_at, 1_790_000_102);
    let hex = report.content_hash.as_str();
    assert_eq!(report.blob_path, format!("blobs/{}/{hex}.eml", &hex[..2]));
}

#[test]
fn absent_message_headers_are_none() {
    let messages = open_default(&fixture("clean")).messages().unwrap();
    let bare = &messages[3];
    assert_eq!(bare.message_id, None);
    assert_eq!(bare.subject, None);
    assert_eq!(bare.from_addr, None);
    assert_eq!(bare.date_sent, None);
    assert!(bare.to_addrs.is_empty() && !bare.has_attachments);
}

#[test]
fn placements_and_tombstones_are_read() {
    let archive = open_default(&fixture("clean"));
    let placements = archive.placements().unwrap();
    assert_eq!(placements.len(), 5);
    assert_eq!(placements[1].flags, ["\\Seen", "\\Flagged"]);
    let shared: Vec<_> = placements.iter().filter(|p| p.message_id == 3).collect();
    assert_eq!((shared[0].folder_id, shared[1].folder_id), (1, 2));
    assert_eq!((shared[1].imap_uid, shared[1].imap_uidvalidity), (1, 2222));
    assert_eq!(shared[1].fetched_at, 1_790_000_204);
    let tombstones = archive.tombstones().unwrap();
    assert_eq!(tombstones.len(), 1);
    assert_eq!(tombstones[0].content_hash.as_str(), "ab".repeat(32));
    assert_eq!(tombstones[0].deleted_at, 1_790_000_300);
}

#[test]
fn message_bytes_are_returned_verified() {
    let archive = open_default(&fixture("clean"));
    let first = &archive.messages().unwrap()[0];
    let raw = archive.read_message(&first.content_hash).unwrap();
    let expected = "From: Alice <alice@example.com>\r\nTo: bob@example.org\r\n\
        Subject: Hello\r\n\r\nfirst body\r\n";
    assert_eq!(raw, expected.as_bytes());
    assert_eq!(u64::try_from(raw.len()).unwrap(), first.size_bytes);
}

#[test]
fn rows_that_exist_only_in_the_wal_are_read() {
    let archive = open_default(&fixture("wal"));
    let accounts = archive.accounts().unwrap();
    assert_eq!(accounts[1].display_name, "Only In Wal");
    assert_eq!(archive.placements().unwrap().len(), 1);
    let pending = &archive.messages().unwrap()[0];
    assert!(archive.read_message(&pending.content_hash).is_ok());

    let without_wal = copy_of("wal");
    fs::remove_file(default_archive_dir(without_wal.path()).join("catalog.db-wal")).unwrap();
    assert_eq!(
        open_default(without_wal.path()).accounts().unwrap().len(),
        1
    );
}

#[test]
fn only_valid_names_holding_a_catalog_are_listed_in_order() {
    let data = copy_of("clean");
    let archives = data.path().join("archives");
    let catalog = default_archive_dir(data.path()).join("catalog.db");
    for name in ["zeta", "Alpha_1", "has space", "dot.name"] {
        fs::create_dir(archives.join(name)).unwrap();
        fs::copy(&catalog, archives.join(name).join("catalog.db")).unwrap();
    }
    fs::create_dir(archives.join("empty")).unwrap();
    fs::create_dir_all(archives.join("folder-db").join("catalog.db")).unwrap();
    fs::write(archives.join("stray"), b"file").unwrap();
    let names = LegacyDataDir::open(data.path()).unwrap().archive_names();
    assert_eq!(names.unwrap(), ["Alpha_1", "default", "zeta"]);
}

#[test]
fn unknown_and_unsafe_archive_names_are_refused() {
    let data = LegacyDataDir::open(fixture("clean")).unwrap();
    for name in ["..", "default/..", "", "a\\b"] {
        let result = data.open_archive(name);
        assert!(matches!(result, Err(LegacyError::InvalidArchiveName)));
    }
    let result = data.open_archive("missing");
    assert!(matches!(result, Err(LegacyError::ArchiveNotFound)));
}

#[test]
fn data_folder_must_exist_and_may_hold_no_archives() {
    let empty = tempfile::tempdir().unwrap();
    let data = LegacyDataDir::open(empty.path()).unwrap();
    assert!(data.archive_names().unwrap().is_empty());
    assert!(data.credentials(None).unwrap().is_empty());
    let result = LegacyDataDir::open(empty.path().join("absent"));
    assert!(matches!(result, Err(LegacyError::DataDirUnavailable)));
}
