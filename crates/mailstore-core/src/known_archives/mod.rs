use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mailstore_store::{read_file_bounded, read_vault_header, write_file_atomically};
use mailstore_vault::{ArchiveId, VaultHeader, VaultMode};

use crate::error::CoreError;
use crate::input::RootSource;

mod failure;
mod registry;
mod root_key;

pub use failure::RecordFailure;
use registry::Registry;
use root_key::root_key;

const FILE_NAME: &str = "known-archives.json";
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct KnownArchives {
    file: PathBuf,
    exclusive: Arc<Mutex<()>>,
}

impl KnownArchives {
    pub fn in_directory(directory: &Path) -> Self {
        Self {
            file: directory.join(FILE_NAME),
            exclusive: Arc::new(Mutex::new(())),
        }
    }

    pub fn forget(
        &self,
        root: RootSource<'_>,
        archive_id: Option<&ArchiveId>,
    ) -> Result<bool, CoreError> {
        let root = root_key(&root.resolve()?);
        self.update(|registry| registry.forget(&root, archive_id))
    }

    pub fn forget_archive_at(&self, root: RootSource<'_>) -> Result<bool, CoreError> {
        let root = root.resolve()?;
        let archive_id = read_vault_header(&root)
            .ok()
            .map(|header| *header.archive_id());
        self.forget(RootSource::Resolved(&root), archive_id.as_ref())
    }

    pub fn reset(&self) -> Result<(), CoreError> {
        let _exclusive = self.hold();
        match std::fs::remove_file(&self.file) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(RecordFailure::Unwritable(error.kind()).into())
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn require_not_downgraded(
        &self,
        root: &Path,
        header: &VaultHeader,
    ) -> Result<(), CoreError> {
        if header.mode() == VaultMode::Encrypted {
            return Ok(());
        }
        let _exclusive = self.hold();
        if self.load()?.pins(&root_key(root), header.archive_id()) {
            return Err(CoreError::EncryptionDowngradeBlocked);
        }
        Ok(())
    }

    pub(crate) fn remember_encrypted(
        &self,
        root: &Path,
        header: &VaultHeader,
    ) -> Result<(), CoreError> {
        if header.mode() != VaultMode::Encrypted {
            return Ok(());
        }
        self.update(|registry| registry.remember(&root_key(root), *header.archive_id()))
            .map(drop)
    }

    pub(crate) fn require_creatable(
        &self,
        root: &Path,
        header: &VaultHeader,
    ) -> Result<(), CoreError> {
        if header.mode() == VaultMode::Plaintext {
            return self.require_not_downgraded(root, header);
        }
        let _exclusive = self.hold();
        self.load().map(drop)
    }

    pub(crate) fn record_created(
        &self,
        root: &Path,
        header: &VaultHeader,
    ) -> Result<(), CoreError> {
        if header.mode() != VaultMode::Encrypted {
            return Ok(());
        }
        let archive_id = Some(*header.archive_id());
        self.update(|registry| registry.replace_root(&root_key(root), archive_id))
            .map(drop)
    }

    fn hold(&self) -> MutexGuard<'_, ()> {
        self.exclusive
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn update(&self, change: impl FnOnce(&mut Registry) -> bool) -> Result<bool, CoreError> {
        let _exclusive = self.hold();
        let mut registry = self.load()?;
        let changed = change(&mut registry);
        if changed {
            self.save(&registry)?;
        }
        Ok(changed)
    }

    fn load(&self) -> Result<Registry, CoreError> {
        let bytes = read_file_bounded(&self.file, MAX_FILE_BYTES)
            .map_err(|error| RecordFailure::Unreadable(error.kind()))?;
        match bytes {
            None => Ok(Registry::default()),
            Some(bytes) => Ok(Registry::parse(&bytes)?),
        }
    }

    fn save(&self, registry: &Registry) -> Result<(), CoreError> {
        let json = registry.to_json()?;
        if json.len() as u64 > MAX_FILE_BYTES {
            return Err(RecordFailure::Unwritable(ErrorKind::InvalidData).into());
        }
        write_file_atomically(&self.file, &json)
            .map_err(|error| RecordFailure::Unwritable(error.kind()).into())
    }
}
