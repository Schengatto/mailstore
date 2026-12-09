use mailstore_store::{AccountId, AccountRecord};

use super::input::Security;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountSummary {
    pub id: AccountId,
    pub provider_id: String,
    pub display_name: String,
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub username: String,
    pub last_sync_at: Option<i64>,
}

impl From<AccountRecord> for AccountSummary {
    fn from(record: AccountRecord) -> Self {
        Self {
            id: record.id,
            provider_id: record.provider_id,
            display_name: record.display_name,
            host: record.host,
            port: record.port,
            security: Security::from_implicit_tls(record.use_tls),
            username: record.username,
            last_sync_at: record.last_sync_at,
        }
    }
}
