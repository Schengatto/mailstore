use serde_json::{Value, json};
use tauri::ipc::InvokeResponseBody;

use super::content::seeded_message;
use super::harness::{Harness, error_of};
use crate::ipc::dto::AttachmentHeader;

fn attachment_frame(harness: &Harness, message_id: i64) -> Vec<u8> {
    let arguments = json!({ "messageId": message_id, "index": 0 });
    match harness.invoke("messages_get_attachment", arguments) {
        Ok(InvokeResponseBody::Raw(frame)) => frame,
        other => panic!("expected a raw response, got {:?}", other.map(|_| "json")),
    }
}

#[test]
fn get_attachment_returns_a_raw_frame_with_header_and_bytes() {
    let (harness, message_id) = seeded_message();

    let frame = attachment_frame(&harness, message_id);

    let (length, rest) = frame.split_first_chunk::<4>().unwrap();
    let (header, bytes) = rest.split_at(usize::try_from(u32::from_le_bytes(*length)).unwrap());
    assert_eq!(
        serde_json::from_slice::<Value>(header).unwrap(),
        json!({ "fileName": "report.pdf", "contentType": "application/pdf" })
    );
    assert_eq!(bytes, b"pdf-bytes");
}

#[test]
fn get_attachment_of_an_unknown_index_or_message_is_a_typed_error() {
    let (harness, message_id) = seeded_message();

    let unknown_index = harness.call(
        "messages_get_attachment",
        json!({ "messageId": message_id, "index": 7 }),
    );
    let unknown_message = harness.call(
        "messages_get_attachment",
        json!({ "messageId": message_id + 1_000, "index": 0 }),
    );

    assert_eq!(unknown_index, Err(error_of("AttachmentNotFound")));
    assert_eq!(unknown_message, Err(error_of("MessageNotFound")));
}

#[test]
fn get_attachment_while_locked_is_vault_locked() {
    let (harness, message_id) = seeded_message();
    harness.call("vault_lock", json!({})).unwrap();

    let outcome = harness.call(
        "messages_get_attachment",
        json!({ "messageId": message_id, "index": 0 }),
    );

    assert_eq!(outcome, Err(error_of("VaultLocked")));
}

#[test]
fn debug_output_of_the_header_never_contains_the_name() {
    let header = AttachmentHeader {
        file_name: "secret-name.pdf".into(),
        content_type: "application/pdf".into(),
    };

    assert!(!format!("{header:?}").contains("secret"));
}
