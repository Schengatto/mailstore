#[cfg(test)]
mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mailstore_oauth_fake::{
    BrowserBehaviour, FakeAuthorizationServer, FakeBrowser, TokenFault, TokenRequest, TokenScript,
};
use mailstore_providers::{
    AuthorizationRedirect, AuthorizationState, AuthorizationUrl, CallbackParameters,
    ClientRegistry, LoopbackRedirect, OAuthClient, OAuthClientKind, OAuthError, PkceVerifier,
    TokenSet, authorize,
};
use secrecy::{ExposeSecret, SecretString};
use support::oauth::{
    GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, MICROSOFT_CLIENT_ID, client_for, known_state, send_raw,
    token_client,
};
use url::Url;

const TOKEN_PREFIX: &str = "canary-redaction";
const CODE_CANARY: &str = "code-canary-91d3f7";
const STATE_CANARY: &str = "state-canary-5c2e88";
const ERROR_CANARY: &str = "error-canary-7b1a40";
const CALLBACK_WAIT: Duration = Duration::from_secs(2);
const TOKEN_WAIT: Duration = Duration::from_secs(1);
const SECRET_PREFIX_LENGTH: usize = 12;
const EXPECTED_ERROR_COUNT: usize = 23;
const REQUEST_SECRET_FIELDS: [&str; 4] =
    ["code", "code_verifier", "refresh_token", "client_secret"];
const TOKEN_FAULTS: [TokenFault; 9] = [
    TokenFault::InvalidGrant,
    TokenFault::InvalidGrantOnRefresh,
    TokenFault::ErrorCode("invalid_client"),
    TokenFault::ErrorCode("surprise"),
    TokenFault::Status(503),
    TokenFault::OversizedBody,
    TokenFault::MalformedJson,
    TokenFault::TokenType("mac"),
    TokenFault::Stall,
];
const BROWSER_BEHAVIOURS: [BrowserBehaviour; 7] = [
    BrowserBehaviour::Consent,
    BrowserBehaviour::Deny,
    BrowserBehaviour::AuthorizationError("server_error"),
    BrowserBehaviour::WrongState,
    BrowserBehaviour::OmitState,
    BrowserBehaviour::WrongChallenge,
    BrowserBehaviour::Ignore,
];

#[cfg(test)]
struct Flow {
    result: Result<TokenSet, OAuthError>,
    server: FakeAuthorizationServer,
    opened_url: Option<String>,
}

#[cfg(test)]
fn scripted(fault: Option<TokenFault>) -> TokenScript {
    let script = TokenScript::default().with_token_prefix(TOKEN_PREFIX);
    match fault {
        Some(fault) => script.with_fault(fault),
        None => script,
    }
}

#[cfg(test)]
async fn run_flow(fault: Option<TokenFault>, behaviour: BrowserBehaviour) -> Flow {
    let server = FakeAuthorizationServer::start(scripted(fault))
        .await
        .unwrap();
    let client = client_for(&server, OAuthClientKind::Google);
    let browser = FakeBrowser::new(&server, behaviour);
    let redirect = LoopbackRedirect::bind_with_timeout(CALLBACK_WAIT)
        .await
        .unwrap();
    let opened = Arc::new(Mutex::new(None::<String>));
    let recorder = Arc::clone(&opened);
    let open_browser = move |url: &AuthorizationUrl| {
        *recorder.lock().unwrap() = Some(url.as_str().to_owned());
        browser.open(url.as_str())
    };
    let tokens = token_client(&server).with_timeout(TOKEN_WAIT);

    let result = authorize(&client, &tokens, redirect, open_browser).await;

    let opened_url = opened.lock().unwrap().take();
    Flow {
        result,
        server,
        opened_url,
    }
}

#[cfg(test)]
fn query_value(url: &str, name: &str) -> Option<String> {
    Url::parse(url)
        .ok()?
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

#[cfg(test)]
fn leading(text: String) -> String {
    text.chars().take(SECRET_PREFIX_LENGTH).collect()
}

#[cfg(test)]
fn static_secrets(server: &FakeAuthorizationServer) -> Vec<String> {
    vec![
        TOKEN_PREFIX.to_owned(),
        MICROSOFT_CLIENT_ID.to_owned(),
        GOOGLE_CLIENT_ID.to_owned(),
        GOOGLE_CLIENT_SECRET.to_owned(),
        server.authorization_url(),
        server.token_url(),
    ]
}

#[cfg(test)]
fn request_secrets(request: &TokenRequest) -> Vec<String> {
    REQUEST_SECRET_FIELDS
        .iter()
        .filter_map(|name| request.field(name))
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
fn flow_secrets(flow: &Flow) -> Vec<String> {
    let mut secrets = static_secrets(&flow.server);
    if let Some(opened) = &flow.opened_url {
        secrets.push(opened.clone());
        secrets.extend(query_value(opened, "state").map(leading));
        secrets.extend(query_value(opened, "code_challenge").map(leading));
        secrets.extend(query_value(opened, "redirect_uri"));
    }
    for request in flow.server.requests() {
        secrets.extend(request_secrets(&request));
    }
    secrets
}

#[cfg(test)]
fn assert_error_is_clean(
    label: &str,
    result: &Result<TokenSet, OAuthError>,
    secrets: &[String],
) -> usize {
    let Err(error) = result else { return 0 };
    let rendered = format!("{error} | {error:?}");
    for secret in secrets {
        assert!(
            !rendered.contains(secret.as_str()),
            "{label} leaks {secret:?}: {rendered}"
        );
    }
    1
}

#[cfg(test)]
async fn refresh_error_count(fault: TokenFault) -> usize {
    let server = FakeAuthorizationServer::start(scripted(Some(fault)))
        .await
        .unwrap();
    let client = client_for(&server, OAuthClientKind::Microsoft);
    let refresh_token = server.issue_refresh_token();
    let result = token_client(&server)
        .with_timeout(TOKEN_WAIT)
        .refresh(&client, &SecretString::from(refresh_token.clone()))
        .await;
    let mut secrets = static_secrets(&server);
    secrets.push(refresh_token);
    assert_error_is_clean(&format!("refresh {fault:?}"), &result, &secrets)
}

#[cfg(test)]
async fn flow_error_count(
    label: String,
    fault: Option<TokenFault>,
    behaviour: BrowserBehaviour,
) -> usize {
    let flow = run_flow(fault, behaviour).await;
    assert_error_is_clean(&label, &flow.result, &flow_secrets(&flow))
}

#[cfg(test)]
async fn loopback_parameters() -> (CallbackParameters, String) {
    let (state, state_value) = known_state();
    let redirect = LoopbackRedirect::bind().await.unwrap();
    let address = redirect.local_address();
    let waiting = tokio::spawn(redirect.wait_for_callback(state));
    let query = format!("code={CODE_CANARY}&state={state_value}&error={ERROR_CANARY}");
    send_raw(
        address,
        &format!("GET /callback?{query} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
    )
    .await;
    (waiting.await.unwrap().unwrap(), state_value)
}

#[cfg(test)]
fn authorization_debug_renderings(client: &OAuthClient) -> (Vec<String>, Vec<String>) {
    let verifier = PkceVerifier::generate().unwrap();
    let state = AuthorizationState::generate().unwrap();
    let url =
        AuthorizationUrl::build(client, "http://127.0.0.1:1/callback", &state, &verifier).unwrap();
    let forbidden = vec![
        url.as_str().to_owned(),
        query_value(url.as_str(), "state").unwrap(),
        query_value(url.as_str(), "code_challenge").unwrap(),
        verifier.challenge(),
    ];
    let rendered = vec![
        format!("{verifier:?}"),
        format!("{state:?}"),
        format!("{url:?}"),
    ];
    (rendered, forbidden)
}

#[tokio::test]
async fn debug_output_hides_every_secret() {
    let flow = run_flow(None, BrowserBehaviour::Consent).await;
    let tokens = flow.result.as_ref().unwrap();
    let requests = flow.server.requests();
    let mut forbidden = static_secrets(&flow.server);
    forbidden.extend(request_secrets(&requests[0]));
    forbidden.extend([CODE_CANARY, STATE_CANARY, ERROR_CANARY].map(str::to_owned));
    forbidden.push(tokens.access_token.expose_secret().to_owned());
    forbidden.extend(
        tokens
            .refresh_token
            .iter()
            .map(|token| token.expose_secret().to_owned()),
    );
    let client = client_for(&flow.server, OAuthClientKind::Google);
    let registry = ClientRegistry::new(
        Some(MICROSOFT_CLIENT_ID),
        Some(GOOGLE_CLIENT_ID),
        Some(GOOGLE_CLIENT_SECRET),
    );
    let (mut rendered, authorization_secrets) = authorization_debug_renderings(&client);
    forbidden.extend(authorization_secrets);
    let (callback, callback_state) = loopback_parameters().await;
    forbidden.push(callback_state);
    rendered.extend([
        format!("{tokens:?}"),
        format!("{callback:?}"),
        format!("{client:?}"),
        format!("{registry:?}"),
    ]);

    for output in &rendered {
        for secret in &forbidden {
            assert!(
                !output.contains(secret.as_str()),
                "{output} leaks {secret:?}"
            );
        }
    }
}

#[tokio::test]
async fn errors_hide_every_secret() {
    let mut error_count = 0;
    for fault in TOKEN_FAULTS {
        let label = format!("exchange {fault:?}");
        error_count += flow_error_count(label, Some(fault), BrowserBehaviour::Consent).await;
        error_count += refresh_error_count(fault).await;
    }
    for behaviour in BROWSER_BEHAVIOURS {
        let label = format!("browser {behaviour:?}");
        error_count += flow_error_count(label, None, behaviour).await;
    }

    assert_eq!(error_count, EXPECTED_ERROR_COUNT);
}
