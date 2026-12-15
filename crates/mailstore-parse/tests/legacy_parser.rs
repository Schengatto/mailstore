use mailstore_parse::{MessageSummary, ParsedMail};

const SIMPLE_PLAIN: &[u8] = include_bytes!("fixtures/simple_plain.eml");
const MULTIPART_ALTERNATIVE: &[u8] = include_bytes!("fixtures/multipart_alternative.eml");

fn summarize(raw: &[u8]) -> MessageSummary {
    ParsedMail::parse(raw).summary()
}

#[test]
fn simple_message_headers() {
    let summary = summarize(SIMPLE_PLAIN);
    assert_eq!(summary.subject, "Test Subject");
    assert_eq!(summary.from_address, "sender@test.com");
    assert!(
        summary
            .to_addresses
            .contains(&"receiver@test.com".to_owned())
    );
    assert!(summary.cc_addresses.contains(&"cc@test.com".to_owned()));
    assert_eq!(summary.message_id.as_deref(), Some("<test@example.com>"));
}

#[test]
fn date_becomes_unix_seconds() {
    assert_eq!(summarize(SIMPLE_PLAIN).sent_at, Some(1775815200));
}

#[test]
fn plain_text_body_has_no_html() {
    let body = summarize(SIMPLE_PLAIN).body_text;
    assert!(body.contains("Hello, this is a test email."));
    assert_eq!(ParsedMail::parse(SIMPLE_PLAIN).content().body_html, None);
}

#[test]
fn multipart_alternative_has_text_and_html() {
    let body = summarize(MULTIPART_ALTERNATIVE).body_text;
    assert!(body.contains("Plain text body"));
    assert!(!body.contains("<b>"));
    let html = ParsedMail::parse(MULTIPART_ALTERNATIVE).content().body_html;
    assert!(html.is_some_and(|html| html.contains("<b>HTML body</b>")));
}

#[test]
fn simple_message_has_no_attachments() {
    assert!(!summarize(SIMPLE_PLAIN).has_attachments);
}

#[test]
fn fixtures_keep_crlf_line_endings() {
    assert!(SIMPLE_PLAIN.windows(2).any(|pair| pair == b"\r\n"));
    assert!(MULTIPART_ALTERNATIVE.windows(2).any(|pair| pair == b"\r\n"));
}
