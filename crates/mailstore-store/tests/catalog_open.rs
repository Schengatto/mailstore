use std::path::Path;

use mailstore_store::{Catalog, CatalogKey, StoreError};
use mailstore_vault::{ArchiveId, Dek, Subkeys, derive_subkeys};

#[cfg(test)]
mod support {
    use super::*;

    pub fn subkeys_for(seed: u8) -> Subkeys {
        let dek = Dek::from_bytes(&[seed; 32]);
        let archive_id = ArchiveId::from_bytes([seed; 16]);
        derive_subkeys(&dek, &archive_id).unwrap()
    }

    pub fn catalog_bytes(root: &Path) -> Vec<u8> {
        std::fs::read(root.join("catalog.db")).unwrap()
    }

    pub fn open_error(root: &Path, key: CatalogKey<'_>) -> StoreError {
        Catalog::open(root, key).err().unwrap()
    }

    pub fn create_error(root: &Path, key: CatalogKey<'_>) -> StoreError {
        Catalog::create(root, key).err().unwrap()
    }

    #[cfg(windows)]
    pub fn create_junction(link: &Path, target: &Path) {
        let status = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .status()
            .unwrap();
        assert!(status.success());
    }
}

#[test]
fn create_then_open_in_both_modes() {
    let subkeys = support::subkeys_for(1);
    for key in [
        CatalogKey::Encrypted(subkeys.db_key()),
        CatalogKey::Plaintext,
    ] {
        let root = tempfile::tempdir().unwrap();
        drop(Catalog::create(root.path(), key).unwrap());
        assert!(Catalog::open(root.path(), key).is_ok());
    }
}

#[test]
fn wrong_key_is_rejected_and_file_unchanged() {
    let right = support::subkeys_for(1);
    let wrong = support::subkeys_for(2);
    let root = tempfile::tempdir().unwrap();
    drop(Catalog::create(root.path(), CatalogKey::Encrypted(right.db_key())).unwrap());
    let before = support::catalog_bytes(root.path());

    let error = support::open_error(root.path(), CatalogKey::Encrypted(wrong.db_key()));

    assert!(matches!(error, StoreError::CatalogKeyRejected));
    assert_eq!(support::catalog_bytes(root.path()), before);
}

#[test]
fn mode_mix_ups_are_rejected() {
    let subkeys = support::subkeys_for(1);
    let encrypted_root = tempfile::tempdir().unwrap();
    drop(
        Catalog::create(
            encrypted_root.path(),
            CatalogKey::Encrypted(subkeys.db_key()),
        )
        .unwrap(),
    );
    let plaintext_root = tempfile::tempdir().unwrap();
    drop(Catalog::create(plaintext_root.path(), CatalogKey::Plaintext).unwrap());
    let encrypted_before = support::catalog_bytes(encrypted_root.path());
    let plaintext_before = support::catalog_bytes(plaintext_root.path());

    let plaintext_on_encrypted = support::open_error(encrypted_root.path(), CatalogKey::Plaintext);
    let encrypted_on_plaintext = support::open_error(
        plaintext_root.path(),
        CatalogKey::Encrypted(subkeys.db_key()),
    );

    assert!(matches!(
        plaintext_on_encrypted,
        StoreError::CatalogKeyRejected
    ));
    assert!(matches!(
        encrypted_on_plaintext,
        StoreError::CatalogKeyRejected
    ));
    assert_eq!(
        support::catalog_bytes(encrypted_root.path()),
        encrypted_before
    );
    assert_eq!(
        support::catalog_bytes(plaintext_root.path()),
        plaintext_before
    );
}

#[test]
fn open_without_catalog_is_missing_and_creates_nothing() {
    let subkeys = support::subkeys_for(1);
    for key in [
        CatalogKey::Encrypted(subkeys.db_key()),
        CatalogKey::Plaintext,
    ] {
        let root = tempfile::tempdir().unwrap();

        assert!(matches!(
            support::open_error(root.path(), key),
            StoreError::CatalogMissing
        ));
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }
}

#[test]
fn open_of_zero_byte_file_is_missing() {
    let subkeys = support::subkeys_for(1);
    for key in [
        CatalogKey::Encrypted(subkeys.db_key()),
        CatalogKey::Plaintext,
    ] {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("catalog.db"), []).unwrap();

        assert!(matches!(
            support::open_error(root.path(), key),
            StoreError::CatalogMissing
        ));
        assert!(support::catalog_bytes(root.path()).is_empty());
    }
}

#[test]
fn open_of_plain_sqlite_file_at_version_zero_is_missing() {
    let root = tempfile::tempdir().unwrap();
    let connection = rusqlite::Connection::open(root.path().join("catalog.db")).unwrap();
    connection
        .execute_batch("CREATE TABLE foreign_table (id INTEGER)")
        .unwrap();
    drop(connection);
    let before = support::catalog_bytes(root.path());

    let error = support::open_error(root.path(), CatalogKey::Plaintext);

    assert!(matches!(error, StoreError::CatalogMissing));
    assert_eq!(support::catalog_bytes(root.path()), before);
}

#[test]
fn create_over_initialized_catalog_exists() {
    let subkeys = support::subkeys_for(1);
    for key in [
        CatalogKey::Encrypted(subkeys.db_key()),
        CatalogKey::Plaintext,
    ] {
        let root = tempfile::tempdir().unwrap();
        drop(Catalog::create(root.path(), key).unwrap());
        let before = support::catalog_bytes(root.path());

        assert!(matches!(
            support::create_error(root.path(), key),
            StoreError::CatalogExists
        ));
        assert_eq!(support::catalog_bytes(root.path()), before);
    }
}

#[test]
fn create_over_foreign_database_at_version_zero_exists() {
    let root = tempfile::tempdir().unwrap();
    let connection = rusqlite::Connection::open(root.path().join("catalog.db")).unwrap();
    connection
        .execute_batch("CREATE TABLE foreign_table (id INTEGER)")
        .unwrap();
    drop(connection);
    let before = support::catalog_bytes(root.path());

    let error = support::create_error(root.path(), CatalogKey::Plaintext);

    assert!(matches!(error, StoreError::CatalogExists));
    assert_eq!(support::catalog_bytes(root.path()), before);
}

#[test]
fn create_over_zero_byte_file_succeeds() {
    let subkeys = support::subkeys_for(1);
    for key in [
        CatalogKey::Encrypted(subkeys.db_key()),
        CatalogKey::Plaintext,
    ] {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("catalog.db"), []).unwrap();

        drop(Catalog::create(root.path(), key).unwrap());

        assert!(Catalog::open(root.path(), key).is_ok());
    }
}

#[test]
fn missing_root_is_unavailable() {
    let parent = tempfile::tempdir().unwrap();
    let missing_root = parent.path().join("absent");

    assert!(matches!(
        support::open_error(&missing_root, CatalogKey::Plaintext),
        StoreError::ArchiveUnavailable
    ));
    assert!(matches!(
        support::create_error(&missing_root, CatalogKey::Plaintext),
        StoreError::ArchiveUnavailable
    ));
    assert!(!missing_root.exists());
}

#[cfg(unix)]
#[test]
fn linked_catalog_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    drop(Catalog::create(target.path(), CatalogKey::Plaintext).unwrap());
    std::os::unix::fs::symlink(
        target.path().join("catalog.db"),
        root.path().join("catalog.db"),
    )
    .unwrap();

    assert!(matches!(
        support::open_error(root.path(), CatalogKey::Plaintext),
        StoreError::UnexpectedEntry
    ));
    assert!(matches!(
        support::create_error(root.path(), CatalogKey::Plaintext),
        StoreError::UnexpectedEntry
    ));
}

#[cfg(windows)]
#[test]
fn junctioned_catalog_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    support::create_junction(&root.path().join("catalog.db"), target.path());

    assert!(matches!(
        support::open_error(root.path(), CatalogKey::Plaintext),
        StoreError::UnexpectedEntry
    ));
    assert!(matches!(
        support::create_error(root.path(), CatalogKey::Plaintext),
        StoreError::UnexpectedEntry
    ));
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn archive_root_behind_a_link_is_accepted() {
    let real_root = tempfile::tempdir().unwrap();
    let links = tempfile::tempdir().unwrap();
    let linked_root = links.path().join("archive");
    std::os::unix::fs::symlink(real_root.path(), &linked_root).unwrap();

    drop(Catalog::create(&linked_root, CatalogKey::Plaintext).unwrap());
    assert!(Catalog::open(&linked_root, CatalogKey::Plaintext).is_ok());
    assert!(real_root.path().join("catalog.db").is_file());
}

#[cfg(unix)]
#[test]
fn created_catalog_is_private_to_the_owner() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    drop(Catalog::create(root.path(), CatalogKey::Plaintext).unwrap());

    let mode = std::fs::metadata(root.path().join("catalog.db"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[cfg(unix)]
#[test]
fn linked_journal_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    drop(Catalog::create(root.path(), CatalogKey::Plaintext).unwrap());
    std::os::unix::fs::symlink(
        target.path().join("victim"),
        root.path().join("catalog.db-journal"),
    )
    .unwrap();

    assert!(matches!(
        support::open_error(root.path(), CatalogKey::Plaintext),
        StoreError::UnexpectedEntry
    ));
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
}

#[cfg(windows)]
#[test]
fn junctioned_journal_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    drop(Catalog::create(root.path(), CatalogKey::Plaintext).unwrap());
    support::create_junction(&root.path().join("catalog.db-journal"), target.path());

    assert!(matches!(
        support::open_error(root.path(), CatalogKey::Plaintext),
        StoreError::UnexpectedEntry
    ));
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
}

#[test]
fn create_over_catalog_with_another_key_is_rejected_and_file_unchanged() {
    let first = support::subkeys_for(1);
    let second = support::subkeys_for(2);
    let root = tempfile::tempdir().unwrap();
    drop(Catalog::create(root.path(), CatalogKey::Encrypted(first.db_key())).unwrap());
    let before = support::catalog_bytes(root.path());

    let error = support::create_error(root.path(), CatalogKey::Encrypted(second.db_key()));

    assert!(matches!(error, StoreError::CatalogKeyRejected));
    assert_eq!(support::catalog_bytes(root.path()), before);
}

#[test]
fn newer_schema_is_refused_and_file_unchanged() {
    let root = tempfile::tempdir().unwrap();
    drop(Catalog::create(root.path(), CatalogKey::Plaintext).unwrap());
    let connection = rusqlite::Connection::open(root.path().join("catalog.db")).unwrap();
    connection.pragma_update(None, "user_version", 99).unwrap();
    drop(connection);
    let before = support::catalog_bytes(root.path());

    let error = support::open_error(root.path(), CatalogKey::Plaintext);

    assert!(matches!(error, StoreError::CatalogTooNew { found: 99, .. }));
    assert_eq!(support::catalog_bytes(root.path()), before);
}
