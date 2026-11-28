mod folders;
mod messages;
mod reply;

use async_imap::Session;

pub use folders::{Folder, FolderState, FolderStatus};
pub use messages::{FetchedMessage, UidRange};
pub use reply::MAX_REPLY_BYTES;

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

    fn drain_unsolicited(&mut self) {
        while self.inner.unsolicited_responses.try_recv().is_ok() {}
    }
}
