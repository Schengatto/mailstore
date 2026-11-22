use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use mailstore_core::{CoreError, IdleTimeout, lock_shared_session, spawn_idle_watchdog};
use support::{is_locked, unlocked_shared_session, write_temp_attachment};

#[cfg(test)]
mod support {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use mailstore_core::{
        Clock, IdleTimeout, SharedSession, TempAttachments, UnlockedVault, VaultSession,
    };
    use mailstore_vault::create_plaintext_vault;

    static NEXT_DIRECTORY: AtomicU32 = AtomicU32::new(0);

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

    fn unique_directory() -> PathBuf {
        let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "mailstore-core-watchdog-{}-{sequence}",
            std::process::id()
        ))
    }

    pub fn unlocked_shared_session(
        idle_timeout: IdleTimeout,
    ) -> (SharedSession<FakeClock>, FakeClock) {
        let clock = FakeClock {
            now: Arc::new(Mutex::new(Instant::now())),
        };
        let attachments = TempAttachments::new(unique_directory());
        let mut session = VaultSession::new(clock.clone(), idle_timeout, attachments);
        let header = create_plaintext_vault().unwrap();
        session.unlock(UnlockedVault::plaintext(&header).unwrap());
        (Arc::new(Mutex::new(session)), clock)
    }

    pub fn is_locked(session: &SharedSession<FakeClock>) -> bool {
        session.lock().unwrap().is_locked()
    }

    pub fn write_temp_attachment(session: &SharedSession<FakeClock>) -> PathBuf {
        let path = session
            .lock()
            .unwrap()
            .temp_attachment_path("report.pdf")
            .unwrap();
        std::fs::write(&path, b"attachment").unwrap();
        path
    }
}

const INTERVAL: Duration = Duration::from_millis(10);
const DEADLINE: Duration = Duration::from_secs(2);
const TEN_MINUTES: IdleTimeout = IdleTimeout::After(Duration::from_secs(600));

fn wait_until(condition: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < DEADLINE {
        if condition() {
            return true;
        }
        thread::sleep(INTERVAL);
    }
    condition()
}

#[test]
fn watchdog_locks_an_idle_session() {
    let (session, clock) = unlocked_shared_session(TEN_MINUTES);
    spawn_idle_watchdog(&session, INTERVAL).unwrap();

    clock.advance(Duration::from_secs(600));

    assert!(wait_until(|| is_locked(&session)));
}

#[test]
fn watchdog_keeps_an_active_session_unlocked() {
    let (session, clock) = unlocked_shared_session(TEN_MINUTES);
    spawn_idle_watchdog(&session, INTERVAL).unwrap();

    clock.advance(Duration::from_secs(599));
    thread::sleep(INTERVAL * 10);

    assert!(!is_locked(&session));
}

#[test]
fn watchdog_stops_when_the_session_is_dropped() {
    let (session, _clock) = unlocked_shared_session(TEN_MINUTES);
    let handle = spawn_idle_watchdog(&session, INTERVAL).unwrap();

    drop(session);

    assert!(wait_until(|| handle.is_finished()));
}

#[test]
fn lock_shared_session_locks_and_clears_temp_files() {
    let (session, _clock) = unlocked_shared_session(TEN_MINUTES);
    let path = write_temp_attachment(&session);

    lock_shared_session(&session).unwrap();

    assert!(is_locked(&session));
    assert!(!path.exists());
}

#[test]
fn lock_shared_session_recovers_a_poisoned_mutex() {
    let (session, _clock) = unlocked_shared_session(TEN_MINUTES);
    let poisoner = Arc::clone(&session);
    let outcome = thread::spawn(move || {
        let _guard = poisoner.lock().unwrap();
        panic!("poison the session mutex");
    })
    .join();
    assert!(outcome.is_err());
    assert!(session.is_poisoned());

    let result: Result<(), CoreError> = lock_shared_session(&session);

    assert!(result.is_ok());
    assert!(
        session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_locked()
    );
}
