use std::time::Duration;

use mailstore_core::{CoreError, IdleTimeout};
use support::{unlocked_session, write_temp_attachment};

#[cfg(test)]
mod support {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant, SystemTime};

    use mailstore_core::{Clock, IdleTimeout, TempAttachments, VaultSession};
    use mailstore_vault::create_plaintext_vault;

    static NEXT_DIRECTORY: AtomicU32 = AtomicU32::new(0);

    #[derive(Clone)]
    pub struct FakeClock {
        now: Arc<Mutex<Instant>>,
        wall: Arc<Mutex<SystemTime>>,
    }

    impl FakeClock {
        pub fn advance(&self, duration: Duration) {
            *self.now.lock().unwrap() += duration;
            *self.wall.lock().unwrap() += duration;
        }

        pub fn suspend(&self, duration: Duration) {
            *self.wall.lock().unwrap() += duration;
        }

        pub fn jump_wall_back(&self, duration: Duration) {
            *self.wall.lock().unwrap() -= duration;
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            *self.now.lock().unwrap()
        }

        fn wall(&self) -> SystemTime {
            *self.wall.lock().unwrap()
        }
    }

    fn unique_directory() -> PathBuf {
        let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "mailstore-core-idle-{}-{sequence}",
            std::process::id()
        ))
    }

    pub fn unlocked_session(idle_timeout: IdleTimeout) -> (VaultSession<FakeClock>, FakeClock) {
        let clock = FakeClock {
            now: Arc::new(Mutex::new(Instant::now())),
            wall: Arc::new(Mutex::new(SystemTime::now())),
        };
        let attachments = TempAttachments::new(unique_directory());
        let mut session = VaultSession::new(clock.clone(), idle_timeout, attachments);
        let header = create_plaintext_vault().unwrap();
        session.unlock_plaintext(&header).unwrap();
        (session, clock)
    }

    pub fn write_temp_attachment(session: &mut VaultSession<FakeClock>) -> PathBuf {
        let path = session.temp_attachment_path("report.pdf").unwrap();
        std::fs::write(&path, b"attachment").unwrap();
        path
    }
}

const TEN_MINUTES: IdleTimeout = IdleTimeout::After(Duration::from_secs(600));

fn minutes(count: u64) -> Duration {
    Duration::from_secs(count * 60)
}

#[test]
fn default_idle_timeout_is_ten_minutes() {
    assert_eq!(IdleTimeout::default(), TEN_MINUTES);
}

#[test]
fn session_stays_unlocked_before_timeout() {
    let (mut session, clock) = unlocked_session(TEN_MINUTES);

    clock.advance(Duration::from_secs(599));

    assert!(!session.enforce_idle_timeout().unwrap());
    assert!(!session.is_locked());
}

#[test]
fn session_locks_at_timeout() {
    let (mut session, clock) = unlocked_session(TEN_MINUTES);

    clock.advance(minutes(10));

    assert!(session.enforce_idle_timeout().unwrap());
    assert!(session.is_locked());
}

#[test]
fn activity_resets_the_timer() {
    let (mut session, clock) = unlocked_session(TEN_MINUTES);

    clock.advance(minutes(9));
    session.record_activity().unwrap();
    clock.advance(minutes(9));

    assert!(!session.enforce_idle_timeout().unwrap());
    assert!(!session.is_locked());
}

#[test]
fn access_after_timeout_fails_and_deletes_temp_files() {
    let (mut session, clock) = unlocked_session(TEN_MINUTES);
    let path = write_temp_attachment(&mut session);

    clock.advance(minutes(10));

    assert!(matches!(session.unlocked(), Err(CoreError::VaultLocked)));
    assert!(!path.exists());
}

#[test]
fn never_timeout_keeps_session_unlocked() {
    let (mut session, clock) = unlocked_session(IdleTimeout::Never);

    clock.advance(Duration::from_secs(365 * 24 * 3600));

    assert!(!session.enforce_idle_timeout().unwrap());
    assert!(session.unlocked().is_ok());
}

#[test]
fn shorter_timeout_applies_to_the_running_session() {
    let (mut session, clock) = unlocked_session(TEN_MINUTES);

    session.set_idle_timeout(IdleTimeout::After(minutes(1)));
    clock.advance(minutes(2));

    assert_eq!(session.idle_timeout(), IdleTimeout::After(minutes(1)));
    assert!(session.enforce_idle_timeout().unwrap());
}

#[test]
fn suspend_gap_counts_towards_the_idle_timeout() {
    let (mut session, clock) = unlocked_session(TEN_MINUTES);
    let path = write_temp_attachment(&mut session);

    clock.advance(minutes(1));
    clock.suspend(minutes(9));

    assert!(session.enforce_idle_timeout().unwrap());
    assert!(session.is_locked());
    assert!(!path.exists());
}

#[test]
fn short_suspend_gap_keeps_the_session_unlocked() {
    let (mut session, clock) = unlocked_session(TEN_MINUTES);

    clock.advance(minutes(1));
    clock.suspend(minutes(8));

    assert!(!session.enforce_idle_timeout().unwrap());
    assert!(session.unlocked().is_ok());
}

#[test]
fn activity_after_a_suspend_gap_restarts_the_timer() {
    let (mut session, clock) = unlocked_session(TEN_MINUTES);

    clock.suspend(minutes(9));
    session.record_activity().unwrap();
    clock.advance(minutes(9));

    assert!(!session.enforce_idle_timeout().unwrap());
}

#[test]
fn wall_clock_moving_backwards_does_not_lock_or_extend_the_timeout() {
    let (mut session, clock) = unlocked_session(TEN_MINUTES);

    clock.jump_wall_back(minutes(30));
    assert!(!session.enforce_idle_timeout().unwrap());

    clock.advance(minutes(10));
    assert!(session.enforce_idle_timeout().unwrap());
}
