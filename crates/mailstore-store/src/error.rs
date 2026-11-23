use std::io;

use mailstore_vault::VaultError;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("blob store I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error(transparent)]
    Vault(#[from] VaultError),
    #[error("blob content does not match its digest")]
    DigestMismatch,
}
