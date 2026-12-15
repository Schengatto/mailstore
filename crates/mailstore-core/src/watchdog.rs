use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::clock::Clock;
use crate::error::CoreError;
use crate::session::VaultSession;

const WATCHDOG_THREAD_NAME: &str = "vault-idle-watchdog";

pub type SharedSession<C> = Arc<Mutex<VaultSession<C>>>;

pub(crate) fn lock_recovering_poison<C: Clock>(
    session: &Mutex<VaultSession<C>>,
) -> MutexGuard<'_, VaultSession<C>> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn lock_shared_session<C: Clock>(session: &Mutex<VaultSession<C>>) -> Result<(), CoreError> {
    lock_recovering_poison(session).lock()
}

pub fn spawn_idle_watchdog<C: Clock + Send + 'static>(
    session: &SharedSession<C>,
    interval: Duration,
) -> std::io::Result<JoinHandle<()>> {
    let watched = Arc::downgrade(session);
    thread::Builder::new()
        .name(WATCHDOG_THREAD_NAME.to_owned())
        .spawn(move || run_watchdog(&watched, interval))
}

fn run_watchdog<C: Clock>(watched: &Weak<Mutex<VaultSession<C>>>, interval: Duration) {
    loop {
        thread::sleep(interval);
        let Some(session) = watched.upgrade() else {
            return;
        };
        let _ = lock_recovering_poison(&session).enforce_idle_timeout();
    }
}
