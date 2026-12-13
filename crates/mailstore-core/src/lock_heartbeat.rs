use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use mailstore_store::{ArchiveLock, StoreError, WallClock};

const HEARTBEAT_THREAD_NAME: &str = "archive-lock-heartbeat";

pub type SharedArchiveLock<W> = Arc<Mutex<ArchiveLock<W>>>;

pub(crate) fn lock_recovering_poison<W: WallClock>(
    lock: &Mutex<ArchiveLock<W>>,
) -> MutexGuard<'_, ArchiveLock<W>> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn spawn_lock_heartbeat<W: WallClock + Send + 'static>(
    lock: &SharedArchiveLock<W>,
    interval: Duration,
) -> io::Result<JoinHandle<()>> {
    let watched = Arc::downgrade(lock);
    thread::Builder::new()
        .name(HEARTBEAT_THREAD_NAME.to_owned())
        .spawn(move || run_heartbeat(&watched, interval))
}

fn run_heartbeat<W: WallClock>(watched: &Weak<Mutex<ArchiveLock<W>>>, interval: Duration) {
    loop {
        thread::sleep(interval);
        let Some(lock) = watched.upgrade() else {
            return;
        };
        let outcome = lock_recovering_poison(&lock).refresh();
        if matches!(outcome, Err(StoreError::ArchiveLockLost)) {
            return;
        }
    }
}
