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
    #[error("IMAP protocol error: {0}")]
    Protocol(#[source] async_imap::error::Error),
}

impl From<async_imap::error::Error> for ImapError {
    fn from(error: async_imap::error::Error) -> Self {
        match error {
            async_imap::error::Error::Io(source) if source.kind() == io::ErrorKind::TimedOut => {
                Self::Timeout
            }
            async_imap::error::Error::ConnectionLost => Self::ConnectionClosed,
            other => Self::Protocol(other),
        }
    }
}
