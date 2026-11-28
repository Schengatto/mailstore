mod credentials;
mod error;
mod session;
mod settings;
mod sync;
mod transport;
mod trust;

pub use credentials::Credentials;
pub use error::ImapError;
pub use session::{
    FetchedMessage, Folder, FolderState, FolderStatus, MAX_REPLY_BYTES, ReadOnlySession, UidRange,
};
pub use settings::{ConnectionSettings, ServerEndpoint, Timeouts, TlsMode};
pub use sync::{
    ArchiveSink, Archived, COMMIT_EVERY, FailureCode, FolderCursor, FolderFailure,
    FolderFailureCode, FolderKey, FolderResult, MAX_LISTED_SKIPPED_MESSAGES,
    MAX_SEARCHES_PER_WINDOW, MessageOutcome, PlacementOutcome, SEARCH_CHUNK, SinkError, SkipReason,
    SkippedMessage, SyncCancel, SyncEngine, SyncEvent, SyncObserver, SyncOutcome, SyncReport,
    SyncRequest, UID_WINDOW,
};
pub use trust::TlsTrust;
