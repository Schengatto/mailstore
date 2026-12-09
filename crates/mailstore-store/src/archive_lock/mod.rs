mod acquire;
mod device_id;
mod holder;
mod lock_file;
mod record;
mod takeover;
mod wall_clock;

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

pub use device_id::DeviceId;
pub use holder::{LockHolder, LockOwner};
pub use wall_clock::{SystemWallClock, WallClock};

use record::OwnerToken;

use crate::error::StoreError;
use crate::media_checks::require_archive_root;

pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);
pub const STALE_AFTER: Duration = Duration::from_secs(120);

pub struct ArchiveLock<W: WallClock> {
    root: PathBuf,
    owner: LockOwner,
    token: OwnerToken,
    acquired_at: SystemTime,
    clock: W,
    last_confirmed: SystemTime,
    lost: bool,
    released: bool,
}

impl<W: WallClock> ArchiveLock<W> {
    pub fn owner(&self) -> LockOwner {
        self.owner
    }

    pub fn heartbeat_at(&self) -> SystemTime {
        self.last_confirmed
    }

    pub fn refresh(&mut self) -> Result<(), StoreError> {
        if self.lost || self.released {
            return Err(StoreError::ArchiveLockLost);
        }
        if !self.holds_lock_file()? {
            require_archive_root(&self.root)?;
            self.lost = true;
            return Err(StoreError::ArchiveLockLost);
        }
        let now = self.clock.now();
        let bytes = record::render(self.owner, self.token, self.acquired_at, now);
        lock_file::publish_replace(&self.root, &bytes)?;
        self.last_confirmed = now;
        Ok(())
    }

    pub fn ensure_held(&self) -> Result<(), StoreError> {
        let unconfirmed_for = self.clock.now().duration_since(self.last_confirmed);
        if self.lost || unconfirmed_for.is_ok_and(|age| age > STALE_AFTER) {
            return Err(StoreError::ArchiveLockLost);
        }
        Ok(())
    }

    pub fn release(mut self) -> Result<(), StoreError> {
        self.release_once()
    }

    pub fn release_in_place(&mut self) -> Result<(), StoreError> {
        self.release_once()
    }

    fn release_once(&mut self) -> Result<(), StoreError> {
        if self.released {
            return Ok(());
        }
        self.released = true;
        if self.holds_lock_file()? {
            lock_file::remove(&self.root)?;
        }
        Ok(())
    }

    fn holds_lock_file(&self) -> Result<bool, StoreError> {
        let content = lock_file::read(&self.root)?;
        Ok(content.is_some_and(|(bytes, _)| self.owns(&bytes)))
    }

    fn owns(&self, bytes: &[u8]) -> bool {
        record::parse(bytes).is_some_and(|parsed| parsed.owner_token == self.token)
    }
}

impl<W: WallClock> Drop for ArchiveLock<W> {
    fn drop(&mut self) {
        let _ = self.release_once();
    }
}
