use mailstore_store::{AccountId, OAuthTokenRecord};

use crate::clock::Clock;
use crate::error::CoreError;
use crate::open_archive::ArchiveAccess;
use crate::watchdog::{SharedSession, lock_recovering_poison};

pub trait TokenVault {
    fn load(&self, account: AccountId) -> Result<Option<OAuthTokenRecord>, CoreError>;
    fn save(&self, account: AccountId, tokens: &OAuthTokenRecord) -> Result<(), CoreError>;
}

pub struct SessionTokenVault<C: Clock> {
    session: SharedSession<C>,
}

impl<C: Clock> SessionTokenVault<C> {
    pub fn new(session: SharedSession<C>) -> Self {
        Self { session }
    }

    fn with_archive<T>(
        &self,
        action: impl FnOnce(&ArchiveAccess<'_>) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let mut session = lock_recovering_poison(&self.session);
        action(&session.archive()?)
    }
}

impl<C: Clock> TokenVault for SessionTokenVault<C> {
    fn load(&self, account: AccountId) -> Result<Option<OAuthTokenRecord>, CoreError> {
        self.with_archive(|access| Ok(access.catalog()?.oauth_tokens(account)?))
    }

    fn save(&self, account: AccountId, tokens: &OAuthTokenRecord) -> Result<(), CoreError> {
        self.with_archive(|access| {
            access.ensure_writable()?;
            Ok(access.catalog()?.save_oauth_tokens(account, tokens)?)
        })
    }
}
