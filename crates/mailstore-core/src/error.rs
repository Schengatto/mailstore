use crate::input::InputField;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("the vault is locked")]
    VaultLocked,
    #[error("the archive is encrypted: a credential is required")]
    CredentialRequired,
    #[error("invalid attachment file name")]
    InvalidAttachmentName,
    #[error("no archive is open")]
    NoArchiveOpen,
    #[error("invalid input: {0:?}")]
    InvalidInput(InputField),
    #[error("unknown provider")]
    UnknownProvider,
    #[error("account not found")]
    AccountNotFound,
    #[error(transparent)]
    Store(#[from] mailstore_store::StoreError),
    #[error(transparent)]
    Vault(#[from] mailstore_vault::VaultError),
    #[error("temporary attachment storage failed: {0}")]
    TempStorage(#[from] std::io::Error),
}
