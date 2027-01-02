use std::path::Path;

use mailstore_core::{
    CoreError, KnownArchives, OpenCredential, OpenRequest, PreparedArchive, Protection, RootSource,
};
use mailstore_store::{VAULT_FILE, read_vault_header, replace_vault_header};
use mailstore_vault::{RecoveryCode, VaultHeader, create_plaintext_vault};
use secrecy::SecretString;

use super::TEST_PARAMS;
use super::archive::test_owner;

pub const LOCK_FILE: &str = ".lock";
pub const RECORD_FILE: &str = "known-archives.json";

pub fn password() -> SecretString {
    SecretString::from("correct horse")
}

pub fn create_in(
    root: &Path,
    known: &KnownArchives,
    protection: Protection<'_>,
) -> Result<Option<RecoveryCode>, CoreError> {
    PreparedArchive::create(root, test_owner(), protection, known).map(|(_, code)| code)
}

pub fn create_encrypted_in(root: &Path, known: &KnownArchives) {
    let protection = Protection::Password(&password(), TEST_PARAMS);
    create_in(root, known, protection).unwrap();
}

pub fn open_in(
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

pub fn open_plaintext_in(root: &Path, known: &KnownArchives) -> Result<PreparedArchive, CoreError> {
    open_in(root, known, OpenCredential::None)
}

pub fn swap_header_for_plaintext(root: &Path) -> VaultHeader {
    let plaintext = create_plaintext_vault().unwrap();
    replace_vault_header(root, &plaintext).unwrap();
    plaintext
}

pub fn write_header_file(root: &Path, header: &VaultHeader) {
    std::fs::write(root.join(VAULT_FILE), header.to_json().unwrap()).unwrap();
}

pub fn plaintext_header_with_id_of(root: &Path) -> VaultHeader {
    let archive_id = read_vault_header(root).unwrap().archive_id().to_hex();
    let json = format!(
        r#"{{"format":"mailstore-vault","version":1,"archive_id":"{archive_id}","mode":"plaintext","slots":[]}}"#
    );
    VaultHeader::from_json(json.as_bytes()).unwrap()
}

pub fn empty_folder(root: &Path) {
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            std::fs::remove_dir_all(path).unwrap();
        } else {
            std::fs::remove_file(path).unwrap();
        }
    }
}

pub fn is_blocked<T>(result: Result<T, CoreError>) -> bool {
    matches!(result, Err(CoreError::EncryptionDowngradeBlocked))
}

pub fn is_unavailable<T>(result: Result<T, CoreError>) -> bool {
    matches!(result, Err(CoreError::KnownArchivesUnavailable(_)))
}
