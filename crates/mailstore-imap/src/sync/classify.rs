use super::events::FailureCode;
use crate::error::ImapError;

pub(super) fn failure_code(error: &ImapError) -> FailureCode {
    match error {
        ImapError::Timeout => FailureCode::Timeout,
        ImapError::ConnectionClosed | ImapError::Transport(_) | ImapError::Connect(_) => {
            FailureCode::Connection
        }
        ImapError::Tls(_)
        | ImapError::StartTlsRejected
        | ImapError::TlsConfiguration(_)
        | ImapError::InvalidServerName(_) => FailureCode::Tls,
        ImapError::AuthenticationFailed(_) => FailureCode::Authentication,
        ImapError::Protocol(_)
        | ImapError::Rejected(_)
        | ImapError::MissingUidValidity
        | ImapError::MissingBody(_) => FailureCode::Protocol,
        ImapError::InvalidUidRange => FailureCode::Internal,
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    #[test]
    fn every_error_family_maps_to_its_failure_code() {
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
            (ImapError::Rejected("no".into()), FailureCode::Protocol),
            (ImapError::MissingBody(4), FailureCode::Protocol),
            (ImapError::InvalidUidRange, FailureCode::Internal),
        ];

        for (error, expected) in cases {
            assert_eq!(failure_code(&error), expected);
        }
    }
}
