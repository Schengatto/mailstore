use rusqlite::{OptionalExtension, params};
use secrecy::{ExposeSecret, SecretString};

use super::Catalog;
use super::migrations::catalog_error;
use super::writes::{AccountId, NewAccount};
use crate::error::StoreError;

#[cfg(test)]
mod tests;

#[derive(Debug)]
#[non_exhaustive]
pub struct OAuthTokenRecord {
    pub access_token: SecretString,
    pub refresh_token: Option<SecretString>,
    pub expires_at: Option<i64>,
    pub scope: String,
}

impl OAuthTokenRecord {
    pub fn new(
        access_token: SecretString,
        refresh_token: Option<SecretString>,
        expires_at: Option<i64>,
        scope: String,
    ) -> Self {
        Self {
            access_token,
            refresh_token,
            expires_at,
            scope,
        }
    }
}

impl Catalog<'_> {
    pub fn create_oauth_account(
        &self,
        account: &NewAccount<'_>,
        tokens: &OAuthTokenRecord,
    ) -> Result<AccountId, StoreError> {
        let transaction = self
            .connection()
            .unchecked_transaction()
            .map_err(catalog_error)?;
        let id = self.add_account(account)?;
        self.save_oauth_tokens(id, tokens)?;
        transaction.commit().map_err(catalog_error)?;
        Ok(id)
    }

    pub fn save_oauth_tokens(
        &self,
        account: AccountId,
        tokens: &OAuthTokenRecord,
    ) -> Result<(), StoreError> {
        self.connection()
            .execute(
                "INSERT INTO oauth_tokens (account_id, access_token, refresh_token, expires_at, scope) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(account_id) DO UPDATE SET \
                 access_token = excluded.access_token, \
                 refresh_token = excluded.refresh_token, \
                 expires_at = excluded.expires_at, \
                 scope = excluded.scope",
                params![
                    account.get(),
                    tokens.access_token.expose_secret(),
                    tokens
                        .refresh_token
                        .as_ref()
                        .map(|token| token.expose_secret()),
                    tokens.expires_at,
                    tokens.scope,
                ],
            )
            .map(drop)
            .map_err(catalog_error)
    }

    pub fn oauth_tokens(&self, account: AccountId) -> Result<Option<OAuthTokenRecord>, StoreError> {
        self.connection()
            .query_row(
                "SELECT access_token, refresh_token, expires_at, scope \
                 FROM oauth_tokens WHERE account_id = ?1",
                [account.get()],
                |row| {
                    Ok(OAuthTokenRecord::new(
                        SecretString::from(row.get::<_, String>(0)?),
                        row.get::<_, Option<String>>(1)?.map(SecretString::from),
                        row.get(2)?,
                        row.get(3)?,
                    ))
                },
            )
            .optional()
            .map_err(catalog_error)
    }

    pub fn delete_oauth_tokens(&self, account: AccountId) -> Result<bool, StoreError> {
        self.connection()
            .execute(
                "DELETE FROM oauth_tokens WHERE account_id = ?1",
                [account.get()],
            )
            .map(|deleted| deleted > 0)
            .map_err(catalog_error)
    }
}
