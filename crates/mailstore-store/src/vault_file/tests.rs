use mailstore_vault::{Argon2idParams, create_encrypted_vault, create_plaintext_vault};
use secrecy::SecretString;

use super::*;
use crate::{ArchiveLock, DeviceId, LockOwner, SystemWallClock};

const CHEAP_PARAMS: Argon2idParams = Argon2idParams {
    memory_kib: 19_456,
    iterations: 1,
    parallelism: 1,
};

fn encrypted_header() -> VaultHeader {
    let password = SecretString::from("secret".to_owned());
    create_encrypted_vault(&password, CHEAP_PARAMS)
        .unwrap()
        .header
}

#[test]
fn plaintext_header_round_trips() {
    let root = tempfile::tempdir().unwrap();
    let header = create_plaintext_vault().unwrap();
    write_new_vault_header(root.path(), &header).unwrap();
    assert_eq!(read_vault_header(root.path()).unwrap(), header);
}

#[test]
fn encrypted_header_round_trips() {
    let root = tempfile::tempdir().unwrap();
    let header = encrypted_header();
    write_new_vault_header(root.path(), &header).unwrap();
    assert_eq!(read_vault_header(root.path()).unwrap(), header);
}

#[test]
fn empty_root_reports_missing_vault() {
    let root = tempfile::tempdir().unwrap();
    let outcome = read_vault_header(root.path());
    assert!(matches!(outcome, Err(StoreError::VaultMissing)));
}

#[test]
fn missing_root_reports_unavailable_archive() {
    let root = tempfile::tempdir().unwrap();
    let outcome = read_vault_header(&root.path().join("absent"));
    assert!(matches!(outcome, Err(StoreError::ArchiveUnavailable)));
}

#[test]
fn writing_over_an_existing_vault_leaves_the_original() {
    let root = tempfile::tempdir().unwrap();
    write_new_vault_header(root.path(), &create_plaintext_vault().unwrap()).unwrap();
    let original = std::fs::read(root.path().join(VAULT_FILE)).unwrap();
    let outcome = write_new_vault_header(root.path(), &encrypted_header());
    assert!(matches!(outcome, Err(StoreError::VaultExists)));
    assert_eq!(
        std::fs::read(root.path().join(VAULT_FILE)).unwrap(),
        original
    );
}

#[test]
fn failed_new_write_leaves_no_staging_file() {
    let root = tempfile::tempdir().unwrap();
    write_new_vault_header(root.path(), &create_plaintext_vault().unwrap()).unwrap();
    write_new_vault_header(root.path(), &encrypted_header()).unwrap_err();
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn replace_swaps_the_content() {
    let root = tempfile::tempdir().unwrap();
    write_new_vault_header(root.path(), &create_plaintext_vault().unwrap()).unwrap();
    let replacement = encrypted_header();
    replace_vault_header(root.path(), &replacement).unwrap();
    assert_eq!(read_vault_header(root.path()).unwrap(), replacement);
}

#[test]
fn oversized_file_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join(VAULT_FILE),
        vec![b' '; MAX_VAULT_BYTES + 1],
    )
    .unwrap();
    let outcome = read_vault_header(root.path());
    assert!(matches!(outcome, Err(StoreError::UnexpectedEntry)));
}

#[test]
fn malformed_file_is_a_vault_error() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join(VAULT_FILE), b"not json").unwrap();
    let outcome = read_vault_header(root.path());
    assert!(matches!(outcome, Err(StoreError::Vault(_))));
}

#[test]
fn directory_named_like_the_vault_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join(VAULT_FILE)).unwrap();
    let outcome = read_vault_header(root.path());
    assert!(matches!(outcome, Err(StoreError::UnexpectedEntry)));
}

#[cfg(unix)]
#[test]
fn symlinked_vault_file_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("elsewhere.json");
    std::fs::write(&target, b"{}").unwrap();
    std::os::unix::fs::symlink(&target, root.path().join(VAULT_FILE)).unwrap();
    let outcome = read_vault_header(root.path());
    assert!(matches!(outcome, Err(StoreError::UnexpectedEntry)));
}

#[test]
fn acquire_removes_leftover_vault_staging_files() {
    let root = tempfile::tempdir().unwrap();
    let leftover = root.path().join(".vault-x.partial");
    std::fs::write(&leftover, b"x").unwrap();
    let owner = LockOwner::new(DeviceId::generate().unwrap(), 1);
    let _lock = ArchiveLock::acquire(root.path(), owner, SystemWallClock).unwrap();
    assert!(!leftover.exists());
}
