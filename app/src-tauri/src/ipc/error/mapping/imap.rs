use mailstore_core::ImapFailure;

use crate::ipc::IpcError;

impl From<ImapFailure> for IpcError {
    fn from(failure: ImapFailure) -> Self {
        match failure {
            ImapFailure::Connection => Self::ImapConnectionFailed,
            ImapFailure::Tls => Self::ImapTlsFailed,
            ImapFailure::Authentication => Self::ImapAuthenticationFailed,
            ImapFailure::Timeout => Self::ImapTimeout,
            ImapFailure::Protocol => Self::ImapProtocolError,
            ImapFailure::Internal => Self::SyncInternal,
        }
    }
}
