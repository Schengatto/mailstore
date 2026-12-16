use mailstore_imap::TlsTrust;
use mailstore_providers::{ClientRegistry, TokenClient};
use mailstore_store::SystemWallClock;

use crate::access_tokens::AccessTokens;
use crate::error::CoreError;
use crate::imap_failure::ImapFailure;

pub struct RemoteServices {
    pub clients: ClientRegistry,
    pub tokens: AccessTokens<SystemWallClock>,
    pub imap_trust: TlsTrust,
}

impl RemoteServices {
    pub fn production() -> Result<Self, CoreError> {
        let imap_trust =
            TlsTrust::web_pki().map_err(|error| CoreError::Imap(ImapFailure::from(&error)))?;
        Ok(Self {
            clients: ClientRegistry::from_build_environment(),
            tokens: AccessTokens::new(SystemWallClock, TokenClient::web_pki()?),
            imap_trust,
        })
    }
}
