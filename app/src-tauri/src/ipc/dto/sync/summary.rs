use mailstore_core::{CancelReason, SyncRunOutcome, SyncSummary};
use mailstore_imap::{FolderFailure, SkippedMessage};

use super::{
    FailedFolderView, SkippedMessageView, SyncCancelReason, SyncOutcomeView, SyncProgress,
    saturating_count,
};
use crate::ipc::IpcError;

impl From<CancelReason> for SyncCancelReason {
    fn from(reason: CancelReason) -> Self {
        match reason {
            CancelReason::User => Self::User,
            CancelReason::VaultLocked => Self::VaultLocked,
        }
    }
}

impl From<SyncRunOutcome> for SyncOutcomeView {
    fn from(outcome: SyncRunOutcome) -> Self {
        match outcome {
            SyncRunOutcome::Completed => Self::Completed,
            SyncRunOutcome::Cancelled(reason) => Self::Cancelled {
                reason: reason.into(),
            },
            SyncRunOutcome::Failed(error) => Self::Failed {
                error: IpcError::from(error),
            },
        }
    }
}

impl From<FolderFailure> for FailedFolderView {
    fn from(failure: FolderFailure) -> Self {
        Self {
            path: failure.path,
            code: failure.code.into(),
        }
    }
}

impl From<SkippedMessage> for SkippedMessageView {
    fn from(skipped: SkippedMessage) -> Self {
        Self {
            path: skipped.path,
            uid: skipped.uid,
            reason: skipped.reason.into(),
        }
    }
}

pub fn finished_of(summary: SyncSummary) -> SyncProgress {
    let report = summary.report;
    SyncProgress::Finished {
        outcome: summary.outcome.into(),
        messages_added: saturating_count(report.messages_added),
        placements_added: saturating_count(report.placements_added),
        folders_completed: saturating_count(report.folders_completed),
        folders_failed: report.folders_failed.into_iter().map(Into::into).collect(),
        skipped: report
            .skipped_messages
            .into_iter()
            .map(Into::into)
            .collect(),
        skipped_unlisted: saturating_count(report.skipped_messages_unlisted),
    }
}
