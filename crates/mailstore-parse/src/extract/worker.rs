use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

const WORKER_STACK_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Default)]
pub(super) struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub(super) fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub(super) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

pub(super) struct Sandbox {
    workers: AtomicUsize,
    max_workers: usize,
    timeout: Duration,
}

impl Sandbox {
    pub(super) const fn new(timeout: Duration, max_workers: usize) -> Self {
        Self {
            workers: AtomicUsize::new(0),
            max_workers,
            timeout,
        }
    }

    #[cfg(test)]
    fn run(&'static self, job: impl FnOnce(CancelFlag) -> String + Send + 'static) -> String {
        self.run_within(self.timeout, job)
    }

    pub(super) fn run_within(
        &'static self,
        time_limit: Duration,
        job: impl FnOnce(CancelFlag) -> String + Send + 'static,
    ) -> String {
        let Some(seat) = self.claim_seat() else {
            return String::new();
        };
        let cancel = CancelFlag::default();
        let watched = cancel.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        let spawned = thread::Builder::new()
            .name("attachment-text".to_owned())
            .stack_size(WORKER_STACK_BYTES)
            .spawn(move || {
                let held_seat = seat;
                let text = job(watched);
                drop(held_seat);
                sender.send(text)
            });
        if spawned.is_err() {
            return String::new();
        }
        let received = receiver.recv_timeout(self.timeout.min(time_limit));
        if received == Err(RecvTimeoutError::Timeout) {
            cancel.cancel();
        }
        received.unwrap_or_default()
    }

    fn claim_seat(&'static self) -> Option<Seat> {
        self.workers
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |workers| {
                (workers < self.max_workers).then_some(workers + 1)
            })
            .ok()
            .map(|_| Seat { sandbox: self })
    }
}

struct Seat {
    sandbox: &'static Sandbox,
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.sandbox.workers.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{CancelFlag, Sandbox};

    const SHORT: Duration = Duration::from_millis(50);
    const PATIENT: Duration = Duration::from_secs(10);

    fn blocked_job() -> (
        mpsc::Sender<()>,
        impl FnOnce(CancelFlag) -> String + Send + 'static,
    ) {
        let (release, gate) = mpsc::channel::<()>();
        let job = move |_: CancelFlag| {
            let _ = gate.recv();
            "late".to_owned()
        };
        (release, job)
    }

    fn wait_until_idle(sandbox: &Sandbox) {
        let deadline = Instant::now() + PATIENT;
        while sandbox.workers.load(Ordering::SeqCst) > 0 {
            assert!(Instant::now() < deadline, "worker never left");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_finished_job_returns_its_text_and_frees_its_seat() {
        static SANDBOX: Sandbox = Sandbox::new(PATIENT, 1);
        assert_eq!(SANDBOX.run(|_| "done".to_owned()), "done");
        assert_eq!(SANDBOX.workers.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_panicking_job_gives_empty_text_and_frees_its_seat() {
        static SANDBOX: Sandbox = Sandbox::new(PATIENT, 1);
        assert_eq!(SANDBOX.run(|_| panic!("hostile input")), "");
        assert_eq!(SANDBOX.workers.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_timed_out_job_keeps_its_seat_until_it_ends() {
        static SANDBOX: Sandbox = Sandbox::new(SHORT, 1);
        let (release, job) = blocked_job();
        assert_eq!(SANDBOX.run(job), "");
        assert_eq!(SANDBOX.run(|_| "skipped".to_owned()), "");
        release.send(()).unwrap();
        wait_until_idle(&SANDBOX);
        assert_eq!(SANDBOX.run(|_| "resumed".to_owned()), "resumed");
    }

    #[test]
    fn a_caller_can_wait_less_than_the_sandbox_timeout() {
        static SANDBOX: Sandbox = Sandbox::new(PATIENT, 1);
        let (release, job) = blocked_job();
        let started = Instant::now();

        assert_eq!(SANDBOX.run_within(SHORT, job), "");

        assert!(started.elapsed() < PATIENT);
        release.send(()).unwrap();
        wait_until_idle(&SANDBOX);
    }

    #[test]
    fn a_timed_out_job_is_told_to_stop() {
        static SANDBOX: Sandbox = Sandbox::new(SHORT, 1);
        let text = SANDBOX.run(|cancel| {
            while !cancel.is_cancelled() {
                thread::sleep(Duration::from_millis(5));
            }
            "stopped".to_owned()
        });
        assert_eq!(text, "");
        wait_until_idle(&SANDBOX);
    }

    #[test]
    fn running_workers_count_against_the_limit() {
        static SANDBOX: Sandbox = Sandbox::new(PATIENT, 1);
        let (release, job) = blocked_job();
        let first = thread::spawn(|| SANDBOX.run(job));
        while SANDBOX.workers.load(Ordering::SeqCst) == 0 {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(SANDBOX.run(|_| "skipped".to_owned()), "");
        release.send(()).unwrap();
        assert_eq!(first.join().unwrap(), "late");
    }
}
