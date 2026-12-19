#[cfg(test)]
mod support;

use std::cell::Cell;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use mailstore_core::messages;
use mailstore_core::search;
use mailstore_core::{
    AccessTokens, AccountId, CancelReason, CoreError, ImapFailure, PageRequest, PreparedSync,
    Protection, RemoteServices, SessionTokenVault, SharedSession, SyncContext, SyncJob,
    SyncRunOutcome, SyncSummary, cancel_sync, lock_shared_session, prepare_sync, run_sync,
};
use mailstore_imap::{SyncEvent, SyncObserver, TlsTrust};
use mailstore_imap_fake::{FakeAccount, FakeFolder, FakeImapServer};
use mailstore_oauth_fake::{FakeAuthorizationServer, TokenScript};
use mailstore_providers::{ClientRegistry, ProviderCatalog, TokenClient};
use mailstore_store::{NewAccount, OAuthTokenRecord, SystemWallClock};
use rusqlite::{Connection, OpenFlags};
use secrecy::SecretString;
use support::archive::{FakeClock, installed_session};
use support::{PASSWORD, USERNAME, account_with, inbox_with_messages, start_server};
use tempfile::TempDir;

const CLIENT_ID: &str = "test-microsoft-id";
const UID_VALIDITY: u32 = 7;
const REFRESHED_ACCESS_TOKEN: &str = "fake-access-2";

#[cfg(test)]
struct Fixture {
    session: SharedSession<FakeClock>,
    root: TempDir,
    _scratch: TempDir,
}

#[cfg(test)]
impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let scratch = TempDir::new().unwrap();
        let session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
        Self {
            session: Arc::new(Mutex::new(session)),
            root,
            _scratch: scratch,
        }
    }

    fn add_password_account(&self, server: &FakeImapServer, password: &str) -> AccountId {
        let mut session = self.session.lock().unwrap();
        let access = session.archive().unwrap();
        let catalog = access.catalog().unwrap();
        catalog
            .create_account(&imap_account(server, "generic"), password)
            .unwrap()
    }

    fn add_oauth_account(&self, server: &FakeImapServer) -> AccountId {
        let mut session = self.session.lock().unwrap();
        let access = session.archive().unwrap();
        let catalog = access.catalog().unwrap();
        catalog.add_account(&imap_account(server, "fake")).unwrap()
    }

    fn seed_expired_token(&self, account: AccountId, refresh_token: String) {
        let record = OAuthTokenRecord::new(
            SecretString::from("expired-access-token"),
            Some(SecretString::from(refresh_token)),
            Some(unix_now() - 60),
            "mail".to_owned(),
        );
        let mut session = self.session.lock().unwrap();
        let access = session.archive().unwrap();
        let catalog = access.catalog().unwrap();
        catalog.save_oauth_tokens(account, &record).unwrap();
    }

    fn job(&self, account: AccountId) -> SyncJob<FakeClock> {
        let PreparedSync { lease, account } =
            prepare_sync(&mut self.session.lock().unwrap(), account).unwrap();
        SyncJob {
            lease,
            account,
            session: Arc::clone(&self.session),
        }
    }

    fn connection(&self) -> Connection {
        Connection::open_with_flags(
            self.root.path().join("catalog.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap()
    }

    fn message_count(&self) -> i64 {
        self.connection()
            .query_row("SELECT COUNT(*) FROM messages", [], |row| row.get(0))
            .unwrap()
    }

    fn inbox_mark(&self, account: AccountId) -> (u32, u32) {
        self.connection()
            .query_row(
                "SELECT uid_validity, uid_next FROM folders WHERE account_id = ?1 AND path = 'INBOX'",
                [account.get()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }
}

#[cfg(test)]
fn imap_account<'a>(server: &FakeImapServer, provider_id: &'a str) -> NewAccount<'a> {
    NewAccount {
        provider_id,
        display_name: "Archive",
        kind: "imap",
        host: "127.0.0.1",
        port: server.address().port(),
        use_tls: true,
        username: USERNAME,
    }
}

#[cfg(test)]
fn unix_now() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(elapsed.as_secs()).unwrap()
}

#[cfg(test)]
fn remote_services(servers: &[&FakeImapServer], token_client: TokenClient) -> RemoteServices {
    let certificates = servers
        .iter()
        .map(|server| server.ca_certificate())
        .collect();
    RemoteServices {
        clients: ClientRegistry::new(Some(CLIENT_ID), None, None),
        tokens: AccessTokens::new(SystemWallClock, token_client),
        imap_trust: TlsTrust::with_root_certificates(certificates).unwrap(),
    }
}

#[cfg(test)]
fn password_remote(servers: &[&FakeImapServer]) -> RemoteServices {
    remote_services(servers, TokenClient::web_pki().unwrap())
}

#[cfg(test)]
fn fake_providers(authorization_url: &str, token_url: &str) -> ProviderCatalog {
    ProviderCatalog::from_toml(&format!(
        r#"[[provider]]
id = "fake"
display_name = "Fake Mail"
domains = ["fake.example"]
auth_methods = ["oauth2"]

[provider.imap]
host = "imap.fake.example"
port = 993
security = "tls"

[provider.oauth]
client = "microsoft"
authorization_url = "{authorization_url}"
token_url = "{token_url}"
scopes = ["mail"]
"#
    ))
    .unwrap()
}

#[cfg(test)]
struct Silent;

#[cfg(test)]
impl SyncObserver for Silent {
    fn on_event(&self, _event: SyncEvent) {}
}

#[cfg(test)]
struct OnFirstBatch<F: Fn()> {
    action: F,
    fired: Cell<bool>,
}

#[cfg(test)]
impl<F: Fn()> OnFirstBatch<F> {
    fn new(action: F) -> Self {
        Self {
            action,
            fired: Cell::new(false),
        }
    }
}

#[cfg(test)]
impl<F: Fn()> SyncObserver for OnFirstBatch<F> {
    fn on_event(&self, event: SyncEvent) {
        if matches!(event, SyncEvent::BatchCommitted { .. }) && !self.fired.replace(true) {
            (self.action)();
        }
    }
}

#[cfg(test)]
fn message_with_body(number: u32, word: &str) -> Vec<u8> {
    format!(
        "From: alice@test.com\r\n\
To: bob@test.com\r\n\
Subject: Report {number}\r\n\
Date: Mon, 02 Jan 2023 03:04:05 +0000\r\n\
\r\n\
the {word} body {number}\r\n"
    )
    .into_bytes()
}

#[cfg(test)]
async fn sync_with_password(
    fixture: &Fixture,
    server: &FakeImapServer,
    password: &str,
) -> (AccountId, SyncSummary) {
    let account = fixture.add_password_account(server, password);
    let remote = password_remote(&[server]);
    let providers = ProviderCatalog::embedded().unwrap();
    let context = SyncContext {
        remote: &remote,
        providers: &providers,
    };
    let summary = run_sync(fixture.job(account), context, &Silent).await;
    (account, summary)
}

#[tokio::test]
async fn sync_archives_parsed_metadata() {
    let fixture = Fixture::new();
    let inbox = (1..=3).fold(FakeFolder::new("INBOX", UID_VALIDITY), |folder, uid| {
        folder.with_message(uid, &message_with_body(uid, "zanzibar"))
    });
    let server = start_server(account_with([inbox])).await;

    let (_account, summary) = sync_with_password(&fixture, &server, PASSWORD).await;

    assert!(matches!(summary.outcome, SyncRunOutcome::Completed));
    let mut session = fixture.session.lock().unwrap();
    let access = session.archive().unwrap();
    let request = PageRequest {
        after: None,
        limit: None,
    };
    let found = search::query(&access, "zanzibar", request).unwrap();
    assert_eq!(found.items.len(), 3);
    let detail = messages::get(&access, found.items[0].id).unwrap();
    assert!(detail.summary.subject.unwrap().starts_with("Report "));
    assert_eq!(
        detail.summary.from_address.as_deref(),
        Some("alice@test.com")
    );
    assert_eq!(detail.to_addresses, ["bob@test.com"]);
    assert_eq!(detail.summary.sent_at, Some(1_672_628_645));
}

#[tokio::test]
async fn cancel_after_first_batch_commits_it() {
    let fixture = Fixture::new();
    let server = start_server(account_with([inbox_with_messages(UID_VALIDITY, 1..=120)])).await;
    let account = fixture.add_password_account(&server, PASSWORD);
    let remote = password_remote(&[&server]);
    let providers = ProviderCatalog::embedded().unwrap();
    let context = SyncContext {
        remote: &remote,
        providers: &providers,
    };
    let observer = OnFirstBatch::new(|| {
        cancel_sync(&mut fixture.session.lock().unwrap(), account).unwrap();
    });

    let summary = run_sync(fixture.job(account), context, &observer).await;

    assert!(matches!(
        summary.outcome,
        SyncRunOutcome::Cancelled(CancelReason::User)
    ));
    assert_eq!(fixture.message_count(), 50);
    assert_eq!(fixture.inbox_mark(account), (UID_VALIDITY, 51));
}

#[tokio::test]
async fn lock_during_sync_reports_vault_locked() {
    let fixture = Fixture::new();
    let server = start_server(account_with([inbox_with_messages(UID_VALIDITY, 1..=120)])).await;
    let account = fixture.add_password_account(&server, PASSWORD);
    let remote = password_remote(&[&server]);
    let providers = ProviderCatalog::embedded().unwrap();
    let context = SyncContext {
        remote: &remote,
        providers: &providers,
    };
    let count_at_lock = Cell::new(None);
    let observer = OnFirstBatch::new(|| {
        count_at_lock.set(Some(fixture.message_count()));
        lock_shared_session(&fixture.session).unwrap();
    });

    let summary = run_sync(fixture.job(account), context, &observer).await;

    assert!(matches!(
        summary.outcome,
        SyncRunOutcome::Cancelled(CancelReason::VaultLocked)
    ));
    assert_eq!(Some(fixture.message_count()), count_at_lock.get());
}

#[test]
fn two_accounts_sync_in_parallel() {
    let fixture = Fixture::new();
    let servers_runtime = tokio::runtime::Runtime::new().unwrap();
    let first = servers_runtime.block_on(start_server(account_with([inbox_with_messages(
        UID_VALIDITY,
        1..=60,
    )])));
    let second = servers_runtime.block_on(start_server(account_with([inbox_with_messages(
        UID_VALIDITY,
        101..=160,
    )])));
    let first_account = fixture.add_password_account(&first, PASSWORD);
    let second_account = fixture.add_password_account(&second, PASSWORD);
    let remote = password_remote(&[&first, &second]);
    let providers = ProviderCatalog::embedded().unwrap();
    let context = SyncContext {
        remote: &remote,
        providers: &providers,
    };
    let jobs = [fixture.job(first_account), fixture.job(second_account)];

    let outcomes: Vec<SyncRunOutcome> = thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .into_iter()
            .map(|job| scope.spawn(move || run_on_own_thread(job, context)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap().outcome)
            .collect()
    });

    assert!(
        outcomes
            .iter()
            .all(|outcome| matches!(outcome, SyncRunOutcome::Completed))
    );
    assert_eq!(fixture.message_count(), 120);
}

#[cfg(test)]
fn run_on_own_thread(job: SyncJob<FakeClock>, context: SyncContext<'_>) -> SyncSummary {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(run_sync(job, context, &Silent))
}

#[tokio::test]
async fn oauth_account_refreshes_expired_token() {
    let fixture = Fixture::new();
    let oauth = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let imap_account = FakeAccount::new(USERNAME, PASSWORD)
        .with_access_token(REFRESHED_ACCESS_TOKEN)
        .with_folder(inbox_with_messages(UID_VALIDITY, 1..=2));
    let server = start_server(imap_account).await;
    let account = fixture.add_oauth_account(&server);
    fixture.seed_expired_token(account, oauth.issue_refresh_token());
    let token_client = TokenClient::with_root_certificates(vec![oauth.ca_certificate()]).unwrap();
    let remote = remote_services(&[&server], token_client);
    let providers = fake_providers(&oauth.authorization_url(), &oauth.token_url());
    let context = SyncContext {
        remote: &remote,
        providers: &providers,
    };

    let summary = run_sync(fixture.job(account), context, &Silent).await;

    assert!(matches!(summary.outcome, SyncRunOutcome::Completed));
    assert_eq!(oauth.requests().len(), 1);
    assert_eq!(fixture.message_count(), 2);
}

#[tokio::test]
async fn oauth_account_without_token_needs_reauthorization() {
    let fixture = Fixture::new();
    let server = start_server(account_with([inbox_with_messages(UID_VALIDITY, 1..=2)])).await;
    let account = fixture.add_oauth_account(&server);
    let remote = password_remote(&[&server]);
    let providers = fake_providers("https://127.0.0.1:9/authorize", "https://127.0.0.1:9/token");
    let context = SyncContext {
        remote: &remote,
        providers: &providers,
    };

    let summary = run_sync(fixture.job(account), context, &Silent).await;

    assert!(matches!(
        summary.outcome,
        SyncRunOutcome::Failed(CoreError::ReauthorizationRequired)
    ));
}

#[tokio::test]
async fn wrong_password_is_imap_authentication() {
    let fixture = Fixture::new();
    let server = start_server(account_with([inbox_with_messages(UID_VALIDITY, 1..=2)])).await;

    let (_account, summary) = sync_with_password(&fixture, &server, "wrong").await;

    assert!(matches!(
        summary.outcome,
        SyncRunOutcome::Failed(CoreError::Imap(ImapFailure::Authentication))
    ));
}

#[tokio::test]
async fn lease_released_before_return() {
    let fixture = Fixture::new();
    let server = start_server(account_with([inbox_with_messages(UID_VALIDITY, 1..=2)])).await;

    let (account, _summary) = sync_with_password(&fixture, &server, PASSWORD).await;

    assert!(fixture.session.lock().unwrap().begin_sync(account).is_ok());
}

#[cfg(test)]
fn assert_send<T: Send>(_value: &T) {}

#[tokio::test]
async fn access_token_future_is_send() {
    let fixture = Fixture::new();
    let server = start_server(account_with([])).await;
    let account = fixture.add_oauth_account(&server);
    let providers = fake_providers("https://127.0.0.1:9/authorize", "https://127.0.0.1:9/token");
    let client = ClientRegistry::new(Some(CLIENT_ID), None, None)
        .client_for(providers.by_id("fake").unwrap())
        .unwrap();
    let tokens = AccessTokens::new(SystemWallClock, TokenClient::web_pki().unwrap());
    let vault = SessionTokenVault::for_open_archive(Arc::clone(&fixture.session)).unwrap();

    let future = tokens.access_token(&vault, account, &client);

    assert_send(&future);
}
