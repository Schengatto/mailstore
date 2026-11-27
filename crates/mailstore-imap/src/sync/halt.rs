use super::classify::{Severity, Stage, classify};
use super::events::{FailureCode, FolderFailureCode, SkipReason, SyncOutcome};
use super::sink::SinkError;
use crate::error::ImapError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Halt {
    Cancelled { dropped: bool },
    Failed(FailureCode),
    FolderFailed(FolderFailureCode),
    MessageSkipped(SkipReason),
}

impl Halt {
    pub(super) fn imap(error: &ImapError, stage: Stage) -> Self {
        classify(error, stage).into()
    }

    pub(super) fn keeps_processed_work(&self) -> bool {
        !matches!(self, Self::Failed(FailureCode::Archive))
    }

    pub(super) fn leaves_session_usable(&self) -> bool {
        matches!(
            self,
            Self::Failed(FailureCode::Archive)
                | Self::Cancelled { dropped: false }
                | Self::FolderFailed(_)
                | Self::MessageSkipped(_)
        )
    }
}

impl From<Severity> for Halt {
    fn from(severity: Severity) -> Self {
        match severity {
            Severity::EndRun(code) => Self::Failed(code),
            Severity::FailFolder(code) => Self::FolderFailed(code),
            Severity::SkipMessage(reason) => Self::MessageSkipped(reason),
        }
    }
}

impl From<SinkError> for Halt {
    fn from(_: SinkError) -> Self {
        Self::Failed(FailureCode::Archive)
    }
}

impl From<Halt> for SyncOutcome {
    fn from(halt: Halt) -> Self {
        match halt {
            Halt::Cancelled { .. } => Self::Cancelled,
            Halt::Failed(code) => Self::Failed(code),
            Halt::FolderFailed(_) | Halt::MessageSkipped(_) => Self::Failed(FailureCode::Internal),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halts_convert_to_outcomes_and_session_usability() {
        let archive = Halt::from(SinkError::new(std::fmt::Error));
        let timeout = Halt::imap(&ImapError::Timeout, Stage::Session);

        assert_eq!(
            SyncOutcome::from(archive),
            SyncOutcome::Failed(FailureCode::Archive)
        );
        assert_eq!(
            SyncOutcome::from(timeout),
            SyncOutcome::Failed(FailureCode::Timeout)
        );
        let idle_cancel = Halt::Cancelled { dropped: false };
        let dropped_cancel = Halt::Cancelled { dropped: true };
        assert_eq!(SyncOutcome::from(idle_cancel), SyncOutcome::Cancelled);
        assert_eq!(SyncOutcome::from(dropped_cancel), SyncOutcome::Cancelled);
        assert!(archive.leaves_session_usable());
        assert!(!timeout.leaves_session_usable());
        assert!(idle_cancel.leaves_session_usable());
        assert!(!dropped_cancel.leaves_session_usable());
        assert!(!archive.keeps_processed_work());
        assert!(timeout.keeps_processed_work());
        assert!(dropped_cancel.keeps_processed_work());
    }
}
