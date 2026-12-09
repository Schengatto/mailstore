mod support;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use mailstore_providers::{
    AuthorizationRedirect, CallbackParameters, LoopbackRedirect, OAuthError,
};
use secrecy::ExposeSecret;
use support::oauth::{known_state, send_raw};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;

type Waiting = JoinHandle<Result<CallbackParameters, OAuthError>>;

struct Listening {
    address: SocketAddr,
    state: String,
    waiting: Waiting,
}

#[cfg(test)]
async fn start_waiting() -> Listening {
    let (expected, state) = known_state();
    let redirect = LoopbackRedirect::bind().await.unwrap();
    let address = redirect.local_address();
    let waiting = tokio::spawn(redirect.wait_for_callback(expected));
    Listening {
        address,
        state,
        waiting,
    }
}

fn get(target: &str) -> String {
    format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
}

fn matching_callback(state: &str) -> String {
    get(&format!("/callback?code=c&state={state}"))
}

fn status_line(response: &str) -> &str {
    response.lines().next().unwrap_or_default()
}

#[tokio::test]
async fn binds_ipv4_loopback_with_ephemeral_port() {
    let redirect = LoopbackRedirect::bind().await.unwrap();
    let address = redirect.local_address();

    assert_eq!(address.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_ne!(address.port(), 0);
    assert_eq!(
        redirect.redirect_uri(),
        format!("http://127.0.0.1:{}/callback", address.port())
    );
}

#[tokio::test]
async fn returns_callback_parameters() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let response = send_raw(
        address,
        &get(&format!("/callback?code=the-code&state={state}")),
    )
    .await;
    let parameters = waiting.await.unwrap().unwrap();

    assert!(status_line(&response).contains("200"));
    assert_eq!(parameters.code.unwrap().expose_secret(), "the-code");
    assert_eq!(parameters.state.unwrap().expose_secret(), state);
    assert!(parameters.error.is_none());
}

#[tokio::test]
async fn returns_error_parameter_without_code() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    send_raw(
        address,
        &get(&format!("/callback?error=access_denied&state={state}")),
    )
    .await;
    let parameters = waiting.await.unwrap().unwrap();

    assert_eq!(parameters.error.as_deref(), Some("access_denied"));
    assert!(parameters.code.is_none());
}

#[tokio::test]
async fn refuses_connections_after_the_callback() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    send_raw(address, &matching_callback(&state)).await;
    waiting.await.unwrap().unwrap();

    assert!(TcpStream::connect(address).await.is_err());
}

#[tokio::test]
async fn answers_not_found_for_other_paths_and_keeps_waiting() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let rejected = send_raw(address, &get("/favicon.ico")).await;
    assert!(status_line(&rejected).contains("404"));
    assert!(!waiting.is_finished());

    send_raw(address, &matching_callback(&state)).await;
    assert!(waiting.await.unwrap().unwrap().code.is_some());
}

#[tokio::test]
async fn answers_method_not_allowed_for_post_and_keeps_waiting() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let post = format!("POST /callback?code=c&state={state} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    let rejected = send_raw(address, &post).await;
    assert!(status_line(&rejected).contains("405"));
    assert!(!waiting.is_finished());

    send_raw(address, &matching_callback(&state)).await;
    assert!(waiting.await.unwrap().unwrap().code.is_some());
}

#[tokio::test]
async fn answers_header_too_large_for_oversized_head_and_keeps_waiting() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let oversized = format!(
        "GET /callback HTTP/1.1\r\nX-Padding: {}\r\n\r\n",
        "a".repeat(9 * 1024)
    );
    let rejected = send_raw(address, &oversized).await;
    assert!(status_line(&rejected).contains("431"));
    assert!(!waiting.is_finished());

    send_raw(address, &matching_callback(&state)).await;
    assert!(waiting.await.unwrap().unwrap().code.is_some());
}

#[tokio::test]
async fn answers_bad_request_for_malformed_request_line_and_keeps_waiting() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let rejected = send_raw(address, "NONSENSE\r\n\r\n").await;
    assert!(status_line(&rejected).contains("400"));
    assert!(!waiting.is_finished());

    send_raw(address, &matching_callback(&state)).await;
    assert!(waiting.await.unwrap().unwrap().code.is_some());
}

#[tokio::test]
async fn forged_callback_with_foreign_state_gets_bad_request_and_keeps_waiting() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let rejected = send_raw(address, &get("/callback?code=forged&state=foreign")).await;
    assert!(status_line(&rejected).contains("400"));
    assert!(!rejected.contains("sign-in finished"));
    assert!(!waiting.is_finished());

    let accepted = send_raw(address, &matching_callback(&state)).await;
    assert!(status_line(&accepted).contains("200"));
    let parameters = waiting.await.unwrap().unwrap();
    assert_eq!(parameters.code.unwrap().expose_secret(), "c");
}

#[tokio::test]
async fn forged_callback_without_state_gets_bad_request_and_keeps_waiting() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let rejected = send_raw(address, &get("/callback?code=forged")).await;
    assert!(status_line(&rejected).contains("400"));
    assert!(!waiting.is_finished());

    let rejected_error = send_raw(address, &get("/callback?error=access_denied")).await;
    assert!(status_line(&rejected_error).contains("400"));
    assert!(!waiting.is_finished());

    send_raw(address, &matching_callback(&state)).await;
    assert!(waiting.await.unwrap().unwrap().code.is_some());
}

#[tokio::test]
async fn callback_with_empty_or_truncated_state_is_rejected() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let empty = send_raw(address, &get("/callback?code=c&state=")).await;
    let truncated = send_raw(address, &matching_callback(&state[..state.len() - 1])).await;

    assert!(status_line(&empty).contains("400"));
    assert!(status_line(&truncated).contains("400"));
    assert!(!waiting.is_finished());
    send_raw(address, &matching_callback(&state)).await;
    assert!(waiting.await.unwrap().unwrap().code.is_some());
}

#[tokio::test]
async fn duplicated_parameters_get_bad_request_and_keep_waiting() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let duplicated_state = get(&format!("/callback?code=c&state={state}&state={state}"));
    let duplicated_code = get(&format!("/callback?code=c&code=d&state={state}"));
    let first = send_raw(address, &duplicated_state).await;
    let second = send_raw(address, &duplicated_code).await;

    assert!(status_line(&first).contains("400"));
    assert!(status_line(&second).contains("400"));
    assert!(!waiting.is_finished());
    send_raw(address, &matching_callback(&state)).await;
    assert!(waiting.await.unwrap().unwrap().code.is_some());
}

#[tokio::test]
async fn only_forged_callbacks_end_in_timeout() {
    let (expected, _) = known_state();
    let redirect = LoopbackRedirect::bind_with_timeout(Duration::from_millis(300))
        .await
        .unwrap();
    let address = redirect.local_address();
    let waiting = tokio::spawn(redirect.wait_for_callback(expected));

    let rejected = send_raw(address, &get("/callback?code=forged&state=foreign")).await;

    assert!(status_line(&rejected).contains("400"));
    assert!(matches!(
        waiting.await.unwrap(),
        Err(OAuthError::CallbackTimeout)
    ));
}

#[tokio::test]
async fn times_out_without_callback() {
    let (expected, _) = known_state();
    let redirect = LoopbackRedirect::bind_with_timeout(Duration::from_millis(50))
        .await
        .unwrap();

    let outcome = redirect.wait_for_callback(expected).await;

    assert!(matches!(outcome, Err(OAuthError::CallbackTimeout)));
}

#[tokio::test]
async fn page_echoes_nothing_and_is_not_cached() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    let response = send_raw(
        address,
        &get(&format!("/callback?code=CODE-CANARY&state={state}")),
    )
    .await;
    waiting.await.unwrap().unwrap();

    assert!(response.contains("Cache-Control: no-store"));
    assert!(response.contains("Content-Security-Policy: default-src 'none'"));
    assert!(!response.contains("CODE-CANARY"));
    assert!(!response.contains(&state));
}

#[tokio::test]
async fn callback_parameters_debug_hides_values() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;

    send_raw(
        address,
        &get(&format!("/callback?code=CODE-CANARY&state={state}")),
    )
    .await;
    let rendered = format!("{:?}", waiting.await.unwrap().unwrap());

    assert!(!rendered.contains("CODE-CANARY"));
    assert!(!rendered.contains(&state));
}

#[tokio::test]
async fn idle_connection_does_not_delay_the_callback() {
    let Listening {
        address,
        state,
        waiting,
    } = start_waiting().await;
    let _idle = TcpStream::connect(address).await.unwrap();

    send_raw(address, &matching_callback(&state)).await;
    let outcome = tokio::time::timeout(Duration::from_secs(1), waiting).await;

    assert!(outcome.unwrap().unwrap().unwrap().code.is_some());
}
