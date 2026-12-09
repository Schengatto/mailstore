use super::{SessionState, VaultSession};
use crate::clock::Clock;
use crate::error::CoreError;
use crate::open_archive::{ArchiveAccess, PreparedArchive, RememberedArchive};

impl<C: Clock> VaultSession<C> {
    pub fn install(&mut self, prepared: PreparedArchive) {
        let (vault, archive) = prepared.into_parts();
        self.remembered = Some(RememberedArchive::of(&archive));
        self.install_state(vault, Some(archive));
    }

    pub fn begin_open(&mut self) -> Result<(), CoreError> {
        self.lock()
    }

    pub fn remembered(&self) -> Option<&RememberedArchive> {
        self.remembered.as_ref()
    }

    pub fn archive(&mut self) -> Result<ArchiveAccess<'_>, CoreError> {
        self.enforce_idle_timeout()?;
        let now = self.clock.now();
        match &mut self.state {
            SessionState::Locked => Err(CoreError::VaultLocked),
            SessionState::Unlocked { archive: None, .. } => Err(CoreError::NoArchiveOpen),
            SessionState::Unlocked {
                vault,
                archive: Some(archive),
                last_activity,
            } => {
                *last_activity = now;
                Ok(ArchiveAccess::new(vault, archive))
            }
        }
    }
}
