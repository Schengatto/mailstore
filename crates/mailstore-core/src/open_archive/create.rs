use std::io::ErrorKind;
use std::path::Path;

use mailstore_store::{
    ArchiveLock, BLOBS_DIR, CATALOG_FILE, CATALOG_SIDE_FILE_SUFFIXES, Catalog, LockOwner,
    StoreError, SystemWallClock, VAULT_FILE, write_new_vault_header,
};
use mailstore_vault::{
    Argon2idParams, CreatedVault, RecoveryCode, VaultHeader, create_encrypted_vault,
    create_plaintext_vault,
};
use secrecy::SecretString;

use super::PreparedArchive;
use crate::error::CoreError;
use crate::input::resolve_archive_root;
use crate::known_archives::KnownArchives;
use crate::unlocked_vault::UnlockedVault;

pub enum Protection<'a> {
    Password(&'a SecretString, Argon2idParams),
    Plaintext,
}

type NewVault = (VaultHeader, UnlockedVault, Option<RecoveryCode>);

impl PreparedArchive {
    pub fn create(
        root: &Path,
        owner: LockOwner,
        protection: Protection<'_>,
        known_archives: &KnownArchives,
    ) -> Result<(Self, Option<RecoveryCode>), CoreError> {
        let root = &resolve_archive_root(root)?;
        require_no_archive_entries(root)?;
        let lock = ArchiveLock::acquire(root, owner, SystemWallClock)?;
        let (header, vault, recovery_code) = build_vault(protection)?;
        known_archives.require_creatable(root, &header)?;
        write_new_vault_header(root, &header)?;
        if let Err(error) = Catalog::create(root, vault.catalog_key()) {
            discard_partial_archive(root, &error);
            return Err(error.into());
        }
        if let Err(error) = known_archives.record_created(root, &header) {
            discard_partial_archive(root, &StoreError::CatalogMissing);
            return Err(error);
        }
        Ok((Self::assemble(root, header, vault, lock)?, recovery_code))
    }
}

fn catalog_entries() -> impl Iterator<Item = String> {
    let side_files = CATALOG_SIDE_FILE_SUFFIXES.map(|suffix| format!("{CATALOG_FILE}{suffix}"));
    std::iter::once(CATALOG_FILE.to_owned()).chain(side_files)
}

fn discard_partial_archive(root: &Path, catalog_error: &StoreError) {
    let _ = std::fs::remove_file(root.join(VAULT_FILE));
    if matches!(catalog_error, StoreError::CatalogExists) {
        return;
    }
    for entry in catalog_entries() {
        let _ = std::fs::remove_file(root.join(entry));
    }
}

fn require_no_archive_entries(root: &Path) -> Result<(), CoreError> {
    let fixed_entries = [VAULT_FILE, BLOBS_DIR].map(str::to_owned);
    for entry in fixed_entries.into_iter().chain(catalog_entries()) {
        match root.join(entry).symlink_metadata() {
            Ok(_) => return Err(CoreError::ArchiveNotEmpty),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(CoreError::storage_io(error)),
        }
    }
    Ok(())
}

fn build_vault(protection: Protection<'_>) -> Result<NewVault, CoreError> {
    match protection {
        Protection::Plaintext => {
            let header = create_plaintext_vault()?;
            let vault = UnlockedVault::plaintext(&header)?;
            Ok((header, vault, None))
        }
        Protection::Password(password, params) => {
            let CreatedVault {
                header,
                dek,
                recovery_code,
            } = create_encrypted_vault(password, params)?;
            let vault = UnlockedVault::from_dek(&header, &dek)?;
            Ok((header, vault, Some(recovery_code)))
        }
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    fn plant_partial_archive(root: &Path) {
        std::fs::write(root.join(VAULT_FILE), b"header").unwrap();
        for entry in catalog_entries() {
            std::fs::write(root.join(entry), b"catalog").unwrap();
        }
    }

    #[test]
    fn discard_removes_the_vault_and_every_catalog_file_this_call_created() {
        let root = TempDir::new().unwrap();
        plant_partial_archive(root.path());

        discard_partial_archive(root.path(), &StoreError::CatalogMissing);

        assert!(!root.path().join(VAULT_FILE).exists());
        assert!(catalog_entries().all(|entry| !root.path().join(entry).exists()));
    }

    #[test]
    fn discard_keeps_a_catalog_that_another_process_created() {
        let root = TempDir::new().unwrap();
        plant_partial_archive(root.path());

        discard_partial_archive(root.path(), &StoreError::CatalogExists);

        assert!(!root.path().join(VAULT_FILE).exists());
        assert!(catalog_entries().all(|entry| root.path().join(entry).exists()));
    }
}
