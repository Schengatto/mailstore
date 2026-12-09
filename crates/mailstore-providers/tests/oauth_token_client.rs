mod support;

use std::time::Duration;

use mailstore_oauth_fake::{FakeAuthorizationServer, TokenFault, TokenScript};
use mailstore_providers::{OAuthClientKind, OAuthError, TokenClient, TokenErrorCode, TokenSet};
use secrecy::{ExposeSecret, SecretString};
use support::oauth::{client_at, client_for, token_client};
use tokio::net::TcpListener;

#[cfg(test)]
async fn refresh_against(
    script: TokenScript,
) -> (Result<TokenSet, OAuthError>, FakeAuthorizationServer) {
    let server = FakeAuthorizationServer::start(script).await.unwrap();
    let client = client_for(&server, OAuthClientKind::Microsoft);
    let refresh_token = SecretString::from(server.issue_refresh_token());
    let result = token_client(&server).refresh(&client, &refresh_token).await;
    (result, server)
}

fn scripted(fault: TokenFault) -> TokenScript {
    TokenScript::default().with_fault(fault)
}

#[tokio::test]
async fn refresh_returns_bearer_token_set() {
    let script = TokenScript::default()
        .with_token_prefix("canary")
        .with_expires_in(1800);

    let (result, server) = refresh_against(script).await;

    let tokens = result.unwrap();
    assert!(
        tokens
            .access_token
            .expose_secret()
            .starts_with("canary-access-")
    );
    assert_eq!(tokens.expires_in, Some(Duration::from_secs(1800)));
    assert_eq!(tokens.scope.as_deref(), Some("mail"));
    let requests = server.requests();
    assert_eq!(requests[0].field("grant_type"), Some("refresh_token"));
    assert_eq!(
        requests[0].field("client_id"),
        Some(support::oauth::MICROSOFT_CLIENT_ID)
    );
    assert_eq!(requests[0].field("client_secret"), None);
}

#[tokio::test]
async fn refresh_returns_rotated_refresh_token() {
    let script = TokenScript::default().with_rotating_refresh_token();

    let (result, _server) = refresh_against(script).await;

    let tokens = result.unwrap();
    let rotated = tokens.refresh_token.unwrap();
    assert!(rotated.expose_secret().starts_with("fake-refresh-"));
}

#[tokio::test]
async fn refresh_without_rotation_returns_no_refresh_token() {
    let (result, _server) = refresh_against(TokenScript::default()).await;

    assert!(result.unwrap().refresh_token.is_none());
}

#[tokio::test]
async fn google_refresh_sends_client_secret() {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let client = client_for(&server, OAuthClientKind::Google);
    let refresh_token = SecretString::from(server.issue_refresh_token());

    token_client(&server)
        .refresh(&client, &refresh_token)
        .await
        .unwrap();

    let requests = server.requests();
    assert_eq!(
        requests[0].field("client_secret"),
        Some(support::oauth::GOOGLE_CLIENT_SECRET)
    );
}

#[tokio::test]
async fn unknown_refresh_token_maps_to_invalid_grant() {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let client = client_for(&server, OAuthClientKind::Microsoft);

    let result = token_client(&server)
        .refresh(&client, &SecretString::from("never-issued"))
        .await;

    assert!(matches!(result, Err(OAuthError::InvalidGrant)));
}

#[tokio::test]
async fn invalid_grant_maps_to_invalid_grant() {
    let (result, _server) = refresh_against(scripted(TokenFault::InvalidGrant)).await;

    assert!(matches!(result, Err(OAuthError::InvalidGrant)));
}

#[tokio::test]
async fn other_error_code_maps_to_token_endpoint_rejected() {
    let (known, _first) = refresh_against(scripted(TokenFault::ErrorCode("invalid_client"))).await;
    let (unknown, _second) = refresh_against(scripted(TokenFault::ErrorCode("surprise"))).await;

    assert!(matches!(
        known,
        Err(OAuthError::TokenEndpointRejected(
            TokenErrorCode::InvalidClient
        ))
    ));
    assert!(matches!(
        unknown,
        Err(OAuthError::TokenEndpointRejected(TokenErrorCode::Other))
    ));
}

#[tokio::test]
async fn server_error_status_maps_to_token_endpoint_status() {
    let (result, _server) = refresh_against(scripted(TokenFault::Status(503))).await;

    assert!(matches!(result, Err(OAuthError::TokenEndpointStatus(503))));
}

#[tokio::test]
async fn oversized_body_maps_to_response_too_large() {
    let (result, _server) = refresh_against(scripted(TokenFault::OversizedBody)).await;

    assert!(matches!(result, Err(OAuthError::TokenResponseTooLarge)));
}

#[tokio::test]
async fn malformed_json_maps_to_malformed_token_response() {
    let (result, _server) = refresh_against(scripted(TokenFault::MalformedJson)).await;

    assert!(matches!(result, Err(OAuthError::MalformedTokenResponse)));
}

#[tokio::test]
async fn non_bearer_token_type_is_rejected() {
    let (result, _server) = refresh_against(scripted(TokenFault::TokenType("mac"))).await;

    assert!(matches!(result, Err(OAuthError::UnexpectedTokenType)));
}

#[tokio::test]
async fn stalled_endpoint_times_out() {
    let server = FakeAuthorizationServer::start(scripted(TokenFault::Stall))
        .await
        .unwrap();
    let client = client_for(&server, OAuthClientKind::Microsoft);
    let stalled = token_client(&server).with_timeout(Duration::from_millis(200));

    let result = stalled.refresh(&client, &SecretString::from("any")).await;

    assert!(matches!(result, Err(OAuthError::TokenEndpointTimeout)));
}

#[tokio::test]
async fn untrusted_certificate_fails_tls() {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let client = client_for(&server, OAuthClientKind::Microsoft);
    let web_pki = TokenClient::web_pki().unwrap();

    let result = web_pki.refresh(&client, &SecretString::from("any")).await;

    assert!(matches!(result, Err(OAuthError::TokenEndpointTls(_))));
}

#[tokio::test]
async fn unreachable_endpoint_is_reported() {
    let closed_port = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let url = format!("https://127.0.0.1:{closed_port}/token");
    let client = client_at(&url, &url, OAuthClientKind::Microsoft);
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();

    let result = token_client(&server)
        .refresh(&client, &SecretString::from("any"))
        .await;

    assert!(matches!(
        result,
        Err(OAuthError::TokenEndpointUnreachable(_))
    ));
}
