#[cfg(test)]
mod support;

use mailstore_providers::{CatalogError, EntryProblem, OAuthClientKind, ProviderCatalog};
use support::{VALID_OAUTH_ENTRY, oauth_catalog_with};

const AUTHORIZE_URL: &str = "https://login.example.com/common/oauth2/v2.0/authorize";
const TOKEN_URL: &str = "https://login.example.com/common/oauth2/v2.0/token";
const SCOPES_LINE: &str =
    "scopes = [\"https://mail.example.com/IMAP.AccessAsUser.All\", \"offline_access\"]";

fn problem_of(result: Result<ProviderCatalog, CatalogError>) -> EntryProblem {
    match result {
        Err(CatalogError::InvalidEntry { problem, .. }) => problem,
        other => panic!("expected an invalid entry, got {other:?}"),
    }
}

fn with_scopes(scopes: &str) -> Result<ProviderCatalog, CatalogError> {
    oauth_catalog_with(SCOPES_LINE, &format!("scopes = {scopes}"))
}

fn with_parameter(key: &str) -> Result<ProviderCatalog, CatalogError> {
    let entry =
        format!("{VALID_OAUTH_ENTRY}\n[provider.oauth.authorization_parameters]\n{key} = \"x\"\n");
    ProviderCatalog::from_toml(&entry)
}

#[test]
fn accepts_oauth_entry() {
    assert!(ProviderCatalog::from_toml(VALID_OAUTH_ENTRY).is_ok());
}

#[test]
fn parses_google_client_kind() {
    let catalog = oauth_catalog_with("client = \"microsoft\"", "client = \"google\"").unwrap();

    let endpoints = catalog.providers()[0].oauth.as_ref().unwrap();
    assert_eq!(endpoints.client, OAuthClientKind::Google);
    assert_eq!(endpoints.authorization_url, AUTHORIZE_URL);
    assert_eq!(endpoints.token_url, TOKEN_URL);
    assert!(endpoints.authorization_parameters.is_empty());
}

#[test]
fn parses_authorization_parameters() {
    let entry = format!(
        "{VALID_OAUTH_ENTRY}\n[provider.oauth.authorization_parameters]\naccess_type = \"offline\"\nprompt = \"consent\"\n"
    );

    let catalog = ProviderCatalog::from_toml(&entry).unwrap();

    let parameters = &catalog.providers()[0]
        .oauth
        .as_ref()
        .unwrap()
        .authorization_parameters;
    assert_eq!(
        parameters.get("access_type").map(String::as_str),
        Some("offline")
    );
    assert_eq!(
        parameters.get("prompt").map(String::as_str),
        Some("consent")
    );
}

#[test]
fn rejects_unknown_client_kind() {
    let result = oauth_catalog_with("client = \"microsoft\"", "client = \"yahoo\"");

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_unknown_oauth_field() {
    let result = oauth_catalog_with(
        SCOPES_LINE,
        &format!("{SCOPES_LINE}\nclient_secret = \"x\""),
    );

    assert!(matches!(result, Err(CatalogError::Schema(_))));
}

#[test]
fn rejects_oauth2_method_without_endpoints() {
    let without_table = VALID_OAUTH_ENTRY
        .split("\n[provider.oauth]")
        .next()
        .unwrap();

    let result = ProviderCatalog::from_toml(without_table);

    assert_eq!(problem_of(result), EntryProblem::MissingOAuthEndpoints);
}

#[test]
fn rejects_endpoints_without_oauth2_method() {
    let result = oauth_catalog_with("[\"oauth2\", \"password\"]", "[\"password\"]");

    assert_eq!(problem_of(result), EntryProblem::OAuthWithoutMethod);
}

#[test]
fn rejects_http_authorization_url() {
    let insecure = "http://login.example.com/authorize";

    let result = oauth_catalog_with(AUTHORIZE_URL, insecure);

    assert_eq!(
        problem_of(result),
        EntryProblem::InsecureOAuthUrl(insecure.to_owned())
    );
}

#[test]
fn rejects_http_token_url() {
    let insecure = "http://login.example.com/token";

    let result = oauth_catalog_with(TOKEN_URL, insecure);

    assert_eq!(
        problem_of(result),
        EntryProblem::InsecureOAuthUrl(insecure.to_owned())
    );
}

#[test]
fn rejects_url_with_query() {
    let invalid = "https://login.example.com/token?tenant=common";

    let result = oauth_catalog_with(TOKEN_URL, invalid);

    assert_eq!(
        problem_of(result),
        EntryProblem::InvalidOAuthUrl(invalid.to_owned())
    );
}

#[test]
fn rejects_url_with_fragment() {
    let invalid = "https://login.example.com/token#section";

    let result = oauth_catalog_with(TOKEN_URL, invalid);

    assert_eq!(
        problem_of(result),
        EntryProblem::InvalidOAuthUrl(invalid.to_owned())
    );
}

#[test]
fn rejects_url_with_credentials() {
    let invalid = "https://user:secret@login.example.com/token";

    let result = oauth_catalog_with(TOKEN_URL, invalid);

    assert_eq!(
        problem_of(result),
        EntryProblem::InvalidOAuthUrl(invalid.to_owned())
    );
}

#[test]
fn rejects_unparsable_url() {
    let invalid = "not a url";

    let result = oauth_catalog_with(AUTHORIZE_URL, invalid);

    assert_eq!(
        problem_of(result),
        EntryProblem::InvalidOAuthUrl(invalid.to_owned())
    );
}

#[test]
fn rejects_empty_scopes() {
    assert_eq!(problem_of(with_scopes("[]")), EntryProblem::NoOAuthScopes);
}

#[test]
fn rejects_blank_scope() {
    let result = with_scopes("[\"\"]");

    assert_eq!(
        problem_of(result),
        EntryProblem::InvalidOAuthScope(String::new())
    );
}

#[test]
fn rejects_scope_with_space() {
    let result = with_scopes("[\"mail read\"]");

    assert_eq!(
        problem_of(result),
        EntryProblem::InvalidOAuthScope("mail read".to_owned())
    );
}

#[test]
fn rejects_repeated_scope() {
    let result = with_scopes("[\"offline_access\", \"offline_access\"]");

    assert_eq!(
        problem_of(result),
        EntryProblem::InvalidOAuthScope("offline_access".to_owned())
    );
}

#[test]
fn rejects_reserved_authorization_parameter() {
    let result = with_parameter("client_id");

    assert_eq!(
        problem_of(result),
        EntryProblem::ReservedAuthorizationParameter("client_id".to_owned())
    );
}

#[test]
fn rejects_reserved_state_parameter() {
    let result = with_parameter("state");

    assert_eq!(
        problem_of(result),
        EntryProblem::ReservedAuthorizationParameter("state".to_owned())
    );
}
