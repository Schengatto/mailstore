use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::test_client::{challenge_of, post_token};
use crate::{BrowserBehaviour, FakeAuthorizationServer, FakeBrowser, TokenFault, TokenScript};

const VERIFIER: &str = "verifier-0123456789";

async fn exchange(server: &FakeAuthorizationServer, code: &str, verifier: &str) -> (u16, String) {
    let form = format!("grant_type=authorization_code&code={code}&code_verifier={verifier}");
    let response = post_token(server, &form).await;
    (response.status, response.json.to_string())
}

#[tokio::test]
async fn issues_bearer_tokens_for_matching_verifier() {
    let server = FakeAuthorizationServer::start(TokenScript::default().with_token_prefix("canary"))
        .await
        .unwrap();
    let code = server.issue_code(&challenge_of(VERIFIER));
    let form = format!("grant_type=authorization_code&code={code}&code_verifier={VERIFIER}");

    let response = post_token(&server, &form).await;

    assert_eq!(response.status, 200);
    assert_eq!(response.json["token_type"], "Bearer");
    assert_eq!(response.json["expires_in"], 3600);
    assert!(
        response.json["access_token"]
            .as_str()
            .unwrap()
            .starts_with("canary-access-")
    );
    assert!(
        response.json["refresh_token"]
            .as_str()
            .unwrap()
            .starts_with("canary-refresh-")
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].field("code_verifier"), Some(VERIFIER));
}

#[tokio::test]
async fn rejects_mismatched_verifier_with_invalid_grant() {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let code = server.issue_code(&challenge_of(VERIFIER));

    let (status, body) = exchange(&server, &code, "another-verifier").await;

    assert_eq!(status, 400);
    assert_eq!(body, r#"{"error":"invalid_grant"}"#);
}

#[tokio::test]
async fn rotates_refresh_token_when_scripted() {
    let script = TokenScript::default().with_rotating_refresh_token();
    let server = FakeAuthorizationServer::start(script).await.unwrap();
    let refresh_token = server.issue_refresh_token();
    let form = format!("grant_type=refresh_token&refresh_token={refresh_token}");

    let rotated = post_token(&server, &form).await;
    let replayed = post_token(&server, &form).await;

    assert_eq!(rotated.status, 200);
    assert_ne!(rotated.json["refresh_token"], refresh_token.as_str());
    assert_eq!(replayed.status, 400);
}

#[tokio::test]
async fn keeps_refresh_token_when_rotation_is_off() {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let form = format!(
        "grant_type=refresh_token&refresh_token={}",
        server.issue_refresh_token()
    );

    let first = post_token(&server, &form).await;
    let second = post_token(&server, &form).await;

    assert!(first.json.get("refresh_token").is_none());
    assert_eq!(second.status, 200);
}

#[tokio::test]
async fn rejects_refresh_only_when_fault_targets_refresh() {
    let script = TokenScript::default().with_fault(TokenFault::InvalidGrantOnRefresh);
    let server = FakeAuthorizationServer::start(script).await.unwrap();
    let code = server.issue_code(&challenge_of(VERIFIER));
    let refresh_form = format!(
        "grant_type=refresh_token&refresh_token={}",
        server.issue_refresh_token()
    );

    let (exchange_status, _) = exchange(&server, &code, VERIFIER).await;
    let refresh = post_token(&server, &refresh_form).await;

    assert_eq!(exchange_status, 200);
    assert_eq!(refresh.json["error"], "invalid_grant");
}

#[tokio::test]
async fn browser_delivers_code_and_state_to_loopback_redirect() {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let redirect = format!(
        "http://127.0.0.1:{}/callback",
        listener.local_addr().unwrap().port()
    );
    let authorization_url = url::Url::parse_with_params(
        &server.authorization_url(),
        [
            ("redirect_uri", redirect.as_str()),
            ("state", "state-value"),
            ("code_challenge", "challenge-value"),
        ],
    )
    .unwrap();

    FakeBrowser::new(&server, BrowserBehaviour::Consent)
        .open(authorization_url.as_str())
        .unwrap();
    let (mut socket, _) = listener.accept().await.unwrap();
    let mut buffer = vec![0u8; 1024];
    let read = socket.read(&mut buffer).await.unwrap();
    socket
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
        .await
        .unwrap();

    let request_line = String::from_utf8_lossy(&buffer[..read])
        .lines()
        .next()
        .unwrap()
        .to_owned();
    assert!(request_line.starts_with("GET /callback?code=fake-code-"));
    assert!(request_line.contains("&state=state-value HTTP/1.1"));
}
