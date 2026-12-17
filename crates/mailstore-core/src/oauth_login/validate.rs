use mailstore_imap::ServerEndpoint;
use mailstore_providers::{AuthMethod, Provider, ProviderCatalog};
use mailstore_store::AccountId;
use mailstore_vault::ArchiveId;

use super::OAuthLoginRequest;
use crate::accounts::{
    AccountSummary, NewAccountDraft, find_provider, find_record, require_names, server_endpoint,
};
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
    pub(super) archive_id: ArchiveId,
}

pub(super) enum SaveTarget {
    New(NewAccountDraft),
    Existing(AccountSummary),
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
            plan_new(
                provider,
                display_name,
                username,
                *access.header().archive_id(),
            )
        }
        OAuthLoginRequest::Existing { account } => plan_existing(&access, providers, *account),
    }
}

fn plan_new(
    provider: &Provider,
    display_name: &str,
    username: &str,
    archive_id: ArchiveId,
) -> Result<SignInPlan, CoreError> {
    require_oauth_login(provider)?;
    let imap = provider
        .imap
        .as_ref()
        .ok_or(CoreError::InvalidInput(InputField::Server))?;
    let (display_name, username) = require_names(display_name, username)?;
    let draft = NewAccountDraft::of_provider(provider, imap, display_name, username);
    Ok(SignInPlan {
        provider: provider.clone(),
        username: draft.username.clone(),
        endpoint: draft.server_endpoint()?,
        target: SaveTarget::New(draft),
        archive_id,
    })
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
        username: record.username.clone(),
        target: SaveTarget::Existing(AccountSummary::from(record)),
        archive_id: *access.header().archive_id(),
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
