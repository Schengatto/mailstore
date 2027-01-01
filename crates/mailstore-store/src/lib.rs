mod archive_lock;
mod archive_usage;
mod atomic_file;
mod blob_store;
mod catalog;
mod digest;
mod durability;
mod error;
mod hashing;
mod media_checks;
mod message_ref;
mod sealing;
mod stored;
mod temp_files;
mod tombstones;
mod vault_file;
mod verified_reader;

#[cfg(test)]
mod portability;

pub use archive_lock::{
    ArchiveLock, DeviceId, HEARTBEAT_INTERVAL, LockHolder, LockOwner, STALE_AFTER, SystemWallClock,
    WallClock,
};
pub use archive_usage::{ArchiveUsage, archive_usage};
pub use atomic_file::{read_file_bounded, write_file_atomically};
pub use blob_store::{BLOBS_DIR, BlobStore};
pub use catalog::{
    AccountChanges, AccountId, AccountRecord, CATALOG_FILE, CATALOG_SIDE_FILE_SUFFIXES, Catalog,
    CatalogBatch, CatalogCounts, CatalogKey, CatalogSearch, CatalogTombstones, FolderEntry,
    FolderId, FolderMark, FolderRecord, IntegrityOutcome, MAX_PAGE_LIMIT, MessageAnalyzer,
    MessageCursor, MessageDetailRecord, MessageMetadata, MessageRowId, MessageSummaryRecord,
    MessageText, NewAccount, NewMessage, NewPlacement, OAuthTokenRecord, PlacementOutcome,
    RebuildFailure, RebuildReport, RecordedMessage, SearchPage, SearchResults, SummaryPage,
    TextExtractor,
};
pub use digest::MessageDigest;
pub use error::StoreError;
pub use media_checks::canonical_archive_root;
pub use message_ref::MessageRef;
pub use sealing::BlobSealing;
pub use stored::Stored;
pub use tombstones::{MemoryTombstones, Tombstones};
pub use vault_file::{VAULT_FILE, read_vault_header, replace_vault_header, write_new_vault_header};
pub use verified_reader::VerifiedBlobReader;
