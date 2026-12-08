use std::io;

use crate::catalog::OAuthClientKind;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum OAuthError {
    #[error("this provider does not offer OAuth sign-in")]
    OAuthNotOffered,
    #[error("OAuth sign-in is not available in this build")]
    ClientNotConfigured(OAuthClientKind),
    #[error("the system random generator is unavailable")]
    RandomUnavailable,
    #[error("the local redirect listener could not be opened")]
    RedirectUnavailable(#[source] io::Error),
    #[error("the system browser could not be opened")]
    BrowserLaunchFailed(#[source] io::Error),
    #[error("the sign-in was not completed in time")]
    CallbackTimeout,
    #[error("the sign-in callback was malformed")]
    MalformedCallback,
    #[error("the sign-in callback has no state")]
    StateMissing,
    #[error("the sign-in callback state does not match")]
    StateMismatch,
    #[error("the sign-in was denied")]
    AccessDenied,
    #[error("the authorization server rejected the sign-in: {0}")]
    AuthorizationRejected(AuthorizationErrorCode),
    #[error("the sign-in callback has no authorization code")]
    MissingAuthorizationCode,
    #[error("the OAuth endpoint is not usable")]
    InvalidEndpoint,
    #[error("the token endpoint is unreachable")]
    TokenEndpointUnreachable(#[source] io::Error),
    #[error("the token endpoint TLS handshake failed")]
    TokenEndpointTls(#[source] io::Error),
    #[error("the token endpoint broke the HTTP protocol")]
    TokenEndpointProtocol(#[source] hyper::Error),
    #[error("the token endpoint did not answer in time")]
    TokenEndpointTimeout,
    #[error("the token endpoint answered with HTTP status {0}")]
    TokenEndpointStatus(u16),
    #[error("the token endpoint rejected the request: {0}")]
    TokenEndpointRejected(TokenErrorCode),
    #[error("the refresh token is no longer valid")]
    InvalidGrant,
    #[error("the token response is too large")]
    TokenResponseTooLarge,
    #[error("the token response is malformed")]
    MalformedTokenResponse,
    #[error("the token response has an unexpected token type")]
    UnexpectedTokenType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AuthorizationErrorCode {
    #[error("invalid_request")]
    InvalidRequest,
    #[error("unauthorized_client")]
    UnauthorizedClient,
    #[error("unsupported_response_type")]
    UnsupportedResponseType,
    #[error("invalid_scope")]
    InvalidScope,
    #[error("server_error")]
    ServerError,
    #[error("temporarily_unavailable")]
    TemporarilyUnavailable,
    #[error("other")]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TokenErrorCode {
    #[error("invalid_request")]
    InvalidRequest,
    #[error("invalid_client")]
    InvalidClient,
    #[error("unauthorized_client")]
    UnauthorizedClient,
    #[error("unsupported_grant_type")]
    UnsupportedGrantType,
    #[error("invalid_scope")]
    InvalidScope,
    #[error("other")]
    Other,
}
