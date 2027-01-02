use mailstore_core::CoreError;

use crate::ipc::IpcError;

impl From<CoreError> for IpcError {
    fn from(error: CoreError) -> Self {
        match error {
            CoreError::VaultLocked => Self::VaultLocked,
            CoreError::CredentialRequired => Self::CredentialRequired,
            CoreError::InvalidAttachmentName => Self::InvalidAttachmentName,
            CoreError::NoArchiveOpen => Self::NoArchiveOpen,
            CoreError::InvalidInput(field) => Self::InvalidInput {
                field: field.into(),
            },
            CoreError::ArchiveNotEmpty => Self::ArchiveNotEmpty,
            CoreError::EncryptionDowngradeBlocked => Self::EncryptionDowngradeBlocked,
            CoreError::KnownArchivesUnavailable(_) => Self::KnownArchivesUnavailable,
            CoreError::UnknownProvider => Self::UnknownProvider,
            CoreError::AccountNotFound => Self::AccountNotFound,
            CoreError::FolderNotFound => Self::FolderNotFound,
            CoreError::MessageNotFound => Self::MessageNotFound,
            CoreError::MessageUnparsable => Self::MessageUnparsable,
            CoreError::AttachmentNotFound => Self::AttachmentNotFound,
            CoreError::AttachmentTooLarge => Self::AttachmentTooLarge,
            CoreError::Store(store_error) => Self::from(store_error),
            CoreError::Vault(vault_error) => Self::from(vault_error),
            CoreError::TempStorage(_) => Self::TempStorageFailed,
            CoreError::ReauthorizationRequired => Self::ReauthorizationRequired,
            CoreError::OAuth(oauth_error) => Self::from(oauth_error),
            CoreError::OAuthRefreshTokenMissing => Self::OAuthRefreshTokenMissing,
            CoreError::OAuthIdentityRejected => Self::OAuthIdentityRejected,
            CoreError::SyncAlreadyRunning => Self::SyncAlreadyRunning,
            CoreError::SyncInProgress => Self::SyncInProgress,
            CoreError::Imap(failure) => Self::from(failure),
        }
    }
}
