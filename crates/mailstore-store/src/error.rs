use std::error::Error;
use std::io;

use mailstore_vault::VaultError;

use crate::archive_lock::LockHolder;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    #[error("blob store I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error(transparent)]
    Vault(#[from] VaultError),
    #[error("blob content does not match its digest")]
    DigestMismatch,
    #[error("archive folder is not available")]
    ArchiveUnavailable,
    #[error("unexpected link or special file in the archive")]
    UnexpectedEntry,
    #[error("tombstone store failed: {0}")]
    Tombstones(#[source] Box<dyn Error + Send + Sync>),
    #[error("vault does not exist in this archive")]
    VaultMissing,
    #[error("vault already exists in this archive")]
    VaultExists,
    #[error("catalog does not exist in this archive")]
    CatalogMissing,
    #[error("catalog already exists in this archive")]
    CatalogExists,
    #[error("catalog key rejected or file is not a catalog database")]
    CatalogKeyRejected,
    #[error("SQLCipher is not available to encrypt the catalog")]
    CatalogUnencrypted,
    #[error("catalog schema version {found} is newer than the supported version {supported}")]
    CatalogTooNew { found: u32, supported: u32 },
    #[error("catalog operation failed: {0}")]
    Catalog(#[source] Box<dyn Error + Send + Sync>),
    #[error("archive is in use by another MailStore process")]
    ArchiveInUse {
        holder: Box<LockHolder>,
        stale: bool,
    },
    #[error("the archive lock was lost")]
    ArchiveLockLost,
}

impl StoreError {
    pub fn from_read_error(error: io::Error) -> Self {
        let wraps_store_failure = error
            .get_ref()
            .is_some_and(|inner| inner.is::<VaultError>() || inner.is::<StoreError>());
        if !wraps_store_failure {
            return Self::Io(error);
        }
        let kind = error.kind();
        match error.into_inner() {
            Some(inner) => Self::from_boxed(inner, kind),
            None => Self::Io(kind.into()),
        }
    }

    fn from_boxed(inner: Box<dyn Error + Send + Sync>, kind: io::ErrorKind) -> Self {
        match inner.downcast::<VaultError>() {
            Ok(vault_error) => Self::Vault(*vault_error),
            Err(inner) => match inner.downcast::<StoreError>() {
                Ok(store_error) => *store_error,
                Err(other) => Self::Io(io::Error::new(kind, other)),
            },
        }
    }
}
