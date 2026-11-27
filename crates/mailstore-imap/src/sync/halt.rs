use super::classify::failure_code;
use super::events::{FailureCode, SyncOutcome};
use super::sink::SinkError;
use crate::error::ImapError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Halt {
    Cancelled,
    Failed(FailureCode),
}

impl Halt {
    pub(super) fn leaves_session_usable(&self) -> bool {
        matches!(self, Self::Failed(FailureCode::Archive))
    }
}

impl From<ImapError> for Halt {
    fn from(error: ImapError) -> Self {
        Self::Failed(failure_code(&error))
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
            Halt::Cancelled => Self::Cancelled,
            Halt::Failed(code) => Self::Failed(code),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halts_convert_to_outcomes_and_session_usability() {
        let archive = Halt::from(SinkError::new(std::fmt::Error));
        let timeout = Halt::from(ImapError::Timeout);

        assert_eq!(
            SyncOutcome::from(archive),
            SyncOutcome::Failed(FailureCode::Archive)
        );
        assert_eq!(
            SyncOutcome::from(timeout),
            SyncOutcome::Failed(FailureCode::Timeout)
        );
        assert_eq!(SyncOutcome::from(Halt::Cancelled), SyncOutcome::Cancelled);
        assert!(archive.leaves_session_usable());
        assert!(!timeout.leaves_session_usable());
        assert!(!Halt::Cancelled.leaves_session_usable());
    }
}
