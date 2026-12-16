use mailstore_imap::{ArchiveSink, Archived, FetchedMessage, Folder, FolderCursor, SinkError};

use super::lease::{LeaseGuard, SyncLease};
use crate::error::CoreError;

#[derive(Debug, thiserror::Error)]
#[error("the sync lease no longer permits archive writes")]
struct LeaseRefused;

pub(crate) struct LeasedSink<'l, S> {
    lease: &'l SyncLease,
    inner: S,
    first_error: Option<CoreError>,
}

impl<'l, S: ArchiveSink> LeasedSink<'l, S> {
    pub(crate) fn new(lease: &'l SyncLease, inner: S) -> Self {
        Self {
            lease,
            inner,
            first_error: None,
        }
    }

    pub(crate) fn into_error(self) -> Option<CoreError> {
        self.first_error
    }

    fn refuse(&mut self, error: CoreError) -> SinkError {
        self.first_error.get_or_insert(error);
        SinkError::new(LeaseRefused)
    }

    fn enter(&mut self) -> Result<LeaseGuard<'l>, SinkError> {
        let lease = self.lease;
        lease.enter().map_err(|error| self.refuse(error))
    }
}

impl<S: ArchiveSink> ArchiveSink for LeasedSink<'_, S> {
    fn folder_cursor(&mut self, folder: &Folder) -> Result<FolderCursor, SinkError> {
        let _guard = self.enter()?;
        self.inner.folder_cursor(folder)
    }

    fn archive_message(
        &mut self,
        cursor: &FolderCursor,
        message: &FetchedMessage,
    ) -> Result<Archived, SinkError> {
        let _guard = self.enter()?;
        self.inner.archive_message(cursor, message)
    }

    fn commit_batch(&mut self, cursor: &FolderCursor) -> Result<(), SinkError> {
        let _guard = self.enter()?;
        self.inner.commit_batch(cursor)
    }

    fn complete_folder(&mut self, cursor: &FolderCursor) -> Result<(), SinkError> {
        let _guard = self.enter()?;
        self.inner.complete_folder(cursor)
    }

    fn mark_account_synced(&mut self) -> Result<(), SinkError> {
        let _guard = self.enter()?;
        self.inner.mark_account_synced()
    }
}

#[cfg(test)]
mod tests;
