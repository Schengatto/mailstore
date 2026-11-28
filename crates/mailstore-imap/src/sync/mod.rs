mod cancel;
mod classify;
mod engine;
mod events;
mod folder;
mod halt;
mod sink;
mod uids;
mod watermark;

pub use cancel::SyncCancel;
pub use engine::{SyncEngine, SyncRequest};
pub use events::{
    FailureCode, FolderFailure, FolderFailureCode, FolderResult, SkipReason, SkippedMessage,
    SyncEvent, SyncObserver, SyncOutcome, SyncReport,
};
pub use sink::{
    ArchiveSink, Archived, FolderCursor, FolderKey, MessageOutcome, PlacementOutcome, SinkError,
};

pub const SEARCH_CHUNK: u32 = 5000;
pub const COMMIT_EVERY: usize = 50;
pub const UID_WINDOW: usize = 10_000;
pub const MAX_SEARCHES_PER_WINDOW: u32 = 200;
pub const MAX_LISTED_SKIPPED_MESSAGES: usize = 1000;
