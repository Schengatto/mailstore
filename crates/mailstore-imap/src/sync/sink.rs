use std::error::Error;

use thiserror::Error;

use crate::session::{FetchedMessage, Folder};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FolderKey(pub i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderCursor {
    pub folder: FolderKey,
    pub uid_validity: u32,
    pub uid_next: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageOutcome {
    Added,
    Known,
    Tombstoned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementOutcome {
    Added,
    Updated,
    Skipped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Archived {
    pub message: MessageOutcome,
    pub placement: PlacementOutcome,
}

#[derive(Debug, Error)]
#[error("archive sink failed: {0}")]
pub struct SinkError(#[source] Box<dyn Error + Send + Sync>);

impl SinkError {
    pub fn new(error: impl Error + Send + Sync + 'static) -> Self {
        Self(Box::new(error))
    }
}

pub trait ArchiveSink {
    fn folder_cursor(&mut self, folder: &Folder) -> Result<FolderCursor, SinkError>;
    fn archive_message(
        &mut self,
        cursor: &FolderCursor,
        message: &FetchedMessage,
    ) -> Result<Archived, SinkError>;
    fn commit_batch(&mut self, cursor: &FolderCursor) -> Result<(), SinkError>;
    fn complete_folder(&mut self, cursor: &FolderCursor) -> Result<(), SinkError>;
    fn mark_account_synced(&mut self) -> Result<(), SinkError>;
}
