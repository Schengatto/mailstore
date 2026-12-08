use std::collections::HashSet;

use url::Url;

use super::entry::{AuthMethod, OAuthEndpoints, Provider};
use super::error::EntryProblem;

const RESERVED_AUTHORIZATION_PARAMETERS: [&str; 7] = [
    "response_type",
    "client_id",
    "redirect_uri",
    "scope",
    "state",
    "code_challenge",
    "code_challenge_method",
];

pub(super) fn validate_oauth(provider: &Provider) -> Result<(), EntryProblem> {
    let lists_oauth2 = provider.auth_methods.contains(&AuthMethod::OAuth2);
    match (lists_oauth2, &provider.oauth) {
        (true, None) => Err(EntryProblem::MissingOAuthEndpoints),
        (false, Some(_)) => Err(EntryProblem::OAuthWithoutMethod),
        (false, None) => Ok(()),
        (true, Some(endpoints)) => validate_endpoints(endpoints),
    }
}

fn validate_endpoints(endpoints: &OAuthEndpoints) -> Result<(), EntryProblem> {
    validate_oauth_url(&endpoints.authorization_url)?;
    validate_oauth_url(&endpoints.token_url)?;
    validate_scopes(&endpoints.scopes)?;
    validate_authorization_parameters(endpoints)
}

fn validate_oauth_url(text: &str) -> Result<(), EntryProblem> {
    let invalid = || EntryProblem::InvalidOAuthUrl(text.to_owned());
    let url = Url::parse(text).map_err(|_| invalid())?;
    if url.scheme() != "https" {
        return Err(EntryProblem::InsecureOAuthUrl(text.to_owned()));
    }
    let is_plain = url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    if is_plain { Ok(()) } else { Err(invalid()) }
}

fn validate_scopes(scopes: &[String]) -> Result<(), EntryProblem> {
    if scopes.is_empty() {
        return Err(EntryProblem::NoOAuthScopes);
    }
    let mut seen = HashSet::new();
    match scopes
        .iter()
        .find(|scope| !is_scope_token(scope) || !seen.insert(scope.as_str()))
    {
        Some(scope) => Err(EntryProblem::InvalidOAuthScope(scope.clone())),
        None => Ok(()),
    }
}

fn validate_authorization_parameters(endpoints: &OAuthEndpoints) -> Result<(), EntryProblem> {
    match endpoints
        .authorization_parameters
        .keys()
        .find(|key| RESERVED_AUTHORIZATION_PARAMETERS.contains(&key.as_str()))
    {
        Some(key) => Err(EntryProblem::ReservedAuthorizationParameter(key.clone())),
        None => Ok(()),
    }
}

fn is_scope_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| matches!(b, 0x21 | 0x23..=0x5B | 0x5D..=0x7E))
}
