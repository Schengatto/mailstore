use mailstore_core::{CoreError, TempAttachments, UnlockedVault};
use mailstore_vault::create_plaintext_vault;
use std::fs;
use std::io::ErrorKind;
use support::{random_part, unique_directory, unlocked_session_over, write_temp_attachment};

#[cfg(test)]
mod support {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use mailstore_core::{IdleTimeout, SystemClock, TempAttachments, UnlockedVault, VaultSession};
    use mailstore_vault::create_plaintext_vault;

    static NEXT_DIRECTORY: AtomicU32 = AtomicU32::new(0);

    pub fn unique_directory() -> PathBuf {
        let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "mailstore-core-private-{}-{sequence}",
            std::process::id()
        ))
    }

    pub fn unlocked_session_over(attachments: TempAttachments) -> VaultSession<SystemClock> {
        let mut session = VaultSession::new(SystemClock, IdleTimeout::default(), attachments);
        let header = create_plaintext_vault().unwrap();
        session.unlock(UnlockedVault::plaintext(&header).unwrap());
        session
    }

    pub fn write_temp_attachment(session: &mut VaultSession<SystemClock>) -> PathBuf {
        let path = session.temp_attachment_path("report.pdf").unwrap();
        std::fs::write(&path, b"attachment").unwrap();
        path
    }

    pub fn random_part(attachments: &TempAttachments) -> String {
        let name = attachments.directory().file_name().unwrap();
        name.to_str()
            .unwrap()
            .strip_prefix("mailstore-")
            .unwrap()
            .to_owned()
    }
}

#[test]
fn in_os_temp_dir_names_are_unique_and_random() {
    let first = TempAttachments::in_os_temp_dir().unwrap();
    let second = TempAttachments::in_os_temp_dir().unwrap();

    assert_ne!(first.directory(), second.directory());
    for attachments in [&first, &second] {
        let random = random_part(attachments);
        assert_eq!(random.len(), 32);
        assert!(
            random
                .chars()
                .all(|character| matches!(character, '0'..='9' | 'a'..='f'))
        );
        assert_eq!(
            attachments.directory().parent(),
            Some(std::env::temp_dir().as_path())
        );
    }
}

#[test]
fn pre_existing_temp_directory_is_refused() {
    let directory = unique_directory();
    fs::create_dir(&directory).unwrap();
    let mut session = unlocked_session_over(TempAttachments::new(directory.clone()));

    let result = session.temp_attachment_path("report.pdf");

    session.lock().unwrap();
    let foreign_directory_survived = directory.exists();
    fs::remove_dir(&directory).unwrap();
    assert!(foreign_directory_survived);
    assert!(
        matches!(&result, Err(CoreError::TempStorage(error)) if error.kind() == ErrorKind::AlreadyExists),
        "pre-existing directory must be refused"
    );
}

#[test]
fn relock_and_reuse_recreates_the_directory() {
    let mut session = unlocked_session_over(TempAttachments::new(unique_directory()));
    let first = write_temp_attachment(&mut session);
    session.lock().unwrap();
    assert!(!first.exists());

    let header = create_plaintext_vault().unwrap();
    session.unlock(UnlockedVault::plaintext(&header).unwrap());
    let second = write_temp_attachment(&mut session);

    assert!(second.exists());
}

#[cfg(unix)]
#[test]
fn temp_directory_is_private() {
    use std::os::unix::fs::PermissionsExt;

    let mut session = unlocked_session_over(TempAttachments::new(unique_directory()));
    let path = write_temp_attachment(&mut session);

    let mode = fs::metadata(path.parent().unwrap())
        .unwrap()
        .permissions()
        .mode();

    assert_eq!(mode & 0o777, 0o700);
}
