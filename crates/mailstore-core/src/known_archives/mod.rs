use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mailstore_store::{read_file_bounded, read_vault_header, write_file_atomically};
use mailstore_vault::{ArchiveId, VaultHeader, VaultMode};

use crate::error::CoreError;
use crate::input::RootSource;

mod registry;

use registry::Registry;

const FILE_NAME: &str = "known-archives.json";
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct KnownArchives {
    file: PathBuf,
    exclusive: Arc<Mutex<()>>,
}

fn root_key(root: &Path) -> String {
    root.to_string_lossy().into_owned()
}

impl KnownArchives {
    pub fn in_directory(directory: &Path) -> Self {
        Self {
            file: directory.join(FILE_NAME),
            exclusive: Arc::new(Mutex::new(())),
        }
    }

    pub fn forget(&self, root: &Path, archive_id: Option<&ArchiveId>) -> Result<(), CoreError> {
        self.update(|registry| registry.forget(&root_key(root), archive_id))
    }

    pub fn forget_archive_at(&self, root: RootSource<'_>) -> Result<(), CoreError> {
        let root = root.resolve()?;
        let archive_id = read_vault_header(&root)
            .ok()
            .map(|header| *header.archive_id());
        self.forget(&root, archive_id.as_ref())
    }

    pub fn reset(&self) -> Result<(), CoreError> {
        match std::fs::remove_file(&self.file) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(CoreError::KnownArchivesUnavailable)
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
    }

    pub(crate) fn replace_for_new_archive(
        &self,
        root: &Path,
        header: &VaultHeader,
    ) -> Result<(), CoreError> {
        let archive_id = (header.mode() == VaultMode::Encrypted).then(|| *header.archive_id());
        self.update(|registry| registry.replace_root(&root_key(root), archive_id))
    }

    fn hold(&self) -> MutexGuard<'_, ()> {
        self.exclusive
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn update(&self, change: impl FnOnce(&mut Registry) -> bool) -> Result<(), CoreError> {
        let _exclusive = self.hold();
        let mut registry = self.load()?;
        if change(&mut registry) {
            self.save(&registry)?;
        }
        Ok(())
    }

    fn load(&self) -> Result<Registry, CoreError> {
        let bytes = read_file_bounded(&self.file, MAX_FILE_BYTES)
            .map_err(|_| CoreError::KnownArchivesUnavailable)?;
        match bytes {
            None => Ok(Registry::default()),
            Some(bytes) => Registry::parse(&bytes).ok_or(CoreError::KnownArchivesUnavailable),
        }
    }

    fn save(&self, registry: &Registry) -> Result<(), CoreError> {
        let json = registry
            .to_json()
            .filter(|json| json.len() as u64 <= MAX_FILE_BYTES)
            .ok_or(CoreError::KnownArchivesUnavailable)?;
        write_file_atomically(&self.file, &json).map_err(|_| CoreError::KnownArchivesUnavailable)
    }
}
