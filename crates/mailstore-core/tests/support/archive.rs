use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mailstore_core::{
    Clock, IdleTimeout, PreparedArchive, Protection, TempAttachments, VaultSession,
};
use mailstore_store::{DeviceId, LockOwner};
use mailstore_vault::RecoveryCode;

#[derive(Clone)]
pub struct FakeClock {
    now: Arc<Mutex<Instant>>,
}

impl FakeClock {
    pub fn advance(&self, duration: Duration) {
        *self.now.lock().unwrap() += duration;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Instant {
        *self.now.lock().unwrap()
    }
}

pub fn test_owner() -> LockOwner {
    LockOwner::new(DeviceId::generate().unwrap(), std::process::id())
}

pub fn create_archive(
    root: &Path,
    protection: Protection<'_>,
) -> (PreparedArchive, Option<RecoveryCode>) {
    PreparedArchive::create(root, test_owner(), protection).unwrap()
}

pub fn fake_clock_session(scratch: &Path) -> (VaultSession<FakeClock>, FakeClock) {
    let clock = FakeClock {
        now: Arc::new(Mutex::new(Instant::now())),
    };
    let attachments = TempAttachments::new(scratch.join("attachments"));
    let session = VaultSession::new(clock.clone(), IdleTimeout::default(), attachments);
    (session, clock)
}
