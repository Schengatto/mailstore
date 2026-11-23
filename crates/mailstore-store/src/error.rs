use std::error::Error;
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
