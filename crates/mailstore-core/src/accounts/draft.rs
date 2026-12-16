use std::num::NonZeroU16;

use mailstore_imap::{ServerEndpoint, TlsMode as ImapTlsMode};
use mailstore_providers::{ImapServer, Provider, TlsMode, is_valid_host_name};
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

pub(crate) fn server_endpoint(
    host: &str,
    port: u16,
    implicit_tls: bool,
) -> Result<ServerEndpoint, CoreError> {
    let port = NonZeroU16::new(port).ok_or(CoreError::InvalidInput(InputField::Port))?;
    let tls_mode = if implicit_tls {
        ImapTlsMode::Tls
    } else {
        ImapTlsMode::StartTls
    };
    Ok(ServerEndpoint {
        host: host.to_owned(),
        port,
        tls_mode,
    })
}

pub(crate) struct NewAccountDraft {
    provider_id: String,
    display_name: String,
    pub(crate) username: String,
    endpoint: Endpoint,
}

impl NewAccountDraft {
    pub(super) fn new(
        provider: &Provider,
        endpoint: Endpoint,
        display_name: &str,
        username: &str,
    ) -> Self {
        Self {
            provider_id: provider.id.clone(),
            display_name: display_name.to_owned(),
            username: username.to_owned(),
            endpoint,
        }
    }

    pub(crate) fn of_provider(
        provider: &Provider,
        imap: &ImapServer,
        display_name: &str,
        username: &str,
    ) -> Self {
        Self::new(
            provider,
            Endpoint::of_provider(imap),
            display_name,
            username,
        )
    }

    pub(crate) fn server_endpoint(&self) -> Result<ServerEndpoint, CoreError> {
        server_endpoint(
            &self.endpoint.host,
            self.endpoint.port,
            self.endpoint.implicit_tls,
        )
    }

    pub(crate) fn as_new_account(&self) -> NewAccount<'_> {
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
