#[cfg(test)]
mod support;

use std::io::ErrorKind;

use mailstore_core::{
    CoreError, KnownArchives, OpenCredential, Protection, RecordFailure, RootSource,
};
use mailstore_store::VAULT_FILE;
use support::TEST_PARAMS;
use support::archive::{now_ms, write_foreign_lock};
use support::pinning::{
    LOCK_FILE, RECORD_FILE, create_encrypted_in, create_in, is_unavailable, open_in,
    open_plaintext_in, password,
};
use tempfile::TempDir;

#[cfg(test)]
fn plaintext_archive_with_record(record: &[u8]) -> (TempDir, TempDir, KnownArchives) {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_in(root.path(), &known, Protection::Plaintext).unwrap();
    std::fs::write(data.path().join(RECORD_FILE), record).unwrap();
    (root, data, known)
}

#[cfg(test)]
fn failure_of<T>(result: Result<T, CoreError>) -> RecordFailure {
    match result {
        Err(CoreError::KnownArchivesUnavailable(failure)) => failure,
        _ => panic!("expected KnownArchivesUnavailable"),
    }
}

#[test]
fn a_corrupt_record_fails_a_plaintext_open_closed_before_the_archive_lock() {
    let (root, _data, known) = plaintext_archive_with_record(b"{ not json");
    write_foreign_lock(root.path(), now_ms());

    let failure = failure_of(open_plaintext_in(root.path(), &known));

    assert_eq!(failure, RecordFailure::Corrupt);
}

#[test]
fn a_record_of_an_unknown_version_fails_closed() {
    let record = br#"{"version":9,"archives":[]}"#;
    let (root, _data, known) = plaintext_archive_with_record(record);

    let failure = failure_of(open_plaintext_in(root.path(), &known));

    assert_eq!(failure, RecordFailure::UnsupportedVersion);
}

#[test]
fn an_oversized_record_fails_closed() {
    let (root, _data, known) = plaintext_archive_with_record(&vec![b' '; 5 * 1024 * 1024]);

    let failure = failure_of(open_plaintext_in(root.path(), &known));

    assert_eq!(failure, RecordFailure::Unreadable(ErrorKind::InvalidData));
}

#[test]
fn an_encrypted_open_with_a_corrupt_record_fails_after_the_unlock() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    std::fs::write(data.path().join(RECORD_FILE), b"{ not json").unwrap();

    let opened = open_in(root.path(), &known, OpenCredential::Password(&password()));

    assert_eq!(failure_of(opened), RecordFailure::Corrupt);
    assert!(!root.path().join(LOCK_FILE).exists());
}

#[test]
fn a_corrupt_record_fails_an_encrypted_create_before_the_archive_exists() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    std::fs::write(data.path().join(RECORD_FILE), b"garbage").unwrap();
    let known = KnownArchives::in_directory(data.path());
    let password = password();

    let created = create_in(
        root.path(),
        &known,
        Protection::Password(&password, TEST_PARAMS),
    );

    assert!(is_unavailable(created));
    assert!(!root.path().join(VAULT_FILE).exists());
}

#[test]
fn reset_discards_a_corrupt_record() {
    let (root, data, known) = plaintext_archive_with_record(b"{ not json");

    known.reset().unwrap();

    assert!(!data.path().join(RECORD_FILE).exists());
    assert!(open_plaintext_in(root.path(), &known).is_ok());
}

#[test]
fn reset_without_a_record_is_a_no_op() {
    let data = TempDir::new().unwrap();

    assert!(KnownArchives::in_directory(data.path()).reset().is_ok());
}

#[test]
fn forget_on_a_corrupt_record_fails_and_keeps_the_file() {
    let (root, data, known) = plaintext_archive_with_record(b"{ not json");

    let forgotten = known.forget_archive_at(RootSource::Picked(root.path()));

    assert!(is_unavailable(forgotten));
    assert_eq!(
        std::fs::read(data.path().join(RECORD_FILE)).unwrap(),
        b"{ not json"
    );
}

#[test]
fn the_failure_message_names_the_cause_and_no_path() {
    let (root, data, known) = plaintext_archive_with_record(b"{ not json");

    let message = open_plaintext_in(root.path(), &known)
        .map(drop)
        .unwrap_err()
        .to_string();

    assert!(message.contains("not a valid record"));
    assert!(!message.contains(data.path().to_str().unwrap()));
}
