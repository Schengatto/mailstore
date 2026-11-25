use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use mailstore_store::{ArchiveLock, DeviceId, LockOwner, StoreError, SystemWallClock};

const ROOT_VARIABLE: &str = "MAILSTORE_LOCK_CHILD_ROOT";
const HELD_MARKER: &str = "held";
const READY_TIMEOUT: Duration = Duration::from_secs(30);

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn forward_lines(stdout: ChildStdout) -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    receiver
}

fn wait_for_marker(lines: &Receiver<String>) {
    let deadline = Instant::now() + READY_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match lines.recv_timeout(remaining) {
            Ok(line) if line.contains(HELD_MARKER) => return,
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => panic!("child did not report the held lock in time"),
            Err(RecvTimeoutError::Disconnected) => panic!("child exited before holding the lock"),
        }
    }
}

#[cfg(test)]
fn spawn_holder(root: &Path) -> ChildGuard {
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "lock_holder_child",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ROOT_VARIABLE, root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    ChildGuard(child)
}

#[test]
fn lock_holder_child() {
    let Some(root) = std::env::var_os(ROOT_VARIABLE) else {
        return;
    };
    let owner = LockOwner::current(DeviceId::generate().unwrap());
    let lock = ArchiveLock::acquire(Path::new(&root), owner, SystemWallClock).unwrap();
    println!("{HELD_MARKER}");
    std::io::stdout().flush().unwrap();
    let mut remaining_input = Vec::new();
    std::io::stdin().read_to_end(&mut remaining_input).unwrap();
    lock.release().unwrap();
}

#[test]
fn second_process_is_refused_while_first_holds_the_lock() {
    let root = tempfile::tempdir().unwrap();
    let mut child = spawn_holder(root.path());
    let lines = forward_lines(child.0.stdout.take().unwrap());
    wait_for_marker(&lines);

    let owner = LockOwner::current(DeviceId::generate().unwrap());
    match ArchiveLock::acquire(root.path(), owner, SystemWallClock) {
        Err(StoreError::ArchiveInUse { holder, stale }) => {
            assert!(!stale);
            assert_eq!(holder.pid(), Some(child.0.id()));
        }
        other => panic!("expected ArchiveInUse, got {:?}", other.err()),
    }

    drop(child.0.stdin.take());
    assert!(child.0.wait().unwrap().success());
    let _lock = ArchiveLock::acquire(root.path(), owner, SystemWallClock).unwrap();
}
