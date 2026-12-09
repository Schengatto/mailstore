use std::io::ErrorKind;
use std::path::Path;

use mailstore_store::{
    ArchiveLock, Catalog, LockOwner, SystemWallClock, VAULT_FILE, write_new_vault_header,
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

const CATALOG_ENTRY: &str = "catalog.db";
const BLOBS_ENTRY: &str = "blobs";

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
        Catalog::create(root, vault.catalog_key())?;
        Ok((Self::assemble(root, header, vault, lock)?, recovery_code))
    }
}

fn require_no_archive_entries(root: &Path) -> Result<(), CoreError> {
    for entry in [VAULT_FILE, CATALOG_ENTRY, BLOBS_ENTRY] {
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
