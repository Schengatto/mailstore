#[cfg(test)]
mod support;

use std::io::{self, Cursor, Read};

use mailstore_core::{MimeAnalyzer, PageRequest, messages, search};
use mailstore_imap_fake::FakeFolder;
use mailstore_store::{MessageAnalyzer, MessageMetadata, MessageText, TextExtractor};
use support::archive::sync_folder;
use support::catalog_seed::{create_account, fixture};

const MESSAGE_WITH_ATTACHMENT: &[u8] = b"From: alice@test.com\r\n\
To: bob@test.com, carol@test.com\r\n\
Cc: dave@test.com\r\n\
Subject: Quarterly plan\r\n\
Message-ID: <plan-1@test.com>\r\n\
Date: Mon, 02 Jan 2023 03:04:05 +0000\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
--b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nthe body text\r\n\
--b\r\nContent-Type: application/pdf\r\n\
Content-Disposition: attachment; filename=\"plan.pdf\"\r\n\r\npdf bytes\r\n\
--b--\r\n";

const HTML_ONLY_WITH_ATTACHMENT: &[u8] = b"From: alice@test.com\r\n\
To: bob@test.com, carol@test.com\r\n\
Subject: Island trip\r\n\
Message-ID: <trip-1@test.com>\r\n\
Date: Mon, 02 Jan 2023 03:04:05 +0000\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"outer\"\r\n\r\n\
--outer\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>zanzibar</p>\r\n\
--outer\r\nContent-Type: application/pdf\r\n\
Content-Disposition: attachment; filename=\"trip.pdf\"\r\n\r\npdf bytes\r\n\
--outer--\r\n";

struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::InvalidData.into())
    }
}

#[test]
fn analyze_maps_every_field() {
    let (metadata, text) = MimeAnalyzer.analyze(MESSAGE_WITH_ATTACHMENT);

    let expected_metadata = MessageMetadata {
        message_id: Some("<plan-1@test.com>".to_owned()),
        to_addresses: vec!["bob@test.com".to_owned(), "carol@test.com".to_owned()],
        cc_addresses: vec!["dave@test.com".to_owned()],
        sent_at: Some(1_672_628_645),
        has_attachments: true,
    };
    assert_eq!(metadata, expected_metadata);
    assert_eq!(text.subject, "Quarterly plan");
    assert_eq!(text.from_address, "alice@test.com");
    assert!(text.body_text.contains("the body text"));
    assert_eq!(text.attachments_text, "");
}

#[test]
fn extract_matches_analyze_text() {
    let extracted = MimeAnalyzer
        .extract(&mut Cursor::new(MESSAGE_WITH_ATTACHMENT))
        .unwrap();

    assert_eq!(extracted, MimeAnalyzer.analyze(MESSAGE_WITH_ATTACHMENT).1);
}

#[test]
fn extract_propagates_read_errors() {
    let error = MimeAnalyzer.extract(&mut FailingReader).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn garbage_bytes_give_defaults_without_panic() {
    let garbage = [0xFF, 0xFE, 0x00, 0x80, 0x01];

    let (metadata, text) = MimeAnalyzer.analyze(&garbage);

    assert_eq!(metadata, MessageMetadata::default());
    assert_eq!(text, MessageText::default());
}

#[tokio::test]
async fn synced_message_is_analyzed_and_found_by_html_only_word() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    let account = create_account(&access);
    let inbox = FakeFolder::new("INBOX", 7).with_message(1, HTML_ONLY_WITH_ATTACHMENT);

    sync_folder(&access, account, inbox).await;

    let request = PageRequest {
        after: None,
        limit: None,
    };
    let found = search::query(&access, "zanzibar", request).unwrap();
    assert_eq!(found.items.len(), 1);
    let detail = messages::get(&access, found.items[0].id).unwrap();
    assert_eq!(detail.message_id.as_deref(), Some("<trip-1@test.com>"));
    assert_eq!(detail.to_addresses, ["bob@test.com", "carol@test.com"]);
    assert_eq!(detail.summary.sent_at, Some(1_672_628_645));
    assert!(detail.summary.has_attachments);
}
