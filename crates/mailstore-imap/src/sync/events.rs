use super::MAX_LISTED_SKIPPED_MESSAGES;
use super::sink::{Archived, MessageOutcome, PlacementOutcome};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderFailureCode {
    Rejected,
    MissingUidValidity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderResult {
    Completed,
    Failed(FolderFailureCode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureCode {
    Connection,
    Tls,
    Authentication,
    Timeout,
    Protocol,
    Archive,
    Internal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SyncOutcome {
    #[default]
    Completed,
    Cancelled,
    Failed(FailureCode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    MissingBody,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderFailure {
    pub path: String,
    pub code: FolderFailureCode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedMessage {
    pub path: String,
    pub uid: u32,
    pub reason: SkipReason,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub outcome: SyncOutcome,
    pub messages_added: usize,
    pub placements_added: usize,
    pub folders_completed: usize,
    pub folders_failed: Vec<FolderFailure>,
    pub skipped_messages: Vec<SkippedMessage>,
    pub skipped_messages_unlisted: usize,
    pub archive_error: Option<String>,
}

impl SyncReport {
    pub(super) fn record(&mut self, archived: Archived) {
        self.messages_added += usize::from(archived.message == MessageOutcome::Added);
        self.placements_added += usize::from(archived.placement == PlacementOutcome::Added);
    }

    pub(super) fn record_skip(&mut self, skipped: SkippedMessage) {
        if self.skipped_messages.len() < MAX_LISTED_SKIPPED_MESSAGES {
            self.skipped_messages.push(skipped);
        } else {
            self.skipped_messages_unlisted += 1;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncEvent {
    Connecting,
    FoldersListed {
        total: usize,
    },
    FolderStarted {
        path: String,
        index: usize,
        total_folders: usize,
        new_messages: usize,
    },
    MessageProgress {
        path: String,
        done: usize,
        total: usize,
    },
    BatchCommitted {
        path: String,
        messages: usize,
    },
    MessageSkipped {
        path: String,
        uid: u32,
        reason: SkipReason,
    },
    FolderFinished {
        path: String,
        result: FolderResult,
    },
    Finished(SyncReport),
}

pub trait SyncObserver {
    fn on_event(&self, event: SyncEvent);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_counts_only_added_messages_and_placements() {
        let mut report = SyncReport::default();

        report.record(Archived {
            message: MessageOutcome::Added,
            placement: PlacementOutcome::Added,
        });
        report.record(Archived {
            message: MessageOutcome::Known,
            placement: PlacementOutcome::Updated,
        });
        report.record(Archived {
            message: MessageOutcome::Tombstoned,
            placement: PlacementOutcome::Skipped,
        });

        assert_eq!(report.messages_added, 1);
        assert_eq!(report.placements_added, 1);
    }

    #[test]
    fn skips_beyond_the_listing_cap_are_only_counted() {
        let mut report = SyncReport::default();
        let listed = u32::try_from(MAX_LISTED_SKIPPED_MESSAGES).expect("cap fits a UID");

        (1..=listed + 3).for_each(|uid| {
            report.record_skip(SkippedMessage {
                path: "INBOX".to_owned(),
                uid,
                reason: SkipReason::MissingBody,
            });
        });

        assert_eq!(report.skipped_messages.len(), MAX_LISTED_SKIPPED_MESSAGES);
        assert_eq!(
            report.skipped_messages.last().map(|skip| skip.uid),
            Some(listed)
        );
        assert_eq!(report.skipped_messages_unlisted, 3);
    }
}
