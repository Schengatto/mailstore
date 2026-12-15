use std::io::{self, Cursor, Read};

use mailstore_core::MimeAnalyzer;
use mailstore_store::{MessageAnalyzer, MessageMetadata, MessageText, TextExtractor};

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
