mod mapping;

use std::time::UNIX_EPOCH;

use mailstore_core::LockHolder;
use serde::Serialize;
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum InputField {
    Root,
    Credential,
    Password,
    RecoveryCode,
    Email,
    ProviderId,
    DisplayName,
    Username,
    Server,
    Host,
    Port,
    AuthMethod,
    SettingValue,
    Takeover,
    PageLimit,
    Cursor,
    FolderName,
    Query,
}

type Nullable<T> = Option<T>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LockHolderView {
    pub device_id: Nullable<String>,
    pub pid: Nullable<u32>,
    #[specta(type = specta_typescript::Number)]
    pub heartbeat_at_ms: u64,
    pub readable: bool,
}

impl From<&LockHolder> for LockHolderView {
    fn from(holder: &LockHolder) -> Self {
        let elapsed = holder.heartbeat_at().duration_since(UNIX_EPOCH);
        Self {
            device_id: holder.device_id().map(|device_id| device_id.to_hex()),
            pid: holder.pid(),
            heartbeat_at_ms: elapsed.map_or(0, |since_epoch| {
                u64::try_from(since_epoch.as_millis()).unwrap_or(u64::MAX)
            }),
            readable: holder.is_readable(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "code")]
pub enum IpcError {
    VaultLocked,
    CredentialRequired,
    InvalidAttachmentName,
    NoArchiveOpen,
    InvalidInput { field: InputField },
    InvalidCredentials,
    NotEncrypted,
    UnknownProvider,
    AccountNotFound,
    FolderNotFound,
    MessageNotFound,
    MessageUnparsable,
    AttachmentNotFound,
    AttachmentTooLarge,
    ArchiveUnavailable,
    ArchiveNotEmpty,
    EncryptionDowngradeBlocked,
    KnownArchivesUnavailable,
    ArchiveNotFound,
    ArchiveInUse { holder: LockHolderView, stale: bool },
    ArchiveLockLost,
    ArchiveTooNew,
    ArchiveCorrupt,
    VaultUnavailable,
    StorageFailed,
    TempStorageFailed,
    SessionUnavailable,
    ReauthorizationRequired,
    OAuthFailed,
    OAuthCancelled,
    OAuthOffline,
    OAuthNotConfigured,
    OAuthRefreshTokenMissing,
    OAuthIdentityRejected,
    SyncAlreadyRunning,
    SyncInProgress,
    ImapConnectionFailed,
    ImapTlsFailed,
    ImapAuthenticationFailed,
    ImapTimeout,
    ImapProtocolError,
    SyncInternal,
}
