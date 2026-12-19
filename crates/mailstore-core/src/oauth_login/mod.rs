mod identity;
mod validate;

use std::io;
use std::sync::Arc;

use mailstore_providers::{LoopbackRedirect, Provider, ProviderCatalog, TokenSet, authorize};
use mailstore_store::AccountId;
use mailstore_vault::ArchiveId;

use crate::access_tokens::SessionTokenVault;
use crate::accounts::{AccountSummary, NewAccountDraft, find_record};
use crate::clock::Clock;
use crate::error::CoreError;
use crate::remote::RemoteServices;
use crate::watchdog::{SharedSession, lock_recovering_poison};
use identity::verify_identity;
use validate::{SaveTarget, plan_sign_in};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthLoginRequest {
    New {
        provider_id: String,
        display_name: String,
        username: String,
    },
    Existing {
        account: AccountId,
    },
}

pub struct OAuthLogin<'a, C: Clock> {
    pub session: &'a SharedSession<C>,
    pub providers: &'a ProviderCatalog,
    pub remote: &'a RemoteServices,
    pub open_url: &'a (dyn Fn(&str) -> io::Result<()> + Sync),
}

pub async fn authorize_oauth<C: Clock>(
    login: OAuthLogin<'_, C>,
    request: OAuthLoginRequest,
) -> Result<AccountSummary, CoreError> {
    let plan = plan_sign_in(login.session, login.providers, &request)?;
    let tokens = obtain_tokens(&login, &plan.provider).await?;
    verify_identity(&plan, &tokens.access_token, &login.remote.imap_trust).await?;
    let archive_id = plan.archive_id;
    match plan.target {
        SaveTarget::New(account) => create_account(&login, &account, &tokens, &archive_id),
        SaveTarget::Existing(account) => replace_tokens(&login, account, &tokens, archive_id).await,
    }
}

async fn obtain_tokens<C: Clock>(
    login: &OAuthLogin<'_, C>,
    provider: &Provider,
) -> Result<TokenSet, CoreError> {
    let client = login.remote.clients.client_for(provider)?;
    let redirect = LoopbackRedirect::bind().await?;
    let open_url = login.open_url;
    let token_client = login.remote.tokens.token_client();
    let tokens = authorize(&client, token_client, redirect, move |url| {
        open_url(url.as_str())
    })
    .await?;
    if tokens.refresh_token.is_none() {
        return Err(CoreError::OAuthRefreshTokenMissing);
    }
    Ok(tokens)
}

fn create_account<C: Clock>(
    login: &OAuthLogin<'_, C>,
    account: &NewAccountDraft,
    tokens: &TokenSet,
    archive_id: &ArchiveId,
) -> Result<AccountSummary, CoreError> {
    let record = login.remote.tokens.authorized_record(tokens);
    let mut session = lock_recovering_poison(login.session);
    let access = session.archive()?;
    access.ensure_archive(archive_id)?;
    access.ensure_writable()?;
    let catalog = access.catalog()?;
    let id = catalog.create_oauth_account(&account.as_new_account(), &record)?;
    find_record(&catalog, id).map(AccountSummary::from)
}

async fn replace_tokens<C: Clock>(
    login: &OAuthLogin<'_, C>,
    account: AccountSummary,
    tokens: &TokenSet,
    archive_id: ArchiveId,
) -> Result<AccountSummary, CoreError> {
    let vault = SessionTokenVault::new(Arc::clone(login.session), archive_id);
    login
        .remote
        .tokens
        .save_authorized(&vault, account.id, tokens)
        .await?;
    Ok(account)
}
