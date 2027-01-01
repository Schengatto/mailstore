#[cfg(test)]
mod support;

use std::path::Path;

use mailstore_core::{
    CoreError, KnownArchives, OpenCredential, OpenRequest, PreparedArchive, Protection, RootSource,
};
use mailstore_store::{VAULT_FILE, read_vault_header, replace_vault_header};
use mailstore_vault::{RecoveryCode, VaultHeader, create_plaintext_vault};
use secrecy::SecretString;
use support::TEST_PARAMS;
use support::archive::test_owner;
use tempfile::TempDir;

const LOCK_FILE: &str = ".lock";
const RECORD_FILE: &str = "known-archives.json";

#[cfg(test)]
fn password() -> SecretString {
    SecretString::from("correct horse")
}

#[cfg(test)]
fn create_in(
    root: &Path,
    known: &KnownArchives,
    protection: Protection<'_>,
) -> Option<RecoveryCode> {
    let (prepared, code) = PreparedArchive::create(root, test_owner(), protection, known).unwrap();
    drop(prepared);
    code
}

#[cfg(test)]
fn create_encrypted_in(root: &Path, known: &KnownArchives) {
    create_in(root, known, Protection::Password(&password(), TEST_PARAMS));
}

#[cfg(test)]
fn open_in(
    root: &Path,
    known: &KnownArchives,
    credential: OpenCredential<'_>,
) -> Result<PreparedArchive, CoreError> {
    PreparedArchive::open(OpenRequest {
        root: RootSource::Picked(root),
        owner: test_owner(),
        credential,
        takeover: None,
        known_archives: known,
    })
}

#[cfg(test)]
fn open_plaintext_in(root: &Path, known: &KnownArchives) -> Result<PreparedArchive, CoreError> {
    open_in(root, known, OpenCredential::None)
}

#[cfg(test)]
fn swap_header_for_plaintext(root: &Path) -> VaultHeader {
    let plaintext = create_plaintext_vault().unwrap();
    replace_vault_header(root, &plaintext).unwrap();
    plaintext
}

#[cfg(test)]
fn write_header_file(root: &Path, header: &VaultHeader) {
    std::fs::write(root.join(VAULT_FILE), header.to_json().unwrap()).unwrap();
}

#[cfg(test)]
fn plaintext_header_with_id_of(root: &Path) -> VaultHeader {
    let archive_id = read_vault_header(root).unwrap().archive_id().to_hex();
    let json = format!(
        r#"{{"format":"mailstore-vault","version":1,"archive_id":"{archive_id}","mode":"plaintext","slots":[]}}"#
    );
    VaultHeader::from_json(json.as_bytes()).unwrap()
}

#[cfg(test)]
fn blocked(result: Result<PreparedArchive, CoreError>) -> bool {
    matches!(
        result.map(|_| ()),
        Err(CoreError::EncryptionDowngradeBlocked)
    )
}

#[test]
fn plaintext_header_over_a_created_encrypted_archive_is_blocked_before_any_write() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    swap_header_for_plaintext(root.path());

    assert!(blocked(open_plaintext_in(root.path(), &known)));
    assert!(!root.path().join(LOCK_FILE).exists());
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

    assert!(!blocked(open_plaintext_in(root.path(), &device)));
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

    assert!(blocked(open_plaintext_in(root.path(), &device)));
}

#[test]
fn a_copy_with_the_pinned_archive_id_at_another_root_is_blocked() {
    let (root, copy, data) = (
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
    );
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    write_header_file(copy.path(), &plaintext_header_with_id_of(root.path()));

    assert!(blocked(open_plaintext_in(copy.path(), &known)));
    assert!(!copy.path().join(LOCK_FILE).exists());
}

#[test]
fn plaintext_archives_are_never_recorded() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_in(root.path(), &known, Protection::Plaintext);

    assert!(open_plaintext_in(root.path(), &known).is_ok());
    assert!(!data.path().join(RECORD_FILE).exists());
}

#[test]
fn creating_in_an_emptied_folder_replaces_the_record() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    for entry in std::fs::read_dir(root.path()).unwrap() {
        std::fs::remove_file(entry.unwrap().path()).unwrap();
    }

    create_in(root.path(), &known, Protection::Plaintext);

    assert!(open_plaintext_in(root.path(), &known).is_ok());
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
fn forgetting_an_archive_lifts_the_block() {
    let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let known = KnownArchives::in_directory(data.path());
    create_encrypted_in(root.path(), &known);
    swap_header_for_plaintext(root.path());
    assert!(blocked(open_plaintext_in(root.path(), &known)));

    known
        .forget_archive_at(RootSource::Picked(root.path()))
        .unwrap();

    assert!(!blocked(open_plaintext_in(root.path(), &known)));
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
    let moved = plaintext_header_with_id_of(root.path());
    write_header_file(copy.path(), &moved);

    known
        .forget_archive_at(RootSource::Picked(copy.path()))
        .unwrap();

    assert!(!blocked(open_plaintext_in(copy.path(), &known)));
}
