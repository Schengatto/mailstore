mod core;
mod imap;
mod oauth;

use mailstore_core::InputField as CoreField;
use mailstore_store::StoreError;
use mailstore_vault::VaultError;

use super::{InputField, IpcError, LockHolderView};

impl From<CoreField> for InputField {
    fn from(field: CoreField) -> Self {
        match field {
            CoreField::Root => Self::Root,
            CoreField::Credential => Self::Credential,
            CoreField::Password => Self::Password,
            CoreField::RecoveryCode => Self::RecoveryCode,
            CoreField::Email => Self::Email,
            CoreField::ProviderId => Self::ProviderId,
            CoreField::DisplayName => Self::DisplayName,
            CoreField::Username => Self::Username,
            CoreField::Server => Self::Server,
            CoreField::Host => Self::Host,
            CoreField::Port => Self::Port,
            CoreField::AuthMethod => Self::AuthMethod,
            CoreField::SettingValue => Self::SettingValue,
            CoreField::Takeover => Self::Takeover,
            CoreField::PageLimit => Self::PageLimit,
            CoreField::Cursor => Self::Cursor,
            CoreField::FolderName => Self::FolderName,
            CoreField::Query => Self::Query,
        }
    }
}

impl From<StoreError> for IpcError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Vault(vault_error) => Self::from(vault_error),
            StoreError::ArchiveUnavailable => Self::ArchiveUnavailable,
            StoreError::VaultExists | StoreError::CatalogExists => Self::ArchiveNotEmpty,
            StoreError::VaultMissing | StoreError::CatalogMissing => Self::ArchiveNotFound,
            StoreError::ArchiveInUse { holder, stale } => Self::ArchiveInUse {
                holder: LockHolderView::from(holder.as_ref()),
                stale,
            },
            StoreError::ArchiveLockLost => Self::ArchiveLockLost,
            StoreError::CatalogTooNew { .. } => Self::ArchiveTooNew,
            StoreError::DigestMismatch
            | StoreError::UnexpectedEntry
            | StoreError::CatalogKeyRejected
            | StoreError::CatalogUnencrypted
            | StoreError::Tombstones(_) => Self::ArchiveCorrupt,
            _ => Self::StorageFailed,
        }
    }
}

impl From<VaultError> for IpcError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::EmptyPassword => Self::InvalidInput {
                field: InputField::Password,
            },
            VaultError::MalformedRecoveryCode => Self::InvalidInput {
                field: InputField::RecoveryCode,
            },
            VaultError::InvalidCredentials => Self::InvalidCredentials,
            VaultError::NotEncrypted => Self::NotEncrypted,
            VaultError::UnsupportedVersion(_) => Self::ArchiveTooNew,
            VaultError::MalformedHeader(_)
            | VaultError::KdfParamsOutOfBounds
            | VaultError::BlobCorrupted
            | VaultError::BlobTruncated
            | VaultError::UnsupportedBlobVersion(_)
            | VaultError::BlobTooLarge => Self::ArchiveCorrupt,
            VaultError::HeaderSerialization(_) => Self::StorageFailed,
            VaultError::RandomUnavailable
            | VaultError::KeyDerivation
            | VaultError::EncryptionFailed => Self::VaultUnavailable,
        }
    }
}
