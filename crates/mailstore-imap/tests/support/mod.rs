#![allow(dead_code)]

use std::num::NonZeroU16;

use mailstore_imap::{
    ConnectionSettings, Credentials, ImapError, ReadOnlySession, ServerEndpoint, Timeouts, TlsMode,
    TlsTrust,
};
use mailstore_imap_fake::{FakeAccount, FakeFolder, FakeImapServer, FakeScript, ListenMode};
use secrecy::SecretString;

pub const USERNAME: &str = "archiver";
pub const PASSWORD: &str = "secret";
pub const ACCESS_TOKEN: &str = "token-1";

pub fn sample_account() -> FakeAccount {
    FakeAccount::new(USERNAME, PASSWORD)
        .with_access_token(ACCESS_TOKEN)
        .with_folder(
            FakeFolder::new("INBOX", 1).with_message(1, b"Subject: first\r\n\r\nhello\r\n"),
        )
}

pub async fn start_server(mode: ListenMode) -> FakeImapServer {
    let script = FakeScript::new(mode, sample_account());
    FakeImapServer::start(script)
        .await
        .expect("fake server starts")
}

pub fn settings_for(
    server: &FakeImapServer,
    tls_mode: TlsMode,
    timeouts: Timeouts,
) -> ConnectionSettings {
    let port = NonZeroU16::new(server.address().port()).expect("bound port is not zero");
    ConnectionSettings {
        endpoint: ServerEndpoint {
            host: "127.0.0.1".to_owned(),
            port,
            tls_mode,
        },
        trust: TlsTrust::with_root_certificates(vec![server.ca_certificate()])
            .expect("test trust builds"),
        timeouts,
    }
}

pub fn password(username: &str, password: &str) -> Credentials {
    Credentials::Password {
        username: username.to_owned(),
        password: SecretString::from(password.to_owned()),
    }
}

pub fn bearer(username: &str, access_token: &str) -> Credentials {
    Credentials::OAuth2Bearer {
        username: username.to_owned(),
        access_token: SecretString::from(access_token.to_owned()),
    }
}

pub async fn open_session(
    server: &FakeImapServer,
    tls_mode: TlsMode,
) -> Result<ReadOnlySession, ImapError> {
    let settings = settings_for(server, tls_mode, Timeouts::default());
    ReadOnlySession::open(&settings, &password(USERNAME, PASSWORD)).await
}
