use rusqlite::Row;

use crate::catalog::AccountId;

pub(super) const ACCOUNT_COLUMNS: &str =
    "id, provider_id, display_name, kind, host, port, use_tls, username, last_sync_at";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountRecord {
    pub id: AccountId,
    pub provider_id: String,
    pub display_name: String,
    pub kind: String,
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub username: String,
    pub last_sync_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountChanges<'a> {
    pub display_name: &'a str,
    pub host: &'a str,
    pub port: u16,
    pub use_tls: bool,
    pub username: &'a str,
}

pub(super) fn account_from_row(row: &Row<'_>) -> rusqlite::Result<AccountRecord> {
    Ok(AccountRecord {
        id: AccountId::new(row.get(0)?),
        provider_id: row.get(1)?,
        display_name: row.get(2)?,
        kind: row.get(3)?,
        host: row.get(4)?,
        port: row.get(5)?,
        use_tls: row.get(6)?,
        username: row.get(7)?,
        last_sync_at: row.get(8)?,
    })
}
