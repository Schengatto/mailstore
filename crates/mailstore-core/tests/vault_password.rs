#[cfg(test)]
mod support;

use std::path::Path;

use mailstore_core::{
    CoreError, InputField, OpenCredential, OpenRequest, PreparedArchive, Protection, RootSource,
    VaultSession, change_password,
};
use mailstore_vault::{RecoveryCode, VaultError};
use secrecy::SecretString;
use support::TEST_PARAMS;
use support::archive::{FakeClock, create_archive, fake_clock_session, test_owner};
use tempfile::TempDir;

#[cfg(test)]
fn old_password() -> SecretString {
    SecretString::from("correct horse")
}

#[cfg(test)]
fn new_password() -> SecretString {
    SecretString::from("battery staple")
}

#[cfg(test)]
fn open_with(root: &Path, credential: OpenCredential<'_>) -> Result<PreparedArchive, CoreError> {
    PreparedArchive::open(OpenRequest {
        root: RootSource::Picked(root),
        owner: test_owner(),
        credential,
        takeover: None,
    })
}

#[cfg(test)]
fn encrypted_session(root: &Path, scratch: &Path) -> (VaultSession<FakeClock>, RecoveryCode) {
    let password = old_password();
    let (prepared, code) = create_archive(root, Protection::Password(&password, TEST_PARAMS));
    let (mut session, _clock) = fake_clock_session(scratch);
    let ticket = session.begin_open().unwrap();
    session.install(ticket, prepared).unwrap();
    (session, code.unwrap())
}

#[test]
fn changed_password_replaces_the_old_one_after_lock() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _code) = encrypted_session(root.path(), scratch.path());
    let (old, new) = (old_password(), new_password());

    change_password(
        &mut session,
        OpenCredential::Password(&old),
        &new,
        TEST_PARAMS,
    )
    .unwrap();
    session.lock().unwrap();

    let rejected = open_with(root.path(), OpenCredential::Password(&old));
    assert!(matches!(rejected.map(|_| ()), Err(CoreError::Vault(_))));
    assert!(open_with(root.path(), OpenCredential::Password(&new)).is_ok());
}

#[test]
fn recovery_code_still_opens_after_a_password_change() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, code) = encrypted_session(root.path(), scratch.path());
    let (old, new) = (old_password(), new_password());

    change_password(
        &mut session,
        OpenCredential::Password(&old),
        &new,
        TEST_PARAMS,
    )
    .unwrap();
    session.lock().unwrap();

    assert!(open_with(root.path(), OpenCredential::RecoveryCode(&code)).is_ok());
}

#[test]
fn session_header_follows_the_change() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _code) = encrypted_session(root.path(), scratch.path());
    let (old, new) = (old_password(), new_password());
    let newest = SecretString::from("third password");

    change_password(
        &mut session,
        OpenCredential::Password(&old),
        &new,
        TEST_PARAMS,
    )
    .unwrap();
    change_password(
        &mut session,
        OpenCredential::Password(&new),
        &newest,
        TEST_PARAMS,
    )
    .unwrap();
    session.lock().unwrap();

    assert!(open_with(root.path(), OpenCredential::Password(&newest)).is_ok());
}

#[test]
fn wrong_current_password_changes_nothing() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _code) = encrypted_session(root.path(), scratch.path());
    let (old, new) = (old_password(), new_password());

    let outcome = change_password(
        &mut session,
        OpenCredential::Password(&new),
        &new,
        TEST_PARAMS,
    );
    session.lock().unwrap();

    assert!(matches!(outcome, Err(CoreError::Vault(_))));
    assert!(open_with(root.path(), OpenCredential::Password(&old)).is_ok());
}

#[test]
fn plaintext_archive_cannot_change_password() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _clock) = fake_clock_session(scratch.path());
    let (prepared, _code) = create_archive(root.path(), Protection::Plaintext);
    let ticket = session.begin_open().unwrap();
    session.install(ticket, prepared).unwrap();

    let outcome = change_password(
        &mut session,
        OpenCredential::None,
        &new_password(),
        TEST_PARAMS,
    );

    assert!(matches!(
        outcome,
        Err(CoreError::Vault(VaultError::NotEncrypted))
    ));
}

#[test]
fn empty_new_password_is_rejected() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _code) = encrypted_session(root.path(), scratch.path());
    let old = old_password();
    let empty = SecretString::from("");

    let outcome = change_password(
        &mut session,
        OpenCredential::Password(&old),
        &empty,
        TEST_PARAMS,
    );

    assert!(matches!(
        outcome,
        Err(CoreError::InvalidInput(InputField::Password))
    ));
}

#[test]
fn locked_session_reports_vault_locked_even_for_an_invalid_new_password() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let (mut session, _code) = encrypted_session(root.path(), scratch.path());
    session.lock().unwrap();
    let old = old_password();
    let empty = SecretString::from("");

    let outcome = change_password(
        &mut session,
        OpenCredential::Password(&old),
        &empty,
        TEST_PARAMS,
    );

    assert!(matches!(outcome, Err(CoreError::VaultLocked)));
}
