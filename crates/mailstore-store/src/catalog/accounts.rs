use rusqlite::{OptionalExtension, params};
use secrecy::SecretString;

use self::record::{ACCOUNT_COLUMNS, account_from_row};
use super::Catalog;
use super::migrations::catalog_error;
use super::writes::{AccountId, NewAccount};
use crate::error::StoreError;

mod record;

#[cfg(test)]
mod credential_update_tests;
#[cfg(test)]
mod tests;

pub use record::{AccountChanges, AccountRecord};

impl Catalog<'_> {
    pub fn create_account(
        &self,
        account: &NewAccount<'_>,
        password: &str,
    ) -> Result<AccountId, StoreError> {
        let transaction = self
            .connection()
            .unchecked_transaction()
            .map_err(catalog_error)?;
        let id = self.add_account(account)?;
        transaction
            .execute(
                "INSERT INTO credentials (account_id, password) VALUES (?1, ?2)",
                params![id.get(), password],
            )
            .map_err(catalog_error)?;
        transaction.commit().map_err(catalog_error)?;
        Ok(id)
    }

    pub fn credential(&self, id: AccountId) -> Result<Option<SecretString>, StoreError> {
        self.connection()
            .query_row(
                "SELECT password FROM credentials WHERE account_id = ?1",
                [id.get()],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map(|password| password.map(SecretString::from))
            .map_err(catalog_error)
    }

    pub fn account(&self, id: AccountId) -> Result<Option<AccountRecord>, StoreError> {
        self.connection()
            .query_row(
                &format!("SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE id = ?1"),
                [id.get()],
                account_from_row,
            )
            .optional()
            .map_err(catalog_error)
    }

    pub fn accounts(&self) -> Result<Vec<AccountRecord>, StoreError> {
        let mut statement = self
            .connection()
            .prepare(&format!(
                "SELECT {ACCOUNT_COLUMNS} FROM accounts ORDER BY id"
            ))
            .map_err(catalog_error)?;
        let rows = statement
            .query_map([], account_from_row)
            .map_err(catalog_error)?;
        rows.collect::<Result<_, _>>().map_err(catalog_error)
    }

    pub fn update_account(
        &self,
        id: AccountId,
        changes: &AccountChanges<'_>,
    ) -> Result<bool, StoreError> {
        let updated = self
            .connection()
            .execute(
                "UPDATE accounts \
                 SET display_name = ?2, host = ?3, port = ?4, use_tls = ?5, username = ?6 \
                 WHERE id = ?1",
                params![
                    id.get(),
                    changes.display_name,
                    changes.host,
                    changes.port,
                    changes.use_tls,
                    changes.username,
                ],
            )
            .map_err(catalog_error)?;
        Ok(updated > 0)
    }

    pub fn update_account_with_credential(
        &self,
        id: AccountId,
        changes: &AccountChanges<'_>,
        password: Option<&str>,
    ) -> Result<bool, StoreError> {
        let transaction = self
            .connection()
            .unchecked_transaction()
            .map_err(catalog_error)?;
        let updated = self.update_account(id, changes)?;
        if let (true, Some(password)) = (updated, password) {
            self.set_credential(id, password)?;
        }
        transaction.commit().map_err(catalog_error)?;
        Ok(updated)
    }

    pub fn set_credential(&self, id: AccountId, password: &str) -> Result<(), StoreError> {
        self.connection()
            .execute(
                "INSERT INTO credentials (account_id, password) VALUES (?1, ?2) \
                 ON CONFLICT(account_id) DO UPDATE SET password = excluded.password",
                params![id.get(), password],
            )
            .map(drop)
            .map_err(catalog_error)
    }

    pub fn delete_account(&self, id: AccountId) -> Result<bool, StoreError> {
        let deleted = self
            .connection()
            .execute("DELETE FROM accounts WHERE id = ?1", [id.get()])
            .map_err(catalog_error)?;
        Ok(deleted > 0)
    }
}
