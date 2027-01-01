use std::path::Path;

use mailstore_store::{ArchiveLock, Catalog, LockHolder, LockOwner, SystemWallClock};
use mailstore_store::{StoreError, read_vault_header};
use mailstore_vault::{Credential, RecoveryCode, VaultHeader, VaultMode};
use secrecy::SecretString;

use super::PreparedArchive;
use crate::error::CoreError;
use crate::input::{InputField, RootSource};
use crate::known_archives::KnownArchives;
use crate::unlocked_vault::UnlockedVault;

pub enum OpenCredential<'a> {
    None,
    Password(&'a SecretString),
    RecoveryCode(&'a RecoveryCode),
}

pub struct OpenRequest<'a> {
    pub root: RootSource<'a>,
    pub owner: LockOwner,
    pub credential: OpenCredential<'a>,
    pub takeover: Option<&'a LockHolder>,
    pub known_archives: &'a KnownArchives,
}

impl PreparedArchive {
    pub fn open(request: OpenRequest<'_>) -> Result<Self, CoreError> {
        let root = request.root.resolve()?;
        let known = request.known_archives;
        reject_downgrade_before_lock(known, &root)?;
        let lock = acquire_lock(&root, &request)?;
        let header = read_unpinned_header(known, &root)?;
        let vault = unlock_vault(&header, request.credential)?;
        Catalog::open(&root, vault.catalog_key())?;
        known.remember_encrypted(&root, &header)?;
        Self::assemble(&root, header, vault, lock)
    }
}

fn reject_downgrade_before_lock(known: &KnownArchives, root: &Path) -> Result<(), CoreError> {
    match read_vault_header(root) {
        Ok(header) => known.require_not_downgraded(root, &header),
        Err(_) => Ok(()),
    }
}

fn read_unpinned_header(known: &KnownArchives, root: &Path) -> Result<VaultHeader, CoreError> {
    let header = read_vault_header(root)?;
    known.require_not_downgraded(root, &header)?;
    Ok(header)
}

fn acquire_lock(
    root: &Path,
    request: &OpenRequest<'_>,
) -> Result<ArchiveLock<SystemWallClock>, StoreError> {
    match request.takeover {
        Some(holder) => ArchiveLock::take_over(root, request.owner, SystemWallClock, holder),
        None => ArchiveLock::acquire(root, request.owner, SystemWallClock),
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
