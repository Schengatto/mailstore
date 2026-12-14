#[cfg(test)]
mod support;

use std::collections::HashSet;
use std::fs;

use mailstore_core::folders;
use mailstore_core::messages;
use mailstore_core::{
    AccountId, ArchiveAccess, CoreError, FolderId, InputField, MessageCursor, MessageRowId,
    MessageSummary, PageRequest,
};
use mailstore_store::{FolderMark, NewPlacement, Tombstones};
use support::archive::sync_inbox;
use support::catalog_seed::{create_account, fixture, seed_folder_messages};
use support::{digest_of, files_under, numbered_message};

fn first_page(limit: Option<u32>) -> PageRequest<MessageCursor> {
    PageRequest { after: None, limit }
}

#[cfg(test)]
fn inbox_of(access: &ArchiveAccess<'_>, account: AccountId) -> FolderId {
    folders::list(access, account)
        .unwrap()
        .into_iter()
        .find(|summary| summary.path == "INBOX")
        .unwrap()
        .id
}

#[cfg(test)]
fn all_messages(access: &ArchiveAccess<'_>, folder: FolderId) -> Vec<MessageSummary> {
    messages::list(access, folder, first_page(Some(200)))
        .unwrap()
        .items
}

#[cfg(test)]
fn place_again(access: &ArchiveAccess<'_>, message: MessageRowId, folder: FolderId) {
    let catalog = access.catalog().unwrap();
    let batch = catalog.begin_batch().unwrap();
    batch
        .record_placement(&NewPlacement {
            message,
            folder,
            uid: 1,
            uid_validity: 1,
            flags: &[],
            fetched_at: 0,
        })
        .unwrap();
    let mark = FolderMark {
        uid_validity: 1,
        uid_next: 2,
    };
    batch.commit(folder, mark).unwrap();
}

#[test]
fn list_pages_through_a_folder_with_a_cursor() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let (_account, folder) = seed_folder_messages(&access, 25, "note");
    let mut seen = Vec::new();
    let mut after = None;
    let mut page_sizes = Vec::new();

    loop {
        let request = PageRequest {
            after,
            limit: Some(10),
        };
        let page = messages::list(&access, folder, request).unwrap();
        page_sizes.push(page.items.len());
        seen.extend(page.items.iter().map(|item| item.id));
        if let Some(next) = page.next {
            let last = page.items.last().unwrap();
            assert_eq!((next.sent_at, next.id), (last.sent_at, last.id));
        }
        after = page.next;
        if after.is_none() {
            break;
        }
    }

    assert_eq!(page_sizes, vec![10, 10, 5]);
    assert_eq!(
        seen.iter().map(|id| id.get()).collect::<HashSet<_>>().len(),
        25
    );
}

#[test]
fn list_of_an_unknown_folder_is_folder_not_found() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, 3, "note");

    let listed = messages::list(&access, FolderId::new(9_999), first_page(None));
    let purged = messages::purge_folder(&access, FolderId::new(9_999));

    assert!(matches!(listed, Err(CoreError::FolderNotFound)));
    assert!(matches!(purged, Err(CoreError::FolderNotFound)));
}

#[test]
fn list_rejects_page_limits_zero_and_201() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let (_account, folder) = seed_folder_messages(&access, 3, "note");

    for limit in [0, 201] {
        let outcome = messages::list(&access, folder, first_page(Some(limit)));
        assert!(matches!(
            outcome,
            Err(CoreError::InvalidInput(InputField::PageLimit))
        ));
    }
    assert_eq!(
        messages::list(&access, folder, first_page(Some(200)))
            .unwrap()
            .items
            .len(),
        3
    );
}

#[test]
fn get_returns_detail_with_folder_ids() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let (account, folder) = seed_folder_messages(&access, 3, "note");
    let other = access
        .catalog()
        .unwrap()
        .folder_record(account, "Archive", "/")
        .unwrap()
        .id;
    let target = all_messages(&access, folder)[0].clone();
    place_again(&access, target.id, other);

    let detail = messages::get(&access, target.id).unwrap();

    assert_eq!(detail.summary, target);
    let mut folder_ids = detail.folders.clone();
    folder_ids.sort_by_key(|id| id.get());
    assert_eq!(folder_ids, vec![folder, other]);
}

#[test]
fn get_and_delete_of_an_unknown_message_are_message_not_found() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, 3, "note");
    let unknown = MessageRowId::new(9_999);

    assert!(matches!(
        messages::get(&access, unknown),
        Err(CoreError::MessageNotFound)
    ));
    assert!(matches!(
        messages::delete(&access, unknown),
        Err(CoreError::MessageNotFound)
    ));
}

#[tokio::test]
async fn delete_removes_the_message_from_every_folder_with_a_tombstone_and_no_blob() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    sync_inbox(&access, account, 1..=3).await;
    let inbox = inbox_of(&access, account);
    let archive = access
        .catalog()
        .unwrap()
        .folder_record(account, "Archive", "/")
        .unwrap()
        .id;
    let target = all_messages(&access, inbox)[0].id;
    place_again(&access, target, archive);

    messages::delete(&access, target).unwrap();

    let catalog = access.catalog().unwrap();
    let digests: Vec<_> = (1..=3)
        .map(|uid| digest_of(&numbered_message(uid)))
        .collect();
    let blobs = access.blobs();
    let removed: Vec<_> = digests
        .iter()
        .filter(|digest| !blobs.contains(digest).unwrap())
        .collect();
    assert_eq!(removed.len(), 1);
    assert!(catalog.tombstones().contains(removed[0]).unwrap());
    assert_eq!(folders::count_messages(&access, inbox, true).unwrap(), 2);
    assert_eq!(folders::count_messages(&access, archive, true).unwrap(), 0);
    assert!(matches!(
        messages::get(&access, target),
        Err(CoreError::MessageNotFound)
    ));
}

#[tokio::test]
async fn purge_keeps_going_when_one_blob_cannot_be_removed() {
    let mut fixture = fixture();
    let blobs_dir = fixture.blobs_dir();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    sync_inbox(&access, account, 1..=3).await;
    let inbox = inbox_of(&access, account);
    let blob_files = files_under(&blobs_dir);
    let stuck = blob_files[0].clone();
    fs::remove_file(&stuck).unwrap();
    fs::create_dir(&stuck).unwrap();

    let removed = messages::purge_folder(&access, inbox).unwrap();

    assert_eq!(removed, 3);
    assert_eq!(folders::count_messages(&access, inbox, true).unwrap(), 0);
    assert!(stuck.is_dir());
    let remaining: Vec<_> = blob_files.iter().filter(|path| path.exists()).collect();
    assert_eq!(remaining, vec![&stuck]);
}

#[tokio::test]
async fn emptying_a_folder_keeps_the_folder_and_shared_messages() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    sync_inbox(&access, account, 1..=3).await;
    let inbox = inbox_of(&access, account);
    let archive = access
        .catalog()
        .unwrap()
        .folder_record(account, "Archive", "/")
        .unwrap()
        .id;
    let shared = all_messages(&access, inbox)[0].id;
    place_again(&access, shared, archive);

    let removed = messages::purge_folder(&access, inbox).unwrap();

    assert_eq!(removed, 2);
    assert_eq!(folders::count_messages(&access, inbox, true).unwrap(), 0);
    assert!(
        folders::list(&access, account)
            .unwrap()
            .iter()
            .any(|summary| summary.id == inbox)
    );
    assert_eq!(folders::count_messages(&access, archive, true).unwrap(), 1);
    assert_eq!(
        messages::get(&access, shared).unwrap().folders,
        vec![archive]
    );
}
