mod support;

use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use mailstore_oauth_fake::{BrowserBehaviour, FakeAuthorizationServer, FakeBrowser, TokenScript};
use mailstore_providers::{
    AuthorizationErrorCode, AuthorizationState, AuthorizationUrl, LoopbackRedirect, OAuthClient,
    OAuthClientKind, OAuthError, PkceVerifier, TokenSet, authorize,
};
use secrecy::ExposeSecret;
use sha2::{Digest, Sha256};
use support::oauth::{
    GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, MICROSOFT_CLIENT_ID, client_for,
    client_with_parameters, token_client,
};
use url::Url;

const GOOGLE_PARAMETERS: &str =
    "[provider.oauth.authorization_parameters]\naccess_type = \"offline\"\nprompt = \"consent\"\n";

struct Outcome {
    result: Result<TokenSet, OAuthError>,
    server: FakeAuthorizationServer,
    opened_url: Option<Url>,
}

#[cfg(test)]
async fn run_flow(
    behaviour: BrowserBehaviour,
    kind: OAuthClientKind,
    callback_timeout: Duration,
) -> Outcome {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let client = client_with_parameters(&server, kind, GOOGLE_PARAMETERS);
    let browser = FakeBrowser::new(&server, behaviour);
    let redirect = LoopbackRedirect::bind_with_timeout(callback_timeout)
        .await
        .unwrap();
    let opened = Arc::new(Mutex::new(None));
    let recorder = Arc::clone(&opened);
    let open_browser = move |url: &AuthorizationUrl| {
        *recorder.lock().unwrap() = Some(url.as_str().to_owned());
        browser.open(url.as_str())
    };

    let result = authorize(&client, &token_client(&server), redirect, open_browser).await;

    let opened_url = opened
        .lock()
        .unwrap()
        .take()
        .map(|url| Url::parse(&url).unwrap());
    Outcome {
        result,
        server,
        opened_url,
    }
}

async fn run_consenting_flow(kind: OAuthClientKind) -> Outcome {
    run_flow(BrowserBehaviour::Consent, kind, Duration::from_secs(5)).await
}

async fn run_rejected_flow(behaviour: BrowserBehaviour) -> Outcome {
    run_flow(
        behaviour,
        OAuthClientKind::Microsoft,
        Duration::from_secs(5),
    )
    .await
}

fn query_value(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

fn challenge_of(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[cfg(test)]
fn unwrap_error(outcome: Outcome) -> (OAuthError, FakeAuthorizationServer) {
    (outcome.result.unwrap_err(), outcome.server)
}

#[tokio::test]
async fn authorize_exchanges_code_for_tokens() {
    let outcome = run_consenting_flow(OAuthClientKind::Google).await;

    let tokens = outcome.result.unwrap();
    assert!(!tokens.access_token.expose_secret().is_empty());
    let url = outcome.opened_url.unwrap();
    assert_eq!(query_value(&url, "response_type").as_deref(), Some("code"));
    assert_eq!(
        query_value(&url, "code_challenge_method").as_deref(),
        Some("S256")
    );
    assert_eq!(
        query_value(&url, "client_id").as_deref(),
        Some(GOOGLE_CLIENT_ID)
    );
    assert_eq!(query_value(&url, "scope").as_deref(), Some("mail extra"));
    assert_eq!(query_value(&url, "access_type").as_deref(), Some("offline"));
    assert_eq!(query_value(&url, "prompt").as_deref(), Some("consent"));
    let requests = outcome.server.requests();
    assert_eq!(requests.len(), 1);
    let verifier = requests[0].field("code_verifier").unwrap();
    assert_eq!(
        query_value(&url, "code_challenge"),
        Some(challenge_of(verifier))
    );
    assert_eq!(
        requests[0].field("client_secret"),
        Some(GOOGLE_CLIENT_SECRET)
    );
    assert_eq!(
        requests[0].field("redirect_uri"),
        query_value(&url, "redirect_uri").as_deref()
    );
}

#[tokio::test]
async fn microsoft_exchange_carries_no_client_secret() {
    let outcome = run_consenting_flow(OAuthClientKind::Microsoft).await;

    outcome.result.unwrap();
    let requests = outcome.server.requests();
    assert_eq!(requests[0].field("client_id"), Some(MICROSOFT_CLIENT_ID));
    assert_eq!(requests[0].field("client_secret"), None);
}

#[tokio::test]
async fn callback_with_foreign_state_never_reaches_the_token_endpoint() {
    let outcome = run_flow(
        BrowserBehaviour::WrongState,
        OAuthClientKind::Microsoft,
        Duration::from_millis(300),
    )
    .await;

    let (error, server) = unwrap_error(outcome);

    assert!(matches!(error, OAuthError::CallbackTimeout));
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn callback_without_state_never_reaches_the_token_endpoint() {
    let outcome = run_flow(
        BrowserBehaviour::OmitState,
        OAuthClientKind::Microsoft,
        Duration::from_millis(300),
    )
    .await;

    let (error, server) = unwrap_error(outcome);

    assert!(matches!(error, OAuthError::CallbackTimeout));
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn pkce_verifier_mismatch_is_rejected() {
    let (error, _) = unwrap_error(run_rejected_flow(BrowserBehaviour::WrongChallenge).await);

    assert!(matches!(error, OAuthError::InvalidGrant));
}

#[tokio::test]
async fn access_denied_is_rejected() {
    let (error, server) = unwrap_error(run_rejected_flow(BrowserBehaviour::Deny).await);

    assert!(matches!(error, OAuthError::AccessDenied));
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn other_authorization_error_is_typed() {
    let behaviour = BrowserBehaviour::AuthorizationError("server_error");

    let (error, server) = unwrap_error(run_rejected_flow(behaviour).await);

    assert!(matches!(
        error,
        OAuthError::AuthorizationRejected(AuthorizationErrorCode::ServerError)
    ));
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn callback_timeout_is_rejected() {
    let outcome = run_flow(
        BrowserBehaviour::Ignore,
        OAuthClientKind::Microsoft,
        Duration::from_millis(100),
    )
    .await;

    let (error, server) = unwrap_error(outcome);

    assert!(matches!(error, OAuthError::CallbackTimeout));
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn browser_launch_failure_is_reported() {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let client = client_for(&server, OAuthClientKind::Microsoft);
    let redirect = LoopbackRedirect::bind().await.unwrap();
    let failing_opener = |_: &AuthorizationUrl| Err(io::Error::other("no browser"));

    let result = authorize(&client, &token_client(&server), redirect, failing_opener).await;

    assert!(matches!(result, Err(OAuthError::BrowserLaunchFailed(_))));
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn authorization_url_debug_hides_query() {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let client: OAuthClient = client_for(&server, OAuthClientKind::Microsoft);
    let verifier = PkceVerifier::generate().unwrap();
    let state = AuthorizationState::generate().unwrap();

    let url =
        AuthorizationUrl::build(&client, "http://127.0.0.1:1/callback", &state, &verifier).unwrap();
    let rendered = format!("{url:?}");

    assert!(rendered.contains("127.0.0.1"));
    assert!(!rendered.contains(&verifier.challenge()));
    assert!(!rendered.contains(MICROSOFT_CLIENT_ID));
    assert!(!rendered.contains("state="));
}
