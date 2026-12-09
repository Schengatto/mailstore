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

#[cfg(test)]
mod tests {
    use super::*;

    fn parameters(
        code: Option<&str>,
        state: Option<&str>,
        error: Option<&str>,
    ) -> CallbackParameters {
        CallbackParameters {
            code: code.map(SecretString::from),
            state: state.map(SecretString::from),
            error: error.map(str::to_owned),
        }
    }

    fn expected_state() -> AuthorizationState {
        AuthorizationState::generate().unwrap()
    }

    #[test]
    fn forged_error_with_wrong_state_is_a_state_mismatch() {
        let state = expected_state();

        let result = validate_callback(
            parameters(None, Some("forged"), Some("access_denied")),
            &state,
        );

        assert!(matches!(result, Err(OAuthError::StateMismatch)));
    }

    #[test]
    fn error_with_matching_state_is_reported() {
        let state = expected_state();
        let received = parameters(None, Some(state.expose()), Some("access_denied"));

        let result = validate_callback(received, &state);

        assert!(matches!(result, Err(OAuthError::AccessDenied)));
    }

    #[test]
    fn empty_code_is_missing() {
        let state = expected_state();

        let result = validate_callback(parameters(Some(""), Some(state.expose()), None), &state);

        assert!(matches!(result, Err(OAuthError::MissingAuthorizationCode)));
    }

    #[test]
    fn absent_code_is_missing() {
        let state = expected_state();

        let result = validate_callback(parameters(None, Some(state.expose()), None), &state);

        assert!(matches!(result, Err(OAuthError::MissingAuthorizationCode)));
    }

    #[test]
    fn absent_state_is_reported_before_anything_else() {
        let state = expected_state();

        let result = validate_callback(
            parameters(Some("code"), None, Some("access_denied")),
            &state,
        );

        assert!(matches!(result, Err(OAuthError::StateMissing)));
    }

    #[test]
    fn accepted_code_debug_hides_the_code() {
        let state = expected_state();
        let received = parameters(Some("code-canary-4e7a19"), Some(state.expose()), None);

        let code = validate_callback(received, &state).unwrap();

        assert_eq!(format!("{code:?}"), "AuthorizationCode");
    }
}
