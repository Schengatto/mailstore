#![cfg(unix)]

#[cfg(test)]
mod support;

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use mailstore_store::{ArchiveLock, StoreError, SystemWallClock};
use support::owner_with_pid;

const DEADLINE: Duration = Duration::from_secs(10);

#[cfg(test)]
fn make_fifo(path: &Path) {
    let c_path = CString::new(path.as_os_str().as_bytes()).unwrap();
    let status = unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) };
    assert_eq!(status, 0);
}

#[cfg(test)]
fn acquire_outcome_within_deadline(root: &Path) -> Result<(), StoreError> {
    let (sender, receiver) = mpsc::channel();
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        let outcome = ArchiveLock::acquire(&root, owner_with_pid(1), SystemWallClock);
        sender.send(outcome.map(drop)).ok();
    });
    receiver.recv_timeout(DEADLINE).unwrap()
}

#[test]
fn fifo_lock_is_refused_without_blocking() {
    let root = tempfile::tempdir().unwrap();
    make_fifo(&root.path().join(".lock"));
    let outcome = acquire_outcome_within_deadline(root.path());
    assert!(matches!(outcome, Err(StoreError::UnexpectedEntry)));
}

#[test]
fn symlink_lock_to_regular_file_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("target");
    std::fs::write(&target, b"{}").unwrap();
    std::os::unix::fs::symlink(&target, root.path().join(".lock")).unwrap();
    let outcome = acquire_outcome_within_deadline(root.path());
    assert!(matches!(outcome, Err(StoreError::UnexpectedEntry)));
}

#[test]
fn dangling_symlink_lock_is_refused() {
    let root = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(root.path().join("gone"), root.path().join(".lock")).unwrap();
    let outcome = acquire_outcome_within_deadline(root.path());
    assert!(matches!(outcome, Err(StoreError::UnexpectedEntry)));
}
