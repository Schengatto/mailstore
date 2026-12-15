use std::time::Duration;

use secrecy::SecretString;
use serde::Deserialize;

use super::TokenSet;
use super::transport::Reply;
use crate::oauth::error::{OAuthError, TokenErrorCode};

const MAX_EXPIRES_IN_SECONDS: u64 = 365 * 24 * 60 * 60;

#[derive(Deserialize)]
struct SuccessBody {
    access_token: String,
    token_type: String,
    expires_in: Option<u64>,
    refresh_token: Option<String>,
    scope: Option<String>,
}

#[derive(Deserialize)]
struct FailureBody {
    error: String,
}

pub(super) fn parse(reply: &Reply) -> Result<TokenSet, OAuthError> {
    match reply.status {
        200 => parse_success(&reply.body),
        400 | 401 => Err(parse_failure(reply)),
        status => Err(OAuthError::TokenEndpointStatus(status)),
    }
}

fn parse_success(body: &[u8]) -> Result<TokenSet, OAuthError> {
    let parsed: SuccessBody =
        serde_json::from_slice(body).map_err(|_| OAuthError::MalformedTokenResponse)?;
    if parsed.access_token.is_empty() {
        return Err(OAuthError::MalformedTokenResponse);
    }
    if !parsed.token_type.eq_ignore_ascii_case("bearer") {
        return Err(OAuthError::UnexpectedTokenType);
    }
    Ok(TokenSet {
        access_token: SecretString::from(parsed.access_token),
        refresh_token: parsed
            .refresh_token
            .filter(|token| !token.is_empty())
            .map(SecretString::from),
        expires_in: parsed
            .expires_in
            .map(|seconds| Duration::from_secs(seconds.min(MAX_EXPIRES_IN_SECONDS))),
        scope: parsed.scope,
    })
}

fn parse_failure(reply: &Reply) -> OAuthError {
    match serde_json::from_slice::<FailureBody>(&reply.body) {
        Ok(failure) => failure_for(&failure.error),
        Err(_) => OAuthError::TokenEndpointStatus(reply.status),
    }
}

fn failure_for(code: &str) -> OAuthError {
    let rejected = match code {
        "invalid_grant" => return OAuthError::InvalidGrant,
        "invalid_request" => TokenErrorCode::InvalidRequest,
        "invalid_client" => TokenErrorCode::InvalidClient,
        "unauthorized_client" => TokenErrorCode::UnauthorizedClient,
        "unsupported_grant_type" => TokenErrorCode::UnsupportedGrantType,
        "invalid_scope" => TokenErrorCode::InvalidScope,
        _ => TokenErrorCode::Other,
    };
    OAuthError::TokenEndpointRejected(rejected)
}
