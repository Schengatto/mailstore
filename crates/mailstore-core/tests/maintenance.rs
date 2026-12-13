#[cfg(test)]
mod support;

use mailstore_core::accounts::{self, AccountInput, Security, ServerInput};
use mailstore_core::{ArchiveAccess, Protection, VaultSession, maintenance};
use mailstore_providers::ProviderCatalog;
use mailstore_store::AccountId;
use secrecy::SecretString;
use support::archive::{FakeClock, installed_session, sync_inbox};
use support::{TEST_PARAMS, files_contain};
use tempfile::TempDir;

const SEEDED_BODY: &[u8] = b"body 2";

#[cfg(test)]
fn create_account(access: &ArchiveAccess<'_>) -> AccountId {
    let password = SecretString::from("secret");
    let input = AccountInput {
        provider_id: "generic",
        display_name: "Work",
        username: "user@example.test",
        password: &password,
        server: Some(ServerInput {
            host: "mail.example.test",
            port: 993,
            security: Security::Tls,
        }),
    };
    let providers = ProviderCatalog::embedded().unwrap();
    accounts::create(access, &providers, &input).unwrap().id
}

#[cfg(test)]
fn session_for(root: &TempDir, scratch: &TempDir, encrypted: bool) -> VaultSession<FakeClock> {
    let password = SecretString::from("correct horse");
    let protection = if encrypted {
        Protection::Password(&password, TEST_PARAMS)
    } else {
        Protection::Plaintext
    };
    installed_session(root.path(), scratch.path(), protection)
}

#[tokio::test]
async fn stats_count_the_seeded_sync() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let mut session = session_for(&root, &scratch, false);
    let access = session.archive().unwrap();
    let empty = maintenance::stats(&access).unwrap();
    let account = create_account(&access);

    sync_inbox(&access, account, 1..=3).await;
    let stats = maintenance::stats(&access).unwrap();

    assert_eq!(
        (empty.accounts, empty.messages, empty.blob_bytes),
        (0, 0, 0)
    );
    assert_eq!(
        (
            stats.accounts,
            stats.folders,
            stats.messages,
            stats.placements
        ),
        (1, 1, 3, 3)
    );
    assert!(stats.catalog_bytes > 0);
    assert!(stats.blob_bytes > 0);
}

#[tokio::test]
async fn integrity_is_ok_in_both_modes() {
    for encrypted in [false, true] {
        let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
        let mut session = session_for(&root, &scratch, encrypted);
        let access = session.archive().unwrap();
        let account = create_account(&access);
        sync_inbox(&access, account, 1..=2).await;

        let report = maintenance::integrity(&access).unwrap();

        assert!(report.ok, "encrypted: {encrypted}");
        assert_eq!(report.problems, 0);
    }
}

#[tokio::test]
async fn vacuum_keeps_the_archive_readable_in_both_modes() {
    for encrypted in [false, true] {
        let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
        let mut session = session_for(&root, &scratch, encrypted);
        let access = session.archive().unwrap();
        let account = create_account(&access);
        sync_inbox(&access, account, 1..=2).await;
        let before = maintenance::stats(&access).unwrap();

        maintenance::vacuum(&access).unwrap();

        let after = maintenance::stats(&access).unwrap();
        assert_eq!(
            (after.accounts, after.messages),
            (before.accounts, before.messages)
        );
        assert!(maintenance::integrity(&access).unwrap().ok);
    }
}

#[tokio::test]
async fn vacuum_in_encrypted_mode_leaves_no_plaintext_behind() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let mut session = session_for(&root, &scratch, true);
    let access = session.archive().unwrap();
    let account = create_account(&access);
    sync_inbox(&access, account, 1..=3).await;

    maintenance::vacuum(&access).unwrap();

    assert!(!files_contain(root.path(), SEEDED_BODY));
    assert!(!files_contain(root.path(), b"SQLite format 3"));
}

#[tokio::test]
async fn the_plaintext_control_archive_does_contain_the_seeded_body() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let mut session = session_for(&root, &scratch, false);
    let access = session.archive().unwrap();
    let account = create_account(&access);
    sync_inbox(&access, account, 1..=3).await;

    maintenance::vacuum(&access).unwrap();

    assert!(files_contain(root.path(), SEEDED_BODY));
}
