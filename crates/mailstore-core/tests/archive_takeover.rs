#[cfg(test)]
mod support;

use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mailstore_core::{
    CoreError, LockHolder, OpenCredential, OpenRequest, PreparedArchive, Protection, RootSource,
    maintenance,
};
use mailstore_store::StoreError;
use support::archive::{create_archive, fake_clock_session, test_owner};
use tempfile::TempDir;

const FOREIGN_DEVICE: &str = "0123456789abcdef0123456789abcdef";
const FOREIGN_TOKEN: &str = "fedcba9876543210fedcba9876543210";
const LONG_AGO_MS: u64 = 1_000;
const LOCK_LOST_DEADLINE: Duration = Duration::from_secs(90);
const POLL_STEP: Duration = Duration::from_millis(250);

#[cfg(test)]
fn write_foreign_lock(root: &Path, heartbeat_at_ms: u64) {
    let record = format!(
        "{{\"format\":\"mailstore-lock\",\"version\":1,\"device_id\":\"{FOREIGN_DEVICE}\",\
         \"pid\":4242,\"owner_token\":\"{FOREIGN_TOKEN}\",\"acquired_at_ms\":{LONG_AGO_MS},\
         \"heartbeat_at_ms\":{heartbeat_at_ms}}}\n"
    );
    std::fs::write(root.join(".lock"), record).unwrap();
}

#[cfg(test)]
fn now_ms() -> u64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    u64::try_from(elapsed.as_millis()).unwrap()
}

#[cfg(test)]
fn open_with_takeover(
    root: &Path,
    takeover: Option<&LockHolder>,
) -> Result<PreparedArchive, CoreError> {
    PreparedArchive::open(OpenRequest {
        root: RootSource::Picked(root),
        owner: test_owner(),
        credential: OpenCredential::None,
        takeover,
    })
}

#[cfg(test)]
fn observed_holder(root: &Path) -> (LockHolder, bool) {
    match open_with_takeover(root, None) {
        Err(CoreError::Store(StoreError::ArchiveInUse { holder, stale })) => (*holder, stale),
        other => panic!("expected ArchiveInUse, got {:?}", other.err()),
    }
}

#[cfg(test)]
fn archive_with_foreign_lock(heartbeat_at_ms: u64) -> TempDir {
    let root = TempDir::new().unwrap();
    drop(create_archive(root.path(), Protection::Plaintext));
    write_foreign_lock(root.path(), heartbeat_at_ms);
    root
}

#[cfg(test)]
fn lock_text(root: &Path) -> String {
    std::fs::read_to_string(root.join(".lock")).unwrap()
}

#[test]
fn stale_foreign_lock_is_taken_over_with_the_noted_holder() {
    let root = archive_with_foreign_lock(LONG_AGO_MS);
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let (holder, stale) = observed_holder(root.path());
    assert!(stale);
    session.note_in_use(root.path(), holder);

    let noted = session.takeover_holder(root.path());
    let prepared = open_with_takeover(root.path(), noted.as_ref()).unwrap();

    assert!(!lock_text(root.path()).contains(FOREIGN_TOKEN));
    session.install(prepared);
    assert!(session.archive().unwrap().ensure_writable().is_ok());
}

#[test]
fn fresh_foreign_lock_is_refused_even_with_a_noted_holder() {
    let root = archive_with_foreign_lock(now_ms());
    let (holder, stale) = observed_holder(root.path());
    assert!(!stale);
    let before = lock_text(root.path());

    let outcome = open_with_takeover(root.path(), Some(&holder));

    assert!(matches!(
        outcome.map(|_| ()),
        Err(CoreError::Store(StoreError::ArchiveInUse {
            stale: false,
            ..
        }))
    ));
    assert_eq!(lock_text(root.path()), before);
}

#[test]
fn takeover_holder_requires_a_noted_holder_for_the_same_root() {
    let root = archive_with_foreign_lock(LONG_AGO_MS);
    let other_root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    assert!(session.takeover_holder(root.path()).is_none());
    let (holder, _stale) = observed_holder(root.path());

    session.note_in_use(root.path(), holder.clone());

    assert_eq!(session.takeover_holder(root.path()), Some(holder));
    assert!(session.takeover_holder(other_root.path()).is_none());
}

#[test]
fn installing_an_archive_discards_the_noted_holder() {
    let root = archive_with_foreign_lock(LONG_AGO_MS);
    let fresh_root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let (holder, _stale) = observed_holder(root.path());
    session.note_in_use(root.path(), holder);

    let (prepared, _code) = create_archive(fresh_root.path(), Protection::Plaintext);
    session.install(prepared);

    assert!(session.takeover_holder(root.path()).is_none());
}

#[test]
fn lock_replaced_by_a_foreign_owner_stops_being_writable_and_blocks_vacuum() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let (prepared, _code) = create_archive(root.path(), Protection::Plaintext);
    session.install(prepared);
    write_foreign_lock(root.path(), now_ms());

    let deadline = Instant::now() + LOCK_LOST_DEADLINE;
    let outcome = loop {
        let outcome = session.archive().unwrap().ensure_writable();
        if outcome.is_err() || Instant::now() >= deadline {
            break outcome;
        }
        std::thread::sleep(POLL_STEP);
    };

    assert!(matches!(
        outcome,
        Err(CoreError::Store(StoreError::ArchiveLockLost))
    ));
    let vacuum = maintenance::vacuum(&session.archive().unwrap());
    assert!(matches!(
        vacuum,
        Err(CoreError::Store(StoreError::ArchiveLockLost))
    ));
}
