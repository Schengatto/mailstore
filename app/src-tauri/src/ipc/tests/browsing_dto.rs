use mailstore_core::folders::FolderSummary;
use mailstore_core::search::SearchCursor as CoreSearchCursor;
use mailstore_core::{
    AccountId, CoreError, FolderId, InputField as CoreField, MessageCursor as CoreMessageCursor,
    MessageDetail as CoreMessageDetail, MessageRowId, MessageSummary as CoreMessageSummary,
    Page as CorePage,
};
use serde_json::{from_value, json, to_value};

use crate::ipc::IpcError;
use crate::ipc::dto::{
    Folder, FolderKey, MessageCount, MessageCursor, MessageDetail, MessageKey, MessageSummary,
    SearchCursor,
};
use crate::ipc::paging::{Page, PageRequest};

fn core_summary(id: i64) -> CoreMessageSummary {
    CoreMessageSummary {
        id: MessageRowId::new(id),
        subject: Some("Hello".to_owned()),
        from_address: None,
        sent_at: Some(1_700_000_000),
        length: 4_096,
        has_attachments: true,
    }
}

#[test]
fn folder_serializes_camel_case_with_nullable_parent() {
    let folder = Folder::from(FolderSummary {
        id: FolderId::new(7),
        account: AccountId::new(3),
        path: "INBOX/Work".to_owned(),
        delimiter: "/".to_owned(),
        display_name: None,
        parent: None,
    });

    assert_eq!(
        to_value(&folder).unwrap(),
        json!({
            "id": 7,
            "accountId": 3,
            "path": "INBOX/Work",
            "delimiter": "/",
            "displayName": null,
            "parentId": null,
        })
    );
    assert_eq!(to_value(MessageCount::from(12)).unwrap(), json!(12));
}

#[test]
fn folder_with_parent_and_label_keeps_both() {
    let folder = Folder::from(FolderSummary {
        id: FolderId::new(8),
        account: AccountId::new(3),
        path: "INBOX/Work".to_owned(),
        delimiter: "/".to_owned(),
        display_name: Some("Jobs".to_owned()),
        parent: Some(FolderId::new(7)),
    });

    assert_eq!(folder.parent_id, Some(FolderKey::from(FolderId::new(7))));
    assert_eq!(folder.display_name.as_deref(), Some("Jobs"));
}

#[test]
fn message_cursor_round_trips_with_a_null_sent_at() {
    let cursor: MessageCursor = from_value(json!({ "sentAt": null, "id": 41 })).unwrap();

    let core_cursor = CoreMessageCursor::from(cursor);
    assert_eq!(core_cursor.sent_at, None);
    assert_eq!(core_cursor.id, MessageRowId::new(41));
    assert_eq!(
        to_value(MessageCursor::from(core_cursor)).unwrap(),
        json!({ "sentAt": null, "id": 41 })
    );

    let dated: MessageCursor = from_value(json!({ "sentAt": 99, "id": 2 })).unwrap();
    assert_eq!(CoreMessageCursor::from(dated).sent_at, Some(99));
}

#[test]
fn search_cursor_round_trips_the_offset() {
    let cursor: SearchCursor = from_value(json!({ "offset": 150 })).unwrap();

    let core_cursor = CoreSearchCursor::from(cursor);
    assert_eq!(core_cursor.offset, 150);
    assert_eq!(
        to_value(SearchCursor::from(core_cursor)).unwrap(),
        json!({ "offset": 150 })
    );
}

#[test]
fn page_request_converts_keys_to_core_cursors() {
    let request: PageRequest<MessageCursor> =
        from_value(json!({ "after": { "sentAt": 5, "id": 9 }, "limit": 25 })).unwrap();

    let core_request = request.into_core::<CoreMessageCursor>();

    assert_eq!(core_request.limit, Some(25));
    assert_eq!(core_request.after.unwrap().id, MessageRowId::new(9));
}

#[test]
fn page_from_core_converts_items_and_cursor() {
    let page = Page::<MessageSummary, SearchCursor>::from_core(CorePage {
        items: vec![core_summary(1), core_summary(2)],
        next: Some(CoreSearchCursor { offset: 2 }),
    });

    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[1].id, MessageKey::from(MessageRowId::new(2)));
    assert_eq!(page.next, Some(SearchCursor { offset: 2 }));
    assert_eq!(
        to_value(&page.items[0]).unwrap(),
        json!({
            "id": 1,
            "subject": "Hello",
            "fromAddress": null,
            "sentAt": 1_700_000_000,
            "length": 4096,
            "hasAttachments": true,
        })
    );
}

#[test]
fn message_detail_repeats_the_summary_fields_and_lists_folders() {
    let detail = MessageDetail::from(CoreMessageDetail {
        summary: core_summary(5),
        message_id: Some("<a@b>".to_owned()),
        to_addresses: vec!["to@example.org".to_owned()],
        cc_addresses: Vec::new(),
        indexed_at: 1_700_000_100,
        folders: vec![FolderId::new(1), FolderId::new(2)],
    });

    assert_eq!(
        to_value(&detail).unwrap(),
        json!({
            "id": 5,
            "subject": "Hello",
            "fromAddress": null,
            "sentAt": 1_700_000_000,
            "length": 4096,
            "hasAttachments": true,
            "messageId": "<a@b>",
            "toAddresses": ["to@example.org"],
            "ccAddresses": [],
            "indexedAt": 1_700_000_100,
            "folderIds": [1, 2],
        })
    );
}

#[test]
fn new_core_errors_map_to_their_codes_without_details() {
    let cases = [
        (
            CoreError::FolderNotFound,
            json!({ "code": "FolderNotFound" }),
        ),
        (
            CoreError::MessageNotFound,
            json!({ "code": "MessageNotFound" }),
        ),
        (
            CoreError::InvalidInput(CoreField::FolderName),
            json!({ "code": "InvalidInput", "field": "FolderName" }),
        ),
        (
            CoreError::InvalidInput(CoreField::Query),
            json!({ "code": "InvalidInput", "field": "Query" }),
        ),
    ];

    for (core_error, expected) in cases {
        assert_eq!(to_value(IpcError::from(core_error)).unwrap(), expected);
    }
}
