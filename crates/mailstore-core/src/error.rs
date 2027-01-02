use crate::imap_failure::ImapFailure;
use crate::input::InputField;
use crate::known_archives::RecordFailure;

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
    #[error("the archive folder already contains archive data")]
    ArchiveNotEmpty,
    #[error("the archive was encrypted when it was last opened on this computer")]
    EncryptionDowngradeBlocked,
    #[error("the record of known encrypted archives is unusable: {0}")]
    KnownArchivesUnavailable(#[from] RecordFailure),
    #[error("unknown provider")]
    UnknownProvider,
    #[error("account not found")]
    AccountNotFound,
    #[error("folder not found")]
    FolderNotFound,
    #[error("message not found")]
    MessageNotFound,
    #[error("the message could not be parsed")]
    MessageUnparsable,
    #[error("attachment not found")]
    AttachmentNotFound,
    #[error("the attachment is too large")]
    AttachmentTooLarge,
    #[error("a sync is already running for this account")]
    SyncAlreadyRunning,
    #[error("the operation is not allowed while a sync is running")]
    SyncInProgress,
    #[error(transparent)]
    Store(#[from] mailstore_store::StoreError),
    #[error(transparent)]
    Vault(#[from] mailstore_vault::VaultError),
    #[error("temporary attachment storage failed: {0}")]
    TempStorage(#[from] std::io::Error),
    #[error("the account must be authorized again")]
    ReauthorizationRequired,
    #[error(transparent)]
    OAuth(#[from] mailstore_providers::OAuthError),
    #[error("the provider granted no refresh token")]
    OAuthRefreshTokenMissing,
    #[error("the mail server rejected the authorized identity")]
    OAuthIdentityRejected,
    #[error("the IMAP exchange failed: {0:?}")]
    Imap(ImapFailure),
}

impl CoreError {
    pub(crate) fn storage_io(error: std::io::Error) -> Self {
        Self::Store(mailstore_store::StoreError::Io(error))
    }
}
