use mailstore_core::CoreError;
use serde::Serialize;
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "code")]
pub enum IpcError {
    VaultLocked,
    CredentialRequired,
    InvalidAttachmentName,
    VaultUnavailable,
    TempStorageFailed,
    SessionUnavailable,
}

impl From<CoreError> for IpcError {
    fn from(error: CoreError) -> Self {
        match error {
            CoreError::VaultLocked => Self::VaultLocked,
            CoreError::CredentialRequired => Self::CredentialRequired,
            CoreError::InvalidAttachmentName => Self::InvalidAttachmentName,
            CoreError::Vault(_) => Self::VaultUnavailable,
            CoreError::TempStorage(_) => Self::TempStorageFailed,
        }
    }
}
