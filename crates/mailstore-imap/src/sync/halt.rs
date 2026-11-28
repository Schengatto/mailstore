use super::classify::{Severity, Stage, classify};
use super::events::{FailureCode, FolderFailureCode, SkipReason, SyncOutcome};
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
    fn halts_convert_to_outcomes() {
        let archive = Halt::Failed(FailureCode::Archive);
        let timeout = Halt::imap(&ImapError::Timeout, Stage::Session);

        assert_eq!(
            SyncOutcome::from(archive),
            SyncOutcome::Failed(FailureCode::Archive)
        );
        assert_eq!(
            SyncOutcome::from(timeout),
            SyncOutcome::Failed(FailureCode::Timeout)
        );
        assert_eq!(
            SyncOutcome::from(Halt::Cancelled { dropped: false }),
            SyncOutcome::Cancelled
        );
        assert_eq!(
            SyncOutcome::from(Halt::Cancelled { dropped: true }),
            SyncOutcome::Cancelled
        );
    }

    #[test]
    fn halts_report_session_usability() {
        let archive = Halt::Failed(FailureCode::Archive);
        let timeout = Halt::imap(&ImapError::Timeout, Stage::Session);

        assert!(archive.leaves_session_usable());
        assert!(!timeout.leaves_session_usable());
        assert!(Halt::Cancelled { dropped: false }.leaves_session_usable());
        assert!(!Halt::Cancelled { dropped: true }.leaves_session_usable());
    }

    #[test]
    fn halts_report_whether_processed_work_is_kept() {
        let archive = Halt::Failed(FailureCode::Archive);
        let timeout = Halt::imap(&ImapError::Timeout, Stage::Session);

        assert!(!archive.keeps_processed_work());
        assert!(timeout.keeps_processed_work());
        assert!(Halt::Cancelled { dropped: true }.keeps_processed_work());
    }
}
