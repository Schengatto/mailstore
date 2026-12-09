use mailstore_providers::{ImapServer, TlsMode, is_valid_host_name};
use mailstore_store::{AccountChanges, AccountRecord, NewAccount};

use super::input::ServerInput;
use crate::error::CoreError;
use crate::input::InputField;

#[derive(PartialEq, Eq)]
pub(super) struct Endpoint {
    host: String,
    port: u16,
    implicit_tls: bool,
}

impl Endpoint {
    pub(super) fn of_provider(imap: &ImapServer) -> Self {
        Self {
            host: imap.host.clone(),
            port: imap.port.get(),
            implicit_tls: imap.security == TlsMode::Tls,
        }
    }

    pub(super) fn of_server(server: ServerInput<'_>) -> Result<Self, CoreError> {
        if !is_valid_host_name(server.host) {
            return Err(CoreError::InvalidInput(InputField::Host));
        }
        if server.port == 0 {
            return Err(CoreError::InvalidInput(InputField::Port));
        }
        Ok(Self {
            host: server.host.to_owned(),
            port: server.port,
            implicit_tls: server.security.is_implicit_tls(),
        })
    }

    pub(super) fn of_record(record: &AccountRecord) -> Self {
        Self {
            host: record.host.clone(),
            port: record.port,
            implicit_tls: record.use_tls,
        }
    }
}

pub(super) struct NewAccountDraft {
    pub(super) provider_id: String,
    pub(super) display_name: String,
    pub(super) username: String,
    pub(super) endpoint: Endpoint,
}

impl NewAccountDraft {
    pub(super) fn as_new_account(&self) -> NewAccount<'_> {
        NewAccount {
            provider_id: &self.provider_id,
            display_name: &self.display_name,
            kind: &self.provider_id,
            host: &self.endpoint.host,
            port: self.endpoint.port,
            use_tls: self.endpoint.implicit_tls,
            username: &self.username,
        }
    }
}

pub(super) struct AccountChangesDraft {
    pub(super) display_name: String,
    pub(super) username: String,
    pub(super) endpoint: Endpoint,
}

impl AccountChangesDraft {
    pub(super) fn as_changes(&self) -> AccountChanges<'_> {
        AccountChanges {
            display_name: &self.display_name,
            host: &self.endpoint.host,
            port: self.endpoint.port,
            use_tls: self.endpoint.implicit_tls,
            username: &self.username,
        }
    }
}
