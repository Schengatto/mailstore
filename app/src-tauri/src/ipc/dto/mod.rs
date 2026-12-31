mod accounts;
mod archive;
mod attachment;
mod content;
mod folders;
mod messages;
mod oauth;
mod secret;
mod settings;
mod sync;

pub type Nullable<T> = Option<T>;

pub use accounts::{
    Account, AccountCreateInput, AccountKey, AccountUpdateInput, ConnectionSecurity, ServerInput,
};
pub use archive::{
    ArchiveInfo, ArchiveOpenInput, ArchiveStats, CreatedArchive, CredentialInput, IntegrityReport,
    ProtectionInput, RebuildSummaryView, VaultStatus,
};
pub use attachment::{AttachmentHeader, AttachmentPayload};
pub use content::{AttachmentView, MessageContentView};
pub use folders::{Folder, FolderKey, MessageCount};
pub use messages::{MessageCursor, MessageDetail, MessageKey, MessageSummary, SearchCursor};
pub use oauth::OAuthAuthorizeInput;
pub use secret::{ParsedCredential, ParsedProtection, calibrated_params, secret};
pub use settings::{SettingUpdateInput, SettingsView, ThemeView};
pub use sync::{SyncProgress, SyncProgressEvent, finished_of, progress_of};
