use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use mailstore_core::{SharedArchiveLock, spawn_lock_heartbeat};
use mailstore_store::{ArchiveLock, DeviceId, LockOwner, StoreError, SystemWallClock};

const INTERVAL: Duration = Duration::from_millis(20);
const DEADLINE: Duration = Duration::from_secs(10);
const POLL_STEP: Duration = Duration::from_millis(5);

#[cfg(test)]
fn shared_lock(root: &Path) -> SharedArchiveLock<SystemWallClock> {
    let owner = LockOwner::current(DeviceId::generate().unwrap());
    let lock = ArchiveLock::acquire(root, owner, SystemWallClock).unwrap();
    Arc::new(Mutex::new(lock))
}

fn wait_until(condition: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + DEADLINE;
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(POLL_STEP);
    }
    condition()
}

#[cfg(test)]
fn join_within_deadline(handle: JoinHandle<()>) {
    assert!(wait_until(|| handle.is_finished()));
    handle.join().unwrap();
}

#[test]
fn heartbeat_thread_refreshes_the_lock() {
    let root = tempfile::tempdir().unwrap();
    let lock = shared_lock(root.path());
    let first_beat = lock.lock().unwrap().heartbeat_at();
    let handle = spawn_lock_heartbeat(&lock, INTERVAL).unwrap();
    assert!(wait_until(
        || lock.lock().unwrap().heartbeat_at() > first_beat
    ));
    drop(lock);
    join_within_deadline(handle);
}

#[test]
fn heartbeat_thread_exits_when_lock_dropped() {
    let root = tempfile::tempdir().unwrap();
    let lock = shared_lock(root.path());
    let handle = spawn_lock_heartbeat(&lock, INTERVAL).unwrap();
    drop(lock);
    join_within_deadline(handle);
    assert!(!root.path().join(".lock").exists());
}

#[test]
fn heartbeat_thread_stops_after_lock_lost() {
    let root = tempfile::tempdir().unwrap();
    let foreign_root = tempfile::tempdir().unwrap();
    let lock = shared_lock(root.path());
    let _foreign = shared_lock(foreign_root.path());
    let foreign_record = std::fs::read(foreign_root.path().join(".lock")).unwrap();
    std::fs::write(root.path().join(".lock"), foreign_record).unwrap();
    let handle = spawn_lock_heartbeat(&lock, INTERVAL).unwrap();
    join_within_deadline(handle);
    let outcome = lock.lock().unwrap().ensure_held();
    assert!(matches!(outcome, Err(StoreError::ArchiveLockLost)));
}
