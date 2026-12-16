use mailstore_imap::{FailureCode, ImapError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImapFailure {
    Connection,
    Tls,
    Authentication,
    Timeout,
    Protocol,
    Internal,
}

impl From<&ImapError> for ImapFailure {
    fn from(error: &ImapError) -> Self {
        match error {
            ImapError::Connect(_)
            | ImapError::InvalidServerName(_)
            | ImapError::ConnectionClosed
            | ImapError::Transport(_) => Self::Connection,
            ImapError::Tls(_) | ImapError::TlsConfiguration(_) | ImapError::StartTlsRejected => {
                Self::Tls
            }
            ImapError::Timeout => Self::Timeout,
            ImapError::AuthenticationFailed(_) => Self::Authentication,
            ImapError::InvalidUidRange
            | ImapError::MissingUidValidity
            | ImapError::MissingBody(_)
            | ImapError::Rejected(_)
            | ImapError::Protocol(_) => Self::Protocol,
        }
    }
}

impl From<FailureCode> for ImapFailure {
    fn from(code: FailureCode) -> Self {
        match code {
            FailureCode::Connection => Self::Connection,
            FailureCode::Tls => Self::Tls,
            FailureCode::Authentication => Self::Authentication,
            FailureCode::Timeout => Self::Timeout,
            FailureCode::Protocol => Self::Protocol,
            FailureCode::Archive | FailureCode::Internal => Self::Internal,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    fn io_error() -> io::Error {
        io::Error::from(io::ErrorKind::ConnectionRefused)
    }

    #[test]
    fn connection_errors_map_to_connection() {
        let errors = [
            ImapError::Connect(io_error()),
            ImapError::InvalidServerName("bad host".to_owned()),
            ImapError::ConnectionClosed,
            ImapError::Transport(io_error()),
        ];

        for error in &errors {
            assert_eq!(ImapFailure::from(error), ImapFailure::Connection);
        }
    }

    #[test]
    fn tls_errors_map_to_tls() {
        let errors = [ImapError::Tls(io_error()), ImapError::StartTlsRejected];

        for error in &errors {
            assert_eq!(ImapFailure::from(error), ImapFailure::Tls);
        }
    }

    #[test]
    fn timeout_and_authentication_keep_their_kind() {
        assert_eq!(ImapFailure::from(&ImapError::Timeout), ImapFailure::Timeout);
        assert_eq!(
            ImapFailure::from(&ImapError::AuthenticationFailed("no".to_owned())),
            ImapFailure::Authentication
        );
    }

    #[test]
    fn other_errors_map_to_protocol() {
        let errors = [
            ImapError::InvalidUidRange,
            ImapError::MissingUidValidity,
            ImapError::MissingBody(7),
            ImapError::Rejected("no".to_owned()),
        ];

        for error in &errors {
            assert_eq!(ImapFailure::from(error), ImapFailure::Protocol);
        }
    }

    #[test]
    fn failure_codes_map_one_to_one() {
        let pairs = [
            (FailureCode::Connection, ImapFailure::Connection),
            (FailureCode::Tls, ImapFailure::Tls),
            (FailureCode::Authentication, ImapFailure::Authentication),
            (FailureCode::Timeout, ImapFailure::Timeout),
            (FailureCode::Protocol, ImapFailure::Protocol),
            (FailureCode::Internal, ImapFailure::Internal),
        ];

        for (code, failure) in pairs {
            assert_eq!(ImapFailure::from(code), failure);
        }
    }
}
