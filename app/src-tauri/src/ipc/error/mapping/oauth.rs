use mailstore_providers::OAuthError;

use crate::ipc::IpcError;

impl From<OAuthError> for IpcError {
    fn from(error: OAuthError) -> Self {
        match error {
            OAuthError::AccessDenied | OAuthError::CallbackTimeout => Self::OAuthCancelled,
            OAuthError::TokenEndpointUnreachable(_) => Self::OAuthOffline,
            OAuthError::ClientNotConfigured(_) => Self::OAuthNotConfigured,
            _ => Self::OAuthFailed,
        }
    }
}
