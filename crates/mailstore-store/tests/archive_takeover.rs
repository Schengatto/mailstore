#[cfg(test)]
mod support;

use std::path::Path;
use std::time::{Duration, SystemTime};

use mailstore_store::{ArchiveLock, LockHolder, StoreError};
use support::{FakeWallClock, START_SECONDS, acquire_with, owner_with_pid};

fn observe(root: &Path, clock: &FakeWallClock) -> (LockHolder, bool) {
    match ArchiveLock::acquire(root, owner_with_pid(900), clock.clone()) {
        Err(StoreError::ArchiveInUse { holder, stale }) => (*holder, stale),
        other => panic!("expected ArchiveInUse, got {:?}", other.err()),
    }
}

fn expect_refused(outcome: Result<ArchiveLock<FakeWallClock>, StoreError>) -> LockHolder {
    match outcome {
        Err(StoreError::ArchiveInUse { holder, .. }) => *holder,
        other => panic!("expected ArchiveInUse, got {:?}", other.err()),
    }
}

fn clock_after_stale_window() -> FakeWallClock {
    FakeWallClock::at_seconds(START_SECONDS + 121)
}

#[test]
fn take_over_of_fresh_lock_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let _first = acquire_with(root.path(), 11, &FakeWallClock::starting());
    let observer = FakeWallClock::starting();
    let (observed, stale) = observe(root.path(), &observer);
    assert!(!stale);
    let before = std::fs::read(root.path().join(".lock")).unwrap();
    let outcome = ArchiveLock::take_over(root.path(), owner_with_pid(22), observer, &observed);
    assert_eq!(expect_refused(outcome).pid(), Some(11));
    assert_eq!(std::fs::read(root.path().join(".lock")).unwrap(), before);
}

#[test]
fn take_over_of_stale_lock_succeeds_and_old_holder_loses() {
    let root = tempfile::tempdir().unwrap();
    let mut old = acquire_with(root.path(), 11, &FakeWallClock::starting());
    let later = clock_after_stale_window();
    let (observed, stale) = observe(root.path(), &later);
    assert!(stale);
    let new = ArchiveLock::take_over(root.path(), owner_with_pid(22), later, &observed).unwrap();
    assert!(matches!(old.refresh(), Err(StoreError::ArchiveLockLost)));
    old.release().unwrap();
    assert!(root.path().join(".lock").exists());
    new.ensure_held().unwrap();
    assert_eq!(support::lock_json(root.path())["pid"], 22);
}

#[test]
fn take_over_is_refused_when_holder_refreshed_after_observation() {
    let root = tempfile::tempdir().unwrap();
    let old_clock = FakeWallClock::starting();
    let mut old = acquire_with(root.path(), 11, &old_clock);
    let later = clock_after_stale_window();
    let (observed, stale) = observe(root.path(), &later);
    assert!(stale);
    old_clock.advance(Duration::from_secs(121));
    old.refresh().unwrap();
    later.advance(Duration::from_secs(300));
    let outcome = ArchiveLock::take_over(root.path(), owner_with_pid(22), later, &observed);
    assert_eq!(expect_refused(outcome).pid(), Some(11));
    old.ensure_held().unwrap();
    old.refresh().unwrap();
}

#[test]
fn take_over_of_missing_lock_acquires() {
    let root = tempfile::tempdir().unwrap();
    let first = acquire_with(root.path(), 11, &FakeWallClock::starting());
    let (observed, _) = observe(root.path(), &FakeWallClock::starting());
    first.release().unwrap();
    let outcome = ArchiveLock::take_over(
        root.path(),
        owner_with_pid(22),
        FakeWallClock::starting(),
        &observed,
    );
    let new = outcome.unwrap();
    new.ensure_held().unwrap();
    assert_eq!(support::lock_json(root.path())["pid"], 22);
}

#[test]
fn unreadable_lock_is_reported_as_unknown_holder() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join(".lock"), b"\xff\xfe not json").unwrap();
    let (holder, stale) = observe(root.path(), &FakeWallClock::starting());
    assert!(!holder.is_readable());
    assert_eq!(holder.device_id(), None);
    assert_eq!(holder.pid(), None);
    assert!(!stale);
}

#[test]
fn unreadable_lock_staleness_follows_file_mtime_and_can_be_taken_over() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join(".lock"), b"garbage").unwrap();
    let in_ten_minutes = FakeWallClock::at_seconds(0);
    in_ten_minutes.set(SystemTime::now() + Duration::from_secs(600));
    let (observed, stale) = observe(root.path(), &in_ten_minutes);
    assert!(stale);
    assert!(!observed.is_readable());
    let lock =
        ArchiveLock::take_over(root.path(), owner_with_pid(22), in_ten_minutes, &observed).unwrap();
    lock.ensure_held().unwrap();
    assert_eq!(support::lock_json(root.path())["pid"], 22);
}

#[test]
fn oversized_lock_is_unreadable() {
    let root = tempfile::tempdir().unwrap();
    let first = acquire_with(root.path(), 11, &FakeWallClock::starting());
    let mut padded = std::fs::read(root.path().join(".lock")).unwrap();
    padded.resize(5000, b' ');
    std::fs::write(root.path().join(".lock"), padded).unwrap();
    let (holder, _) = observe(root.path(), &FakeWallClock::starting());
    assert!(!holder.is_readable());
    assert_eq!(holder.pid(), None);
    assert!(matches!(first.ensure_held(), Ok(())));
}

#[test]
fn take_over_sweeps_blob_temp_files() {
    let root = tempfile::tempdir().unwrap();
    let _old = acquire_with(root.path(), 11, &FakeWallClock::starting());
    let blobs = root.path().join("blobs");
    std::fs::create_dir_all(&blobs).unwrap();
    let blob_leftover = blobs.join("tmp-x.partial");
    let lock_leftover = root.path().join(".lock-y.partial");
    std::fs::write(&blob_leftover, b"x").unwrap();
    std::fs::write(&lock_leftover, b"x").unwrap();
    let later = clock_after_stale_window();
    let (observed, _) = observe(root.path(), &later);
    let _new = ArchiveLock::take_over(root.path(), owner_with_pid(22), later, &observed).unwrap();
    assert!(!blob_leftover.exists());
    assert!(!lock_leftover.exists());
}
