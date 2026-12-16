use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mailstore_store::{ArchiveLock, HEARTBEAT_INTERVAL, SystemWallClock};
use mailstore_vault::{VaultHeader, VaultMode};

use crate::error::CoreError;
use crate::lock_heartbeat::{SharedArchiveLock, lock_recovering_poison, spawn_lock_heartbeat};
use crate::sync::SyncRegistry;
use crate::unlocked_vault::UnlockedVault;

mod access;
mod create;
mod leases;
mod password;
mod prepare;

pub use access::ArchiveAccess;
pub use create::Protection;
pub use password::change_password;
pub use prepare::{OpenCredential, OpenRequest};

pub struct OpenArchive {
    root: PathBuf,
    header: VaultHeader,
    lock: SharedArchiveLock<SystemWallClock>,
    syncs: SyncRegistry,
}

impl OpenArchive {
    pub(crate) fn release(self) -> Result<(), CoreError> {
        self.syncs.revoke_all();
        Ok(lock_recovering_poison(&self.lock).release_in_place()?)
    }

    pub(crate) fn ensure_held(&self) -> Result<(), CoreError> {
        Ok(lock_recovering_poison(&self.lock).ensure_held()?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RememberedArchive {
    root: PathBuf,
    mode: VaultMode,
}

impl RememberedArchive {
    pub(crate) fn of(archive: &OpenArchive) -> Self {
        Self {
            root: archive.root.clone(),
            mode: archive.header.mode(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn mode(&self) -> VaultMode {
        self.mode
    }
}

pub struct PreparedArchive {
    vault: UnlockedVault,
    archive: OpenArchive,
}

impl PreparedArchive {
    pub(crate) fn into_parts(self) -> (UnlockedVault, OpenArchive) {
        (self.vault, self.archive)
    }

    fn assemble(
        root: &Path,
        header: VaultHeader,
        vault: UnlockedVault,
        lock: ArchiveLock<SystemWallClock>,
    ) -> Result<Self, CoreError> {
        let lock = Arc::new(Mutex::new(lock));
        spawn_lock_heartbeat(&lock, HEARTBEAT_INTERVAL).map_err(CoreError::storage_io)?;
        let archive = OpenArchive {
            root: root.to_path_buf(),
            header,
            lock,
            syncs: SyncRegistry::default(),
        };
        Ok(Self { vault, archive })
    }
}
