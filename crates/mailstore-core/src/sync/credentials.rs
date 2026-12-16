use std::sync::Arc;

use mailstore_imap::Credentials;
use mailstore_store::AccountId;
use secrecy::SecretString;

use super::job::SyncContext;
use super::prepare::SyncAccount;
use crate::access_tokens::SessionTokenVault;
use crate::clock::Clock;
use crate::error::CoreError;
use crate::watchdog::SharedSession;

pub(super) async fn resolve_credentials<C: Clock>(
    account: &SyncAccount,
    account_id: AccountId,
    session: &SharedSession<C>,
    context: SyncContext<'_>,
) -> Result<Credentials, CoreError> {
    let username = account.username.clone();
    if let Some(password) = &account.password {
        return Ok(Credentials::Password {
            username,
            password: password.clone(),
        });
    }
    let access_token = oauth_access_token(account, account_id, session, context).await?;
    Ok(Credentials::OAuth2Bearer {
        username,
        access_token,
    })
}

async fn oauth_access_token<C: Clock>(
    account: &SyncAccount,
    account_id: AccountId,
    session: &SharedSession<C>,
    context: SyncContext<'_>,
) -> Result<SecretString, CoreError> {
    let provider = context
        .providers
        .by_id(&account.provider_id)
        .ok_or(CoreError::UnknownProvider)?;
    let client = context.remote.clients.client_for(provider)?;
    let vault = SessionTokenVault::new(Arc::clone(session));
    context
        .remote
        .tokens
        .access_token(&vault, account_id, &client)
        .await
}
