use std::time::Duration;

use mailstore_core::{CoreError, IdleTimeout};
use support::{unlocked_session, write_temp_attachment};

#[cfg(test)]
mod support {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use mailstore_core::{Clock, IdleTimeout, TempAttachments, UnlockedVault, VaultSession};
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
            "mailstore-core-idle-{}-{sequence}",
            std::process::id()
        ))
    }

    pub fn unlocked_session(idle_timeout: IdleTimeout) -> (VaultSession<FakeClock>, FakeClock) {
        let clock = FakeClock {
            now: Arc::new(Mutex::new(Instant::now())),
        };
        let attachments = TempAttachments::new(unique_directory());
        let mut session = VaultSession::new(clock.clone(), idle_timeout, attachments);
        let header = create_plaintext_vault().unwrap();
        session
            .unlock(UnlockedVault::plaintext(&header).unwrap())
            .unwrap();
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
