use mailstore_core::{CoreError, TempAttachments};
use mailstore_vault::create_plaintext_vault;
use std::fs;
use std::io::ErrorKind;
use support::{random_part, unique_directory, unlocked_session_over, write_temp_attachment};

#[cfg(test)]
mod support {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use mailstore_core::{IdleTimeout, SystemClock, TempAttachments, VaultSession};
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
        session.unlock_plaintext(&header).unwrap();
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
    session.unlock_plaintext(&header).unwrap();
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

#[test]
fn os_temp_directory_name_changes_every_time_it_is_created() {
    let mut session = unlocked_session_over(TempAttachments::in_os_temp_dir().unwrap());
    let first = write_temp_attachment(&mut session);
    session.lock().unwrap();
    let header = create_plaintext_vault().unwrap();
    session.unlock_plaintext(&header).unwrap();

    let second = write_temp_attachment(&mut session);
    session.lock().unwrap();

    assert_ne!(first.parent(), second.parent());
    assert!(!first.exists());
    assert!(!second.exists());
}

#[test]
fn occupied_random_name_is_not_a_denial_of_service() {
    let attachments = TempAttachments::in_os_temp_dir().unwrap();
    let squatted = attachments.directory().to_path_buf();
    fs::create_dir(&squatted).unwrap();
    let mut session = unlocked_session_over(attachments);

    let path = session.temp_attachment_path("report.pdf");

    session.lock().unwrap();
    fs::remove_dir(&squatted).unwrap();
    assert!(path.is_ok());
}

#[cfg(test)]
mod sweep {
    use std::fs::{self, File};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use mailstore_core::{IdleTimeout, SystemClock, TempAttachments, VaultSession};
    use mailstore_vault::create_plaintext_vault;
    use tempfile::TempDir;

    fn stale_pair(base: &Path, name: &str) -> (PathBuf, PathBuf) {
        let directory = base.join(name);
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("report.pdf"), b"attachment").unwrap();
        let lock = base.join(format!("{name}.lock"));
        File::create(&lock).unwrap();
        (directory, lock)
    }

    #[test]
    fn stale_directory_and_lock_file_are_removed() {
        let base = TempDir::new().unwrap();
        let (directory, lock) = stale_pair(base.path(), "mailstore-aaaa");

        let removed = TempAttachments::sweep_stale(base.path(), Duration::ZERO).unwrap();

        assert_eq!(removed, 1);
        assert!(!directory.exists());
        assert!(!lock.exists());
    }

    fn live_session(directory: PathBuf) -> (VaultSession<SystemClock>, PathBuf) {
        let mut session = VaultSession::new(
            SystemClock,
            IdleTimeout::default(),
            TempAttachments::new(directory),
        );
        session
            .unlock_plaintext(&create_plaintext_vault().unwrap())
            .unwrap();
        let path = session.temp_attachment_path("report.pdf").unwrap();
        fs::write(&path, b"attachment").unwrap();
        (session, path)
    }

    #[test]
    fn directory_of_a_live_instance_is_kept() {
        let base = TempDir::new().unwrap();
        let (mut session, live_file) = live_session(base.path().join("mailstore-live"));

        let removed = TempAttachments::sweep_stale(base.path(), Duration::ZERO).unwrap();

        assert_eq!(removed, 0);
        assert!(live_file.exists());
        session.lock().unwrap();
    }

    #[test]
    fn cleared_instance_leaves_no_lock_file() {
        let base = TempDir::new().unwrap();
        let (mut session, _file) = live_session(base.path().join("mailstore-cleared"));

        session.lock().unwrap();

        assert_eq!(fs::read_dir(base.path()).unwrap().count(), 0);
    }

    #[test]
    fn young_lock_files_are_left_alone() {
        let base = TempDir::new().unwrap();
        let (directory, _lock) = stale_pair(base.path(), "mailstore-young");

        let removed = TempAttachments::sweep_stale(base.path(), Duration::from_secs(3600)).unwrap();

        assert_eq!(removed, 0);
        assert!(directory.exists());
    }

    #[test]
    fn unrelated_entries_are_never_touched() {
        let base = TempDir::new().unwrap();
        let (other, other_lock) = stale_pair(base.path(), "other-aaaa");
        let plain = base.path().join("mailstore-plain");
        fs::create_dir(&plain).unwrap();
        let lock_named_directory = base.path().join("mailstore-dir.lock");
        fs::create_dir(&lock_named_directory).unwrap();

        let removed = TempAttachments::sweep_stale(base.path(), Duration::ZERO).unwrap();

        assert_eq!(removed, 0);
        for kept in [&other, &other_lock, &plain, &lock_named_directory] {
            assert!(kept.exists());
        }
    }

    #[test]
    fn orphan_lock_file_is_removed() {
        let base = TempDir::new().unwrap();
        let lock = base.path().join("mailstore-orphan.lock");
        File::create(&lock).unwrap();

        TempAttachments::sweep_stale(base.path(), Duration::ZERO).unwrap();

        assert!(!lock.exists());
    }
}
