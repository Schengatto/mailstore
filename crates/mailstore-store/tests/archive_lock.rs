#[cfg(test)]
mod support;

use mailstore_store::{ArchiveLock, DeviceId, LockOwner, StoreError, SystemWallClock};
use support::{
    FakeWallClock, START_SECONDS, acquire_with, expect_in_use, lock_json, owner_with_pid,
};

#[test]
fn acquire_creates_lock_with_owner_identity() {
    let root = tempfile::tempdir().unwrap();
    let owner = LockOwner::new(DeviceId::generate().unwrap(), 4242);
    let _lock = ArchiveLock::acquire(root.path(), owner, FakeWallClock::starting()).unwrap();
    let json = lock_json(root.path());
    assert_eq!(json["format"], "mailstore-lock");
    assert_eq!(json["version"], 1);
    assert_eq!(json["pid"], 4242);
    assert_eq!(json["device_id"], owner.device_id().to_hex());
    assert_eq!(json["owner_token"].as_str().unwrap().len(), 32);
    assert_eq!(json["acquired_at_ms"], START_SECONDS * 1000);
    assert_eq!(json["heartbeat_at_ms"], START_SECONDS * 1000);
}

#[test]
fn second_acquire_is_refused_while_heartbeat_is_fresh() {
    let root = tempfile::tempdir().unwrap();
    let clock = FakeWallClock::starting();
    let first_owner = owner_with_pid(11);
    let _first = ArchiveLock::acquire(root.path(), first_owner, clock.clone()).unwrap();
    let outcome = ArchiveLock::acquire(root.path(), owner_with_pid(22), clock);
    match outcome {
        Err(StoreError::ArchiveInUse { holder, stale }) => {
            assert!(!stale);
            assert_eq!(holder.pid(), Some(11));
            assert_eq!(holder.device_id(), Some(first_owner.device_id()));
        }
        other => panic!("expected ArchiveInUse, got {:?}", other.err()),
    }
}

#[test]
fn heartbeat_exactly_two_minutes_old_is_not_stale() {
    let root = tempfile::tempdir().unwrap();
    let _first = acquire_with(root.path(), 11, &FakeWallClock::starting());
    let later = FakeWallClock::at_seconds(START_SECONDS + 120);
    let outcome = ArchiveLock::acquire(root.path(), owner_with_pid(22), later);
    assert_eq!(expect_in_use(outcome), (11, false));
}

#[test]
fn heartbeat_older_than_two_minutes_is_stale() {
    let root = tempfile::tempdir().unwrap();
    let _first = acquire_with(root.path(), 11, &FakeWallClock::starting());
    let later = FakeWallClock::at_seconds(START_SECONDS + 121);
    let outcome = ArchiveLock::acquire(root.path(), owner_with_pid(22), later);
    assert_eq!(expect_in_use(outcome), (11, true));
}

#[test]
fn future_heartbeat_is_not_stale() {
    let root = tempfile::tempdir().unwrap();
    let _first = acquire_with(root.path(), 11, &FakeWallClock::starting());
    let earlier = FakeWallClock::at_seconds(START_SECONDS - 600);
    let outcome = ArchiveLock::acquire(root.path(), owner_with_pid(22), earlier);
    assert_eq!(expect_in_use(outcome), (11, false));
}

#[test]
fn garbage_lock_is_reported_as_unreadable_holder() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join(".lock"), b"not a lock").unwrap();
    let outcome = ArchiveLock::acquire(root.path(), owner_with_pid(1), SystemWallClock);
    match outcome {
        Err(StoreError::ArchiveInUse { holder, stale }) => {
            assert!(!holder.is_readable());
            assert_eq!(holder.pid(), None);
            assert!(!stale);
        }
        other => panic!("expected ArchiveInUse, got {:?}", other.err()),
    }
    assert_eq!(
        std::fs::read(root.path().join(".lock")).unwrap(),
        b"not a lock"
    );
}

#[test]
fn oversize_lock_is_reported_as_unreadable_holder() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join(".lock"), vec![b' '; 100_000]).unwrap();
    let outcome = ArchiveLock::acquire(root.path(), owner_with_pid(1), SystemWallClock);
    assert!(matches!(
        outcome,
        Err(StoreError::ArchiveInUse { holder, .. }) if !holder.is_readable()
    ));
}

#[test]
fn acquire_sweeps_blob_temp_files_and_lock_leftovers() {
    let root = tempfile::tempdir().unwrap();
    let shard = root.path().join("blobs").join("aa");
    std::fs::create_dir_all(&shard).unwrap();
    let stored_blob = shard.join("blob.msb");
    std::fs::write(&stored_blob, b"kept").unwrap();
    let blob_leftover = root.path().join("blobs").join("tmp-x.partial");
    let lock_leftover = root.path().join(".lock-y.partial");
    let unrelated = root.path().join("notes.txt");
    for path in [&blob_leftover, &lock_leftover, &unrelated] {
        std::fs::write(path, b"x").unwrap();
    }
    let _lock = acquire_with(root.path(), 1, &FakeWallClock::starting());
    assert!(!blob_leftover.exists());
    assert!(!lock_leftover.exists());
    assert!(stored_blob.exists());
    assert!(unrelated.exists());
}

#[test]
fn acquire_on_missing_root_is_archive_unavailable() {
    let root = tempfile::tempdir().unwrap();
    let outcome = ArchiveLock::acquire(
        &root.path().join("gone"),
        owner_with_pid(1),
        SystemWallClock,
    );
    assert!(matches!(outcome, Err(StoreError::ArchiveUnavailable)));
}

#[test]
fn sweep_error_releases_the_lock_and_is_returned() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("blobs"), b"not a directory").unwrap();
    let outcome = ArchiveLock::acquire(root.path(), owner_with_pid(1), SystemWallClock);
    assert!(matches!(outcome, Err(StoreError::UnexpectedEntry)));
    assert!(!root.path().join(".lock").exists());
}

#[test]
fn acquire_leaves_no_temp_files_behind() {
    let root = tempfile::tempdir().unwrap();
    let _lock = acquire_with(root.path(), 1, &FakeWallClock::starting());
    let names: Vec<_> = std::fs::read_dir(root.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from(".lock")]);
}
