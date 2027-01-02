use std::path::{Path, PathBuf};

use mailstore_store::LockHolder;

use super::{OpenTicket, SessionState, VaultSession};
use crate::clock::Clock;
use crate::error::CoreError;
use crate::open_archive::{ArchiveAccess, OpenArchive, PreparedArchive, RememberedArchive};

pub(super) struct PendingTakeover {
    root: PathBuf,
    holder: LockHolder,
}

impl<C: Clock> VaultSession<C> {
    pub fn install(
        &mut self,
        ticket: OpenTicket,
        prepared: PreparedArchive,
    ) -> Result<(), CoreError> {
        if ticket.generation != self.generation {
            return Err(CoreError::VaultLocked);
        }
        let (vault, archive) = prepared.into_parts();
        self.remembered = Some(RememberedArchive::of(&archive));
        self.pending_takeover = None;
        self.install_state(vault, Some(archive));
        Ok(())
    }

    pub fn begin_open(&mut self) -> Result<OpenTicket, CoreError> {
        self.lock()?;
        Ok(OpenTicket {
            generation: self.generation,
        })
    }

    pub fn remembered(&self) -> Option<&RememberedArchive> {
        self.remembered.as_ref()
    }

    pub fn note_in_use(&mut self, root: &Path, holder: LockHolder) {
        self.pending_takeover = Some(PendingTakeover {
            root: root.to_path_buf(),
            holder,
        });
    }

    pub fn takeover_holder(&self, root: &Path) -> Option<LockHolder> {
        self.pending_takeover
            .as_ref()
            .filter(|pending| pending.root == root)
            .map(|pending| pending.holder.clone())
    }

    pub(crate) fn archive_mut(&mut self) -> Result<&mut OpenArchive, CoreError> {
        self.enforce_idle_timeout()?;
        self.record_activity_now();
        match &mut self.state {
            SessionState::Locked => Err(CoreError::VaultLocked),
            SessionState::Unlocked { archive: None, .. } => Err(CoreError::NoArchiveOpen),
            SessionState::Unlocked {
                archive: Some(archive),
                ..
            } => Ok(archive),
        }
    }

    pub fn archive(&mut self) -> Result<ArchiveAccess<'_>, CoreError> {
        self.enforce_idle_timeout()?;
        self.record_activity_now();
        match &mut self.state {
            SessionState::Locked => Err(CoreError::VaultLocked),
            SessionState::Unlocked { archive: None, .. } => Err(CoreError::NoArchiveOpen),
            SessionState::Unlocked {
                vault,
                archive: Some(archive),
                ..
            } => Ok(ArchiveAccess::new(vault, archive)),
        }
    }
}
