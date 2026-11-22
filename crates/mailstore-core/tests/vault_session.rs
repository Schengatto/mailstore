use mailstore_core::{CoreError, IdleTimeout, SystemClock, TempAttachments, VaultSession};
use mailstore_vault::{Credential, VaultError, create_plaintext_vault};
use support::{
    new_session, new_vault, secret, unique_directory, unlocked_plaintext_session,
    write_temp_attachment,
};

#[cfg(test)]
mod support {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use mailstore_core::{IdleTimeout, SystemClock, TempAttachments, VaultSession};
    use mailstore_vault::{
        Argon2idParams, CreatedVault, create_encrypted_vault, create_plaintext_vault,
    };
    use secrecy::SecretString;

    const TEST_PARAMS: Argon2idParams = Argon2idParams {
        memory_kib: 19_456,
        iterations: 1,
        parallelism: 1,
    };
    static NEXT_DIRECTORY: AtomicU32 = AtomicU32::new(0);

    pub fn secret(text: &str) -> SecretString {
        SecretString::from(text)
    }

    pub fn new_vault(password: &str) -> CreatedVault {
        create_encrypted_vault(&secret(password), TEST_PARAMS).unwrap()
    }

    pub fn unique_directory() -> PathBuf {
        let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("mailstore-core-{}-{sequence}", std::process::id()))
    }

    pub fn new_session() -> VaultSession<SystemClock> {
        let attachments = TempAttachments::new(unique_directory());
        VaultSession::new(SystemClock, IdleTimeout::default(), attachments)
    }

    pub fn unlocked_plaintext_session() -> VaultSession<SystemClock> {
        let mut session = new_session();
        let header = create_plaintext_vault().unwrap();
        session.unlock_plaintext(&header).unwrap();
        session
    }

    pub fn write_temp_attachment(session: &mut VaultSession<SystemClock>) -> PathBuf {
        let path = session.temp_attachment_path("report.pdf").unwrap();
        std::fs::write(&path, b"attachment").unwrap();
        path
    }
}

#[test]
fn new_session_is_locked() {
    assert!(new_session().is_locked());
}

#[test]
fn encrypted_unlock_exposes_subkeys() {
    let created = new_vault("correct horse");
    let password = secret("correct horse");
    let mut session = new_session();
    session
        .unlock_encrypted(&created.header, Credential::Password(&password))
        .unwrap();

    let unlocked = session.unlocked().unwrap();

    assert!(unlocked.subkeys().is_some());
    assert_eq!(unlocked.archive_id(), created.header.archive_id());
}

#[test]
fn wrong_password_is_rejected() {
    let created = new_vault("correct horse");
    let password = secret("wrong horse");

    let mut session = new_session();

    let result = session.unlock_encrypted(&created.header, Credential::Password(&password));

    assert!(matches!(
        result,
        Err(CoreError::Vault(VaultError::InvalidCredentials))
    ));
}

#[test]
fn failed_unlock_keeps_the_running_session() {
    let created = new_vault("correct horse");
    let password = secret("wrong horse");
    let mut session = unlocked_plaintext_session();
    let path = write_temp_attachment(&mut session);

    let result = session.unlock_encrypted(&created.header, Credential::Password(&password));

    assert!(result.is_err());
    assert!(!session.is_locked());
    assert!(path.exists());
}

#[test]
fn plaintext_vault_has_no_subkeys() {
    let mut session = unlocked_plaintext_session();

    assert!(session.unlocked().unwrap().subkeys().is_none());
}

#[test]
fn plaintext_open_of_encrypted_header_requires_credential() {
    let created = new_vault("correct horse");

    let mut session = new_session();

    let result = session.unlock_plaintext(&created.header);

    assert!(matches!(result, Err(CoreError::CredentialRequired)));
}

#[test]
fn lock_on_demand_relocks_the_session() {
    let mut session = unlocked_plaintext_session();

    session.lock().unwrap();

    assert!(session.is_locked());
    assert!(matches!(session.unlocked(), Err(CoreError::VaultLocked)));
}

#[test]
fn lock_deletes_temp_attachments() {
    let mut session = unlocked_plaintext_session();
    let path = write_temp_attachment(&mut session);
    let directory = path.parent().unwrap().to_path_buf();
    assert!(path.exists());

    session.lock().unwrap();

    assert!(!directory.exists());
}

#[test]
fn lock_without_temp_dir_succeeds() {
    let mut session = unlocked_plaintext_session();

    assert!(session.lock().is_ok());
}

#[test]
fn lock_twice_succeeds() {
    let mut session = unlocked_plaintext_session();

    session.lock().unwrap();

    assert!(session.lock().is_ok());
}

#[test]
fn drop_deletes_temp_attachments() {
    let mut session = unlocked_plaintext_session();
    let directory = write_temp_attachment(&mut session)
        .parent()
        .unwrap()
        .to_path_buf();

    drop(session);

    assert!(!directory.exists());
}

#[test]
fn unlock_over_unlocked_session_clears_previous_temp_files() {
    let mut session = unlocked_plaintext_session();
    let path = write_temp_attachment(&mut session);
    let header = create_plaintext_vault().unwrap();

    session.unlock_plaintext(&header).unwrap();

    assert!(!path.exists());
    assert!(!session.is_locked());
}

#[test]
fn unsafe_attachment_names_are_rejected() {
    let mut session = unlocked_plaintext_session();

    let names = [
        "", ".", "..", "../evil", "a/b", "a\\b", "c:evil", "a\0b", "a\u{7}b", "a\nb",
    ];
    for name in names {
        let result = session.temp_attachment_path(name);
        assert!(
            matches!(result, Err(CoreError::InvalidAttachmentName)),
            "name {name:?} must be rejected"
        );
    }
}

#[test]
fn safe_attachment_name_resolves_inside_temp_directory() {
    let directory = unique_directory();
    let attachments = TempAttachments::new(directory.clone());
    let mut session = VaultSession::new(SystemClock, IdleTimeout::Never, attachments);
    let header = create_plaintext_vault().unwrap();
    session.unlock_plaintext(&header).unwrap();

    let path = session.temp_attachment_path("report.pdf").unwrap();

    assert_eq!(path, directory.join("report.pdf"));
}
