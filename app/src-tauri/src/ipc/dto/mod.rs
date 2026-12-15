mod accounts;
mod archive;
mod folders;
mod messages;
mod secret;
mod settings;

pub type Nullable<T> = Option<T>;

pub use accounts::{
    Account, AccountCreateInput, AccountKey, AccountUpdateInput, ConnectionSecurity, ServerInput,
};
pub use archive::{
    ArchiveInfo, ArchiveOpenInput, ArchiveStats, CreatedArchive, CredentialInput, IntegrityReport,
    ProtectionInput, VaultStatus,
};
pub use folders::{Folder, FolderKey, MessageCount};
pub use messages::{MessageCursor, MessageDetail, MessageKey, MessageSummary, SearchCursor};
pub use secret::{ParsedCredential, ParsedProtection, calibrated_params, secret};
pub use settings::{SettingUpdateInput, SettingsView, ThemeView};
