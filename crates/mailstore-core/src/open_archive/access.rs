use std::path::Path;

use mailstore_store::{BlobStore, Catalog};
use mailstore_vault::VaultHeader;

use super::OpenArchive;
use crate::error::CoreError;
use crate::lock_heartbeat::lock_recovering_poison;
use crate::unlocked_vault::UnlockedVault;

pub struct ArchiveAccess<'a> {
    vault: &'a UnlockedVault,
    archive: &'a OpenArchive,
}

impl<'a> ArchiveAccess<'a> {
    pub(crate) fn new(vault: &'a UnlockedVault, archive: &'a OpenArchive) -> Self {
        Self { vault, archive }
    }

    pub fn catalog(&self) -> Result<Catalog<'a>, CoreError> {
        Ok(Catalog::open(
            &self.archive.root,
            self.vault.catalog_key(),
        )?)
    }

    pub fn blobs(&self) -> BlobStore<'a> {
        BlobStore::new(&self.archive.root, self.vault.blob_sealing())
    }

    pub fn ensure_writable(&self) -> Result<(), CoreError> {
        Ok(lock_recovering_poison(&self.archive.lock).ensure_held()?)
    }

    pub fn header(&self) -> &'a VaultHeader {
        &self.archive.header
    }

    pub fn root(&self) -> &'a Path {
        &self.archive.root
    }
}
