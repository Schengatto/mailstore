mod access_tokens;
pub mod accounts;
mod attachment_text;
mod catalog_sink;
mod clock;
mod contained;
pub mod content;
mod error;
pub mod folders;
mod idle_timeout;
mod imap_failure;
mod input;
mod known_archives;
mod lock_heartbeat;
pub mod maintenance;
pub mod messages;
mod mime_analyzer;
mod oauth_login;
mod open_archive;
mod paging;
mod rebuild_extractor;
mod remote;
pub mod search;
mod session;
pub mod settings;
mod sync;
mod temp_attachments;
mod unlocked_vault;
mod watchdog;

pub use access_tokens::{AccessTokens, REFRESH_MARGIN, SessionTokenVault, TokenVault};
pub use catalog_sink::{CatalogSink, SinkArchive};
pub use clock::{Clock, SystemClock};
pub use contained::contained;
pub use content::{
    AttachmentFile, AttachmentInfo, ContentView, MAX_VIEW_ATTACHMENTS, MAX_VIEW_HTML_BYTES,
    MAX_VIEW_TEXT_BYTES, message_attachment, message_content, read_message,
};
pub use error::CoreError;
pub use idle_timeout::IdleTimeout;
pub use imap_failure::ImapFailure;
pub use input::{
    InputField, MAX_ROOT_PATH_BYTES, RootSource, require_archive_root_path, require_secret,
    require_text, resolve_archive_root,
};
pub use known_archives::{KnownArchives, RecordFailure};
pub use lock_heartbeat::{SharedArchiveLock, spawn_lock_heartbeat};
pub use mailstore_store::{
    AccountId, DeviceId, FolderEntry, FolderId, LockHolder, LockOwner, MessageCursor,
    MessageDetailRecord as MessageDetail, MessageDigest, MessageRowId,
    MessageSummaryRecord as MessageSummary,
};
pub use mime_analyzer::MimeAnalyzer;
pub use oauth_login::{OAuthLogin, OAuthLoginRequest, authorize_oauth};
pub use open_archive::{
    ArchiveAccess, OpenArchive, OpenCredential, OpenRequest, PreparedArchive, Protection,
    RememberedArchive, change_password,
};
pub use paging::{DEFAULT_PAGE_LIMIT, MAX_PAGE_LIMIT, Page, PageRequest, page_limit};
pub use remote::RemoteServices;
pub use session::VaultSession;
pub use sync::{
    CancelReason, LeaseGuard, LeaseId, LeaseState, PreparedSync, SyncAccount, SyncContext, SyncJob,
    SyncLease, SyncRunOutcome, SyncSummary, cancel_sync, prepare_sync, run_sync,
};
pub use temp_attachments::TempAttachments;
pub use unlocked_vault::UnlockedVault;
pub use watchdog::{SharedSession, lock_shared_session, spawn_idle_watchdog};
