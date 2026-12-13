use std::time::Duration;

use mailstore_core::accounts::{self, AccountInput, AccountUpdate};
use mailstore_core::folders;
use mailstore_core::messages;
use mailstore_core::search;
use mailstore_core::settings::{self, SettingUpdate, Theme};
use mailstore_core::{
    AccountId, CoreError, FolderId, IdleTimeout, MessageRowId, OpenCredential, PageRequest,
    VaultSession, change_password, maintenance,
};
use mailstore_providers::ProviderCatalog;
use mailstore_vault::Argon2idParams;
use secrecy::SecretString;
use support::{FakeClock, new_session, unlock};

#[cfg(test)]
mod support {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use mailstore_core::{Clock, IdleTimeout, TempAttachments, VaultSession};
    use mailstore_vault::create_plaintext_vault;

    static NEXT_DIRECTORY: AtomicU32 = AtomicU32::new(0);

    #[derive(Clone)]
    pub struct FakeClock {
        now: Arc<Mutex<Instant>>,
    }

    impl FakeClock {
        pub fn advance(&self, duration: Duration) {
            *self.now.lock().unwrap() += duration;
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            *self.now.lock().unwrap()
        }
    }

    fn unique_directory() -> PathBuf {
        let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "mailstore-core-locked-{}-{sequence}",
            std::process::id()
        ))
    }

    pub fn new_session() -> (VaultSession<FakeClock>, FakeClock) {
        let clock = FakeClock {
            now: Arc::new(Mutex::new(Instant::now())),
        };
        let attachments = TempAttachments::new(unique_directory());
        let session = VaultSession::new(clock.clone(), IdleTimeout::default(), attachments);
        (session, clock)
    }

    pub fn unlock(session: &mut VaultSession<FakeClock>) {
        let header = create_plaintext_vault().unwrap();
        session.unlock_plaintext(&header).unwrap();
    }
}

#[cfg(test)]
fn embedded_providers() -> ProviderCatalog {
    ProviderCatalog::embedded().unwrap()
}

type DataCommand = fn(&mut VaultSession<FakeClock>) -> Result<(), CoreError>;

const DATA_COMMANDS: &[(&str, DataCommand)] = &[
    ("unlocked", |session| session.unlocked().map(|_| ())),
    ("record_activity", |session| session.record_activity()),
    ("archive", |session| session.archive().map(|_| ())),
    ("temp_attachment_path", |session| {
        session.temp_attachment_path("report.pdf").map(|_| ())
    }),
    ("change_password", |session| {
        let new_password = SecretString::from("new password");
        let params = Argon2idParams {
            memory_kib: 19_456,
            iterations: 1,
            parallelism: 1,
        };
        change_password(session, OpenCredential::None, &new_password, params)
    }),
    ("accounts::list", |session| {
        accounts::list(&session.archive()?).map(drop)
    }),
    ("accounts::get", |session| {
        accounts::get(&session.archive()?, AccountId::new(1)).map(drop)
    }),
    ("accounts::create", |session| {
        let providers = embedded_providers();
        let password = SecretString::from("secret");
        let input = AccountInput {
            provider_id: "gmail",
            display_name: "Work",
            username: "user@example.test",
            password: &password,
            server: None,
        };
        accounts::create(&session.archive()?, &providers, &input).map(drop)
    }),
    ("accounts::update", |session| {
        let providers = embedded_providers();
        let update = AccountUpdate {
            display_name: "Work",
            username: "user@example.test",
            password: None,
            server: None,
        };
        accounts::update(&session.archive()?, &providers, AccountId::new(1), &update).map(drop)
    }),
    ("accounts::delete", |session| {
        accounts::delete(&session.archive()?, AccountId::new(1))
    }),
    ("settings::get", |session| {
        settings::get(&session.archive()?).map(drop)
    }),
    ("settings::set", |session| {
        settings::set(&session.archive()?, SettingUpdate::Theme(Theme::Dark)).map(drop)
    }),
    ("maintenance::stats", |session| {
        maintenance::stats(&session.archive()?).map(drop)
    }),
    ("folders::list", |session| {
        folders::list(&session.archive()?, AccountId::new(1)).map(drop)
    }),
    ("folders::count_messages", |session| {
        folders::count_messages(&session.archive()?, FolderId::new(1), true).map(drop)
    }),
    ("folders::rename", |session| {
        folders::rename(&session.archive()?, FolderId::new(1), Some("Bills")).map(drop)
    }),
    ("folders::delete", |session| {
        folders::delete(&session.archive()?, FolderId::new(1)).map(drop)
    }),
    ("messages::list", |session| {
        let request = PageRequest {
            after: None,
            limit: None,
        };
        messages::list(&session.archive()?, FolderId::new(1), request).map(drop)
    }),
    ("messages::get", |session| {
        messages::get(&session.archive()?, MessageRowId::new(1)).map(drop)
    }),
    ("messages::delete", |session| {
        messages::delete(&session.archive()?, MessageRowId::new(1))
    }),
    ("messages::purge_folder", |session| {
        messages::purge_folder(&session.archive()?, FolderId::new(1)).map(drop)
    }),
    ("search::query", |session| {
        let request = PageRequest {
            after: None,
            limit: None,
        };
        search::query(&session.archive()?, "invoice", request).map(drop)
    }),
    ("maintenance::integrity", |session| {
        maintenance::integrity(&session.archive()?).map(drop)
    }),
    ("maintenance::vacuum", |session| {
        maintenance::vacuum(&session.archive()?)
    }),
];

fn assert_every_command_is_locked(session: &mut VaultSession<FakeClock>) {
    for (name, command) in DATA_COMMANDS {
        let result = command(session);
        assert!(
            matches!(result, Err(CoreError::VaultLocked)),
            "command {name} must fail with VaultLocked"
        );
    }
}

#[test]
fn every_data_command_fails_on_a_new_session() {
    let (mut session, _clock) = new_session();

    assert_every_command_is_locked(&mut session);
}

#[test]
fn every_data_command_fails_after_lock() {
    let (mut session, _clock) = new_session();
    unlock(&mut session);

    session.lock().unwrap();

    assert_every_command_is_locked(&mut session);
}

#[test]
fn every_data_command_fails_after_idle_timeout() {
    let (mut session, clock) = new_session();
    unlock(&mut session);
    session.set_idle_timeout(IdleTimeout::After(Duration::from_secs(60)));

    clock.advance(Duration::from_secs(60));

    assert_every_command_is_locked(&mut session);
}

#[test]
fn no_archive_open_on_vault_only_session() {
    let (mut session, _clock) = new_session();
    unlock(&mut session);

    assert!(matches!(session.archive(), Err(CoreError::NoArchiveOpen)));
}
