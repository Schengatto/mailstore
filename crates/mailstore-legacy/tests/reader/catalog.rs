use std::fs;

use mailstore_legacy::{LegacyDataDir, LegacyError};

use crate::support::{copy_of, default_archive_dir, edit_catalog, open_default};

#[cfg(test)]
fn open_error_after(sql: &str) -> LegacyError {
    let data = copy_of("clean");
    edit_catalog(data.path(), sql);
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    data_dir.open_archive("default").unwrap_err()
}

#[test]
fn schema_version_one_has_no_tombstones() {
    let data = copy_of("clean");
    edit_catalog(
        data.path(),
        "DROP TABLE deleted_messages; DELETE FROM schema_version WHERE version > 1;",
    );
    let archive = open_default(data.path());
    assert_eq!(archive.schema_version(), 1);
    assert!(archive.tombstones().unwrap().is_empty());
    assert_eq!(archive.messages().unwrap().len(), 4);
}

#[test]
fn newer_schema_version_is_unsupported() {
    let error = open_error_after("INSERT INTO schema_version VALUES (4, 0)");
    assert!(matches!(error, LegacyError::UnsupportedSchemaVersion(4)));
}

#[test]
fn missing_or_garbled_schema_version_is_invalid() {
    let edits = [
        "DROP TABLE schema_version",
        "DELETE FROM schema_version",
        "DELETE FROM schema_version; INSERT INTO schema_version VALUES (-1, 0)",
        "DROP TABLE schema_version; CREATE TABLE schema_version (version TEXT); \
         INSERT INTO schema_version VALUES ('three')",
        "DROP TABLE schema_version; CREATE TABLE schema_version (other TEXT)",
    ];
    for sql in edits {
        let error = open_error_after(sql);
        assert!(matches!(error, LegacyError::InvalidSchemaVersion), "{sql}");
    }
}

#[test]
fn file_that_is_not_a_database_is_a_catalog_error() {
    let data = copy_of("clean");
    let catalog = default_archive_dir(data.path()).join("catalog.db");
    fs::write(catalog, vec![b'x'; 4096]).unwrap();
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    let result = data_dir.open_archive("default");
    assert!(matches!(result, Err(LegacyError::Catalog(_))));
}

#[test]
fn bad_json_names_the_column_without_echoing_the_value() {
    let data = copy_of("clean");
    edit_catalog(
        data.path(),
        "UPDATE messages SET to_addrs = 'private-value'; \
         UPDATE message_placements SET flags = '[1]'",
    );
    let archive = open_default(data.path());
    let error = archive.messages().unwrap_err();
    assert_eq!(error.to_string(), "invalid JSON list in messages.to_addrs");
    assert!(matches!(
        archive.placements(),
        Err(LegacyError::InvalidJsonColumn {
            column: "flags",
            ..
        })
    ));
}

#[test]
fn numbers_outside_their_range_are_refused() {
    let data = copy_of("clean");
    edit_catalog(
        data.path(),
        "UPDATE accounts SET port = 70000; UPDATE folders SET uidnext = -1; \
         UPDATE messages SET size_bytes = -1; UPDATE message_placements SET imap_uid = -1",
    );
    let archive = open_default(data.path());
    let errors = [
        archive.accounts().unwrap_err(),
        archive.folders().unwrap_err(),
        archive.messages().unwrap_err(),
        archive.placements().unwrap_err(),
    ];
    for error in errors {
        assert!(
            matches!(error, LegacyError::ValueOutOfRange { .. }),
            "{error}"
        );
    }
}

#[test]
fn fractional_times_are_rounded_down() {
    let data = copy_of("clean");
    edit_catalog(
        data.path(),
        "UPDATE messages SET date_sent = 1789990100.75; \
         UPDATE accounts SET last_sync_at = 1790000000.5",
    );
    let archive = open_default(data.path());
    let messages = archive.messages().unwrap();
    assert_eq!(messages[0].date_sent, Some(1_789_990_100));
    let accounts = archive.accounts().unwrap();
    assert_eq!(accounts[0].last_sync_at, Some(1_790_000_000));
}

#[test]
fn times_that_are_not_numbers_are_refused() {
    let data = copy_of("clean");
    edit_catalog(
        data.path(),
        "UPDATE messages SET date_sent = 'soon'; UPDATE accounts SET last_sync_at = 1e300",
    );
    let archive = open_default(data.path());
    let errors = [
        archive.messages().unwrap_err(),
        archive.accounts().unwrap_err(),
    ];
    for error in errors {
        assert!(
            matches!(error, LegacyError::ValueOutOfRange { .. }),
            "{error}"
        );
    }
}

#[test]
fn invalid_content_hashes_are_refused_for_messages_and_tombstones() {
    let data = copy_of("clean");
    edit_catalog(
        data.path(),
        "UPDATE messages SET content_hash = '../../outside' WHERE id = 1; \
         UPDATE deleted_messages SET content_hash = upper(content_hash)",
    );
    let archive = open_default(data.path());
    let messages = archive.messages();
    assert!(matches!(messages, Err(LegacyError::InvalidContentHash)));
    let tombstones = archive.tombstones();
    assert!(matches!(tombstones, Err(LegacyError::InvalidContentHash)));
}
