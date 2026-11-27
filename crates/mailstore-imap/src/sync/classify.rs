use super::events::{FailureCode, FolderFailureCode, SkipReason};
use crate::error::ImapError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Session,
    Folder,
    Fetch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Severity {
    SkipMessage(SkipReason),
    FailFolder(FolderFailureCode),
    EndRun(FailureCode),
}

pub(super) fn classify(error: &ImapError, stage: Stage) -> Severity {
    match error {
        ImapError::Rejected(_) => match stage {
            Stage::Session => Severity::EndRun(FailureCode::Protocol),
            Stage::Folder => Severity::FailFolder(FolderFailureCode::Rejected),
            Stage::Fetch => Severity::SkipMessage(SkipReason::Rejected),
        },
        ImapError::MissingBody(_) => match stage {
            Stage::Fetch => Severity::SkipMessage(SkipReason::MissingBody),
            Stage::Session | Stage::Folder => Severity::EndRun(FailureCode::Internal),
        },
        ImapError::MissingUidValidity => match stage {
            Stage::Folder => Severity::FailFolder(FolderFailureCode::MissingUidValidity),
            Stage::Session | Stage::Fetch => Severity::EndRun(FailureCode::Internal),
        },
        ImapError::Timeout => Severity::EndRun(FailureCode::Timeout),
        ImapError::ConnectionClosed | ImapError::Transport(_) | ImapError::Connect(_) => {
            Severity::EndRun(FailureCode::Connection)
        }
        ImapError::Tls(_)
        | ImapError::StartTlsRejected
        | ImapError::TlsConfiguration(_)
        | ImapError::InvalidServerName(_) => Severity::EndRun(FailureCode::Tls),
        ImapError::AuthenticationFailed(_) => Severity::EndRun(FailureCode::Authentication),
        ImapError::Protocol(_) => Severity::EndRun(FailureCode::Protocol),
        ImapError::InvalidUidRange => Severity::EndRun(FailureCode::Internal),
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    const STAGES: [Stage; 3] = [Stage::Session, Stage::Folder, Stage::Fetch];

    fn end_run(code: FailureCode) -> Severity {
        Severity::EndRun(code)
    }

    #[test]
    fn stage_independent_errors_end_the_run_with_their_failure_code() {
        let cases = [
            (ImapError::Timeout, FailureCode::Timeout),
            (ImapError::ConnectionClosed, FailureCode::Connection),
            (
                ImapError::Transport(io::Error::from(io::ErrorKind::BrokenPipe)),
                FailureCode::Connection,
            ),
            (ImapError::StartTlsRejected, FailureCode::Tls),
            (
                ImapError::AuthenticationFailed("no".into()),
                FailureCode::Authentication,
            ),
            (
                ImapError::Protocol(async_imap::error::Error::ConnectionLost),
                FailureCode::Protocol,
            ),
            (ImapError::InvalidUidRange, FailureCode::Internal),
        ];

        for (error, code) in cases {
            for stage in STAGES {
                assert_eq!(classify(&error, stage), end_run(code));
            }
        }
    }

    #[test]
    fn rejected_depends_on_the_stage() {
        let error = ImapError::Rejected("no".into());

        assert_eq!(
            classify(&error, Stage::Session),
            end_run(FailureCode::Protocol)
        );
        assert_eq!(
            classify(&error, Stage::Folder),
            Severity::FailFolder(FolderFailureCode::Rejected)
        );
        assert_eq!(
            classify(&error, Stage::Fetch),
            Severity::SkipMessage(SkipReason::Rejected)
        );
    }

    #[test]
    fn missing_body_skips_only_while_fetching() {
        let error = ImapError::MissingBody(4);

        assert_eq!(
            classify(&error, Stage::Fetch),
            Severity::SkipMessage(SkipReason::MissingBody)
        );
        assert_eq!(
            classify(&error, Stage::Folder),
            end_run(FailureCode::Internal)
        );
        assert_eq!(
            classify(&error, Stage::Session),
            end_run(FailureCode::Internal)
        );
    }

    #[test]
    fn missing_uid_validity_fails_only_the_folder() {
        let error = ImapError::MissingUidValidity;

        assert_eq!(
            classify(&error, Stage::Folder),
            Severity::FailFolder(FolderFailureCode::MissingUidValidity)
        );
        assert_eq!(
            classify(&error, Stage::Fetch),
            end_run(FailureCode::Internal)
        );
        assert_eq!(
            classify(&error, Stage::Session),
            end_run(FailureCode::Internal)
        );
    }
}
