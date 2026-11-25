use std::io::ErrorKind;
use std::path::Path;
use std::time::SystemTime;

use super::holder::{LockHolder, LockOwner};
use super::record::{OwnerToken, render};
use super::wall_clock::WallClock;
use super::{ArchiveLock, lock_file};
use crate::error::StoreError;
use crate::media_checks::{require_archive_root, require_real_directory};
use crate::temp_files;

const BLOBS_DIR: &str = "blobs";

impl<W: WallClock> ArchiveLock<W> {
    pub fn acquire(archive_root: &Path, owner: LockOwner, clock: W) -> Result<Self, StoreError> {
        require_archive_root(archive_root)?;
        let now = clock.now();
        let token = OwnerToken::generate()?;
        claim(archive_root, &render(owner, token, now, now), now)?;
        Self::started(archive_root, (owner, token), clock, now).finish_opening()
    }

    pub(crate) fn started(
        root: &Path,
        identity: (LockOwner, OwnerToken),
        clock: W,
        now: SystemTime,
    ) -> Self {
        Self {
            root: root.to_path_buf(),
            owner: identity.0,
            token: identity.1,
            acquired_at: now,
            clock,
            last_confirmed: now,
            lost: false,
            released: false,
        }
    }

    pub(crate) fn finish_opening(self) -> Result<Self, StoreError> {
        lock_file::remove_leftovers(&self.root)?;
        let blobs_dir = self.root.join(BLOBS_DIR);
        if require_real_directory(&blobs_dir)? {
            temp_files::sweep(&blobs_dir)?;
        }
        Ok(self)
    }
}

fn claim(root: &Path, bytes: &[u8], now: SystemTime) -> Result<(), StoreError> {
    for _ in 0..2 {
        if lock_file::publish_new(root, bytes)? {
            return Ok(());
        }
        if let Some((content, modified)) = lock_file::read(root)? {
            return Err(in_use_error(&content, modified, now));
        }
    }
    Err(StoreError::Io(ErrorKind::WouldBlock.into()))
}

pub(crate) fn in_use_error(content: &[u8], modified: SystemTime, now: SystemTime) -> StoreError {
    let holder = LockHolder::from_file(content, modified);
    let stale = holder.is_stale(now);
    StoreError::ArchiveInUse {
        holder: Box::new(holder),
        stale,
    }
}
