use std::path::Path;

use mailstore_core::AccountId;
use mailstore_store::{
    BlobSealing, BlobStore, Catalog, CatalogKey, FolderMark, MessageMetadata, MessageText,
    NewMessage, NewPlacement,
};
use serde_json::{Value, json};

use super::harness::Harness;
use crate::ipc::dto::{AttachmentView, MessageContentView};

const RAW_MESSAGE: &[u8] = b"Subject: s\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
--b\r\nContent-Type: text/plain\r\n\r\nhello-body\r\n\
--b\r\nContent-Type: application/pdf\r\n\
Content-Disposition: attachment; filename=\"report.pdf\"\r\n\r\npdf-bytes\r\n--b--\r\n";

fn error_of(code: &str) -> Value {
    json!({ "code": code })
}

fn seed_raw_message(root: &Path, account_id: i64, raw: &[u8]) -> i64 {
    let catalog = Catalog::open(root, CatalogKey::Plaintext).unwrap();
    let stored = BlobStore::new(root, BlobSealing::Plaintext)
        .put(raw, &catalog.tombstones())
        .unwrap();
    let folder = catalog
        .folder_record(AccountId::new(account_id), "INBOX", "/")
        .unwrap()
        .id;
    let batch = catalog.begin_batch().unwrap();
    let recorded = batch
        .record_message(&NewMessage {
            message_ref: stored.message_ref(),
            metadata: &MessageMetadata::default(),
            text: &MessageText::default(),
            indexed_at: 0,
        })
        .unwrap();
    batch
        .record_placement(&NewPlacement {
            message: recorded.id,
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
    recorded.id.get()
}

fn seeded_message() -> (Harness, i64) {
    let harness = Harness::new();
    harness.create_plaintext_archive();
    let account_id = harness.create_account();
    let message_id = seed_raw_message(harness.root.path(), account_id, RAW_MESSAGE);
    (harness, message_id)
}

#[test]
fn get_content_returns_the_parsed_view_of_a_stored_message() {
    let (harness, message_id) = seeded_message();

    let view = harness
        .call("messages_get_content", json!({ "messageId": message_id }))
        .unwrap();

    assert!(view["bodyText"].as_str().unwrap().contains("hello-body"));
    assert_eq!(view["textTruncated"], false);
    assert_eq!(view["bodyHtml"], Value::Null);
    assert_eq!(view["htmlOmitted"], false);
    assert_eq!(view["attachmentsOmitted"], 0);
    assert_eq!(view["attachments"].as_array().unwrap().len(), 1);
    assert_eq!(view["attachments"][0]["fileName"], "report.pdf");
    assert_eq!(view["attachments"][0]["contentType"], "application/pdf");
    assert_eq!(view["attachments"][0]["index"], 0);
}

#[test]
fn get_content_of_an_unknown_message_is_message_not_found() {
    let (harness, message_id) = seeded_message();

    let outcome = harness.call(
        "messages_get_content",
        json!({ "messageId": message_id + 1_000 }),
    );

    assert_eq!(outcome, Err(error_of("MessageNotFound")));
}

#[test]
fn get_content_of_a_message_whose_blob_is_gone_is_an_error() {
    let harness = Harness::new();
    harness.create_plaintext_archive();
    let account_id = harness.create_account();
    let message_id = seed_raw_message(harness.root.path(), account_id, RAW_MESSAGE);
    std::fs::remove_dir_all(harness.root.path().join("blobs")).unwrap();

    let outcome = harness.call("messages_get_content", json!({ "messageId": message_id }));

    assert!(outcome.is_err());
}

#[test]
fn get_content_while_locked_is_vault_locked() {
    let (harness, message_id) = seeded_message();
    harness.call("vault_lock", json!({})).unwrap();

    let outcome = harness.call("messages_get_content", json!({ "messageId": message_id }));

    assert_eq!(outcome, Err(error_of("VaultLocked")));
}

#[test]
fn rebuild_reports_the_indexed_count() {
    let (harness, _) = seeded_message();

    let summary = harness.call("archive_rebuild_fts", json!({})).unwrap();

    assert_eq!(
        summary,
        json!({ "indexed": 1, "fallbacks": 0, "failures": 0 })
    );
}

#[test]
fn rebuild_while_locked_is_vault_locked() {
    let (harness, _) = seeded_message();
    harness.call("vault_lock", json!({})).unwrap();

    let outcome = harness.call("archive_rebuild_fts", json!({}));

    assert_eq!(outcome, Err(error_of("VaultLocked")));
}

#[test]
fn authorize_oauth_while_locked_is_vault_locked() {
    let (harness, _) = seeded_message();
    harness.call("vault_lock", json!({})).unwrap();

    let outcome = harness.call(
        "accounts_authorize_oauth",
        json!({ "request": { "kind": "existing", "accountId": 1 } }),
    );

    assert_eq!(outcome, Err(error_of("VaultLocked")));
}

fn unlocked_harness() -> Harness {
    let harness = Harness::new();
    harness.create_plaintext_archive();
    harness
}

#[test]
fn authorize_oauth_for_a_new_account_with_an_unknown_provider_is_rejected() {
    let harness = unlocked_harness();

    let outcome = harness.call(
        "accounts_authorize_oauth",
        json!({ "request": {
            "kind": "new",
            "providerId": "no-such-provider",
            "displayName": "Work",
            "username": "me@example.test",
        } }),
    );

    assert_eq!(outcome, Err(error_of("UnknownProvider")));
}

#[test]
fn authorize_oauth_for_a_missing_existing_account_is_rejected() {
    let harness = unlocked_harness();

    let outcome = harness.call(
        "accounts_authorize_oauth",
        json!({ "request": { "kind": "existing", "accountId": 999 } }),
    );

    assert_eq!(outcome, Err(error_of("AccountNotFound")));
}

#[test]
fn debug_output_of_the_views_never_contains_content() {
    let attachment = AttachmentView {
        index: 0,
        file_name: "secret-name.pdf".into(),
        content_type: "application/pdf".into(),
        size: 9,
    };
    let view = MessageContentView {
        body_text: "secret-body-marker".into(),
        text_truncated: false,
        body_html: Some("<p>secret-html-marker</p>".into()),
        html_omitted: false,
        attachments: vec![attachment.clone()],
        attachments_omitted: 0,
    };

    let printed = format!("{view:?} {attachment:?}");

    for fragment in ["secret-body-marker", "secret-html-marker", "secret-name"] {
        assert!(!printed.contains(fragment), "{printed}");
    }
}
