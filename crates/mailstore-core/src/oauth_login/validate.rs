use std::num::NonZeroU16;

use mailstore_imap::{ServerEndpoint, TlsMode};
use mailstore_providers::{AuthMethod, ImapServer, Provider, ProviderCatalog};
use mailstore_store::{AccountId, NewAccount};

use super::OAuthLoginRequest;
use crate::accounts::{find_provider, find_record, require_names};
use crate::clock::Clock;
use crate::error::CoreError;
use crate::input::InputField;
use crate::open_archive::ArchiveAccess;
use crate::watchdog::{SharedSession, lock_recovering_poison};

pub(super) struct SignInPlan {
    pub(super) provider: Provider,
    pub(super) username: String,
    pub(super) endpoint: ServerEndpoint,
    pub(super) target: SaveTarget,
}

pub(super) enum SaveTarget {
    New(NewOAuthAccount),
    Existing(AccountId),
}

pub(super) struct NewOAuthAccount {
    provider_id: String,
    display_name: String,
    username: String,
    host: String,
    port: u16,
    use_tls: bool,
}

impl NewOAuthAccount {
    pub(super) fn as_new_account(&self) -> NewAccount<'_> {
        NewAccount {
            provider_id: &self.provider_id,
            display_name: &self.display_name,
            kind: &self.provider_id,
            host: &self.host,
            port: self.port,
            use_tls: self.use_tls,
            username: &self.username,
        }
    }
}

pub(super) fn plan_sign_in<C: Clock>(
    session: &SharedSession<C>,
    providers: &ProviderCatalog,
    request: &OAuthLoginRequest,
) -> Result<SignInPlan, CoreError> {
    let mut session = lock_recovering_poison(session);
    let access = session.archive()?;
    match request {
        OAuthLoginRequest::New {
            provider_id,
            display_name,
            username,
        } => {
            let provider = find_provider(providers, provider_id)?;
            plan_new(provider, display_name, username)
        }
        OAuthLoginRequest::Existing { account } => plan_existing(&access, providers, *account),
    }
}

fn plan_new(
    provider: &Provider,
    display_name: &str,
    username: &str,
) -> Result<SignInPlan, CoreError> {
    require_oauth_login(provider)?;
    let imap = provider
        .imap
        .as_ref()
        .ok_or(CoreError::InvalidInput(InputField::Server))?;
    let (display_name, username) = require_names(display_name, username)?;
    let account = new_account(provider, imap, display_name, username);
    Ok(SignInPlan {
        provider: provider.clone(),
        username: account.username.clone(),
        endpoint: server_endpoint(&account.host, account.port, account.use_tls)?,
        target: SaveTarget::New(account),
    })
}

fn new_account(
    provider: &Provider,
    imap: &ImapServer,
    display_name: &str,
    username: &str,
) -> NewOAuthAccount {
    NewOAuthAccount {
        provider_id: provider.id.clone(),
        display_name: display_name.to_owned(),
        username: username.to_owned(),
        host: imap.host.clone(),
        port: imap.port.get(),
        use_tls: imap.security == mailstore_providers::TlsMode::Tls,
    }
}

fn plan_existing(
    access: &ArchiveAccess<'_>,
    providers: &ProviderCatalog,
    account: AccountId,
) -> Result<SignInPlan, CoreError> {
    let catalog = access.catalog()?;
    let record = find_record(&catalog, account)?;
    if catalog.credential(account)?.is_some() {
        return Err(CoreError::InvalidInput(InputField::AuthMethod));
    }
    let provider = providers
        .by_id(&record.provider_id)
        .ok_or(CoreError::UnknownProvider)?;
    require_oauth_login(provider)?;
    Ok(SignInPlan {
        provider: provider.clone(),
        endpoint: server_endpoint(&record.host, record.port, record.use_tls)?,
        username: record.username,
        target: SaveTarget::Existing(account),
    })
}

fn require_oauth_login(provider: &Provider) -> Result<(), CoreError> {
    let offers_oauth =
        provider.auth_methods.contains(&AuthMethod::OAuth2) && provider.oauth.is_some();
    if offers_oauth {
        Ok(())
    } else {
        Err(CoreError::InvalidInput(InputField::AuthMethod))
    }
}

fn server_endpoint(host: &str, port: u16, implicit_tls: bool) -> Result<ServerEndpoint, CoreError> {
    let port = NonZeroU16::new(port).ok_or(CoreError::InvalidInput(InputField::Port))?;
    let tls_mode = if implicit_tls {
        TlsMode::Tls
    } else {
        TlsMode::StartTls
    };
    Ok(ServerEndpoint {
        host: host.to_owned(),
        port,
        tls_mode,
    })
}
