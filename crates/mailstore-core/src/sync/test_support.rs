use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mailstore_imap::{SyncEvent, SyncObserver};
use mailstore_store::{DeviceId, LockOwner};

use crate::clock::Clock;
use crate::idle_timeout::IdleTimeout;
use crate::known_archives::KnownArchives;
use crate::open_archive::{PreparedArchive, Protection};
use crate::session::VaultSession;
use crate::temp_attachments::TempAttachments;

#[derive(Clone)]
pub(super) struct FakeClock {
    now: Arc<Mutex<Instant>>,
}

impl FakeClock {
    pub(super) fn new() -> Self {
        Self {
            now: Arc::new(Mutex::new(Instant::now())),
        }
    }

    pub(super) fn advance(&self, duration: Duration) {
        *self.now.lock().unwrap() += duration;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Instant {
        *self.now.lock().unwrap()
    }
}

#[derive(Clone, Default)]
pub(super) struct RecordingObserver {
    events: Rc<RefCell<Vec<SyncEvent>>>,
}

impl RecordingObserver {
    pub(super) fn events(&self) -> Vec<SyncEvent> {
        self.events.borrow().clone()
    }
}

impl SyncObserver for RecordingObserver {
    fn on_event(&self, event: SyncEvent) {
        self.events.borrow_mut().push(event);
    }
}

pub(super) fn installed_session(
    root: &Path,
    scratch: &Path,
    clock: &FakeClock,
    idle_limit: Duration,
) -> VaultSession<FakeClock> {
    let owner = LockOwner::new(DeviceId::generate().unwrap(), std::process::id());
    let known_archives = KnownArchives::in_directory(scratch);
    let (prepared, _code) =
        PreparedArchive::create(root, owner, Protection::Plaintext, &known_archives).unwrap();
    let attachments = TempAttachments::new(scratch.join("attachments"));
    let mut session = VaultSession::new(clock.clone(), IdleTimeout::After(idle_limit), attachments);
    session.install(prepared);
    session
}
