#[cfg(test)]
mod support;

use std::path::Path;
use std::time::Duration;

use mailstore_core::{
    CoreError, IdleTimeout, InputField, OpenCredential, OpenRequest, PreparedArchive, Protection,
    RootSource, resolve_archive_root,
};
use mailstore_store::{CATALOG_FILE, StoreError, VAULT_FILE};
use mailstore_vault::{RecoveryCode, VaultError, VaultMode};
use secrecy::{ExposeSecret, SecretString};
use support::TEST_PARAMS;
use support::archive::{create_archive, fake_clock_session, test_owner};
use tempfile::TempDir;

const LOCK_FILE: &str = ".lock";

#[cfg(test)]
fn password() -> SecretString {
    SecretString::from("correct horse")
}

#[cfg(test)]
fn open_with(root: &Path, credential: OpenCredential<'_>) -> Result<PreparedArchive, CoreError> {
    open_from(RootSource::Picked(root), credential)
}

#[cfg(test)]
fn open_from(
    root: RootSource<'_>,
    credential: OpenCredential<'_>,
) -> Result<PreparedArchive, CoreError> {
    PreparedArchive::open(OpenRequest {
        root,
        owner: test_owner(),
        credential,
        takeover: None,
    })
}

#[cfg(test)]
fn lock_file_exists(root: &Path) -> bool {
    root.join(LOCK_FILE).exists()
}

#[cfg(test)]
fn create_encrypted(root: &Path) -> (PreparedArchive, RecoveryCode) {
    let password = password();
    let (prepared, code) = create_archive(root, Protection::Password(&password, TEST_PARAMS));
    (
        prepared,
        code.expect("encrypted creation returns a recovery code"),
    )
}

#[cfg(test)]
fn error_of(result: Result<PreparedArchive, CoreError>) -> CoreError {
    result.map(|_| ()).unwrap_err()
}

#[test]
fn create_encrypted_returns_a_recovery_code() {
    let root = TempDir::new().unwrap();

    let (_prepared, code) = create_encrypted(root.path());

    assert!(!code.to_printable().expose_secret().is_empty());
    assert!(root.path().join("vault.json").is_file());
    assert!(lock_file_exists(root.path()));
}

#[test]
fn create_plaintext_returns_no_recovery_code() {
    let root = TempDir::new().unwrap();

    let (_prepared, code) = create_archive(root.path(), Protection::Plaintext);

    assert!(code.is_none());
}

#[test]
fn create_on_an_existing_archive_is_refused() {
    let root = TempDir::new().unwrap();
    drop(create_archive(root.path(), Protection::Plaintext));

    let result = PreparedArchive::create(root.path(), test_owner(), Protection::Plaintext);

    assert!(matches!(
        result.map(|_| ()),
        Err(CoreError::ArchiveNotEmpty)
    ));
}

#[test]
fn create_tolerates_unrelated_files() {
    let root = TempDir::new().unwrap();
    std::fs::write(root.path().join("notes.txt"), b"keep me").unwrap();

    let (_prepared, code) = create_archive(root.path(), Protection::Plaintext);

    assert!(code.is_none());
    assert!(root.path().join("notes.txt").is_file());
}

#[test]
fn open_with_password_succeeds_after_release() {
    let root = TempDir::new().unwrap();
    drop(create_encrypted(root.path()));

    let opened = open_with(root.path(), OpenCredential::Password(&password()));

    assert!(opened.is_ok());
}

#[test]
fn open_with_recovery_code_succeeds() {
    let root = TempDir::new().unwrap();
    let (created, code) = create_encrypted(root.path());
    drop(created);

    let opened = open_with(root.path(), OpenCredential::RecoveryCode(&code));

    assert!(opened.is_ok());
}

#[test]
fn wrong_password_fails_and_releases_the_lock() {
    let root = TempDir::new().unwrap();
    drop(create_encrypted(root.path()));
    let wrong = SecretString::from("wrong horse");

    let error = error_of(open_with(root.path(), OpenCredential::Password(&wrong)));

    assert!(matches!(
        error,
        CoreError::Vault(VaultError::InvalidCredentials)
    ));
    assert!(!lock_file_exists(root.path()));
}

#[test]
fn encrypted_archive_without_credential_requires_one() {
    let root = TempDir::new().unwrap();
    drop(create_encrypted(root.path()));

    let error = error_of(open_with(root.path(), OpenCredential::None));

    assert!(matches!(error, CoreError::CredentialRequired));
    assert!(!lock_file_exists(root.path()));
}

#[test]
fn plaintext_archive_rejects_a_credential() {
    let root = TempDir::new().unwrap();
    drop(create_archive(root.path(), Protection::Plaintext));

    let error = error_of(open_with(
        root.path(),
        OpenCredential::Password(&password()),
    ));

    assert!(matches!(
        error,
        CoreError::InvalidInput(InputField::Credential)
    ));
}

#[test]
fn open_while_another_owner_holds_the_lock_reports_in_use() {
    let root = TempDir::new().unwrap();
    let (_held, _code) = create_encrypted(root.path());

    let error = error_of(open_with(
        root.path(),
        OpenCredential::Password(&password()),
    ));

    assert!(matches!(
        error,
        CoreError::Store(StoreError::ArchiveInUse { stale: false, .. })
    ));
    assert!(lock_file_exists(root.path()));
}

#[test]
fn lock_removes_the_lock_file_and_keeps_the_remembered_archive() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let (prepared, _code) = create_encrypted(root.path());
    let ticket = session.begin_open().unwrap();
    session.install(ticket, prepared).unwrap();

    session.lock().unwrap();

    assert!(!lock_file_exists(root.path()));
    let remembered = session.remembered().unwrap();
    assert_eq!(
        remembered.root(),
        resolve_archive_root(root.path()).unwrap()
    );
    assert_eq!(remembered.mode(), VaultMode::Encrypted);
    assert!(matches!(session.archive(), Err(CoreError::VaultLocked)));
}

#[test]
fn reopen_through_the_remembered_archive() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let (prepared, _code) = create_encrypted(root.path());
    let ticket = session.begin_open().unwrap();
    session.install(ticket, prepared).unwrap();
    session.lock().unwrap();
    let remembered_root = session.remembered().unwrap().root().to_path_buf();

    let ticket = session.begin_open().unwrap();
    let reopened = open_from(
        RootSource::Resolved(&remembered_root),
        OpenCredential::Password(&password()),
    )
    .unwrap();
    session.install(ticket, reopened).unwrap();

    let access = session.archive().unwrap();
    assert_eq!(access.root(), resolve_archive_root(root.path()).unwrap());
    assert_eq!(access.header().mode(), VaultMode::Encrypted);
    access.ensure_writable().unwrap();
    access.catalog().unwrap();
}

#[test]
fn begin_open_releases_the_current_archive_so_the_same_root_reopens() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let (prepared, _code) = create_archive(root.path(), Protection::Plaintext);
    let ticket = session.begin_open().unwrap();
    session.install(ticket, prepared).unwrap();

    session.begin_open().unwrap();

    assert!(!lock_file_exists(root.path()));
    assert!(open_with(root.path(), OpenCredential::None).is_ok());
}

#[test]
fn idle_timeout_releases_the_lock() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, clock) = fake_clock_session(scratch.path());
    let (prepared, _code) = create_archive(root.path(), Protection::Plaintext);
    let ticket = session.begin_open().unwrap();
    session.install(ticket, prepared).unwrap();
    session.set_idle_timeout(IdleTimeout::After(Duration::from_secs(60)));

    clock.advance(Duration::from_secs(60));

    assert!(matches!(session.archive(), Err(CoreError::VaultLocked)));
    assert!(!lock_file_exists(root.path()));
}

#[test]
fn catalog_side_entry_blocks_creation_and_allows_a_retry_once_removed() {
    let root = TempDir::new().unwrap();
    let blocker = root.path().join(format!("{CATALOG_FILE}-journal"));
    std::fs::create_dir(&blocker).unwrap();

    let failed = PreparedArchive::create(root.path(), test_owner(), Protection::Plaintext);

    assert!(matches!(failed, Err(CoreError::ArchiveNotEmpty)));
    assert!(!root.path().join(VAULT_FILE).exists());
    assert!(!lock_file_exists(root.path()));
    std::fs::remove_dir(&blocker).unwrap();
    assert!(PreparedArchive::create(root.path(), test_owner(), Protection::Plaintext).is_ok());
}

#[test]
fn pre_existing_catalog_side_files_are_left_in_place() {
    for suffix in ["-journal", "-wal", "-shm"] {
        let root = TempDir::new().unwrap();
        let side_file = root.path().join(format!("{CATALOG_FILE}{suffix}"));
        std::fs::write(&side_file, b"foreign").unwrap();

        let failed = PreparedArchive::create(root.path(), test_owner(), Protection::Plaintext);

        assert!(matches!(failed, Err(CoreError::ArchiveNotEmpty)));
        assert_eq!(std::fs::read(&side_file).unwrap(), b"foreign");
        assert!(!root.path().join(VAULT_FILE).exists());
    }
}

#[test]
fn installing_over_an_open_archive_releases_its_lock() {
    let first_root = TempDir::new().unwrap();
    let second_root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let (first, _code) = create_archive(first_root.path(), Protection::Plaintext);
    let ticket = session.begin_open().unwrap();
    session.install(ticket, first).unwrap();

    let (second, _code) = create_archive(second_root.path(), Protection::Plaintext);
    let ticket = session.begin_open().unwrap();
    session.install(ticket, second).unwrap();

    assert!(!lock_file_exists(first_root.path()));
    assert!(lock_file_exists(second_root.path()));
}

#[test]
fn lock_during_an_open_leaves_the_session_locked_and_releases_the_archive() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let ticket = session.begin_open().unwrap();
    let (prepared, _code) = create_archive(root.path(), Protection::Plaintext);

    session.lock().unwrap();
    let result = session.install(ticket, prepared);

    assert!(matches!(result, Err(CoreError::VaultLocked)));
    assert!(session.is_locked());
    assert!(matches!(session.archive(), Err(CoreError::VaultLocked)));
    assert!(session.remembered().is_none());
    assert!(!lock_file_exists(root.path()));
}

#[test]
fn lock_during_an_open_of_a_running_session_keeps_it_locked() {
    let first_root = TempDir::new().unwrap();
    let second_root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let (first, _code) = create_archive(first_root.path(), Protection::Plaintext);
    let ticket = session.begin_open().unwrap();
    session.install(ticket, first).unwrap();
    let ticket = session.begin_open().unwrap();
    let (second, _code) = create_archive(second_root.path(), Protection::Plaintext);

    session.lock().unwrap();

    assert!(session.install(ticket, second).is_err());
    assert!(session.is_locked());
}

#[test]
fn an_older_open_is_refused_when_a_newer_one_began() {
    let older_root = TempDir::new().unwrap();
    let newer_root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let older_ticket = session.begin_open().unwrap();
    let (older, _code) = create_archive(older_root.path(), Protection::Plaintext);
    let newer_ticket = session.begin_open().unwrap();
    let (newer, _code) = create_archive(newer_root.path(), Protection::Plaintext);

    assert!(matches!(
        session.install(older_ticket, older),
        Err(CoreError::VaultLocked)
    ));
    session.install(newer_ticket, newer).unwrap();

    assert_eq!(
        session.archive().unwrap().root(),
        resolve_archive_root(newer_root.path()).unwrap()
    );
    assert!(!lock_file_exists(older_root.path()));
}

#[test]
fn a_fresh_ticket_installs_after_an_earlier_lock() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    session.lock().unwrap();
    let ticket = session.begin_open().unwrap();
    let (prepared, _code) = create_archive(root.path(), Protection::Plaintext);

    session.install(ticket, prepared).unwrap();

    assert!(!session.is_locked());
}
