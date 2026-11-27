use std::io;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ImapError {
    #[error("invalid server name: {0}")]
    InvalidServerName(String),
    #[error("invalid TLS configuration: {0}")]
    TlsConfiguration(#[from] rustls::Error),
    #[error("could not connect to the server: {0}")]
    Connect(#[source] io::Error),
    #[error("TLS handshake failed: {0}")]
    Tls(#[source] io::Error),
    #[error("the server rejected STARTTLS")]
    StartTlsRejected,
    #[error("the server did not answer in time")]
    Timeout,
    #[error("the server closed the connection")]
    ConnectionClosed,
    #[error("authentication failed: {0}")]
    AuthenticationFailed(String),
    #[error("invalid UID range")]
    InvalidUidRange,
    #[error("the server did not report UIDVALIDITY")]
    MissingUidValidity,
    #[error("message {0} has no body in the response")]
    MissingBody(u32),
    #[error("the server rejected the command: {0}")]
    Rejected(String),
    #[error("connection error: {0}")]
    Transport(#[source] io::Error),
    #[error("IMAP protocol error: {0}")]
    Protocol(#[source] async_imap::error::Error),
}

impl From<async_imap::error::Error> for ImapError {
    fn from(error: async_imap::error::Error) -> Self {
        match error {
            async_imap::error::Error::Io(source) if source.kind() == io::ErrorKind::TimedOut => {
                Self::Timeout
            }
            async_imap::error::Error::Io(source) => Self::Transport(source),
            async_imap::error::Error::No(text) => Self::Rejected(text),
            async_imap::error::Error::ConnectionLost => Self::ConnectionClosed,
            other => Self::Protocol(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_response_maps_to_rejected() {
        let error = ImapError::from(async_imap::error::Error::No("nope".into()));

        assert!(matches!(error, ImapError::Rejected(text) if text == "nope"));
    }

    #[test]
    fn reset_io_maps_to_transport() {
        let reset = io::Error::from(io::ErrorKind::ConnectionReset);

        let error = ImapError::from(async_imap::error::Error::Io(reset));

        assert!(matches!(error, ImapError::Transport(_)));
    }

    #[test]
    fn timed_out_io_still_maps_to_timeout() {
        let timed_out = io::Error::from(io::ErrorKind::TimedOut);

        let error = ImapError::from(async_imap::error::Error::Io(timed_out));

        assert!(matches!(error, ImapError::Timeout));
    }

    #[test]
    fn bad_response_stays_protocol() {
        let error = ImapError::from(async_imap::error::Error::Bad("bad".into()));

        assert!(matches!(error, ImapError::Protocol(_)));
    }
}
