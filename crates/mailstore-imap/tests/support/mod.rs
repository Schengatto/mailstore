#![allow(dead_code)]

pub mod memory_sink;
pub mod recording_observer;

use std::num::NonZeroU16;

use mailstore_imap::{
    ArchiveSink, ConnectionSettings, Credentials, ImapError, ReadOnlySession, ServerEndpoint,
    SyncCancel, SyncEngine, SyncObserver, SyncReport, SyncRequest, Timeouts, TlsMode, TlsTrust,
};
use mailstore_imap_fake::{FakeAccount, FakeFolder, FakeImapServer, FakeScript, Fault, ListenMode};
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

pub const FIRST_MESSAGE: &[u8] = b"Subject: one\r\n\r\nbody one\r\n";
pub const SECOND_MESSAGE: &[u8] = b"Subject: two\r\n\r\nbody two\r\n";
pub const THIRD_MESSAGE: &[u8] = b"Subject: three\r\n\r\nbody three\r\n";
pub const ARCHIVED_MESSAGE: &[u8] = b"Subject: old\r\n\r\nbody old\r\n";

pub const FOURTH_MESSAGE: &[u8] = b"Subject: four\r\n\r\nbody four\r\n";
pub const FIFTH_MESSAGE: &[u8] = b"Subject: five\r\n\r\nbody five\r\n";
pub const WALKED_MESSAGE_COUNT: usize = 6;

fn archive_inbox() -> FakeFolder {
    FakeFolder::new("INBOX", 7)
        .with_message(1, FIRST_MESSAGE)
        .with_message(2, SECOND_MESSAGE)
        .with_flags(2, &["\\Seen"])
        .with_message(3, THIRD_MESSAGE)
}

fn archive_account_with_inbox(inbox: FakeFolder) -> FakeAccount {
    FakeAccount::new(USERNAME, PASSWORD)
        .with_folder(inbox)
        .with_folder(FakeFolder::new("Archive", 8).not_selectable())
        .with_folder(FakeFolder::new("Archive/2024", 9).with_message(10, ARCHIVED_MESSAGE))
}

pub fn archive_account() -> FakeAccount {
    archive_account_with_inbox(archive_inbox())
}

pub fn walk_account() -> FakeAccount {
    archive_account_with_inbox(
        archive_inbox()
            .with_message(4, FOURTH_MESSAGE)
            .with_message(5, FIFTH_MESSAGE),
    )
}

pub async fn start_walk_server(mode: ListenMode) -> FakeImapServer {
    FakeImapServer::start(FakeScript::new(mode, walk_account()))
        .await
        .expect("fake server starts")
}

pub async fn start_faulty_server(account: FakeAccount, fault: Option<Fault>) -> FakeImapServer {
    let script = FakeScript::new(ListenMode::ImplicitTls, account);
    let script = match fault {
        Some(fault) => script.with_fault(fault),
        None => script,
    };
    FakeImapServer::start(script)
        .await
        .expect("fake server starts")
}

pub async fn start_archive_server(fault: Option<Fault>) -> FakeImapServer {
    start_faulty_server(archive_account(), fault).await
}

pub async fn open_archive_session(server: &FakeImapServer, timeouts: Timeouts) -> ReadOnlySession {
    open_session_with(server, TlsMode::Tls, timeouts)
        .await
        .unwrap_or_else(|error| panic!("session should open: {error}"))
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

pub async fn open_session_with(
    server: &FakeImapServer,
    tls_mode: TlsMode,
    timeouts: Timeouts,
) -> Result<ReadOnlySession, ImapError> {
    let settings = settings_for(server, tls_mode, timeouts);
    ReadOnlySession::open(&settings, &password(USERNAME, PASSWORD)).await
}

pub async fn open_session(
    server: &FakeImapServer,
    tls_mode: TlsMode,
) -> Result<ReadOnlySession, ImapError> {
    open_session_with(server, tls_mode, Timeouts::default()).await
}

pub async fn start_sync_server(account: FakeAccount) -> FakeImapServer {
    FakeImapServer::start(FakeScript::new(ListenMode::ImplicitTls, account))
        .await
        .expect("fake server starts")
}

pub async fn run_sync<S: ArchiveSink, O: SyncObserver>(
    server: &FakeImapServer,
    sink: &mut S,
    observer: &O,
) -> SyncReport {
    run_sync_cancellable(server, sink, observer, SyncCancel::default()).await
}

pub struct SyncSetup<'a> {
    pub timeouts: Timeouts,
    pub credentials: &'a Credentials,
}

pub async fn run_sync_configured<S: ArchiveSink, O: SyncObserver>(
    server: &FakeImapServer,
    sink: &mut S,
    observer: &O,
    setup: SyncSetup<'_>,
) -> SyncReport {
    let settings = settings_for(server, TlsMode::Tls, setup.timeouts);
    let request = SyncRequest {
        settings: &settings,
        credentials: setup.credentials,
    };
    SyncEngine::new(request, sink, observer, SyncCancel::default())
        .run()
        .await
}

pub async fn run_sync_cancellable<S: ArchiveSink, O: SyncObserver>(
    server: &FakeImapServer,
    sink: &mut S,
    observer: &O,
    cancel: SyncCancel,
) -> SyncReport {
    let settings = settings_for(server, TlsMode::Tls, Timeouts::default());
    let credentials = password(USERNAME, PASSWORD);
    let request = SyncRequest {
        settings: &settings,
        credentials: &credentials,
    };
    SyncEngine::new(request, sink, observer, cancel).run().await
}
