mod freshness;
mod vault;

use mailstore_providers::{OAuthClient, OAuthError, TokenClient, TokenSet};
use mailstore_store::{AccountId, OAuthTokenRecord, WallClock};
use secrecy::SecretString;
use tokio::sync::Mutex;

use crate::error::CoreError;
use freshness::{copy_secret, is_fresh, record_from};
pub use freshness::REFRESH_MARGIN;
pub use vault::{SessionTokenVault, TokenVault};

pub struct AccessTokens<W: WallClock> {
    clock: W,
    token_client: TokenClient,
    refresh_lock: Mutex<()>,
}

impl<W: WallClock> AccessTokens<W> {
    pub fn new(clock: W, token_client: TokenClient) -> Self {
        Self {
            clock,
            token_client,
            refresh_lock: Mutex::new(()),
        }
    }

    pub async fn save_authorized(
        &self,
        vault: &impl TokenVault,
        account: AccountId,
        tokens: &TokenSet,
    ) -> Result<(), CoreError> {
        let _refreshing = self.refresh_lock.lock().await;
        vault.save(account, &record_from(tokens, self.clock.now(), None))
    }

    pub async fn access_token(
        &self,
        vault: &impl TokenVault,
        account: AccountId,
        client: &OAuthClient,
    ) -> Result<SecretString, CoreError> {
        let stored = self.stored_record(vault, account)?;
        if self.is_usable(&stored) {
            return Ok(copy_secret(&stored.access_token));
        }
        let _refreshing = self.refresh_lock.lock().await;
        let current = self.stored_record(vault, account)?;
        if self.is_usable(&current) {
            return Ok(copy_secret(&current.access_token));
        }
        self.refresh(vault, account, client, &current).await
    }

    fn stored_record(
        &self,
        vault: &impl TokenVault,
        account: AccountId,
    ) -> Result<OAuthTokenRecord, CoreError> {
        vault
            .load(account)?
            .ok_or(CoreError::ReauthorizationRequired)
    }

    fn is_usable(&self, record: &OAuthTokenRecord) -> bool {
        is_fresh(record.expires_at, self.clock.now())
    }

    async fn refresh(
        &self,
        vault: &impl TokenVault,
        account: AccountId,
        client: &OAuthClient,
        current: &OAuthTokenRecord,
    ) -> Result<SecretString, CoreError> {
        let refresh_token = current
            .refresh_token
            .as_ref()
            .ok_or(CoreError::ReauthorizationRequired)?;
        let tokens = self
            .token_client
            .refresh(client, refresh_token)
            .await
            .map_err(refresh_failure)?;
        let renewed = record_from(&tokens, self.clock.now(), Some(current));
        vault.save(account, &renewed)?;
        Ok(copy_secret(&renewed.access_token))
    }
}

fn refresh_failure(error: OAuthError) -> CoreError {
    match error {
        OAuthError::InvalidGrant => CoreError::ReauthorizationRequired,
        other => CoreError::OAuth(other),
    }
}
