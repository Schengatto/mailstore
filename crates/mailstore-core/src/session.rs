use std::path::PathBuf;
use std::time::Instant;

use mailstore_vault::{Credential, VaultHeader};

use crate::clock::Clock;
use crate::error::CoreError;
use crate::idle_timeout::IdleTimeout;
use crate::temp_attachments::TempAttachments;
use crate::unlocked_vault::UnlockedVault;

enum SessionState {
    Locked,
    Unlocked {
        vault: UnlockedVault,
        last_activity: Instant,
    },
}

pub struct VaultSession<C: Clock> {
    clock: C,
    idle_timeout: IdleTimeout,
    temp_attachments: TempAttachments,
    state: SessionState,
}

impl<C: Clock> VaultSession<C> {
    pub fn new(clock: C, idle_timeout: IdleTimeout, temp_attachments: TempAttachments) -> Self {
        Self {
            clock,
            idle_timeout,
            temp_attachments,
            state: SessionState::Locked,
        }
    }

    pub fn is_locked(&self) -> bool {
        matches!(self.state, SessionState::Locked)
    }

    pub fn idle_timeout(&self) -> IdleTimeout {
        self.idle_timeout
    }

    pub fn set_idle_timeout(&mut self, idle_timeout: IdleTimeout) {
        self.idle_timeout = idle_timeout;
    }

    pub fn unlock_encrypted(
        &mut self,
        header: &VaultHeader,
        credential: Credential<'_>,
    ) -> Result<(), CoreError> {
        let vault = UnlockedVault::encrypted(header, credential)?;
        self.install(vault);
        Ok(())
    }

    pub fn unlock_plaintext(&mut self, header: &VaultHeader) -> Result<(), CoreError> {
        let vault = UnlockedVault::plaintext(header)?;
        self.install(vault);
        Ok(())
    }

    fn install(&mut self, vault: UnlockedVault) {
        self.state = SessionState::Locked;
        let _ = self.temp_attachments.clear();
        self.state = SessionState::Unlocked {
            vault,
            last_activity: self.clock.now(),
        };
    }

    pub fn lock(&mut self) -> Result<(), CoreError> {
        self.state = SessionState::Locked;
        self.temp_attachments.clear()?;
        Ok(())
    }

    pub fn enforce_idle_timeout(&mut self) -> Result<bool, CoreError> {
        let SessionState::Unlocked { last_activity, .. } = &self.state else {
            return Ok(false);
        };
        let idle_for = self.clock.now().saturating_duration_since(*last_activity);
        if !self.idle_timeout.has_expired(idle_for) {
            return Ok(false);
        }
        self.lock()?;
        Ok(true)
    }

    pub fn unlocked(&mut self) -> Result<&UnlockedVault, CoreError> {
        self.enforce_idle_timeout()?;
        let now = self.clock.now();
        match &mut self.state {
            SessionState::Locked => Err(CoreError::VaultLocked),
            SessionState::Unlocked {
                vault,
                last_activity,
            } => {
                *last_activity = now;
                Ok(vault)
            }
        }
    }

    pub fn record_activity(&mut self) -> Result<(), CoreError> {
        self.unlocked().map(|_| ())
    }

    pub fn temp_attachment_path(&mut self, file_name: &str) -> Result<PathBuf, CoreError> {
        self.unlocked()?;
        self.temp_attachments.path_for(file_name)
    }
}

impl<C: Clock> Drop for VaultSession<C> {
    fn drop(&mut self) {
        let _ = self.lock();
    }
}
