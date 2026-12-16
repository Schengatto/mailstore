use mailstore_store::AccountId;

use super::OpenArchive;
use crate::error::CoreError;
use crate::sync::{LeaseId, LeaseSource, SyncLease};
use crate::unlocked_vault::UnlockedVault;

impl OpenArchive {
    pub(crate) fn begin_sync(
        &mut self,
        id: LeaseId,
        account: AccountId,
        vault: &UnlockedVault,
    ) -> Result<SyncLease, CoreError> {
        let source = LeaseSource {
            vault: vault.clone(),
            root: self.root.clone(),
            lock: self.lock.clone(),
        };
        self.syncs.register(id, account, source)
    }

    pub(crate) fn end_sync(&mut self, id: LeaseId) {
        self.syncs.end(id);
    }

    pub(crate) fn cancel_sync(&self, account: AccountId) {
        self.syncs.cancel(account);
    }
}
