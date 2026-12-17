mod summary;

use mailstore_imap::{FolderFailureCode, FolderResult, SkipReason, SyncEvent};
use serde::Serialize;
use specta::Type;
use tauri_specta::Event;

use super::{AccountKey, Nullable};
use crate::ipc::IpcError;
pub use summary::finished_of;

#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct SyncProgressEvent {
    pub account_id: AccountKey,
    pub progress: SyncProgress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum SyncSkipReason {
    MissingBody,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum SyncFolderFailure {
    Rejected,
    MissingUidValidity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum SyncCancelReason {
    User,
    VaultLocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum SyncOutcomeView {
    Completed,
    Cancelled { reason: SyncCancelReason },
    Failed { error: IpcError },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FailedFolderView {
    pub path: String,
    pub code: SyncFolderFailure,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkippedMessageView {
    pub path: String,
    pub uid: u32,
    pub reason: SyncSkipReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum SyncProgress {
    Connecting,
    FoldersListed {
        total: u32,
    },
    FolderStarted {
        path: String,
        index: u32,
        total_folders: u32,
        new_messages: u32,
    },
    MessageProgress {
        path: String,
        done: u32,
        total: u32,
    },
    BatchCommitted {
        path: String,
        messages: u32,
    },
    MessageSkipped {
        path: String,
        uid: u32,
        reason: SyncSkipReason,
    },
    FolderFinished {
        path: String,
        failure: Nullable<SyncFolderFailure>,
    },
    Finished {
        outcome: SyncOutcomeView,
        messages_added: u32,
        placements_added: u32,
        folders_completed: u32,
        folders_failed: Vec<FailedFolderView>,
        skipped: Vec<SkippedMessageView>,
        skipped_unlisted: u32,
    },
}

impl From<SkipReason> for SyncSkipReason {
    fn from(reason: SkipReason) -> Self {
        match reason {
            SkipReason::MissingBody => Self::MissingBody,
            SkipReason::Rejected => Self::Rejected,
        }
    }
}

impl From<FolderFailureCode> for SyncFolderFailure {
    fn from(code: FolderFailureCode) -> Self {
        match code {
            FolderFailureCode::Rejected => Self::Rejected,
            FolderFailureCode::MissingUidValidity => Self::MissingUidValidity,
        }
    }
}

fn saturating_count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn failure_of(result: FolderResult) -> Option<SyncFolderFailure> {
    match result {
        FolderResult::Completed => None,
        FolderResult::Failed(code) => Some(code.into()),
    }
}

pub fn progress_of(event: SyncEvent) -> Option<SyncProgress> {
    let progress = match event {
        SyncEvent::Connecting => SyncProgress::Connecting,
        SyncEvent::FoldersListed { total } => SyncProgress::FoldersListed {
            total: saturating_count(total),
        },
        SyncEvent::FolderStarted {
            path,
            index,
            total_folders,
            new_messages,
        } => SyncProgress::FolderStarted {
            path,
            index: saturating_count(index),
            total_folders: saturating_count(total_folders),
            new_messages: saturating_count(new_messages),
        },
        SyncEvent::MessageProgress { path, done, total } => SyncProgress::MessageProgress {
            path,
            done: saturating_count(done),
            total: saturating_count(total),
        },
        SyncEvent::BatchCommitted { path, messages } => SyncProgress::BatchCommitted {
            path,
            messages: saturating_count(messages),
        },
        SyncEvent::MessageSkipped { path, uid, reason } => SyncProgress::MessageSkipped {
            path,
            uid,
            reason: reason.into(),
        },
        SyncEvent::FolderFinished { path, result } => SyncProgress::FolderFinished {
            path,
            failure: failure_of(result),
        },
        SyncEvent::Finished(_) => return None,
    };
    Some(progress)
}
