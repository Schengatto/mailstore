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
        reject_downgrade_before_lock(request.known_archives, &root)?;
        let lock = acquire_lock(&root, &request)?;
        Self::open_locked(&root, request, lock)
    }

    fn open_locked(
        root: &Path,
        request: OpenRequest<'_>,
        lock: ArchiveLock<SystemWallClock>,
    ) -> Result<Self, CoreError> {
        let known = request.known_archives;
        let header = read_unpinned_header(known, root)?;
        let vault = unlock_vault(&header, request.credential)?;
        Catalog::open(root, vault.catalog_key())?;
        known.remember_encrypted(root, &header)?;
        Self::assemble(root, header, vault, lock)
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

#[cfg(test)]
mod tests {
    use mailstore_store::write_new_vault_header;
    use mailstore_vault::{Argon2idParams, create_encrypted_vault, create_plaintext_vault};
    use tempfile::TempDir;

    use super::*;

    const FAST_PARAMS: Argon2idParams = Argon2idParams {
        memory_kib: 19_456,
        iterations: 1,
        parallelism: 1,
    };

    fn owner() -> LockOwner {
        LockOwner::new(mailstore_store::DeviceId::generate().unwrap(), 1)
    }

    fn request<'a>(root: &'a Path, known: &'a KnownArchives) -> OpenRequest<'a> {
        OpenRequest {
            root: RootSource::Picked(root),
            owner: owner(),
            credential: OpenCredential::None,
            takeover: None,
            known_archives: known,
        }
    }

    #[test]
    fn a_header_swapped_after_the_early_check_is_still_refused_under_the_lock() {
        let (root, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
        let known = KnownArchives::in_directory(data.path());
        let password = SecretString::from("correct horse");
        let encrypted = create_encrypted_vault(&password, FAST_PARAMS).unwrap();
        known
            .remember_encrypted(root.path(), &encrypted.header)
            .unwrap();
        write_new_vault_header(root.path(), &create_plaintext_vault().unwrap()).unwrap();
        let request = request(root.path(), &known);
        let lock = acquire_lock(root.path(), &request).unwrap();

        let outcome = PreparedArchive::open_locked(root.path(), request, lock);

        assert!(matches!(
            outcome,
            Err(CoreError::EncryptionDowngradeBlocked)
        ));
    }
}
