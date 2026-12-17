use mailstore_core::AccountId;
use mailstore_core::accounts::{AccountSummary, Security, ServerInput as CoreServerInput};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use super::Nullable;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionSecurity {
    Tls,
    StartTls,
}

impl From<Security> for ConnectionSecurity {
    fn from(security: Security) -> Self {
        match security {
            Security::Tls => Self::Tls,
            Security::StartTls => Self::StartTls,
        }
    }
}

impl From<ConnectionSecurity> for Security {
    fn from(security: ConnectionSecurity) -> Self {
        match security {
            ConnectionSecurity::Tls => Self::Tls,
            ConnectionSecurity::StartTls => Self::StartTls,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct AccountKey(#[specta(type = Number)] i64);

impl AccountKey {
    pub fn account_id(&self) -> AccountId {
        AccountId::new(self.0)
    }
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerInput {
    pub host: String,
    pub port: u16,
    pub security: ConnectionSecurity,
}

impl ServerInput {
    pub fn as_core(&self) -> CoreServerInput<'_> {
        CoreServerInput {
            host: &self.host,
            port: self.port,
            security: self.security.into(),
        }
    }
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountCreateInput {
    pub provider_id: String,
    pub display_name: String,
    pub username: String,
    pub password: String,
    pub server: Nullable<ServerInput>,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountUpdateInput {
    pub display_name: String,
    pub username: String,
    pub password: Nullable<String>,
    pub server: Nullable<ServerInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    #[specta(type = Number)]
    pub id: i64,
    pub provider_id: String,
    pub display_name: String,
    pub host: String,
    pub port: u16,
    pub security: ConnectionSecurity,
    pub username: String,
    #[specta(type = Nullable<Number>)]
    pub last_sync_at: Nullable<i64>,
}

impl From<AccountSummary> for Account {
    fn from(summary: AccountSummary) -> Self {
        Self {
            id: summary.id.get(),
            provider_id: summary.provider_id,
            display_name: summary.display_name,
            host: summary.host,
            port: summary.port,
            security: summary.security.into(),
            username: summary.username,
            last_sync_at: summary.last_sync_at,
        }
    }
}
