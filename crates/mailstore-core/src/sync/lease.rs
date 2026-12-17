use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mailstore_imap::SyncCancel;
use mailstore_store::{AccountId, BlobStore, Catalog, SystemWallClock};
use mailstore_vault::ArchiveId;

use crate::error::CoreError;
use crate::lock_heartbeat::{SharedArchiveLock, lock_recovering_poison};
use crate::unlocked_vault::UnlockedVault;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeaseId(pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseState {
    Live,
    Revoked,
}

pub(crate) struct LeaseSource {
    pub(crate) vault: UnlockedVault,
    pub(crate) root: PathBuf,
    pub(crate) lock: SharedArchiveLock<SystemWallClock>,
}

pub struct SyncLease {
    pub(super) id: LeaseId,
    pub(super) account: AccountId,
    pub(super) source: LeaseSource,
    pub(super) cancel: SyncCancel,
    pub(super) gate: Arc<Mutex<LeaseState>>,
}

pub struct LeaseGuard<'a> {
    lease: &'a SyncLease,
    _gate: MutexGuard<'a, LeaseState>,
}

impl SyncLease {
    pub fn id(&self) -> LeaseId {
        self.id
    }

    pub fn account(&self) -> AccountId {
        self.account
    }

    pub(crate) fn archive_id(&self) -> ArchiveId {
        *self.source.vault.archive_id()
    }

    pub fn cancel(&self) -> &SyncCancel {
        &self.cancel
    }

    pub fn state(&self) -> LeaseState {
        *self.gate.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn enter(&self) -> Result<LeaseGuard<'_>, CoreError> {
        let gate = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        if *gate == LeaseState::Revoked {
            return Err(CoreError::VaultLocked);
        }
        lock_recovering_poison(&self.source.lock).ensure_held()?;
        Ok(LeaseGuard {
            lease: self,
            _gate: gate,
        })
    }

    pub(crate) fn open_store(&self) -> Result<(Catalog<'_>, BlobStore<'_>), CoreError> {
        let _guard = self.enter()?;
        Ok((self.source.catalog()?, self.source.blobs()))
    }
}

impl LeaseSource {
    fn catalog(&self) -> Result<Catalog<'_>, CoreError> {
        Ok(Catalog::open(&self.root, self.vault.catalog_key())?)
    }

    fn blobs(&self) -> BlobStore<'_> {
        BlobStore::new(&self.root, self.vault.blob_sealing())
    }
}

impl fmt::Debug for SyncLease {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SyncLease")
            .field("id", &self.id)
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}

impl LeaseGuard<'_> {
    pub fn catalog(&self) -> Result<Catalog<'_>, CoreError> {
        self.lease.source.catalog()
    }

    pub fn blobs(&self) -> BlobStore<'_> {
        self.lease.source.blobs()
    }
}
