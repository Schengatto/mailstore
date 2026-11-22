#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("the vault is locked")]
    VaultLocked,
    #[error("the archive is encrypted: a credential is required")]
    CredentialRequired,
    #[error("invalid attachment file name")]
    InvalidAttachmentName,
    #[error(transparent)]
    Vault(#[from] mailstore_vault::VaultError),
    #[error("temporary attachment storage failed: {0}")]
    TempStorage(#[from] std::io::Error),
}
