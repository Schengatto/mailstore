use mailstore_providers::{AuthMethod, Provider, ProviderCatalog};
use mailstore_store::AccountRecord;
use secrecy::SecretString;

use super::draft::{AccountChangesDraft, Endpoint, NewAccountDraft};
use crate::error::CoreError;
use crate::input::{InputField, require_secret, require_text};

const MAX_PROVIDER_ID_BYTES: usize = 64;
const MAX_DISPLAY_NAME_BYTES: usize = 200;
const MAX_USERNAME_BYTES: usize = 320;
const MAX_PASSWORD_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Tls,
    StartTls,
}

impl Security {
    pub(super) fn from_implicit_tls(implicit_tls: bool) -> Self {
        if implicit_tls {
            Self::Tls
        } else {
            Self::StartTls
        }
    }

    pub(super) fn is_implicit_tls(self) -> bool {
        self == Self::Tls
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ServerInput<'a> {
    pub host: &'a str,
    pub port: u16,
    pub security: Security,
}

#[derive(Debug)]
pub struct AccountInput<'a> {
    pub provider_id: &'a str,
    pub display_name: &'a str,
    pub username: &'a str,
    pub password: &'a SecretString,
    pub server: Option<ServerInput<'a>>,
}

#[derive(Debug)]
pub struct AccountUpdate<'a> {
    pub display_name: &'a str,
    pub username: &'a str,
    pub password: Option<&'a SecretString>,
    pub server: Option<ServerInput<'a>>,
}

pub(crate) fn find_provider<'a>(
    providers: &'a ProviderCatalog,
    provider_id: &str,
) -> Result<&'a Provider, CoreError> {
    let provider_id = require_text(InputField::ProviderId, provider_id, MAX_PROVIDER_ID_BYTES)?;
    providers
        .by_id(provider_id)
        .ok_or(CoreError::UnknownProvider)
}

pub(crate) fn require_names<'a>(
    display_name: &'a str,
    username: &'a str,
) -> Result<(&'a str, &'a str), CoreError> {
    let display_name = require_text(
        InputField::DisplayName,
        display_name,
        MAX_DISPLAY_NAME_BYTES,
    )?;
    let username = require_text(InputField::Username, username, MAX_USERNAME_BYTES)?;
    Ok((display_name, username))
}

fn require_password_login(provider: &Provider) -> Result<(), CoreError> {
    let accepts_password = provider
        .auth_methods
        .iter()
        .any(|method| matches!(method, AuthMethod::Password | AuthMethod::AppPassword));
    if accepts_password {
        Ok(())
    } else {
        Err(CoreError::InvalidInput(InputField::AuthMethod))
    }
}

impl AccountInput<'_> {
    pub(super) fn validate(
        &self,
        providers: &ProviderCatalog,
    ) -> Result<NewAccountDraft, CoreError> {
        let provider = find_provider(providers, self.provider_id)?;
        require_password_login(provider)?;
        let endpoint = match (&provider.imap, self.server) {
            (Some(imap), None) => Endpoint::of_provider(imap),
            (None, Some(server)) => Endpoint::of_server(server)?,
            _ => return Err(CoreError::InvalidInput(InputField::Server)),
        };
        require_secret(InputField::Password, self.password, MAX_PASSWORD_BYTES)?;
        let (display_name, username) = require_names(self.display_name, self.username)?;
        Ok(NewAccountDraft {
            provider_id: provider.id.clone(),
            display_name: display_name.to_owned(),
            username: username.to_owned(),
            endpoint,
        })
    }
}

impl AccountUpdate<'_> {
    pub(super) fn validate(
        &self,
        current: &AccountRecord,
        server_is_editable: bool,
    ) -> Result<AccountChangesDraft, CoreError> {
        let (display_name, username) = require_names(self.display_name, self.username)?;
        if let Some(password) = self.password {
            require_secret(InputField::Password, password, MAX_PASSWORD_BYTES)?;
        }
        let endpoint = match self.server {
            None => Endpoint::of_record(current),
            Some(server) if server_is_editable => Endpoint::of_server(server)?,
            Some(_) => return Err(CoreError::InvalidInput(InputField::Server)),
        };
        if self.password.is_none() && endpoint != Endpoint::of_record(current) {
            return Err(CoreError::InvalidInput(InputField::Password));
        }
        Ok(AccountChangesDraft {
            display_name: display_name.to_owned(),
            username: username.to_owned(),
            endpoint,
        })
    }
}
