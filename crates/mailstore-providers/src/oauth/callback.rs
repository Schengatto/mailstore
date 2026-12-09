use std::fmt;

use secrecy::{ExposeSecret, SecretString};

use super::authorization::AuthorizationCode;
use super::error::{AuthorizationErrorCode, OAuthError};
use super::pkce::AuthorizationState;

#[derive(Default)]
pub struct CallbackParameters {
    pub code: Option<SecretString>,
    pub state: Option<SecretString>,
    pub error: Option<String>,
}

impl fmt::Debug for CallbackParameters {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CallbackParameters")
            .field("has_code", &self.code.is_some())
            .field("has_state", &self.state.is_some())
            .field("has_error", &self.error.is_some())
            .finish()
    }
}

pub(crate) fn validate_callback(
    parameters: CallbackParameters,
    expected_state: &AuthorizationState,
) -> Result<AuthorizationCode, OAuthError> {
    let received_state = parameters.state.ok_or(OAuthError::StateMissing)?;
    if !expected_state.matches(received_state.expose_secret()) {
        return Err(OAuthError::StateMismatch);
    }
    if let Some(error) = parameters.error {
        return Err(rejection_for(&error));
    }
    parameters
        .code
        .filter(|code| !code.expose_secret().is_empty())
        .map(AuthorizationCode)
        .ok_or(OAuthError::MissingAuthorizationCode)
}

fn rejection_for(error: &str) -> OAuthError {
    let code = match error {
        "access_denied" => return OAuthError::AccessDenied,
        "invalid_request" => AuthorizationErrorCode::InvalidRequest,
        "unauthorized_client" => AuthorizationErrorCode::UnauthorizedClient,
        "unsupported_response_type" => AuthorizationErrorCode::UnsupportedResponseType,
        "invalid_scope" => AuthorizationErrorCode::InvalidScope,
        "server_error" => AuthorizationErrorCode::ServerError,
        "temporarily_unavailable" => AuthorizationErrorCode::TemporarilyUnavailable,
        _ => AuthorizationErrorCode::Other,
    };
    OAuthError::AuthorizationRejected(code)
}
