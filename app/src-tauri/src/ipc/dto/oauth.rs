use mailstore_core::OAuthLoginRequest;
use serde::Deserialize;
use specta::Type;

use super::AccountKey;

#[derive(Deserialize, Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OAuthAuthorizeInput {
    New {
        provider_id: String,
        display_name: String,
        username: String,
    },
    Existing {
        account_id: AccountKey,
    },
}

impl From<OAuthAuthorizeInput> for OAuthLoginRequest {
    fn from(input: OAuthAuthorizeInput) -> Self {
        match input {
            OAuthAuthorizeInput::New {
                provider_id,
                display_name,
                username,
            } => Self::New {
                provider_id,
                display_name,
                username,
            },
            OAuthAuthorizeInput::Existing { account_id } => Self::Existing {
                account: account_id.account_id(),
            },
        }
    }
}
