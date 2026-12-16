use mailstore_store::AccountId;

use super::{SessionState, VaultSession};
use crate::accounts::find_record;
use crate::clock::Clock;
use crate::error::CoreError;
use crate::sync::{LeaseId, SyncLease};

impl<C: Clock> VaultSession<C> {
    pub fn begin_sync(&mut self, account: AccountId) -> Result<SyncLease, CoreError> {
        find_record(&self.archive()?.catalog()?, account)?;
        let SessionState::Unlocked {
            vault,
            archive: Some(archive),
            ..
        } = &mut self.state
        else {
            return Err(CoreError::VaultLocked);
        };
        let lease = archive.begin_sync(LeaseId(self.next_lease_id), account, vault)?;
        self.next_lease_id += 1;
        Ok(lease)
    }

    pub fn end_sync(&mut self, lease: LeaseId) {
        if let SessionState::Unlocked {
            archive: Some(archive),
            ..
        } = &mut self.state
        {
            archive.end_sync(lease);
        }
    }

    pub fn cancel_sync(&mut self, account: AccountId) -> Result<(), CoreError> {
        self.unlocked()?;
        if let SessionState::Unlocked {
            archive: Some(archive),
            ..
        } = &self.state
        {
            archive.cancel_sync(account);
        }
        Ok(())
    }
}
