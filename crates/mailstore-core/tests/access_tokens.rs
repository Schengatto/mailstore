#[cfg(test)]
mod support;

use std::time::{Duration, Instant};

use mailstore_core::{
    AccessTokens, CoreError, Protection, REFRESH_MARGIN, SessionTokenVault, SharedSession,
    TokenVault, lock_shared_session,
};
use mailstore_oauth_fake::{
    BrowserBehaviour, FakeAuthorizationServer, FakeBrowser, TokenFault, TokenScript,
};
use mailstore_providers::{
    ClientRegistry, LoopbackRedirect, OAuthClient, ProviderCatalog, TokenClient, TokenSet,
    authorize,
};
use mailstore_store::{AccountId, OAuthTokenRecord, StoreError, WallClock};
use secrecy::{ExposeSecret, SecretString};
use support::archive::{
    FakeClock, LOCK_LOST_DEADLINE, POLL_STEP, create_archive, now_ms, write_foreign_lock,
};
use support::{ManualWallClock, encrypted_archive_with_account};
use tempfile::TempDir;

const SEEDED_ACCESS_TOKEN: &str = "seeded-access-token";
const SEEDED_CLIENT_ID: &str = "test-microsoft-id";
const ONE_HOUR: u64 = 3600;
const DEFAULT_TOKEN_TIMEOUT: Duration = Duration::from_secs(30);
const STALLED_REFRESH_TIMEOUT: Duration = Duration::from_secs(2);
const SAVE_OBSERVATION_WINDOW: Duration = Duration::from_millis(300);

#[cfg(test)]
struct Fixture {
    server: FakeAuthorizationServer,
    client: OAuthClient,
    clock: ManualWallClock,
    tokens: AccessTokens<ManualWallClock>,
    vault: SessionTokenVault<FakeClock>,
    session: SharedSession<FakeClock>,
    account: AccountId,
    root: TempDir,
    _scratch: TempDir,
}

#[cfg(test)]
impl Fixture {
    async fn start(script: TokenScript) -> Self {
        Self::start_with_token_timeout(script, DEFAULT_TOKEN_TIMEOUT).await
    }

    async fn start_with_token_timeout(script: TokenScript, timeout: Duration) -> Self {
        let server = FakeAuthorizationServer::start(script).await.unwrap();
        let client = client_for(&server);
        let token_client = TokenClient::with_root_certificates(vec![server.ca_certificate()])
            .unwrap()
            .with_timeout(timeout);
        let root = TempDir::new().unwrap();
        let scratch = TempDir::new().unwrap();
        let (session, account) = encrypted_archive_with_account(root.path(), scratch.path());
        let clock = ManualWallClock::starting();
        Self {
            server,
            client,
            tokens: AccessTokens::new(clock.clone(), token_client),
            clock,
            vault: SessionTokenVault::for_open_archive(SharedSession::clone(&session)).unwrap(),
            session,
            account,
            root,
            _scratch: scratch,
        }
    }

    fn seed(&self, refresh_token: Option<String>, expires_in: Duration) {
        let expires_at = unix_seconds(&self.clock) + i64::try_from(expires_in.as_secs()).unwrap();
        let record = OAuthTokenRecord::new(
            SecretString::from(SEEDED_ACCESS_TOKEN),
            refresh_token.map(SecretString::from),
            Some(expires_at),
            "mail".to_owned(),
        );
        self.vault.save(self.account, &record).unwrap();
    }

    fn seed_with_server_refresh_token(&self, expires_in: Duration) -> String {
        let refresh_token = self.server.issue_refresh_token();
        self.seed(Some(refresh_token.clone()), expires_in);
        refresh_token
    }

    fn stored(&self) -> OAuthTokenRecord {
        self.vault.load(self.account).unwrap().unwrap()
    }

    async fn access_token(&self) -> Result<SecretString, CoreError> {
        self.tokens
            .access_token(&self.vault, self.account, &self.client)
            .await
    }

    fn lose_archive_lock(&self) {
        write_foreign_lock(self.root.path(), now_ms());
        let deadline = Instant::now() + LOCK_LOST_DEADLINE;
        while self.is_writable() {
            assert!(Instant::now() < deadline, "the archive lock was never lost");
            std::thread::sleep(POLL_STEP);
        }
    }

    fn is_writable(&self) -> bool {
        let mut session = self.session.lock().unwrap();
        session.archive().unwrap().ensure_writable().is_ok()
    }
}

#[cfg(test)]
fn client_for(server: &FakeAuthorizationServer) -> OAuthClient {
    let catalog = ProviderCatalog::from_toml(&format!(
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
authorization_url = "{}"
token_url = "{}"
scopes = ["mail"]
"#,
        server.authorization_url(),
        server.token_url()
    ))
    .unwrap();
    ClientRegistry::new(Some(SEEDED_CLIENT_ID), None, None)
        .client_for(catalog.by_id("fake").unwrap())
        .unwrap()
}

#[cfg(test)]
fn unix_seconds(clock: &ManualWallClock) -> i64 {
    let elapsed = clock.now().duration_since(std::time::UNIX_EPOCH).unwrap();
    i64::try_from(elapsed.as_secs()).unwrap()
}

#[cfg(test)]
async fn issue_tokens_from_another_server() -> TokenSet {
    let server = FakeAuthorizationServer::start(TokenScript::default())
        .await
        .unwrap();
    let token_client = TokenClient::with_root_certificates(vec![server.ca_certificate()]).unwrap();
    let refresh_token = SecretString::from(server.issue_refresh_token());
    token_client
        .refresh(&client_for(&server), &refresh_token)
        .await
        .unwrap()
}

#[cfg(test)]
fn expose(secret: &SecretString) -> String {
    secret.expose_secret().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn full_flow_stores_and_refreshes_rotated_tokens() {
    let fixture = Fixture::start(TokenScript::default().with_rotating_refresh_token()).await;
    let browser = FakeBrowser::new(&fixture.server, BrowserBehaviour::Consent);
    let token_client =
        TokenClient::with_root_certificates(vec![fixture.server.ca_certificate()]).unwrap();
    let redirect = LoopbackRedirect::bind().await.unwrap();

    let authorized = authorize(&fixture.client, &token_client, redirect, move |url| {
        browser.open(url.as_str())
    })
    .await
    .unwrap();
    fixture
        .tokens
        .save_authorized(&fixture.vault, fixture.account, &authorized)
        .await
        .unwrap();
    let first = fixture.access_token().await.unwrap();

    assert_eq!(expose(&first), expose(&authorized.access_token));
    assert_eq!(fixture.server.requests().len(), 1);
    let original_refresh_token = fixture.stored().refresh_token.as_ref().map(expose).unwrap();

    let lifetime = authorized.expires_in.unwrap();
    fixture.clock.advance(lifetime - Duration::from_secs(240));
    let refreshed = fixture.access_token().await.unwrap();

    assert_ne!(expose(&refreshed), expose(&first));
    let requests = fixture.server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1].field("refresh_token"),
        Some(original_refresh_token.as_str())
    );
    let rotated = fixture.stored().refresh_token.as_ref().map(expose).unwrap();
    assert_ne!(rotated, original_refresh_token);
    assert_eq!(expose(&fixture.stored().access_token), expose(&refreshed));
}

#[tokio::test(flavor = "multi_thread")]
async fn fresh_token_is_returned_without_a_request() {
    let fixture = Fixture::start(TokenScript::default()).await;
    fixture.seed_with_server_refresh_token(Duration::from_secs(ONE_HOUR));

    let token = fixture.access_token().await.unwrap();

    assert_eq!(expose(&token), SEEDED_ACCESS_TOKEN);
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn token_exactly_at_the_margin_is_fresh() {
    let fixture = Fixture::start(TokenScript::default()).await;
    fixture.seed_with_server_refresh_token(REFRESH_MARGIN);

    let token = fixture.access_token().await.unwrap();

    assert_eq!(expose(&token), SEEDED_ACCESS_TOKEN);
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn token_within_margin_is_refreshed() {
    let fixture = Fixture::start(TokenScript::default()).await;
    fixture.seed_with_server_refresh_token(REFRESH_MARGIN - Duration::from_secs(1));

    let token = fixture.access_token().await.unwrap();

    assert_ne!(expose(&token), SEEDED_ACCESS_TOKEN);
    assert_eq!(fixture.server.requests().len(), 1);
    let stored = fixture.stored();
    assert_eq!(expose(&stored.access_token), expose(&token));
    assert_eq!(
        stored.expires_at,
        Some(unix_seconds(&fixture.clock) + i64::try_from(ONE_HOUR).unwrap())
    );
    assert_eq!(stored.scope, "mail");
}

#[tokio::test(flavor = "multi_thread")]
async fn refresh_without_rotation_keeps_the_previous_refresh_token() {
    let fixture = Fixture::start(TokenScript::default()).await;
    let previous = fixture.seed_with_server_refresh_token(Duration::from_secs(10));

    fixture.access_token().await.unwrap();

    let stored = fixture.stored();
    assert_eq!(stored.refresh_token.as_ref().map(expose), Some(previous));
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_grant_requires_reauthorization() {
    let script = TokenScript::default().with_fault(TokenFault::InvalidGrantOnRefresh);
    let fixture = Fixture::start(script).await;
    fixture.seed_with_server_refresh_token(Duration::from_secs(10));

    let outcome = fixture.access_token().await;

    assert!(matches!(outcome, Err(CoreError::ReauthorizationRequired)));
    assert_eq!(expose(&fixture.stored().access_token), SEEDED_ACCESS_TOKEN);
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_tokens_require_reauthorization() {
    let fixture = Fixture::start(TokenScript::default()).await;

    let outcome = fixture.access_token().await;

    assert!(matches!(outcome, Err(CoreError::ReauthorizationRequired)));
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn expired_token_without_refresh_token_requires_reauthorization() {
    let fixture = Fixture::start(TokenScript::default()).await;
    fixture.seed(None, Duration::from_secs(10));

    let outcome = fixture.access_token().await;

    assert!(matches!(outcome, Err(CoreError::ReauthorizationRequired)));
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn locked_vault_fails_without_a_request() {
    let fixture = Fixture::start(TokenScript::default()).await;
    fixture.seed_with_server_refresh_token(Duration::from_secs(10));
    lock_shared_session(&fixture.session).unwrap();

    let outcome = fixture.access_token().await;

    assert!(matches!(outcome, Err(CoreError::VaultLocked)));
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_callers_share_one_refresh() {
    let fixture = Fixture::start(TokenScript::default().with_rotating_refresh_token()).await;
    fixture.seed_with_server_refresh_token(Duration::from_secs(10));

    let (first, second, third) = tokio::join!(
        fixture.access_token(),
        fixture.access_token(),
        fixture.access_token()
    );

    let (first, second, third) = (first.unwrap(), second.unwrap(), third.unwrap());
    assert_eq!(expose(&first), expose(&second));
    assert_eq!(expose(&first), expose(&third));
    assert_ne!(expose(&first), SEEDED_ACCESS_TOKEN);
    assert_eq!(fixture.server.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn core_error_messages_hide_tokens() {
    let fixture = Fixture::start(TokenScript::default().with_fault(TokenFault::Status(500))).await;
    let refresh_token = fixture.seed_with_server_refresh_token(Duration::from_secs(10));
    let failure = fixture.access_token().await.unwrap_err();
    lock_shared_session(&fixture.session).unwrap();
    let locked = fixture.access_token().await.unwrap_err();

    assert!(matches!(failure, CoreError::OAuth(_)));
    for error in [failure, locked, CoreError::ReauthorizationRequired] {
        let rendered = format!("{error} {error:?}");
        assert!(!rendered.contains(SEEDED_ACCESS_TOKEN));
        assert!(!rendered.contains(&refresh_token));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reauthorization_waits_for_an_inflight_refresh() {
    let script = TokenScript::default().with_fault(TokenFault::Stall);
    let fixture = Fixture::start_with_token_timeout(script, STALLED_REFRESH_TIMEOUT).await;
    fixture.seed_with_server_refresh_token(Duration::from_secs(10));
    let reauthorized = issue_tokens_from_another_server().await;

    let refreshing = fixture.access_token();
    let saving = async {
        while fixture.server.requests().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let save = fixture
            .tokens
            .save_authorized(&fixture.vault, fixture.account, &reauthorized);
        tokio::time::timeout(SAVE_OBSERVATION_WINDOW, save)
            .await
            .is_err()
    };
    let (refresh_outcome, save_was_blocked) = tokio::join!(refreshing, saving);

    assert!(matches!(refresh_outcome, Err(CoreError::OAuth(_))));
    assert!(save_was_blocked);
    assert_eq!(expose(&fixture.stored().access_token), SEEDED_ACCESS_TOKEN);
}

#[tokio::test(flavor = "multi_thread")]
async fn save_fails_when_the_archive_lock_is_lost() {
    let fixture = Fixture::start(TokenScript::default()).await;
    fixture.lose_archive_lock();
    let record = OAuthTokenRecord::new(
        SecretString::from(SEEDED_ACCESS_TOKEN),
        None,
        None,
        "mail".to_owned(),
    );

    let outcome = fixture.vault.save(fixture.account, &record);

    assert!(matches!(
        outcome,
        Err(CoreError::Store(StoreError::ArchiveLockLost))
    ));
    assert!(fixture.vault.load(fixture.account).unwrap().is_none());
}

#[cfg(test)]
fn switch_to_second_archive(fixture: &Fixture) -> TempDir {
    let second_root = TempDir::new().unwrap();
    let (prepared, _code) = create_archive(second_root.path(), Protection::Plaintext);
    let mut session = fixture.session.lock().unwrap();
    session.lock().unwrap();
    let ticket = session.begin_open().unwrap();
    session.install(ticket, prepared).unwrap();
    second_root
}

#[tokio::test(flavor = "multi_thread")]
async fn save_for_a_previous_archive_is_refused_after_another_one_is_opened() {
    let fixture = Fixture::start(TokenScript::default()).await;
    let _second_root = switch_to_second_archive(&fixture);
    let record = OAuthTokenRecord::new(
        SecretString::from(SEEDED_ACCESS_TOKEN),
        None,
        None,
        "mail".to_owned(),
    );

    let outcome = fixture.vault.save(fixture.account, &record);

    assert!(matches!(outcome, Err(CoreError::VaultLocked)));
    let mut session = fixture.session.lock().unwrap();
    let catalog = session.archive().unwrap().catalog().unwrap();
    assert!(catalog.oauth_tokens(fixture.account).unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn refresh_for_a_previous_archive_is_refused_after_another_one_is_opened() {
    let fixture = Fixture::start(TokenScript::default()).await;
    fixture.seed_with_server_refresh_token(Duration::from_secs(10));
    let _second_root = switch_to_second_archive(&fixture);

    let outcome = fixture.access_token().await;

    assert!(matches!(outcome, Err(CoreError::VaultLocked)));
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn refresh_returns_no_token_when_the_archive_lock_is_lost() {
    let fixture = Fixture::start(TokenScript::default()).await;
    fixture.seed_with_server_refresh_token(Duration::from_secs(10));
    fixture.lose_archive_lock();

    let outcome = fixture.access_token().await;

    assert!(matches!(
        outcome,
        Err(CoreError::Store(StoreError::ArchiveLockLost))
    ));
    assert_eq!(fixture.server.requests().len(), 1);
    assert_eq!(expose(&fixture.stored().access_token), SEEDED_ACCESS_TOKEN);
}
