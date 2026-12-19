use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use mailstore_imap::{FolderKey, MessageOutcome, PlacementOutcome};
use mailstore_store::AccountId;
use tempfile::TempDir;

use super::*;
use crate::accounts::{self, AccountInput, Security, ServerInput};
use crate::sync::test_support::{FakeClock, installed_session};

#[derive(Clone, Default)]
struct CountingSink {
    calls: Rc<Cell<usize>>,
}

impl ArchiveSink for CountingSink {
    fn folder_cursor(&mut self, _folder: &Folder) -> Result<FolderCursor, SinkError> {
        self.calls.set(self.calls.get() + 1);
        Ok(cursor())
    }

    fn archive_message(
        &mut self,
        _cursor: &FolderCursor,
        _message: &FetchedMessage,
    ) -> Result<Archived, SinkError> {
        self.calls.set(self.calls.get() + 1);
        Ok(Archived {
            message: MessageOutcome::Added,
            placement: PlacementOutcome::Added,
        })
    }

    fn commit_batch(&mut self, _cursor: &FolderCursor) -> Result<(), SinkError> {
        self.calls.set(self.calls.get() + 1);
        Ok(())
    }

    fn complete_folder(&mut self, _cursor: &FolderCursor) -> Result<(), SinkError> {
        self.calls.set(self.calls.get() + 1);
        Ok(())
    }

    fn mark_account_synced(&mut self) -> Result<(), SinkError> {
        self.calls.set(self.calls.get() + 1);
        Ok(())
    }
}

fn cursor() -> FolderCursor {
    FolderCursor {
        folder: FolderKey(1),
        uid_validity: 1,
        uid_next: 1,
    }
}

fn account_in(session: &mut crate::session::VaultSession<FakeClock>) -> AccountId {
    let access = session.archive().unwrap();
    let password = secrecy::SecretString::from("secret");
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
    let providers = mailstore_providers::ProviderCatalog::embedded().unwrap();
    accounts::create(&access, &providers, &input).unwrap().id
}

fn leased_session() -> (
    crate::session::VaultSession<FakeClock>,
    SyncLease,
    TempDir,
    TempDir,
) {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let clock = FakeClock::new();
    let mut session = installed_session(
        root.path(),
        scratch.path(),
        &clock,
        Duration::from_secs(600),
    );
    let account = account_in(&mut session);
    let lease = session.begin_sync(account).unwrap();
    (session, lease, root, scratch)
}

#[test]
fn leased_sink_delegates_while_the_lease_is_live() {
    let (_session, lease, _root, _scratch) = leased_session();
    let inner = CountingSink::default();
    let mut sink = LeasedSink::new(&lease, inner.clone());

    sink.commit_batch(&cursor()).unwrap();
    sink.mark_account_synced().unwrap();

    assert_eq!(inner.calls.get(), 2);
    assert!(sink.into_error().is_none());
}

#[test]
fn leased_sink_refuses_after_revoke() {
    let (mut session, lease, _root, _scratch) = leased_session();
    let inner = CountingSink::default();
    let mut sink = LeasedSink::new(&lease, inner.clone());
    session.lock().unwrap();

    let refused = sink.commit_batch(&cursor());

    assert!(refused.is_err());
    assert_eq!(inner.calls.get(), 0);
    assert!(matches!(sink.into_error(), Some(CoreError::VaultLocked)));
}

#[test]
fn leased_sink_keeps_first_error() {
    let (_session, lease, _root, _scratch) = leased_session();
    let mut sink = LeasedSink::new(&lease, CountingSink::default());

    sink.refuse(CoreError::VaultLocked);
    sink.refuse(CoreError::NoArchiveOpen);

    assert!(matches!(sink.into_error(), Some(CoreError::VaultLocked)));
}
