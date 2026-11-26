#[cfg(test)]
mod support;

use std::num::NonZeroU16;
use std::time::{Duration, Instant};

use tokio::net::TcpListener;

use mailstore_imap::{ImapError, ReadOnlySession, Timeouts, TlsMode, TlsTrust};
use mailstore_imap_fake::{FakeImapServer, FakeScript, Fault, ListenMode, RecordedCommand};
use support::{
    ACCESS_TOKEN, PASSWORD, USERNAME, bearer, open_session, password, sample_account, settings_for,
    start_server,
};

fn verbs(commands: &[RecordedCommand]) -> Vec<&str> {
    commands
        .iter()
        .map(|command| command.verb.as_str())
        .collect()
}

#[tokio::test]
async fn implicit_tls_opens_and_logs_out() {
    let server = start_server(ListenMode::ImplicitTls).await;

    let session = open_session(&server, TlsMode::Tls).await;

    let Ok(session) = session else {
        panic!("session should open");
    };
    assert!(session.logout().await.is_ok());
    let commands = server.commands();
    assert_eq!(verbs(&commands), ["LOGIN", "LOGOUT"]);
    assert!(commands.iter().all(|command| command.encrypted));
}

#[tokio::test]
async fn starttls_upgrades_before_login() {
    let server = start_server(ListenMode::StartTls).await;

    let Ok(session) = open_session(&server, TlsMode::StartTls).await else {
        panic!("session should open");
    };
    assert!(session.logout().await.is_ok());

    let commands = server.commands();
    assert_eq!(verbs(&commands), ["STARTTLS", "LOGIN", "LOGOUT"]);
    assert!(!commands[0].encrypted);
    assert!(commands[1..].iter().all(|command| command.encrypted));
}

#[tokio::test]
async fn refused_starttls_never_sends_credentials() {
    let script =
        FakeScript::new(ListenMode::StartTls, sample_account()).with_fault(Fault::RefuseStartTls);
    let server = FakeImapServer::start(script).await.expect("server starts");

    let result = open_session(&server, TlsMode::StartTls).await;

    assert!(matches!(result, Err(ImapError::StartTlsRejected)));
    assert_eq!(verbs(&server.commands()), ["STARTTLS"]);
}

#[tokio::test]
async fn untrusted_certificate_is_rejected() {
    let server = start_server(ListenMode::ImplicitTls).await;
    let mut settings = settings_for(&server, TlsMode::Tls, Timeouts::default());
    settings.trust = TlsTrust::web_pki().expect("web pki trust builds");

    let result = ReadOnlySession::open(&settings, &password(USERNAME, PASSWORD)).await;

    assert!(matches!(result, Err(ImapError::Tls(_))));
    assert!(server.commands().is_empty());
}

#[tokio::test]
async fn wrong_password_is_an_authentication_failure() {
    let server = start_server(ListenMode::ImplicitTls).await;
    let settings = settings_for(&server, TlsMode::Tls, Timeouts::default());

    let result = ReadOnlySession::open(&settings, &password(USERNAME, "wrong")).await;

    assert!(matches!(result, Err(ImapError::AuthenticationFailed(_))));
}

#[tokio::test]
async fn oauth2_bearer_signs_in_with_xoauth2() {
    let server = start_server(ListenMode::ImplicitTls).await;
    let settings = settings_for(&server, TlsMode::Tls, Timeouts::default());

    let Ok(session) = ReadOnlySession::open(&settings, &bearer(USERNAME, ACCESS_TOKEN)).await
    else {
        panic!("bearer sign-in should open");
    };
    assert!(session.logout().await.is_ok());

    let commands = server.commands();
    assert_eq!(commands[0].verb, "AUTHENTICATE");
    assert_eq!(commands[0].arguments, "XOAUTH2");
    let rejected = ReadOnlySession::open(&settings, &bearer(USERNAME, "wrong-token")).await;
    assert!(matches!(rejected, Err(ImapError::AuthenticationFailed(_))));
}

#[tokio::test]
async fn silent_server_hits_handshake_timeout() {
    let script = FakeScript::new(ListenMode::ImplicitTls, sample_account())
        .with_fault(Fault::SilentGreeting);
    let server = FakeImapServer::start(script).await.expect("server starts");
    let timeouts = Timeouts {
        handshake: Duration::from_millis(300),
        inactivity: Duration::from_secs(10),
    };
    let settings = settings_for(&server, TlsMode::Tls, timeouts);
    let started = Instant::now();

    let result = ReadOnlySession::open(&settings, &password(USERNAME, PASSWORD)).await;

    assert!(matches!(result, Err(ImapError::Timeout)));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[tokio::test]
async fn silent_server_during_tls_handshake_hits_inactivity_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener binds");
    let silent_port = NonZeroU16::new(listener.local_addr().expect("address known").port())
        .expect("bound port is not zero");
    let accepting = tokio::spawn(async move {
        let connection = listener.accept().await;
        std::future::pending::<()>().await;
        connection
    });
    let trust_source = start_server(ListenMode::ImplicitTls).await;
    let timeouts = Timeouts {
        handshake: Duration::from_secs(10),
        inactivity: Duration::from_millis(300),
    };
    let mut settings = settings_for(&trust_source, TlsMode::Tls, timeouts);
    settings.endpoint.port = silent_port;
    let started = Instant::now();

    let result = ReadOnlySession::open(&settings, &password(USERNAME, PASSWORD)).await;

    assert!(matches!(result, Err(ImapError::Timeout)));
    assert!(started.elapsed() < Duration::from_secs(2));
    accepting.abort();
}
