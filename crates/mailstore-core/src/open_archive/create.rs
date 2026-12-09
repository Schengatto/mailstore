use std::io::ErrorKind;
use std::path::Path;

use mailstore_store::{
    ArchiveLock, BLOBS_DIR, CATALOG_FILE, CATALOG_SIDE_FILE_SUFFIXES, Catalog, LockOwner, SystemWallClock, VAULT_FILE,
    write_new_vault_header,
};
use mailstore_vault::{
    Argon2idParams, CreatedVault, RecoveryCode, VaultHeader, create_encrypted_vault,
    create_plaintext_vault,
};
use secrecy::SecretString;

use super::PreparedArchive;
use crate::error::CoreError;
use crate::input::require_archive_root_path;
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
    ) -> Result<(Self, Option<RecoveryCode>), CoreError> {
        require_archive_root_path(root)?;
        require_no_archive_entries(root)?;
        let lock = ArchiveLock::acquire(root, owner, SystemWallClock)?;
        let (header, vault, recovery_code) = build_vault(protection)?;
        write_new_vault_header(root, &header)?;
        if let Err(error) = Catalog::create(root, vault.catalog_key()) {
            discard_partial_archive(root);
            return Err(error.into());
        }
        Ok((Self::assemble(root, header, vault, lock)?, recovery_code))
    }
}

fn discard_partial_archive(root: &Path) {
    let catalog_side_files =
        CATALOG_SIDE_FILE_SUFFIXES.map(|suffix| format!("{CATALOG_FILE}{suffix}"));
    let entries = [VAULT_FILE.to_owned(), CATALOG_FILE.to_owned()]
        .into_iter()
        .chain(catalog_side_files);
    for entry in entries {
        let _ = std::fs::remove_file(root.join(entry));
    }
}

fn require_no_archive_entries(root: &Path) -> Result<(), CoreError> {
    for entry in [VAULT_FILE, CATALOG_FILE, BLOBS_DIR] {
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
