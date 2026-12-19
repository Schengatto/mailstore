use std::cell::Cell;
use std::sync::TryLockError;
use std::time::{Duration, Instant};

use mailstore_imap::{SyncEvent, SyncObserver};

use crate::clock::Clock;
use crate::watchdog::SharedSession;

const ACTIVITY_INTERVAL: Duration = Duration::from_secs(30);

pub(crate) struct ActivityObserver<O, C: Clock, S: Clock> {
    inner: O,
    clock: C,
    session: SharedSession<S>,
    last_recorded: Cell<Option<Instant>>,
}

impl<O: SyncObserver, C: Clock, S: Clock> ActivityObserver<O, C, S> {
    pub(crate) fn new(inner: O, clock: C, session: SharedSession<S>) -> Self {
        Self {
            inner,
            clock,
            session,
            last_recorded: Cell::new(None),
        }
    }

    fn record_if_due(&self) {
        let now = self.clock.now();
        let due = self
            .last_recorded
            .get()
            .is_none_or(|last| now.saturating_duration_since(last) >= ACTIVITY_INTERVAL);
        if !due {
            return;
        }
        let mut session = match self.session.try_lock() {
            Ok(session) => session,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        self.last_recorded.set(Some(now));
        let _ = session.record_activity();
    }
}

impl<O: SyncObserver, C: Clock, S: Clock> SyncObserver for ActivityObserver<O, C, S> {
    fn on_event(&self, event: SyncEvent) {
        self.record_if_due();
        self.inner.on_event(event);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::sync::test_support::{FakeClock, RecordingObserver, installed_session};

    const SESSION_IDLE_LIMIT: Duration = Duration::from_secs(40);

    struct Fixture {
        observer: ActivityObserver<RecordingObserver, FakeClock, FakeClock>,
        recorder: RecordingObserver,
        session: SharedSession<FakeClock>,
        clock: FakeClock,
        _directories: (tempfile::TempDir, tempfile::TempDir),
    }

    fn fixture() -> Fixture {
        let clock = FakeClock::new();
        let directories = (
            tempfile::TempDir::new().unwrap(),
            tempfile::TempDir::new().unwrap(),
        );
        let session = installed_session(
            directories.0.path(),
            directories.1.path(),
            &clock,
            SESSION_IDLE_LIMIT,
        );
        let session = Arc::new(Mutex::new(session));
        let recorder = RecordingObserver::default();
        let observer = ActivityObserver::new(recorder.clone(), clock.clone(), Arc::clone(&session));
        Fixture {
            observer,
            recorder,
            session,
            clock,
            _directories: directories,
        }
    }

    fn session_is_unlocked(fixture: &Fixture) -> bool {
        fixture.session.lock().unwrap().record_activity().is_ok()
    }

    #[test]
    fn activity_recorded_at_most_every_30s() {
        let fixture = fixture();

        fixture.observer.on_event(SyncEvent::Connecting);
        fixture.clock.advance(Duration::from_secs(10));
        fixture.observer.on_event(SyncEvent::Connecting);
        fixture.clock.advance(Duration::from_secs(31));

        assert!(!session_is_unlocked(&fixture));
    }

    #[test]
    fn activity_recorded_again_after_30s() {
        let fixture = fixture();

        fixture.observer.on_event(SyncEvent::Connecting);
        fixture.clock.advance(Duration::from_secs(10));
        fixture.observer.on_event(SyncEvent::Connecting);
        fixture.clock.advance(Duration::from_secs(21));
        fixture.observer.on_event(SyncEvent::Connecting);
        fixture.clock.advance(Duration::from_secs(39));

        assert!(session_is_unlocked(&fixture));
    }

    #[test]
    fn busy_session_skips_without_blocking() {
        let fixture = fixture();
        fixture.clock.advance(Duration::from_secs(20));
        let held = fixture.session.lock().unwrap();

        fixture.observer.on_event(SyncEvent::Connecting);
        drop(held);
        fixture.clock.advance(Duration::from_secs(25));

        assert_eq!(fixture.recorder.events().len(), 1);
        assert!(!session_is_unlocked(&fixture));
    }
}
