#[cfg(test)]
mod support;

use mailstore_core::{
    ArchiveAccess, AttachmentFile, CoreError, MessageRowId, PageRequest, Protection,
    message_attachment, messages, read_message,
};
use mailstore_imap_fake::FakeFolder;
use support::archive::{installed_session, sync_folder};
use support::catalog_seed::{create_account, fixture};
use tempfile::TempDir;

const HOSTILE_NAME_MESSAGE: &[u8] = b"Subject: s\r\n\
Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
--b\r\nContent-Type: text/plain\r\n\r\nhello\r\n\
--b\r\nContent-Type: application/octet-stream\r\nContent-Transfer-Encoding: base64\r\n\
Content-Disposition: attachment; filename=\"../CON.txt\"\r\n\r\n/wABAg==\r\n\
--b--\r\n";

#[cfg(test)]
async fn archive_single(access: &ArchiveAccess<'_>, raw: &[u8]) -> MessageRowId {
    let account = create_account(access);
    let inbox = FakeFolder::new("INBOX", 7).with_message(1, raw);
    sync_folder(access, account, inbox).await;
    let folder = access
        .catalog()
        .unwrap()
        .folder_record(account, "INBOX", "/");
    let request = PageRequest {
        after: None,
        limit: None,
    };
    let listed = messages::list(access, folder.unwrap().id, request).unwrap();
    listed.items[0].id
}

#[cfg(test)]
async fn attachment_of(
    access: &ArchiveAccess<'_>,
    id: MessageRowId,
    index: usize,
) -> Result<AttachmentFile, CoreError> {
    message_attachment(read_message(access, id)?, index).await
}

#[tokio::test]
async fn attachment_has_its_bytes_and_a_safe_name() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let id = archive_single(&access, HOSTILE_NAME_MESSAGE).await;

    let attachment = attachment_of(&access, id, 0).await.unwrap();

    assert_eq!(attachment.bytes, [0xFF, 0x00, 0x01, 0x02]);
    assert_eq!(attachment.file_name, "_CON.txt");
    assert_eq!(attachment.content_type, "application/octet-stream");
}

#[tokio::test]
async fn unknown_index_and_unknown_message_are_typed_errors() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let id = archive_single(&access, HOSTILE_NAME_MESSAGE).await;

    let unknown_index = attachment_of(&access, id, 1).await;
    let unknown_message = attachment_of(&access, MessageRowId::new(9_999), 0).await;

    assert!(matches!(unknown_index, Err(CoreError::AttachmentNotFound)));
    assert!(matches!(unknown_message, Err(CoreError::MessageNotFound)));
}

#[test]
fn attachment_of_a_locked_vault_is_vault_locked() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let mut session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
    session.lock().unwrap();

    let outcome = session
        .archive()
        .and_then(|access| read_message(&access, MessageRowId::new(1)));

    assert!(matches!(outcome, Err(CoreError::VaultLocked)));
}
