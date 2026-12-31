use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

const WORKER_STACK_BYTES: usize = 16 * 1024 * 1024;

pub(super) struct Sandbox {
    abandoned: AtomicUsize,
    max_abandoned: usize,
    timeout: Duration,
}

impl Sandbox {
    pub(super) const fn new(timeout: Duration, max_abandoned: usize) -> Self {
        Self {
            abandoned: AtomicUsize::new(0),
            max_abandoned,
            timeout,
        }
    }

    pub(super) fn run(&'static self, job: impl FnOnce() -> String + Send + 'static) -> String {
        if self.abandoned.load(Ordering::SeqCst) >= self.max_abandoned {
            return String::new();
        }
        let settled = Arc::new(AtomicBool::new(false));
        let departure = Departure {
            sandbox: self,
            settled: Arc::clone(&settled),
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        let spawned = thread::Builder::new()
            .name("attachment-text".to_owned())
            .stack_size(WORKER_STACK_BYTES)
            .spawn(move || {
                let _departure = departure;
                sender.send(job())
            });
        if spawned.is_err() {
            return String::new();
        }
        let received = receiver.recv_timeout(self.timeout);
        if received == Err(RecvTimeoutError::Timeout) {
            self.abandon(&settled);
        }
        received.unwrap_or_default()
    }

    fn abandon(&self, settled: &AtomicBool) {
        self.abandoned.fetch_add(1, Ordering::SeqCst);
        if settled.swap(true, Ordering::SeqCst) {
            self.abandoned.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

struct Departure {
    sandbox: &'static Sandbox,
    settled: Arc<AtomicBool>,
}

impl Drop for Departure {
    fn drop(&mut self) {
        if self.settled.swap(true, Ordering::SeqCst) {
            self.sandbox.abandoned.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::Sandbox;

    const SHORT: Duration = Duration::from_millis(50);
    const PATIENT: Duration = Duration::from_secs(10);

    fn blocked_job() -> (mpsc::Sender<()>, impl FnOnce() -> String + Send + 'static) {
        let (release, gate) = mpsc::channel::<()>();
        let job = move || {
            let _ = gate.recv();
            "late".to_owned()
        };
        (release, job)
    }

    fn wait_until_no_worker_is_abandoned(sandbox: &Sandbox) {
        let deadline = Instant::now() + PATIENT;
        while sandbox.abandoned.load(Ordering::SeqCst) > 0 {
            assert!(Instant::now() < deadline, "abandoned worker never left");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_finished_job_returns_its_text() {
        static SANDBOX: Sandbox = Sandbox::new(PATIENT, 1);
        assert_eq!(SANDBOX.run(|| "done".to_owned()), "done");
        assert_eq!(SANDBOX.abandoned.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_panicking_job_gives_empty_text_and_is_not_abandoned() {
        static SANDBOX: Sandbox = Sandbox::new(PATIENT, 1);
        assert_eq!(SANDBOX.run(|| panic!("hostile input")), "");
        assert_eq!(SANDBOX.abandoned.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_slow_job_times_out_and_is_released_when_it_ends() {
        static SANDBOX: Sandbox = Sandbox::new(SHORT, 1);
        let (release, job) = blocked_job();
        assert_eq!(SANDBOX.run(job), "");
        assert_eq!(SANDBOX.abandoned.load(Ordering::SeqCst), 1);
        release.send(()).unwrap();
        wait_until_no_worker_is_abandoned(&SANDBOX);
    }

    #[test]
    fn jobs_are_skipped_while_too_many_workers_are_abandoned() {
        static SANDBOX: Sandbox = Sandbox::new(SHORT, 1);
        let (release, job) = blocked_job();
        assert_eq!(SANDBOX.run(job), "");
        assert_eq!(SANDBOX.run(|| "skipped".to_owned()), "");
        release.send(()).unwrap();
        wait_until_no_worker_is_abandoned(&SANDBOX);
        assert_eq!(SANDBOX.run(|| "resumed".to_owned()), "resumed");
    }
}
