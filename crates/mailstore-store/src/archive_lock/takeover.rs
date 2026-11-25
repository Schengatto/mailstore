use std::io::ErrorKind;
use std::path::Path;
use std::time::SystemTime;

use super::acquire::in_use_error;
use super::holder::{LockHolder, LockOwner};
use super::record::{self, OwnerToken, render};
use super::wall_clock::WallClock;
use super::{ArchiveLock, lock_file};
use crate::error::StoreError;
use crate::media_checks::require_archive_root;

impl<W: WallClock> ArchiveLock<W> {
    pub fn take_over(
        archive_root: &Path,
        owner: LockOwner,
        clock: W,
        observed: &LockHolder,
    ) -> Result<Self, StoreError> {
        require_archive_root(archive_root)?;
        let now = clock.now();
        let Some((content, modified)) = lock_file::read(archive_root)? else {
            return Self::acquire(archive_root, owner, clock);
        };
        let current = LockHolder::from_file(&content, modified);
        if !current.same_content(observed) || !current.is_stale(now) {
            return Err(in_use_error(&content, modified, now));
        }
        let token = OwnerToken::generate()?;
        lock_file::publish_replace(archive_root, &render(owner, token, now, now))?;
        confirm_winner(archive_root, token, now)?;
        Self::started(archive_root, (owner, token), clock, now).finish_opening()
    }
}

fn confirm_winner(root: &Path, token: OwnerToken, now: SystemTime) -> Result<(), StoreError> {
    match lock_file::read(root)? {
        Some((content, modified)) => {
            let ours = record::parse(&content).is_some_and(|parsed| parsed.owner_token == token);
            if ours {
                Ok(())
            } else {
                Err(in_use_error(&content, modified, now))
            }
        }
        None => Err(StoreError::Io(ErrorKind::WouldBlock.into())),
    }
}
