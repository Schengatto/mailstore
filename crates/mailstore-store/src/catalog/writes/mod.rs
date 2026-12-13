use rusqlite::params;

use super::Catalog;
use super::migrations::catalog_error;
use crate::error::StoreError;

mod batch;
mod types;

#[cfg(test)]
pub(in crate::catalog) mod tests;

pub use batch::CatalogBatch;
pub use types::{
    AccountId, FolderId, FolderMark, FolderRecord, MessageMetadata, MessageRowId, NewAccount,
    NewMessage, NewPlacement, PlacementOutcome, RecordedMessage,
};

impl Catalog<'_> {
    pub fn begin_batch(&self) -> Result<CatalogBatch<'_>, StoreError> {
        CatalogBatch::begin(self.connection())
    }

    pub fn add_account(&self, account: &NewAccount<'_>) -> Result<AccountId, StoreError> {
        self.connection()
            .query_row(
                "INSERT INTO accounts (provider_id, display_name, kind, host, port, use_tls, username) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id",
                params![
                    account.provider_id,
                    account.display_name,
                    account.kind,
                    account.host,
                    account.port,
                    account.use_tls,
                    account.username,
                ],
                |row| row.get(0).map(AccountId),
            )
            .map_err(catalog_error)
    }

    pub fn folder_record(
        &self,
        account: AccountId,
        path: &str,
        delimiter: &str,
    ) -> Result<FolderRecord, StoreError> {
        self.connection()
            .query_row(
                "INSERT INTO folders (account_id, path, delimiter) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(account_id, path) DO UPDATE SET delimiter = excluded.delimiter \
                 RETURNING id, uid_validity, uid_next",
                params![account.get(), path, delimiter],
                |row| {
                    Ok(FolderRecord {
                        id: FolderId(row.get(0)?),
                        mark: FolderMark {
                            uid_validity: row.get(1)?,
                            uid_next: row.get(2)?,
                        },
                    })
                },
            )
            .map_err(catalog_error)
    }

    pub fn mark_account_synced(&self, account: AccountId, at: i64) -> Result<(), StoreError> {
        self.connection()
            .execute(
                "UPDATE accounts SET last_sync_at = ?2 WHERE id = ?1",
                params![account.get(), at],
            )
            .map(drop)
            .map_err(catalog_error)
    }
}
