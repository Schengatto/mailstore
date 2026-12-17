use std::path::Path;

use mailstore_store::{AccountId, BlobStore, Catalog};
use mailstore_vault::{ArchiveId, VaultHeader};

use super::OpenArchive;
use crate::error::CoreError;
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
        Ok(Catalog::open(&self.archive.root, self.vault.catalog_key())?)
    }

    pub fn blobs(&self) -> BlobStore<'a> {
        BlobStore::new(&self.archive.root, self.vault.blob_sealing())
    }

    pub fn ensure_writable(&self) -> Result<(), CoreError> {
        self.archive.ensure_held()
    }

    pub(crate) fn ensure_archive(&self, expected: &ArchiveId) -> Result<(), CoreError> {
        if self.archive.header.archive_id() != expected {
            return Err(CoreError::VaultLocked);
        }
        Ok(())
    }

    pub(crate) fn ensure_no_sync(&self) -> Result<(), CoreError> {
        if self.archive.syncs.is_busy() {
            return Err(CoreError::SyncInProgress);
        }
        Ok(())
    }

    pub(crate) fn ensure_account_idle(&self, account: AccountId) -> Result<(), CoreError> {
        if self.archive.syncs.is_syncing(account) {
            return Err(CoreError::SyncInProgress);
        }
        Ok(())
    }

    pub fn header(&self) -> &'a VaultHeader {
        &self.archive.header
    }

    pub fn root(&self) -> &'a Path {
        &self.archive.root
    }
}
