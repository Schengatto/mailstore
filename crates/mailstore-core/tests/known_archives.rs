#[cfg(test)]
mod support;

use std::io::ErrorKind;

use mailstore_core::{CoreError, KnownArchives, OpenCredential, Protection, RootSource};
use mailstore_store::{StoreError, VAULT_FILE, read_vault_header};
use support::archive::{now_ms, write_foreign_lock};
use support::pinning::{
    LOCK_FILE, RECORD_FILE, create_encrypted_in, create_in, empty_folder, is_blocked, open_in,
    open_plaintext_in, password, plaintext_header_with_id_of, swap_header_for_plaintext,
    write_header_file,
};
use tempfile::TempDir;

#[test]
fn a_blocked_downgrade_is_refused_before_the_archive_lock_is_touched() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    swap_header_for_plaintext(root.path());
    write_foreign_lock(root.path(), now_ms());
    let foreign_lock = std::fs::read(root.path().join(LOCK_FILE)).unwrap();

    assert!(is_blocked(open_plaintext_in(root.path(), &known)));
    assert_eq!(
        std::fs::read(root.path().join(LOCK_FILE)).unwrap(),
        foreign_lock
    );
}

#[test]
fn a_device_that_never_saw_the_archive_is_not_protected() {
    let (root, creator_data, device_data) = (
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
    );
    create_encrypted_in(
        root.path(),
        &KnownArchives::in_directory(creator_data.path()),
    );
    swap_header_for_plaintext(root.path());

    let device = KnownArchives::in_directory(device_data.path());
    let outcome = open_plaintext_in(root.path(), &device);

    assert!(matches!(
        outcome.map(drop),
        Err(CoreError::Store(StoreError::CatalogKeyRejected))
    ));
}

#[test]
fn opening_an_encrypted_archive_pins_it_on_that_device() {
    let (root, creator_data, device_data) = (
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
    );
    create_encrypted_in(
        root.path(),
        &KnownArchives::in_directory(creator_data.path()),
    );
    let device = KnownArchives::in_directory(device_data.path());
    drop(open_in(root.path(), &device, OpenCredential::Password(&password())).unwrap());

    swap_header_for_plaintext(root.path());

    assert!(is_blocked(open_plaintext_in(root.path(), &device)));
}

#[test]
fn a_copy_with_the_pinned_archive_id_at_another_root_is_blocked_before_its_lock() {
    let (root, copy, data) = (
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
    );
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    write_header_file(copy.path(), &plaintext_header_with_id_of(root.path()));
    write_foreign_lock(copy.path(), now_ms());

    assert!(is_blocked(open_plaintext_in(copy.path(), &known)));
}

#[test]
fn plaintext_archives_are_never_recorded() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_in(root.path(), &known, Protection::Plaintext).unwrap();

    assert!(open_plaintext_in(root.path(), &known).is_ok());
    assert!(!data.path().join(RECORD_FILE).exists());
}

#[test]
fn record_holds_only_the_root_and_the_archive_id() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    create_encrypted_in(root.path(), &KnownArchives::in_directory(data.path()));

    let record = std::fs::read_to_string(data.path().join(RECORD_FILE)).unwrap();
    let archive_id = read_vault_header(root.path())
        .unwrap()
        .archive_id()
        .to_hex();

    let value: serde_json::Value = serde_json::from_str(&record).unwrap();
    assert_eq!(value["archives"][0]["archive_id"], archive_id.as_str());
    assert_eq!(value["archives"][0].as_object().unwrap().len(), 2);
    assert!(!record.contains("correct horse"));
}

#[test]
fn forgetting_an_archive_lifts_the_block_and_reports_the_removal() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    swap_header_for_plaintext(root.path());
    assert!(is_blocked(open_plaintext_in(root.path(), &known)));

    let removed = known
        .forget_archive_at(RootSource::Picked(root.path()))
        .unwrap();

    assert!(removed);
    assert!(!is_blocked(open_plaintext_in(root.path(), &known)));
}

#[test]
fn forgetting_an_unknown_archive_reports_that_nothing_was_removed() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_in(root.path(), &known, Protection::Plaintext).unwrap();

    let removed = known.forget(RootSource::Picked(root.path()), None).unwrap();

    assert!(!removed);
}

#[test]
fn forgetting_a_root_that_does_not_exist_is_an_error() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    let missing = root.path().join("gone");

    let outcome = known.forget(RootSource::Picked(&missing), None);

    assert!(outcome.is_err());
}

#[test]
fn forgetting_by_id_lifts_the_block_on_a_moved_copy() {
    let (root, copy, data) = (
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
    );
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    write_header_file(copy.path(), &plaintext_header_with_id_of(root.path()));
    assert!(is_blocked(open_plaintext_in(copy.path(), &known)));

    known
        .forget_archive_at(RootSource::Picked(copy.path()))
        .unwrap();

    assert!(!is_blocked(open_plaintext_in(copy.path(), &known)));
}

#[test]
fn an_encrypted_create_over_a_known_root_replaces_the_old_pin() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    let old_copy = plaintext_header_with_id_of(root.path());
    empty_folder(root.path());

    create_encrypted_in(root.path(), &known);

    let elsewhere = TempDir::new().unwrap();
    write_header_file(elsewhere.path(), &old_copy);
    assert!(!is_blocked(open_plaintext_in(elsewhere.path(), &known)));
    swap_header_for_plaintext(root.path());
    assert!(is_blocked(open_plaintext_in(root.path(), &known)));
}

#[test]
fn a_plaintext_create_over_an_encrypted_pin_fails_closed() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    empty_folder(root.path());

    let created = create_in(root.path(), &known, Protection::Plaintext);

    assert!(is_blocked(created));
    assert!(!root.path().join(VAULT_FILE).exists());
    assert!(!root.path().join(LOCK_FILE).exists());
}

#[test]
fn a_plaintext_create_succeeds_after_the_pin_was_forgotten() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    empty_folder(root.path());

    known.forget(RootSource::Picked(root.path()), None).unwrap();

    assert!(create_in(root.path(), &known, Protection::Plaintext).is_ok());
}

#[test]
fn a_record_write_failure_discards_the_new_archive_and_keeps_its_kind_in_the_error() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(&data.path().join("missing"));

    let outcome = create_in(
        root.path(),
        &known,
        Protection::Password(&password(), support::TEST_PARAMS),
    );

    assert!(!root.path().join(VAULT_FILE).exists());
    let message = outcome.unwrap_err().to_string();
    assert!(message.contains(&ErrorKind::NotFound.to_string()));
    assert!(!message.contains(data.path().to_str().unwrap()));
}
