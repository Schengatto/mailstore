#[cfg(test)]
mod support;

use mailstore_core::accounts::{self, AccountInput, Security, ServerInput};
use mailstore_core::folders::{self, FolderSummary, MAX_FOLDER_NAME_BYTES};
use mailstore_core::{
    AccountId, ArchiveAccess, CoreError, FolderId, InputField, MessageDigest, Protection,
    VaultSession,
};
use mailstore_providers::ProviderCatalog;
use mailstore_store::{
    FolderMark, MessageMetadata, MessageRef, MessageText, NewMessage, NewPlacement, Tombstones,
};
use secrecy::SecretString;
use support::archive::{FakeClock, installed_session, sync_inbox};
use support::digest_of;
use support::numbered_message;
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    _scratch: TempDir,
    session: VaultSession<FakeClock>,
}

#[cfg(test)]
fn fixture() -> Fixture {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
    Fixture {
        _root: root,
        _scratch: scratch,
        session,
    }
}

#[cfg(test)]
fn create_account(access: &ArchiveAccess<'_>) -> AccountId {
    let password = SecretString::from("app password");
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
fn seed_folder(
    access: &ArchiveAccess<'_>,
    account: AccountId,
    path: &str,
    delimiter: &str,
) -> FolderId {
    access
        .catalog()
        .unwrap()
        .folder_record(account, path, delimiter)
        .unwrap()
        .id
}

#[cfg(test)]
fn place(access: &ArchiveAccess<'_>, folder: FolderId, seed: u8) {
    let catalog = access.catalog().unwrap();
    let batch = catalog.begin_batch().unwrap();
    let message_ref = MessageRef {
        digest: MessageDigest::from_bytes([seed; 32]),
        length: 1,
    };
    let recorded = batch
        .record_message(&NewMessage {
            message_ref: &message_ref,
            metadata: &MessageMetadata::default(),
            text: &MessageText::default(),
            indexed_at: 0,
        })
        .unwrap();
    batch
        .record_placement(&NewPlacement {
            message: recorded.id,
            folder,
            uid: u32::from(seed),
            uid_validity: 1,
            flags: &[],
            fetched_at: 0,
        })
        .unwrap();
    let mark = FolderMark {
        uid_validity: 1,
        uid_next: 100,
    };
    batch.commit(folder, mark).unwrap();
}

#[cfg(test)]
fn summary_of(summaries: &[FolderSummary], id: FolderId) -> &FolderSummary {
    summaries.iter().find(|summary| summary.id == id).unwrap()
}

#[cfg(test)]
fn inbox_of(access: &ArchiveAccess<'_>, account: AccountId) -> FolderSummary {
    let summaries = folders::list(access, account).unwrap();
    summaries
        .into_iter()
        .find(|summary| summary.path == "INBOX")
        .unwrap()
}

#[test]
fn folders_list_reports_parents_for_slash_and_dot_delimiters() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    let work = seed_folder(&access, account, "Work", "/");
    let sub = seed_folder(&access, account, "Work/Sub", "/");
    let orphan = seed_folder(&access, account, "Gone/Child", "/");
    let dotted = seed_folder(&access, account, "Mail", ".");
    let dotted_child = seed_folder(&access, account, "Mail.Old", ".");
    let flat = seed_folder(&access, account, "Flat.Name", "");

    let summaries = folders::list(&access, account).unwrap();

    assert_eq!(summary_of(&summaries, work).parent, None);
    assert_eq!(summary_of(&summaries, sub).parent, Some(work));
    assert_eq!(summary_of(&summaries, orphan).parent, None);
    assert_eq!(summary_of(&summaries, dotted).parent, None);
    assert_eq!(summary_of(&summaries, dotted_child).parent, Some(dotted));
    assert_eq!(summary_of(&summaries, flat).parent, None);
}

#[test]
fn folders_list_of_an_unknown_account_is_account_not_found() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();

    let outcome = folders::list(&access, AccountId::new(99));

    assert!(matches!(outcome, Err(CoreError::AccountNotFound)));
}

#[test]
fn count_messages_is_distinct_and_optionally_recursive() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    let work = seed_folder(&access, account, "Work", "/");
    let sub = seed_folder(&access, account, "Work/Sub", "/");
    let sibling = seed_folder(&access, account, "Workshop", "/");
    place(&access, work, 1);
    place(&access, sub, 1);
    place(&access, sub, 2);
    place(&access, sibling, 3);

    assert_eq!(folders::count_messages(&access, work, false).unwrap(), 1);
    assert_eq!(folders::count_messages(&access, work, true).unwrap(), 2);
    assert_eq!(folders::count_messages(&access, sibling, true).unwrap(), 1);
}

#[test]
fn rename_sets_trims_and_clears_the_display_name() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    let folder = seed_folder(&access, account, "INBOX", "/");

    let named = folders::rename(&access, folder, Some("  Bills ")).unwrap();
    let blank = folders::rename(&access, folder, Some("   ")).unwrap();
    folders::rename(&access, folder, Some("Bills")).unwrap();
    let cleared = folders::rename(&access, folder, None).unwrap();

    assert_eq!(named.display_name.as_deref(), Some("Bills"));
    assert_eq!(blank.display_name, None);
    assert_eq!(cleared.display_name, None);
}

#[test]
fn rename_rejects_long_or_control_character_names() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    let folder = seed_folder(&access, account, "INBOX", "/");
    let too_long = "a".repeat(MAX_FOLDER_NAME_BYTES + 1);
    let longest = "a".repeat(MAX_FOLDER_NAME_BYTES);

    for rejected in [too_long.as_str(), "a\u{7}"] {
        let outcome = folders::rename(&access, folder, Some(rejected));
        assert!(matches!(
            outcome,
            Err(CoreError::InvalidInput(InputField::FolderName))
        ));
    }
    let accepted = folders::rename(&access, folder, Some(&longest)).unwrap();
    assert_eq!(accepted.display_name, Some(longest));
}

#[tokio::test]
async fn rename_survives_a_later_sync() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    sync_inbox(&access, account, 1..=2).await;
    let inbox = inbox_of(&access, account);
    folders::rename(&access, inbox.id, Some("Bills")).unwrap();

    sync_inbox(&access, account, 1..=3).await;

    let after = inbox_of(&access, account);
    assert_eq!(after.id, inbox.id);
    assert_eq!(after.display_name.as_deref(), Some("Bills"));
}

#[test]
fn unknown_folder_is_folder_not_found_for_count_rename_and_delete() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let unknown = FolderId::new(99);

    let counted = folders::count_messages(&access, unknown, true);
    let renamed = folders::rename(&access, unknown, Some("Bills"));
    let deleted = folders::delete(&access, unknown);

    assert!(matches!(counted, Err(CoreError::FolderNotFound)));
    assert!(matches!(renamed, Err(CoreError::FolderNotFound)));
    assert!(matches!(deleted, Err(CoreError::FolderNotFound)));
}

#[tokio::test]
async fn deleted_folder_leaves_tombstones_and_no_blob_files() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    sync_inbox(&access, account, 1..=3).await;
    let inbox = inbox_of(&access, account);

    let removed = folders::delete(&access, inbox.id).unwrap();

    assert_eq!(removed, 3);
    for uid in 1..=3 {
        let digest = digest_of(&numbered_message(uid));
        assert!(!access.blobs().contains(&digest).unwrap());
        assert!(
            access
                .catalog()
                .unwrap()
                .tombstones()
                .contains(&digest)
                .unwrap()
        );
    }
}

#[tokio::test]
async fn deleted_folder_is_recreated_by_sync_without_its_messages() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    sync_inbox(&access, account, 1..=3).await;
    let inbox = inbox_of(&access, account);
    folders::delete(&access, inbox.id).unwrap();

    let report = sync_inbox(&access, account, 1..=3).await;

    assert_eq!(report.messages_added, 0);
    let recreated = inbox_of(&access, account);
    assert_eq!(
        folders::count_messages(&access, recreated.id, true).unwrap(),
        0
    );
}
