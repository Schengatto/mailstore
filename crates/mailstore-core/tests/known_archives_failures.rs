#[cfg(test)]
mod support;

use std::path::Path;

use mailstore_core::{
    CoreError, KnownArchives, OpenCredential, OpenRequest, PreparedArchive, Protection, RootSource,
};
use mailstore_store::VAULT_FILE;
use secrecy::SecretString;
use support::TEST_PARAMS;
use support::archive::test_owner;
use tempfile::TempDir;

const LOCK_FILE: &str = ".lock";
const RECORD_FILE: &str = "known-archives.json";

#[cfg(test)]
fn create_plaintext(root: &Path, known: &KnownArchives) -> Result<(), CoreError> {
    PreparedArchive::create(root, test_owner(), Protection::Plaintext, known).map(drop)
}

#[cfg(test)]
fn open_plaintext(root: &Path, known: &KnownArchives) -> Result<(), CoreError> {
    let request = OpenRequest {
        root: RootSource::Picked(root),
        owner: test_owner(),
        credential: OpenCredential::None,
        takeover: None,
        known_archives: known,
    };
    PreparedArchive::open(request).map(drop)
}

#[cfg(test)]
fn plaintext_archive_with_record(record: &[u8]) -> (TempDir, TempDir, KnownArchives) {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_plaintext(root.path(), &known).unwrap();
    std::fs::write(data.path().join(RECORD_FILE), record).unwrap();
    (root, data, known)
}

#[cfg(test)]
fn is_unavailable(result: Result<(), CoreError>) -> bool {
    matches!(result, Err(CoreError::KnownArchivesUnavailable))
}

#[test]
fn a_corrupt_record_fails_a_plaintext_open_closed_before_any_write() {
    let (root, _data, known) = plaintext_archive_with_record(b"{ not json");

    assert!(is_unavailable(open_plaintext(root.path(), &known)));
    assert!(!root.path().join(LOCK_FILE).exists());
}

#[test]
fn a_record_of_an_unknown_version_fails_closed() {
    let record = br#"{"version":9,"archives":[]}"#;
    let (root, _data, known) = plaintext_archive_with_record(record);

    assert!(is_unavailable(open_plaintext(root.path(), &known)));
}

#[test]
fn an_oversized_record_fails_closed() {
    let (root, _data, known) = plaintext_archive_with_record(&vec![b' '; 5 * 1024 * 1024]);

    assert!(is_unavailable(open_plaintext(root.path(), &known)));
}

#[test]
fn a_corrupt_record_also_fails_an_encrypted_create_before_the_archive_exists() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    std::fs::write(data.path().join(RECORD_FILE), b"garbage").unwrap();
    let known = KnownArchives::in_directory(data.path());
    let password = SecretString::from("correct horse");

    let created = PreparedArchive::create(
        root.path(),
        test_owner(),
        Protection::Password(&password, TEST_PARAMS),
        &known,
    );

    assert!(is_unavailable(created.map(drop)));
    assert!(!root.path().join(VAULT_FILE).exists());
}

#[test]
fn an_unreachable_record_location_fails_an_encrypted_create_before_the_archive_exists() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(&data.path().join("missing"));
    let password = SecretString::from("correct horse");

    let created = PreparedArchive::create(
        root.path(),
        test_owner(),
        Protection::Password(&password, TEST_PARAMS),
        &known,
    );

    assert!(is_unavailable(created.map(drop)));
    assert!(!root.path().join(VAULT_FILE).exists());
}

#[test]
fn reset_discards_a_corrupt_record() {
    let (root, data, known) = plaintext_archive_with_record(b"{ not json");

    known.reset().unwrap();

    assert!(!data.path().join(RECORD_FILE).exists());
    assert!(open_plaintext(root.path(), &known).is_ok());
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
