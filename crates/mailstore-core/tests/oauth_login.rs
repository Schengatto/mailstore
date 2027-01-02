#[cfg(test)]
mod support;

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};

use mailstore_core::accounts::AccountSummary;
use mailstore_core::{
    AccessTokens, AccountId, CoreError, InputField, OAuthLogin, OAuthLoginRequest, Protection,
    RemoteServices, SessionTokenVault, SharedSession, authorize_oauth, lock_shared_session,
};
use mailstore_imap::TlsTrust;
use mailstore_imap_fake::{FakeAccount, FakeImapServer, read_only_violations};
use mailstore_oauth_fake::{BrowserBehaviour, FakeAuthorizationServer, FakeBrowser, TokenScript};
use mailstore_providers::{
    ClientRegistry, LoopbackRedirect, OAuthError, ProviderCatalog, TokenClient, authorize,
};
use mailstore_store::{NewAccount, OAuthTokenRecord, SystemWallClock};
use rusqlite::{Connection, OpenFlags};
use secrecy::SecretString;
use support::archive::{FakeClock, create_archive, installed_session};
use support::{PASSWORD, USERNAME, start_server};
use tempfile::TempDir;

const CLIENT_ID: &str = "test-microsoft-id";
const GRANTED_ACCESS_TOKEN: &str = "fake-access-2";
const GRANTED_REFRESH_TOKEN: &str = "fake-refresh-3";
const DISPLAY_NAME: &str = "Work";

type OpenUrl = dyn Fn(&str) -> io::Result<()> + Sync;

#[cfg(test)]
struct Fixture {
    session: SharedSession<FakeClock>,
    providers: ProviderCatalog,
    remote: RemoteServices,
    oauth: FakeAuthorizationServer,
    imap: FakeImapServer,
    root: TempDir,
    _scratch: TempDir,
}

#[cfg(test)]
impl Fixture {
    async fn start(script: TokenScript, accepted_token: &str) -> Self {
        let root = TempDir::new().unwrap();
        let scratch = TempDir::new().unwrap();
        let session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
        let oauth = FakeAuthorizationServer::start(script).await.unwrap();
        let imap =
            start_server(FakeAccount::new(USERNAME, PASSWORD).with_access_token(accepted_token))
                .await;
        let providers = fake_providers(&oauth, &imap);
        let remote = RemoteServices {
            clients: ClientRegistry::new(Some(CLIENT_ID), None, None),
            tokens: AccessTokens::new(
                SystemWallClock,
                TokenClient::with_root_certificates(vec![oauth.ca_certificate()]).unwrap(),
            ),
            imap_trust: TlsTrust::with_root_certificates(vec![imap.ca_certificate()]).unwrap(),
        };
        Self {
            session: Arc::new(Mutex::new(session)),
            providers,
            remote,
            oauth,
            imap,
            root,
            _scratch: scratch,
        }
    }

    async fn consenting() -> Self {
        Self::start(TokenScript::default(), GRANTED_ACCESS_TOKEN).await
    }

    fn login<'a>(&'a self, open_url: &'a OpenUrl) -> OAuthLogin<'a, FakeClock> {
        OAuthLogin {
            session: &self.session,
            providers: &self.providers,
            remote: &self.remote,
            open_url,
        }
    }

    async fn sign_in(
        &self,
        behaviour: BrowserBehaviour,
        request: OAuthLoginRequest,
    ) -> Result<AccountSummary, CoreError> {
        let browser = FakeBrowser::new(&self.oauth, behaviour);
        let open_url = move |url: &str| browser.open(url);
        authorize_oauth(self.login(&open_url), request).await
    }

    fn create_account(&self, provider_id: &str, password: Option<&str>) -> AccountId {
        let mut session = self.session.lock().unwrap();
        let access = session.archive().unwrap();
        let catalog = access.catalog().unwrap();
        let account = NewAccount {
            provider_id,
            display_name: DISPLAY_NAME,
            kind: provider_id,
            host: "127.0.0.1",
            port: self.imap.address().port(),
            use_tls: true,
            username: USERNAME,
        };
        match password {
            Some(password) => catalog.create_account(&account, password).unwrap(),
            None => catalog
                .create_oauth_account(&account, &stale_tokens())
                .unwrap(),
        }
    }

    fn count(&self, table: &str) -> i64 {
        row_count(self.root.path(), table)
    }

    fn stored_tokens(&self, account: AccountId) -> (String, Option<String>) {
        self.connection()
            .query_row(
                "SELECT access_token, refresh_token FROM oauth_tokens WHERE account_id = ?1",
                [account.get()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    fn connection(&self) -> Connection {
        open_catalog(self.root.path())
    }

    fn assert_nothing_saved(&self) {
        assert_eq!(self.count("accounts"), 0);
        assert_eq!(self.count("oauth_tokens"), 0);
        assert_eq!(self.count("credentials"), 0);
    }
}

#[cfg(test)]
fn open_catalog(root: &Path) -> Connection {
    Connection::open_with_flags(root.join("catalog.db"), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
}

#[cfg(test)]
fn row_count(root: &Path, table: &str) -> i64 {
    open_catalog(root)
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
}

#[cfg(test)]
fn fake_providers(oauth: &FakeAuthorizationServer, imap: &FakeImapServer) -> ProviderCatalog {
    let port = imap.address().port();
    ProviderCatalog::from_toml(&format!(
        r#"[[provider]]
id = "fake"
display_name = "Fake Mail"
domains = ["fake.example"]
auth_methods = ["oauth2"]

[provider.imap]
host = "127.0.0.1"
port = {port}
security = "tls"

[provider.oauth]
client = "microsoft"
authorization_url = "{}"
token_url = "{}"
scopes = ["mail"]

[[provider]]
id = "plain"
display_name = "Plain Mail"
domains = ["plain.example"]
auth_methods = ["password"]

[provider.imap]
host = "127.0.0.1"
port = {port}
security = "tls"
"#,
        oauth.authorization_url(),
        oauth.token_url()
    ))
    .unwrap()
}

#[cfg(test)]
fn stale_tokens() -> OAuthTokenRecord {
    OAuthTokenRecord::new(
        SecretString::from("stale-access-token"),
        Some(SecretString::from("stale-refresh-token")),
        Some(0),
        "mail".to_owned(),
    )
}

fn new_request(provider_id: &str) -> OAuthLoginRequest {
    OAuthLoginRequest::New {
        provider_id: provider_id.to_owned(),
        display_name: DISPLAY_NAME.to_owned(),
        username: USERNAME.to_owned(),
    }
}

fn assert_send<T: Send>(_: &T) {}

#[tokio::test(flavor = "multi_thread")]
async fn consent_creates_oauth_account() {
    let fixture = Fixture::consenting().await;

    let account = fixture
        .sign_in(BrowserBehaviour::Consent, new_request("fake"))
        .await
        .unwrap();

    assert_eq!(account.provider_id, "fake");
    assert_eq!(account.username, USERNAME);
    assert_eq!(account.display_name, DISPLAY_NAME);
    assert_eq!(fixture.count("accounts"), 1);
    assert_eq!(fixture.count("credentials"), 0);
    assert_eq!(
        fixture.stored_tokens(account.id),
        (
            GRANTED_ACCESS_TOKEN.to_owned(),
            Some(GRANTED_REFRESH_TOKEN.to_owned())
        )
    );
    assert!(read_only_violations(&fixture.imap.commands()).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn deny_is_access_denied() {
    let fixture = Fixture::consenting().await;

    let result = fixture
        .sign_in(BrowserBehaviour::Deny, new_request("fake"))
        .await;

    assert!(matches!(
        result,
        Err(CoreError::OAuth(OAuthError::AccessDenied))
    ));
    fixture.assert_nothing_saved();
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_refresh_token_saves_nothing() {
    let script = TokenScript::default().without_refresh_token();
    let fixture = Fixture::start(script, GRANTED_ACCESS_TOKEN).await;

    let result = fixture
        .sign_in(BrowserBehaviour::Consent, new_request("fake"))
        .await;

    assert!(matches!(result, Err(CoreError::OAuthRefreshTokenMissing)));
    fixture.assert_nothing_saved();
    assert!(fixture.imap.commands().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn identity_rejected_saves_nothing() {
    let fixture = Fixture::start(TokenScript::default(), "token-of-another-identity").await;

    let result = fixture
        .sign_in(BrowserBehaviour::Consent, new_request("fake"))
        .await;

    assert!(matches!(result, Err(CoreError::OAuthIdentityRejected)));
    fixture.assert_nothing_saved();
}

#[tokio::test(flavor = "multi_thread")]
async fn existing_account_tokens_replaced() {
    let fixture = Fixture::consenting().await;
    let existing = fixture.create_account("fake", None);

    let account = fixture
        .sign_in(
            BrowserBehaviour::Consent,
            OAuthLoginRequest::Existing { account: existing },
        )
        .await
        .unwrap();

    assert_eq!(account.id, existing);
    assert_eq!(fixture.count("accounts"), 1);
    assert_eq!(
        fixture.stored_tokens(existing),
        (
            GRANTED_ACCESS_TOKEN.to_owned(),
            Some(GRANTED_REFRESH_TOKEN.to_owned())
        )
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn existing_password_account_rejected() {
    let fixture = Fixture::consenting().await;
    let existing = fixture.create_account("fake", Some(PASSWORD));

    let result = fixture
        .sign_in(
            BrowserBehaviour::Consent,
            OAuthLoginRequest::Existing { account: existing },
        )
        .await;

    assert!(matches!(
        result,
        Err(CoreError::InvalidInput(InputField::AuthMethod))
    ));
    assert_eq!(fixture.count("oauth_tokens"), 0);
    assert!(fixture.oauth.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn password_only_provider_rejected() {
    let fixture = Fixture::consenting().await;

    let result = fixture
        .sign_in(BrowserBehaviour::Consent, new_request("plain"))
        .await;

    assert!(matches!(
        result,
        Err(CoreError::InvalidInput(InputField::AuthMethod))
    ));
    fixture.assert_nothing_saved();
}

#[tokio::test(flavor = "multi_thread")]
async fn locked_before_save_is_vault_locked() {
    let fixture = Fixture::consenting().await;
    let browser = FakeBrowser::new(&fixture.oauth, BrowserBehaviour::Consent);
    let session = Arc::clone(&fixture.session);
    let open_url = move |url: &str| {
        lock_shared_session(&session).map_err(|_| io::Error::other("lock failed"))?;
        browser.open(url)
    };

    let result = authorize_oauth(fixture.login(&open_url), new_request("fake")).await;

    assert!(matches!(result, Err(CoreError::VaultLocked)));
    fixture.assert_nothing_saved();
}

#[cfg(test)]
fn switch_to_second_archive(session: &SharedSession<FakeClock>, second_root: &Path) {
    let (prepared, _code) = create_archive(second_root, Protection::Plaintext);
    let mut session = session.lock().unwrap();
    session.lock().unwrap();
    let ticket = session.begin_open().unwrap();
    session.install(ticket, prepared).unwrap();
}

#[cfg(test)]
fn assert_archive_is_empty(root: &Path) {
    for table in ["accounts", "oauth_tokens", "credentials"] {
        assert_eq!(row_count(root, table), 0, "{table}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn new_account_is_not_created_in_an_archive_opened_during_sign_in() {
    let fixture = Fixture::consenting().await;
    let second_root = TempDir::new().unwrap();
    let browser = FakeBrowser::new(&fixture.oauth, BrowserBehaviour::Consent);
    let session = Arc::clone(&fixture.session);
    let second_path = second_root.path().to_path_buf();
    let open_url = move |url: &str| {
        switch_to_second_archive(&session, &second_path);
        browser.open(url)
    };

    let result = authorize_oauth(fixture.login(&open_url), new_request("fake")).await;

    assert!(matches!(result, Err(CoreError::VaultLocked)));
    assert_archive_is_empty(second_root.path());
}

#[tokio::test(flavor = "multi_thread")]
async fn tokens_are_not_replaced_in_an_archive_opened_during_sign_in() {
    let fixture = Fixture::consenting().await;
    let account = fixture.create_account("fake", None);
    let second_root = TempDir::new().unwrap();
    let browser = FakeBrowser::new(&fixture.oauth, BrowserBehaviour::Consent);
    let session = Arc::clone(&fixture.session);
    let second_path = second_root.path().to_path_buf();
    let open_url = move |url: &str| {
        switch_to_second_archive(&session, &second_path);
        browser.open(url)
    };

    let result = authorize_oauth(
        fixture.login(&open_url),
        OAuthLoginRequest::Existing { account },
    )
    .await;

    assert!(matches!(result, Err(CoreError::VaultLocked)));
    assert_archive_is_empty(second_root.path());
    assert_eq!(fixture.stored_tokens(account).0, "stale-access-token");
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_in_futures_are_send() {
    let fixture = Fixture::consenting().await;
    let open_url = |_: &str| Ok(());
    let sign_in = authorize_oauth(fixture.login(&open_url), new_request("fake"));
    assert_send(&sign_in);
    drop(sign_in);

    let provider = fixture.providers.by_id("fake").unwrap();
    let client = fixture.remote.clients.client_for(provider).unwrap();
    let redirect = LoopbackRedirect::bind().await.unwrap();
    let token_client = fixture.remote.tokens.token_client();
    let authorization = authorize(&client, token_client, redirect, |_| Ok(()));
    assert_send(&authorization);
    drop(authorization);

    let vault = SessionTokenVault::for_open_archive(Arc::clone(&fixture.session)).unwrap();
    let refresh = fixture
        .remote
        .tokens
        .access_token(&vault, AccountId::new(1), &client);
    assert_send(&refresh);
}
