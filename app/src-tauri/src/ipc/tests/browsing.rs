use serde_json::{Value, json};

use super::browsing_seed::{SeedMessage, SeededFolder, seed_folder};
use super::harness::Harness;
use crate::ipc::render_bindings;

const BROWSING_COMMAND_NAMES: [&str; 9] = [
    "foldersList",
    "foldersCountMessages",
    "foldersRename",
    "foldersDelete",
    "messagesList",
    "messagesGet",
    "messagesDelete",
    "messagesDeleteFolder",
    "searchQuery",
];

struct Seeded {
    harness: Harness,
    account_id: i64,
    inbox: SeededFolder,
    work: SeededFolder,
}

fn message(subject: &'static str, sent_at: i64) -> SeedMessage {
    SeedMessage { subject, sent_at }
}

fn seeded() -> Seeded {
    let harness = Harness::new();
    harness.create_plaintext_archive();
    let account_id = harness.create_account();
    let root = harness.root.path();
    let inbox = seed_folder(
        root,
        account_id,
        "INBOX",
        &[
            message("needle first", 100),
            message("needle second", 200),
            message("needle third", 300),
        ],
    );
    let work = seed_folder(root, account_id, "INBOX/Work", &[message("haystack", 400)]);
    Seeded {
        harness,
        account_id,
        inbox,
        work,
    }
}

fn first_page(limit: u32) -> Value {
    json!({ "after": null, "limit": limit })
}

fn error_of(code: &str) -> Value {
    json!({ "code": code })
}

fn invalid_input(field: &str) -> Value {
    json!({ "code": "InvalidInput", "field": field })
}

fn all_browsing_calls(seeded: &Seeded) -> Vec<(&'static str, Value)> {
    let folder_id = seeded.inbox.folder_id;
    let message_id = seeded.inbox.message_ids[0];
    vec![
        ("folders_list", json!({ "accountId": seeded.account_id })),
        (
            "folders_count_messages",
            json!({ "folderId": folder_id, "recursive": true }),
        ),
        (
            "folders_rename",
            json!({ "folderId": folder_id, "displayName": "Renamed" }),
        ),
        ("folders_delete", json!({ "folderId": folder_id })),
        (
            "messages_list",
            json!({ "folderId": folder_id, "page": first_page(10) }),
        ),
        ("messages_get", json!({ "messageId": message_id })),
        ("messages_delete", json!({ "messageId": message_id })),
        ("messages_delete_folder", json!({ "folderId": folder_id })),
        (
            "search_query",
            json!({ "query": "needle", "page": first_page(10) }),
        ),
    ]
}

#[test]
fn folders_list_count_rename_and_delete_round_trip() {
    let seeded = seeded();
    let harness = &seeded.harness;

    let listed = harness
        .call("folders_list", json!({ "accountId": seeded.account_id }))
        .unwrap();
    let folders = listed.as_array().unwrap();
    assert_eq!(folders.len(), 2);
    let child = folders.iter().find(|f| f["path"] == "INBOX/Work").unwrap();
    let parent = folders.iter().find(|f| f["path"] == "INBOX").unwrap();
    assert_eq!(child["parentId"], json!(seeded.inbox.folder_id));
    assert_eq!(parent["parentId"], Value::Null);
    let count = |recursive: bool| {
        harness.call(
            "folders_count_messages",
            json!({ "folderId": seeded.inbox.folder_id, "recursive": recursive }),
        )
    };
    assert_eq!(count(false), Ok(json!(3)));
    assert_eq!(count(true), Ok(json!(4)));
    let renamed = harness
        .call(
            "folders_rename",
            json!({ "folderId": seeded.work.folder_id, "displayName": "Projects" }),
        )
        .unwrap();
    assert_eq!(renamed["displayName"], "Projects");
    let cleared = harness
        .call(
            "folders_rename",
            json!({ "folderId": seeded.work.folder_id, "displayName": null }),
        )
        .unwrap();
    assert_eq!(cleared["displayName"], Value::Null);
    let deleted = harness.call(
        "folders_delete",
        json!({ "folderId": seeded.inbox.folder_id }),
    );
    assert_eq!(deleted, Ok(json!(4)));
    let remaining = harness
        .call("folders_list", json!({ "accountId": seeded.account_id }))
        .unwrap();
    assert!(remaining.as_array().unwrap().is_empty());
}

#[test]
fn messages_list_pages_with_a_cursor_and_get_returns_detail() {
    let seeded = seeded();
    let harness = &seeded.harness;
    let list = |page: Value| {
        harness.call(
            "messages_list",
            json!({ "folderId": seeded.inbox.folder_id, "page": page }),
        )
    };

    let first = list(first_page(2)).unwrap();
    let first_items = first["items"].as_array().unwrap();
    assert_eq!(first_items.len(), 2);
    assert_eq!(first_items[0]["subject"], "needle third");
    assert_eq!(first_items[1]["subject"], "needle second");
    assert_ne!(first["next"], Value::Null);
    let second = list(json!({ "after": first["next"], "limit": 2 })).unwrap();
    let second_items = second["items"].as_array().unwrap();
    assert_eq!(second_items.len(), 1);
    assert_eq!(second_items[0]["subject"], "needle first");
    assert_eq!(second["next"], Value::Null);
    let detail = harness
        .call(
            "messages_get",
            json!({ "messageId": seeded.inbox.message_ids[0] }),
        )
        .unwrap();
    assert_eq!(detail["subject"], "needle first");
    assert_eq!(detail["folderIds"], json!([seeded.inbox.folder_id]));
}

#[test]
fn messages_delete_and_delete_folder_report_removed_counts() {
    let seeded = seeded();
    let harness = &seeded.harness;

    let deleted = harness.call(
        "messages_delete",
        json!({ "messageId": seeded.inbox.message_ids[0] }),
    );
    assert_eq!(deleted, Ok(Value::Null));
    assert_eq!(
        harness.call(
            "messages_get",
            json!({ "messageId": seeded.inbox.message_ids[0] })
        ),
        Err(error_of("MessageNotFound"))
    );
    let emptied = harness.call(
        "messages_delete_folder",
        json!({ "folderId": seeded.inbox.folder_id }),
    );
    assert_eq!(emptied, Ok(json!(3)));
    let count = harness.call(
        "folders_count_messages",
        json!({ "folderId": seeded.inbox.folder_id, "recursive": false }),
    );
    assert_eq!(count, Ok(json!(0)));
}

#[test]
fn search_query_pages_with_an_offset_cursor() {
    let seeded = seeded();
    let harness = &seeded.harness;
    let search =
        |page: Value| harness.call("search_query", json!({ "query": "needle", "page": page }));

    let first = search(first_page(2)).unwrap();
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    assert_eq!(first["next"], json!({ "offset": 2 }));
    let second = search(json!({ "after": first["next"], "limit": 2 })).unwrap();
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
    assert_eq!(second["next"], Value::Null);
}

#[test]
fn unknown_ids_report_folder_and_message_not_found() {
    let seeded = seeded();
    let harness = &seeded.harness;
    let missing_folder = [
        (
            "folders_count_messages",
            json!({ "folderId": 9999, "recursive": false }),
        ),
        (
            "folders_rename",
            json!({ "folderId": 9999, "displayName": null }),
        ),
        ("folders_delete", json!({ "folderId": 9999 })),
        (
            "messages_list",
            json!({ "folderId": 9999, "page": first_page(10) }),
        ),
        ("messages_delete_folder", json!({ "folderId": 9999 })),
    ];
    let missing_message = [
        ("messages_get", json!({ "messageId": 9999 })),
        ("messages_delete", json!({ "messageId": 9999 })),
    ];

    for (command, arguments) in missing_folder {
        assert_eq!(
            harness.call(command, arguments),
            Err(error_of("FolderNotFound")),
            "{command}"
        );
    }
    for (command, arguments) in missing_message {
        assert_eq!(
            harness.call(command, arguments),
            Err(error_of("MessageNotFound")),
            "{command}"
        );
    }
}

#[test]
fn bad_input_reports_only_the_field() {
    let seeded = seeded();
    let harness = &seeded.harness;
    let folder_id = seeded.inbox.folder_id;

    let long_name = harness.call(
        "folders_rename",
        json!({ "folderId": folder_id, "displayName": "n".repeat(256) }),
    );
    let long_query = harness.call(
        "search_query",
        json!({ "query": "q".repeat(1025), "page": first_page(10) }),
    );
    let zero_limit = harness.call(
        "messages_list",
        json!({ "folderId": folder_id, "page": first_page(0) }),
    );
    let past_cap = harness.call(
        "search_query",
        json!({ "query": "needle", "page": { "after": { "offset": 10001 }, "limit": 10 } }),
    );

    assert_eq!(long_name, Err(invalid_input("FolderName")));
    assert_eq!(long_query, Err(invalid_input("Query")));
    assert_eq!(zero_limit, Err(invalid_input("PageLimit")));
    assert_eq!(past_cap, Err(invalid_input("Cursor")));
}

#[test]
fn locked_vault_rejects_every_browsing_command() {
    let seeded = seeded();
    let calls = all_browsing_calls(&seeded);
    assert_eq!(calls.len(), BROWSING_COMMAND_NAMES.len());
    seeded.harness.call("vault_lock", json!({})).unwrap();

    for (command, arguments) in calls {
        assert_eq!(
            seeded.harness.call(command, arguments),
            Err(error_of("VaultLocked")),
            "{command}"
        );
    }
}

#[test]
fn rendered_bindings_contain_the_browsing_commands() {
    let rendered = render_bindings().unwrap();

    for name in BROWSING_COMMAND_NAMES {
        assert!(rendered.contains(name), "missing command {name}");
    }
    assert!(!rendered.to_lowercase().contains("bigint"));
}
