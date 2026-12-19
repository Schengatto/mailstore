use std::sync::{Arc, Mutex, PoisonError};

use mailstore_imap::SyncCancel;
use mailstore_store::AccountId;

use super::lease::{LeaseId, LeaseSource, LeaseState, SyncLease};
use crate::error::CoreError;

struct LeaseHandle {
    id: LeaseId,
    account: AccountId,
    cancel: SyncCancel,
    gate: Arc<Mutex<LeaseState>>,
}

#[derive(Default)]
pub(crate) struct SyncRegistry {
    handles: Vec<LeaseHandle>,
}

impl SyncRegistry {
    pub(crate) fn is_syncing(&self, account: AccountId) -> bool {
        self.handles.iter().any(|handle| handle.account == account)
    }

    pub(crate) fn is_busy(&self) -> bool {
        !self.handles.is_empty()
    }

    pub(crate) fn register(
        &mut self,
        id: LeaseId,
        account: AccountId,
        source: LeaseSource,
    ) -> Result<SyncLease, CoreError> {
        if self.is_syncing(account) {
            return Err(CoreError::SyncAlreadyRunning);
        }
        let cancel = SyncCancel::default();
        let gate = Arc::new(Mutex::new(LeaseState::Live));
        self.handles.push(LeaseHandle {
            id,
            account,
            cancel: cancel.clone(),
            gate: Arc::clone(&gate),
        });
        Ok(SyncLease {
            id,
            account,
            source,
            cancel,
            gate,
        })
    }

    pub(crate) fn end(&mut self, id: LeaseId) {
        self.handles.retain(|handle| handle.id != id);
    }

    pub(crate) fn cancel(&self, account: AccountId) {
        for handle in self
            .handles
            .iter()
            .filter(|handle| handle.account == account)
        {
            handle.cancel.cancel();
        }
    }

    pub(crate) fn revoke_all(&self) {
        for handle in &self.handles {
            handle.cancel.cancel();
            *handle.gate.lock().unwrap_or_else(PoisonError::into_inner) = LeaseState::Revoked;
        }
    }
}
