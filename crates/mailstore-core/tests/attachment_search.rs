#[cfg(test)]
mod support;

use mailstore_core::maintenance::rebuild_search;
use mailstore_core::{ArchiveAccess, PageRequest, search};
use mailstore_imap_fake::FakeFolder;
use rusqlite::Connection;
use support::archive::sync_folder;
use support::catalog_seed::{create_account, fixture};

const DOCX_TYPE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const PDF_TYPE: &str = "application/pdf";
const DOCX: &[u8] = include_bytes!("../../mailstore-parse/tests/fixtures/extract/sample.docx");
const TXT: &[u8] = include_bytes!("../../mailstore-parse/tests/fixtures/extract/sample.txt");

#[cfg(test)]
fn message_with(attachments: &[(&str, &str, &[u8])]) -> Vec<u8> {
    let mut raw = b"Subject: s\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
--b\r\nContent-Type: text/plain\r\n\r\nhello\r\n"
        .to_vec();
    for (file_name, content_type, bytes) in attachments {
        let headers = format!(
            "--b\r\nContent-Type: {content_type}\r\nContent-Transfer-Encoding: binary\r\n\
             Content-Disposition: attachment; filename=\"{file_name}\"\r\n\r\n"
        );
        raw.extend_from_slice(headers.as_bytes());
        raw.extend_from_slice(bytes);
        raw.extend_from_slice(b"\r\n");
    }
    raw.extend_from_slice(b"--b--\r\n");
    raw
}

#[cfg(test)]
fn hits_for(access: &ArchiveAccess<'_>, term: &str) -> usize {
    let request = PageRequest {
        after: None,
        limit: None,
    };
    search::query(access, term, request).unwrap().items.len()
}

#[cfg(test)]
async fn synced(access: &ArchiveAccess<'_>, raw: &[u8]) -> u32 {
    let account = create_account(access);
    let inbox = FakeFolder::new("INBOX", 7).with_message(1, raw);
    sync_folder(access, account, inbox).await;
    u32::try_from(hits_for(access, "hello")).unwrap()
}

#[tokio::test]
async fn sync_makes_attachment_text_searchable() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let raw = message_with(&[
        ("notes.txt", "text/plain", TXT),
        ("census.docx", DOCX_TYPE, DOCX),
    ]);

    synced(&access, &raw).await;

    assert_eq!(hits_for(&access, "lighthouse"), 1);
    assert_eq!(hits_for(&access, "giraffe"), 1);
}

#[tokio::test]
async fn corrupt_attachments_never_fail_a_sync_or_a_rebuild() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let raw = message_with(&[
        ("broken.pdf", PDF_TYPE, b"%PDF-1.4 truncated"),
        ("broken.docx", DOCX_TYPE, b"not a zip"),
        ("notes.txt", "text/plain", TXT),
    ]);

    assert_eq!(synced(&access, &raw).await, 1);
    let summary = rebuild_search(&access).unwrap();

    assert_eq!((summary.indexed, summary.failures), (1, 0));
    assert_eq!(hits_for(&access, "lighthouse"), 1);
}

#[tokio::test]
async fn rebuild_restores_attachment_text() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    synced(&access, &message_with(&[("census.docx", DOCX_TYPE, DOCX)])).await;
    Connection::open(access.root().join(mailstore_store::CATALOG_FILE))
        .unwrap()
        .execute("DELETE FROM message_text", [])
        .unwrap();
    assert_eq!(hits_for(&access, "giraffe"), 0);

    rebuild_search(&access).unwrap();

    assert_eq!(hits_for(&access, "giraffe"), 1);
}
