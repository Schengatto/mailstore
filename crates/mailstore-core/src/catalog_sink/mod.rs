mod archiver;

use mailstore_imap::{
    ArchiveSink, Archived, FetchedMessage, Folder, FolderCursor, FolderKey, SinkError,
};
use mailstore_store::{
    AccountId, BlobStore, Catalog, CatalogBatch, FolderMark, FolderRecord, MessageAnalyzer,
    WallClock,
};
use thiserror::Error;

use self::archiver::{Archiver, PlacementTarget, unix_seconds};

#[derive(Debug, Error)]
enum CatalogSinkError {
    #[error("no folder is open for archiving")]
    NoOpenFolder,
    #[error("cursor does not belong to the folder being archived")]
    ForeignCursor,
}

#[derive(Clone, Copy)]
pub struct SinkArchive<'a, 'vault> {
    pub catalog: &'a Catalog<'vault>,
    pub blobs: &'a BlobStore<'vault>,
}

pub struct CatalogSink<'a, 'vault, A, C> {
    archive: SinkArchive<'a, 'vault>,
    analyzer: &'a A,
    clock: &'a C,
    account: AccountId,
    folder: Option<FolderRecord>,
    batch: Option<CatalogBatch<'a>>,
}

impl<'a, 'vault, A: MessageAnalyzer, C: WallClock> CatalogSink<'a, 'vault, A, C> {
    pub fn new(
        archive: SinkArchive<'a, 'vault>,
        analyzer: &'a A,
        clock: &'a C,
        account: AccountId,
    ) -> Self {
        Self {
            archive,
            analyzer,
            clock,
            account,
            folder: None,
            batch: None,
        }
    }

    fn batch_or_begin(&mut self) -> Result<CatalogBatch<'a>, SinkError> {
        match self.batch.take() {
            Some(batch) => Ok(batch),
            None => self.archive.catalog.begin_batch().map_err(SinkError::new),
        }
    }

    fn open_folder(&self, cursor: &FolderCursor) -> Result<FolderRecord, SinkError> {
        let folder = self
            .folder
            .ok_or_else(|| SinkError::new(CatalogSinkError::NoOpenFolder))?;
        if cursor.folder != FolderKey(folder.id.get()) {
            return Err(SinkError::new(CatalogSinkError::ForeignCursor));
        }
        Ok(folder)
    }
}

fn mark_of(cursor: &FolderCursor) -> FolderMark {
    FolderMark {
        uid_validity: cursor.uid_validity,
        uid_next: cursor.uid_next,
    }
}

impl<A: MessageAnalyzer, C: WallClock> ArchiveSink for CatalogSink<'_, '_, A, C> {
    fn folder_cursor(&mut self, folder: &Folder) -> Result<FolderCursor, SinkError> {
        self.batch = None;
        let delimiter = folder.delimiter.as_deref().unwrap_or_default();
        let record = self
            .archive
            .catalog
            .folder_record(self.account, &folder.name, delimiter)
            .map_err(SinkError::new)?;
        self.folder = Some(record);
        Ok(FolderCursor {
            folder: FolderKey(record.id.get()),
            uid_validity: record.mark.uid_validity,
            uid_next: record.mark.uid_next,
        })
    }

    fn archive_message(
        &mut self,
        cursor: &FolderCursor,
        message: &FetchedMessage,
    ) -> Result<Archived, SinkError> {
        let batch = self.batch_or_begin()?;
        let folder = self.open_folder(cursor)?;
        let archiver = Archiver {
            blobs: self.archive.blobs,
            analyzer: self.analyzer,
            clock: self.clock,
        };
        let target = PlacementTarget {
            folder: folder.id,
            uid_validity: cursor.uid_validity,
        };
        let archived = archiver
            .archive(&batch, target, message)
            .map_err(SinkError::new)?;
        self.batch = Some(batch);
        Ok(archived)
    }

    fn commit_batch(&mut self, cursor: &FolderCursor) -> Result<(), SinkError> {
        let batch = self.batch_or_begin()?;
        let folder = self.open_folder(cursor)?;
        batch
            .commit(folder.id, mark_of(cursor))
            .map_err(SinkError::new)
    }

    fn complete_folder(&mut self, cursor: &FolderCursor) -> Result<(), SinkError> {
        let batch = self.batch_or_begin()?;
        let folder = self.open_folder(cursor)?;
        batch
            .complete(folder.id, mark_of(cursor))
            .map_err(SinkError::new)
    }

    fn mark_account_synced(&mut self) -> Result<(), SinkError> {
        self.archive
            .catalog
            .mark_account_synced(self.account, unix_seconds(self.clock.now()))
            .map_err(SinkError::new)
    }
}
