#[cfg(test)]
mod support;

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use mailstore_core::accounts::{self, AccountInput, Security, ServerInput};
use mailstore_core::{ArchiveAccess, CoreError, Protection, SyncLease, VaultSession, maintenance};
use mailstore_providers::ProviderCatalog;
use mailstore_store::{AccountId, FolderId};
use secrecy::SecretString;
use support::archive::{FakeClock, create_archive, installed_session};
use tempfile::TempDir;

const COMMIT_HOLD: Duration = Duration::from_millis(200);
const MINIMUM_WAIT: Duration = Duration::from_millis(120);

#[cfg(test)]
fn create_account(access: &ArchiveAccess<'_>, username: &str) -> AccountId {
    let password = SecretString::from("secret");
    let input = AccountInput {
        provider_id: "generic",
        display_name: "Work",
        username,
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
fn plaintext_session_with_accounts(
    root: &TempDir,
    scratch: &TempDir,
) -> (VaultSession<FakeClock>, AccountId, AccountId) {
    let mut session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
    let access = session.archive().unwrap();
    let first = create_account(&access, "first@example.test");
    let second = create_account(&access, "second@example.test");
    (session, first, second)
}

#[cfg(test)]
fn add_folder(session: &mut VaultSession<FakeClock>, account: AccountId) -> FolderId {
    let access = session.archive().unwrap();
    let catalog = access.catalog().unwrap();
    catalog.folder_record(account, "INBOX", "/").unwrap().id
}

#[cfg(test)]
fn assert_send_and_static<T: Send + 'static>() {}

#[test]
fn sync_lease_can_move_into_a_spawned_task() {
    assert_send_and_static::<SyncLease>();
}

#[test]
fn second_begin_sync_is_rejected() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, account, _other) = plaintext_session_with_accounts(&root, &scratch);
    let _lease = session.begin_sync(account).unwrap();

    let second = session.begin_sync(account);

    assert!(matches!(second, Err(CoreError::SyncAlreadyRunning)));
}

#[test]
fn two_accounts_get_two_leases() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, first, second) = plaintext_session_with_accounts(&root, &scratch);

    let first_lease = session.begin_sync(first).unwrap();
    let second_lease = session.begin_sync(second).unwrap();

    assert_ne!(first_lease.id(), second_lease.id());
    assert_eq!(first_lease.account(), first);
    assert_eq!(second_lease.account(), second);
}

#[test]
fn begin_sync_unknown_account_and_locked_session() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, _first, _second) = plaintext_session_with_accounts(&root, &scratch);

    let unknown = session.begin_sync(AccountId::new(999));
    session.lock().unwrap();
    let locked = session.begin_sync(AccountId::new(1));

    assert!(matches!(unknown, Err(CoreError::AccountNotFound)));
    assert!(matches!(locked, Err(CoreError::VaultLocked)));
}

#[test]
fn lock_revokes_lease() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, account, _other) = plaintext_session_with_accounts(&root, &scratch);
    let lease = session.begin_sync(account).unwrap();
    assert!(lease.enter().is_ok());

    session.lock().unwrap();

    assert!(matches!(lease.enter(), Err(CoreError::VaultLocked)));
    assert!(lease.cancel().is_cancelled());
}

#[test]
fn guard_opens_catalog_and_blobs_while_it_lives() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, account, _other) = plaintext_session_with_accounts(&root, &scratch);
    let lease = session.begin_sync(account).unwrap();

    let guard = lease.enter().unwrap();
    let catalog = guard.catalog().unwrap();
    let _blobs = guard.blobs();

    assert_eq!(catalog.accounts().unwrap().len(), 2);
}

#[test]
fn lock_waits_for_open_commit_then_revokes() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, account, _other) = plaintext_session_with_accounts(&root, &scratch);
    let lease = session.begin_sync(account).unwrap();
    let lock_file = root.path().join(".lock");
    let (entered_sender, entered_receiver) = mpsc::channel();

    thread::scope(|scope| {
        scope.spawn(|| {
            let guard = lease.enter().unwrap();
            entered_sender.send(()).unwrap();
            thread::sleep(COMMIT_HOLD);
            assert!(lock_file.exists());
            drop(guard);
        });
        entered_receiver.recv().unwrap();
        let started = Instant::now();
        session.lock().unwrap();
        assert!(started.elapsed() >= MINIMUM_WAIT);
    });

    assert!(!lock_file.exists());
    assert!(matches!(lease.enter(), Err(CoreError::VaultLocked)));
}

#[test]
fn stale_end_sync_keeps_new_lease() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, account, _other) = plaintext_session_with_accounts(&root, &scratch);
    let old_lease = session.begin_sync(account).unwrap();
    session.lock().unwrap();
    let new_root = TempDir::new().unwrap();
    let (prepared, _code) = create_archive(new_root.path(), Protection::Plaintext);
    let ticket = session.begin_open().unwrap();
    session.install(ticket, prepared).unwrap();
    let new_account = create_account(&session.archive().unwrap(), "first@example.test");
    let new_lease = session.begin_sync(new_account).unwrap();

    session.end_sync(old_lease.id());

    assert_ne!(old_lease.id(), new_lease.id());
    assert!(matches!(
        session.begin_sync(new_account),
        Err(CoreError::SyncAlreadyRunning)
    ));
}

#[test]
fn cancel_sync_cancels_only_the_account_lease() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, first, second) = plaintext_session_with_accounts(&root, &scratch);
    let first_lease = session.begin_sync(first).unwrap();
    let second_lease = session.begin_sync(second).unwrap();

    session.cancel_sync(first).unwrap();

    assert!(first_lease.cancel().is_cancelled());
    assert!(!second_lease.cancel().is_cancelled());
}

#[test]
fn cancel_sync_without_lease_is_noop() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, account, _other) = plaintext_session_with_accounts(&root, &scratch);

    assert!(session.cancel_sync(account).is_ok());
}

#[test]
fn cancel_sync_while_locked_is_vault_locked() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, account, _other) = plaintext_session_with_accounts(&root, &scratch);
    session.lock().unwrap();

    assert!(matches!(
        session.cancel_sync(account),
        Err(CoreError::VaultLocked)
    ));
}

#[test]
fn ended_lease_frees_the_account() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, account, _other) = plaintext_session_with_accounts(&root, &scratch);
    let lease = session.begin_sync(account).unwrap();

    session.end_sync(lease.id());

    assert!(session.begin_sync(account).is_ok());
}

#[test]
fn vacuum_rejected_during_sync() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, account, _other) = plaintext_session_with_accounts(&root, &scratch);
    let lease = session.begin_sync(account).unwrap();

    let during = maintenance::vacuum(&session.archive().unwrap());
    session.end_sync(lease.id());
    let after = maintenance::vacuum(&session.archive().unwrap());

    assert!(matches!(during, Err(CoreError::SyncInProgress)));
    assert!(after.is_ok());
}

#[test]
fn accounts_delete_rejected_for_syncing_account() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, syncing, idle) = plaintext_session_with_accounts(&root, &scratch);
    let _lease = session.begin_sync(syncing).unwrap();
    let access = session.archive().unwrap();

    let rejected = accounts::delete(&access, syncing);
    let accepted = accounts::delete(&access, idle);

    assert!(matches!(rejected, Err(CoreError::SyncInProgress)));
    assert!(accepted.is_ok());
}

#[test]
fn folder_delete_and_purge_rejected_for_syncing_account() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let (mut session, syncing, idle) = plaintext_session_with_accounts(&root, &scratch);
    let syncing_folder = add_folder(&mut session, syncing);
    let idle_folder = add_folder(&mut session, idle);
    let _lease = session.begin_sync(syncing).unwrap();
    let access = session.archive().unwrap();

    let delete_rejected = mailstore_core::folders::delete(&access, syncing_folder);
    let purge_rejected = mailstore_core::messages::purge_folder(&access, syncing_folder);
    let delete_accepted = mailstore_core::folders::delete(&access, idle_folder);

    assert!(matches!(delete_rejected, Err(CoreError::SyncInProgress)));
    assert!(matches!(purge_rejected, Err(CoreError::SyncInProgress)));
    assert!(delete_accepted.is_ok());
}
