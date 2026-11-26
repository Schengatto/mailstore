use async_imap::Session;

use crate::credentials::{Credentials, sign_in};
use crate::error::ImapError;
use crate::settings::ConnectionSettings;
use crate::transport::{ImapStream, establish};

pub struct ReadOnlySession {
    inner: Session<ImapStream>,
}

impl ReadOnlySession {
    pub async fn open(
        settings: &ConnectionSettings,
        credentials: &Credentials,
    ) -> Result<Self, ImapError> {
        let client = establish(settings).await?;
        let inner = sign_in(client, credentials).await?;
        Ok(Self { inner })
    }

    pub async fn logout(mut self) -> Result<(), ImapError> {
        self.inner.logout().await?;
        Ok(())
    }
}
