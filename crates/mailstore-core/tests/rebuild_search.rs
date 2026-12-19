#[cfg(test)]
mod support;

use mailstore_core::maintenance::rebuild_search;
use mailstore_core::search::{self, SearchCursor};
use mailstore_core::{CoreError, PageRequest};
use rusqlite::Connection;
use support::archive::sync_inbox;
use support::catalog_seed::{create_account, fixture};

#[cfg(test)]
fn hits_for(access: &mailstore_core::ArchiveAccess<'_>, term: &str) -> usize {
    let request: PageRequest<SearchCursor> = PageRequest {
        after: None,
        limit: None,
    };
    search::query(access, term, request).unwrap().items.len()
}

#[tokio::test]
async fn rebuild_reindexes_bodies() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    sync_inbox(&access, account, 1..=3).await;
    Connection::open(access.root().join(mailstore_store::CATALOG_FILE))
        .unwrap()
        .execute("DELETE FROM message_text", [])
        .unwrap();
    assert_eq!(hits_for(&access, "body"), 0);

    let summary = rebuild_search(&access).unwrap();

    assert_eq!(summary.indexed, 3);
    assert_eq!(summary.failures, 0);
    assert_eq!(hits_for(&access, "body"), 3);
}

#[test]
fn rebuild_rejected_during_sync() {
    let mut fixture = fixture();
    let account = create_account(&fixture.session.archive().unwrap());
    let _lease = fixture.session.begin_sync(account).unwrap();

    let outcome = rebuild_search(&fixture.session.archive().unwrap());

    assert!(matches!(outcome, Err(CoreError::SyncInProgress)));
}
