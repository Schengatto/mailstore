#[cfg(test)]
mod support;

use std::time::Duration;

use mailstore_store::{ArchiveLock, StoreError, WallClock};
use support::{FakeWallClock, START_SECONDS, acquire_with, lock_json};

#[test]
fn refresh_moves_the_heartbeat_forward() {
    let root = tempfile::tempdir().unwrap();
    let clock = FakeWallClock::starting();
    let mut lock = acquire_with(root.path(), 1, &clock);
    clock.advance(Duration::from_secs(30));
    lock.refresh().unwrap();
    let json = lock_json(root.path());
    assert_eq!(json["heartbeat_at_ms"], (START_SECONDS + 30) * 1000);
    assert_eq!(json["acquired_at_ms"], START_SECONDS * 1000);
    assert_eq!(lock.heartbeat_at(), clock.now());
}

#[test]
fn owner_is_the_acquiring_owner() {
    let root = tempfile::tempdir().unwrap();
    let owner = support::owner_with_pid(77);
    let lock = ArchiveLock::acquire(root.path(), owner, FakeWallClock::starting()).unwrap();
    assert_eq!(lock.owner(), owner);
}

#[test]
fn ensure_held_fails_two_minutes_after_last_confirmed_heartbeat() {
    let root = tempfile::tempdir().unwrap();
    let clock = FakeWallClock::starting();
    let lock = acquire_with(root.path(), 1, &clock);
    clock.advance(Duration::from_secs(119));
    assert!(lock.ensure_held().is_ok());
    clock.advance(Duration::from_secs(2));
    assert!(matches!(
        lock.ensure_held(),
        Err(StoreError::ArchiveLockLost)
    ));
}

#[test]
fn refresh_after_lock_file_deleted_reports_lost() {
    let root = tempfile::tempdir().unwrap();
    let clock = FakeWallClock::starting();
    let mut lock = acquire_with(root.path(), 1, &clock);
    std::fs::remove_file(root.path().join(".lock")).unwrap();
    assert!(matches!(lock.refresh(), Err(StoreError::ArchiveLockLost)));
    assert!(!root.path().join(".lock").exists());
    assert!(matches!(lock.refresh(), Err(StoreError::ArchiveLockLost)));
    assert!(matches!(
        lock.ensure_held(),
        Err(StoreError::ArchiveLockLost)
    ));
}

#[test]
fn refresh_after_foreign_lock_reports_lost_and_keeps_file() {
    let root = tempfile::tempdir().unwrap();
    let clock = FakeWallClock::starting();
    let mut lock = acquire_with(root.path(), 1, &clock);
    std::fs::remove_file(root.path().join(".lock")).unwrap();
    let _foreign = acquire_with(root.path(), 2, &clock);
    let foreign_content = std::fs::read(root.path().join(".lock")).unwrap();
    assert!(matches!(lock.refresh(), Err(StoreError::ArchiveLockLost)));
    assert_eq!(
        std::fs::read(root.path().join(".lock")).unwrap(),
        foreign_content
    );
}

#[test]
fn refresh_with_missing_drive_keeps_the_lock_and_recovers_when_it_returns() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("archive");
    let unplugged = parent.path().join("unplugged");
    std::fs::create_dir(&root).unwrap();
    let clock = FakeWallClock::starting();
    let mut lock = acquire_with(&root, 1, &clock);
    std::fs::rename(&root, &unplugged).unwrap();
    clock.advance(Duration::from_secs(30));
    assert!(matches!(
        lock.refresh(),
        Err(StoreError::ArchiveUnavailable)
    ));
    assert!(lock.ensure_held().is_ok());
    std::fs::rename(&unplugged, &root).unwrap();
    lock.refresh().unwrap();
    assert_eq!(
        lock_json(&root)["heartbeat_at_ms"],
        (START_SECONDS + 30) * 1000
    );
    assert_eq!(lock.heartbeat_at(), clock.now());
}

#[test]
fn refresh_after_unreadable_lock_reports_lost_and_keeps_file() {
    let root = tempfile::tempdir().unwrap();
    let mut lock = acquire_with(root.path(), 1, &FakeWallClock::starting());
    std::fs::write(root.path().join(".lock"), b"garbage").unwrap();
    assert!(matches!(lock.refresh(), Err(StoreError::ArchiveLockLost)));
    assert_eq!(
        std::fs::read(root.path().join(".lock")).unwrap(),
        b"garbage"
    );
}

#[test]
fn release_removes_own_lock() {
    let root = tempfile::tempdir().unwrap();
    let lock = acquire_with(root.path(), 1, &FakeWallClock::starting());
    lock.release().unwrap();
    assert!(!root.path().join(".lock").exists());
}

#[test]
fn drop_releases_lock() {
    let root = tempfile::tempdir().unwrap();
    let clock = FakeWallClock::starting();
    drop(acquire_with(root.path(), 1, &clock));
    assert!(!root.path().join(".lock").exists());
    let _again = acquire_with(root.path(), 2, &clock);
}

#[test]
fn release_keeps_foreign_lock() {
    let root = tempfile::tempdir().unwrap();
    let clock = FakeWallClock::starting();
    let first = acquire_with(root.path(), 1, &clock);
    std::fs::remove_file(root.path().join(".lock")).unwrap();
    let _foreign = acquire_with(root.path(), 2, &clock);
    first.release().unwrap();
    assert_eq!(lock_json(root.path())["pid"], 2);
}

#[test]
fn failed_acquire_does_not_remove_the_holders_lock() {
    let root = tempfile::tempdir().unwrap();
    let clock = FakeWallClock::starting();
    let _holder = acquire_with(root.path(), 1, &clock);
    assert!(ArchiveLock::acquire(root.path(), support::owner_with_pid(2), clock).is_err());
    assert_eq!(lock_json(root.path())["pid"], 1);
}

#[test]
fn release_in_place_removes_the_lock_file_and_stops_refreshes() {
    let root = tempfile::tempdir().unwrap();
    let clock = FakeWallClock::starting();
    let mut lock = acquire_with(root.path(), 1, &clock);
    lock.release_in_place().unwrap();
    assert!(!root.path().join(".lock").exists());
    assert!(matches!(lock.refresh(), Err(StoreError::ArchiveLockLost)));
    assert!(!root.path().join(".lock").exists());
    let _next = acquire_with(root.path(), 2, &clock);
}
