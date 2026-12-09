use std::path::Path;

use mailstore_store::{ArchiveLock, Catalog, LockHolder, LockOwner, SystemWallClock};
use mailstore_store::{StoreError, read_vault_header};
use mailstore_vault::{Credential, RecoveryCode, VaultHeader, VaultMode};
use secrecy::SecretString;

use super::PreparedArchive;
use crate::error::CoreError;
use crate::input::{InputField, require_archive_root_path};
use crate::unlocked_vault::UnlockedVault;

pub enum OpenCredential<'a> {
    None,
    Password(&'a SecretString),
    RecoveryCode(&'a RecoveryCode),
}

pub struct OpenRequest<'a> {
    pub root: &'a Path,
    pub owner: LockOwner,
    pub credential: OpenCredential<'a>,
    pub takeover: Option<&'a LockHolder>,
}

impl PreparedArchive {
    pub fn open(request: OpenRequest<'_>) -> Result<Self, CoreError> {
        require_archive_root_path(request.root)?;
        let lock = acquire_lock(&request)?;
        let header = read_vault_header(request.root)?;
        let vault = unlock_vault(&header, request.credential)?;
        Catalog::open(request.root, vault.catalog_key())?;
        Self::assemble(request.root, header, vault, lock)
    }
}

fn acquire_lock(request: &OpenRequest<'_>) -> Result<ArchiveLock<SystemWallClock>, StoreError> {
    match request.takeover {
        Some(holder) => {
            ArchiveLock::take_over(request.root, request.owner, SystemWallClock, holder)
        }
        None => ArchiveLock::acquire(request.root, request.owner, SystemWallClock),
    }
}

fn unlock_vault(
    header: &VaultHeader,
    credential: OpenCredential<'_>,
) -> Result<UnlockedVault, CoreError> {
    match (header.mode(), credential) {
        (VaultMode::Plaintext, OpenCredential::None) => UnlockedVault::plaintext(header),
        (VaultMode::Plaintext, _) => Err(CoreError::InvalidInput(InputField::Credential)),
        (VaultMode::Encrypted, OpenCredential::None) => Err(CoreError::CredentialRequired),
        (VaultMode::Encrypted, OpenCredential::Password(password)) => {
            UnlockedVault::encrypted(header, Credential::Password(password))
        }
        (VaultMode::Encrypted, OpenCredential::RecoveryCode(code)) => {
            UnlockedVault::encrypted(header, Credential::RecoveryCode(code))
        }
    }
}
