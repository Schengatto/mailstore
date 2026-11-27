use std::collections::HashSet;
use std::fmt;

use mailstore_imap::{
    ArchiveSink, Archived, FetchedMessage, Folder, FolderCursor, FolderKey, MessageOutcome,
    PlacementOutcome, SinkError,
};

#[derive(Debug)]
struct MemorySinkFailure;

impl fmt::Display for MemorySinkFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("memory sink failure")
    }
}

impl std::error::Error for MemorySinkFailure {}

pub struct StoredFolder {
    pub path: String,
    pub cursor: FolderCursor,
}

#[derive(Default)]
pub struct MemorySink {
    pub folders: Vec<StoredFolder>,
    pub messages: HashSet<Vec<u8>>,
    pub placements: HashSet<(FolderKey, u32)>,
    pub commits: Vec<FolderCursor>,
    pub completions: Vec<FolderCursor>,
    pub synced: bool,
    pub fail_after: Option<usize>,
    pub fail_commits: bool,
    pub archive_calls: usize,
    pub calls_after_failure: usize,
    pub folder_cursor_calls: usize,
    failed: bool,
}

impl MemorySink {
    pub fn failing_after(archived_messages: usize) -> Self {
        Self {
            fail_after: Some(archived_messages),
            ..Self::default()
        }
    }

    pub fn failing_commits() -> Self {
        Self {
            fail_commits: true,
            ..Self::default()
        }
    }

    pub fn paths(&self) -> Vec<&str> {
        self.folders
            .iter()
            .map(|folder| folder.path.as_str())
            .collect()
    }

    pub fn cursor_of(&self, path: &str) -> Option<FolderCursor> {
        self.folders
            .iter()
            .find(|folder| folder.path == path)
            .map(|folder| folder.cursor)
    }

    fn enter(&mut self) {
        self.calls_after_failure += usize::from(self.failed);
    }

    fn store(&mut self, cursor: &FolderCursor) {
        if let Some(folder) = self
            .folders
            .iter_mut()
            .find(|folder| folder.cursor.folder == cursor.folder)
        {
            folder.cursor = *cursor;
        }
    }
}

impl ArchiveSink for MemorySink {
    fn folder_cursor(&mut self, folder: &Folder) -> Result<FolderCursor, SinkError> {
        self.enter();
        self.folder_cursor_calls += 1;
        if let Some(stored) = self
            .folders
            .iter()
            .find(|stored| stored.path == folder.name)
        {
            return Ok(stored.cursor);
        }
        let cursor = FolderCursor {
            folder: FolderKey(i64::try_from(self.folders.len() + 1).unwrap_or(i64::MAX)),
            uid_validity: 0,
            uid_next: 1,
        };
        self.folders.push(StoredFolder {
            path: folder.name.clone(),
            cursor,
        });
        Ok(cursor)
    }

    fn archive_message(
        &mut self,
        cursor: &FolderCursor,
        message: &FetchedMessage,
    ) -> Result<Archived, SinkError> {
        self.enter();
        if self.fail_after == Some(self.archive_calls) {
            self.failed = true;
            return Err(SinkError::new(MemorySinkFailure));
        }
        self.archive_calls += 1;
        let message_outcome = if self.messages.insert(message.raw.clone()) {
            MessageOutcome::Added
        } else {
            MessageOutcome::Known
        };
        let placement = if self.placements.insert((cursor.folder, message.uid)) {
            PlacementOutcome::Added
        } else {
            PlacementOutcome::Skipped
        };
        Ok(Archived {
            message: message_outcome,
            placement,
        })
    }

    fn commit_batch(&mut self, cursor: &FolderCursor) -> Result<(), SinkError> {
        self.enter();
        if self.fail_commits {
            self.failed = true;
            return Err(SinkError::new(MemorySinkFailure));
        }
        self.store(cursor);
        self.commits.push(*cursor);
        Ok(())
    }

    fn complete_folder(&mut self, cursor: &FolderCursor) -> Result<(), SinkError> {
        self.enter();
        self.store(cursor);
        self.completions.push(*cursor);
        Ok(())
    }

    fn mark_account_synced(&mut self) -> Result<(), SinkError> {
        self.enter();
        self.synced = true;
        Ok(())
    }
}
