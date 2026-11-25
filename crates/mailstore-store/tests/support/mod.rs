#![allow(dead_code)]

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mailstore_store::{ArchiveLock, DeviceId, LockOwner, StoreError, WallClock};

pub const START_SECONDS: u64 = 1_795_000_000;

#[derive(Clone)]
pub struct FakeWallClock {
    now: Arc<Mutex<SystemTime>>,
}

impl FakeWallClock {
    pub fn at_seconds(seconds: u64) -> Self {
        Self {
            now: Arc::new(Mutex::new(UNIX_EPOCH + Duration::from_secs(seconds))),
        }
    }

    pub fn starting() -> Self {
        Self::at_seconds(START_SECONDS)
    }

    pub fn advance(&self, by: Duration) {
        *self.now.lock().unwrap() += by;
    }

    pub fn set(&self, time: SystemTime) {
        *self.now.lock().unwrap() = time;
    }
}

impl WallClock for FakeWallClock {
    fn now(&self) -> SystemTime {
        *self.now.lock().unwrap()
    }
}

pub fn owner_with_pid(pid: u32) -> LockOwner {
    LockOwner::new(DeviceId::generate().unwrap(), pid)
}

pub fn acquire_with(root: &Path, pid: u32, clock: &FakeWallClock) -> ArchiveLock<FakeWallClock> {
    ArchiveLock::acquire(root, owner_with_pid(pid), clock.clone()).unwrap()
}

pub fn lock_json(root: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(root.join(".lock")).unwrap()).unwrap()
}

pub fn expect_in_use(outcome: Result<ArchiveLock<FakeWallClock>, StoreError>) -> (u32, bool) {
    match outcome {
        Err(StoreError::ArchiveInUse { holder, stale }) => (holder.pid().unwrap(), stale),
        other => panic!("expected ArchiveInUse, got {:?}", other.err()),
    }
}
