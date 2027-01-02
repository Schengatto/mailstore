use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use mailstore_vault::{Credential, VaultHeader};

use crate::clock::Clock;
use crate::error::CoreError;
use crate::idle_timeout::IdleTimeout;
use crate::open_archive::{OpenArchive, RememberedArchive};
use crate::temp_attachments::TempAttachments;
use crate::unlocked_vault::UnlockedVault;

mod archive;
mod sync;

use archive::PendingTakeover;

enum SessionState {
    Locked,
    Unlocked {
        vault: UnlockedVault,
        archive: Option<OpenArchive>,
        last_activity: Instant,
        last_activity_wall: SystemTime,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct OpenTicket {
    generation: u64,
}

pub struct VaultSession<C: Clock> {
    clock: C,
    idle_timeout: IdleTimeout,
    temp_attachments: TempAttachments,
    state: SessionState,
    remembered: Option<RememberedArchive>,
    pending_takeover: Option<PendingTakeover>,
    next_lease_id: u64,
    generation: u64,
}

fn release_archive(state: SessionState) -> Result<(), CoreError> {
    let SessionState::Unlocked { vault, archive, .. } = state else {
        return Ok(());
    };
    drop(vault);
    archive.map_or(Ok(()), OpenArchive::release)
}

impl<C: Clock> VaultSession<C> {
    pub fn new(clock: C, idle_timeout: IdleTimeout, temp_attachments: TempAttachments) -> Self {
        Self {
            clock,
            idle_timeout,
            temp_attachments,
            state: SessionState::Locked,
            remembered: None,
            pending_takeover: None,
            next_lease_id: 0,
            generation: 0,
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
        self.install_state(vault, None);
        Ok(())
    }

    pub fn unlock_plaintext(&mut self, header: &VaultHeader) -> Result<(), CoreError> {
        let vault = UnlockedVault::plaintext(header)?;
        self.install_state(vault, None);
        Ok(())
    }

    fn install_state(&mut self, vault: UnlockedVault, archive: Option<OpenArchive>) {
        let _ = self.lock();
        self.state = SessionState::Unlocked {
            vault,
            archive,
            last_activity: self.clock.now(),
            last_activity_wall: self.clock.wall(),
        };
    }

    pub fn lock(&mut self) -> Result<(), CoreError> {
        self.generation = self.generation.wrapping_add(1);
        let previous = std::mem::replace(&mut self.state, SessionState::Locked);
        let released = release_archive(previous);
        let cleared = self.temp_attachments.clear();
        released?;
        cleared?;
        Ok(())
    }

    pub fn enforce_idle_timeout(&mut self) -> Result<bool, CoreError> {
        if !self.idle_timeout.has_expired(self.idle_for()) {
            return Ok(false);
        }
        let _ = self.lock();
        Ok(true)
    }

    fn idle_for(&self) -> Duration {
        let SessionState::Unlocked {
            last_activity,
            last_activity_wall,
            ..
        } = &self.state
        else {
            return Duration::ZERO;
        };
        let monotonic = self.clock.now().saturating_duration_since(*last_activity);
        let wall = self
            .clock
            .wall()
            .duration_since(*last_activity_wall)
            .unwrap_or_default();
        monotonic.max(wall)
    }

    pub(crate) fn record_activity_now(&mut self) {
        let (now, wall) = (self.clock.now(), self.clock.wall());
        if let SessionState::Unlocked {
            last_activity,
            last_activity_wall,
            ..
        } = &mut self.state
        {
            *last_activity = now;
            *last_activity_wall = wall;
        }
    }

    pub fn unlocked(&mut self) -> Result<&UnlockedVault, CoreError> {
        self.enforce_idle_timeout()?;
        self.record_activity_now();
        match &self.state {
            SessionState::Locked => Err(CoreError::VaultLocked),
            SessionState::Unlocked { vault, .. } => Ok(vault),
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
