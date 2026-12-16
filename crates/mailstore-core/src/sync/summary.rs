use std::io;

use mailstore_imap::{FailureCode, SyncOutcome, SyncReport};

use crate::error::CoreError;
use crate::imap_failure::ImapFailure;

const ARCHIVE_WRITE_FAILED: &str = "the sync could not write to the archive";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelReason {
    User,
    VaultLocked,
}

#[derive(Debug)]
pub enum SyncRunOutcome {
    Completed,
    Cancelled(CancelReason),
    Failed(CoreError),
}

#[derive(Debug)]
pub struct SyncSummary {
    pub outcome: SyncRunOutcome,
    pub report: SyncReport,
}

pub(super) struct RunEnd {
    pub(super) sink_error: Option<CoreError>,
    pub(super) lease_revoked: bool,
}

impl SyncSummary {
    pub(super) fn from_error(error: CoreError) -> Self {
        Self {
            outcome: outcome_of_error(error),
            report: SyncReport::default(),
        }
    }

    pub(super) fn from_run(report: SyncReport, end: RunEnd) -> Self {
        Self {
            outcome: outcome_of_run(report.outcome, end),
            report,
        }
    }
}

fn outcome_of_error(error: CoreError) -> SyncRunOutcome {
    match error {
        CoreError::VaultLocked => SyncRunOutcome::Cancelled(CancelReason::VaultLocked),
        other => SyncRunOutcome::Failed(other),
    }
}

fn outcome_of_run(outcome: SyncOutcome, end: RunEnd) -> SyncRunOutcome {
    match outcome {
        SyncOutcome::Completed => SyncRunOutcome::Completed,
        SyncOutcome::Cancelled if end.lease_revoked => {
            SyncRunOutcome::Cancelled(CancelReason::VaultLocked)
        }
        SyncOutcome::Cancelled => SyncRunOutcome::Cancelled(CancelReason::User),
        SyncOutcome::Failed(FailureCode::Archive) => archive_failure(end),
        SyncOutcome::Failed(code) => {
            SyncRunOutcome::Failed(CoreError::Imap(ImapFailure::from(code)))
        }
    }
}

fn archive_failure(end: RunEnd) -> SyncRunOutcome {
    if end.lease_revoked {
        return SyncRunOutcome::Cancelled(CancelReason::VaultLocked);
    }
    let error = end
        .sink_error
        .unwrap_or_else(|| CoreError::storage_io(io::Error::other(ARCHIVE_WRITE_FAILED)));
    outcome_of_error(error)
}

#[cfg(test)]
mod tests {
    use mailstore_store::StoreError;

    use super::*;

    fn end(sink_error: Option<CoreError>, lease_revoked: bool) -> RunEnd {
        RunEnd {
            sink_error,
            lease_revoked,
        }
    }

    fn outcome(outcome: SyncOutcome, run_end: RunEnd) -> SyncRunOutcome {
        outcome_of_run(outcome, run_end)
    }

    #[test]
    fn completed_stays_completed_even_after_a_late_lock() {
        let mapped = outcome(SyncOutcome::Completed, end(None, true));

        assert!(matches!(mapped, SyncRunOutcome::Completed));
    }

    #[test]
    fn cancel_is_user_unless_the_lease_was_revoked() {
        let user = outcome(SyncOutcome::Cancelled, end(None, false));
        let locked = outcome(SyncOutcome::Cancelled, end(None, true));

        assert!(matches!(
            user,
            SyncRunOutcome::Cancelled(CancelReason::User)
        ));
        assert!(matches!(
            locked,
            SyncRunOutcome::Cancelled(CancelReason::VaultLocked)
        ));
    }

    #[test]
    fn archive_failure_reports_the_sink_error() {
        let lost = Some(CoreError::Store(StoreError::ArchiveLockLost));

        let mapped = outcome(SyncOutcome::Failed(FailureCode::Archive), end(lost, false));

        assert!(matches!(
            mapped,
            SyncRunOutcome::Failed(CoreError::Store(StoreError::ArchiveLockLost))
        ));
    }

    #[test]
    fn archive_failure_after_lock_is_a_vault_locked_cancel() {
        let locked = Some(CoreError::VaultLocked);

        let revoked = outcome(SyncOutcome::Failed(FailureCode::Archive), end(None, true));
        let refused = outcome(
            SyncOutcome::Failed(FailureCode::Archive),
            end(locked, false),
        );

        assert!(matches!(
            revoked,
            SyncRunOutcome::Cancelled(CancelReason::VaultLocked)
        ));
        assert!(matches!(
            refused,
            SyncRunOutcome::Cancelled(CancelReason::VaultLocked)
        ));
    }

    #[test]
    fn archive_failure_without_sink_error_is_a_storage_failure() {
        let mapped = outcome(SyncOutcome::Failed(FailureCode::Archive), end(None, false));

        assert!(matches!(
            mapped,
            SyncRunOutcome::Failed(CoreError::Store(StoreError::Io(_)))
        ));
    }

    #[test]
    fn imap_failures_keep_their_code() {
        let mapped = outcome(
            SyncOutcome::Failed(FailureCode::Authentication),
            end(None, false),
        );

        assert!(matches!(
            mapped,
            SyncRunOutcome::Failed(CoreError::Imap(ImapFailure::Authentication))
        ));
    }

    #[test]
    fn vault_locked_error_before_the_run_is_a_cancel() {
        let locked = SyncSummary::from_error(CoreError::VaultLocked);
        let missing = SyncSummary::from_error(CoreError::ReauthorizationRequired);

        assert!(matches!(
            locked.outcome,
            SyncRunOutcome::Cancelled(CancelReason::VaultLocked)
        ));
        assert!(matches!(
            missing.outcome,
            SyncRunOutcome::Failed(CoreError::ReauthorizationRequired)
        ));
    }
}
