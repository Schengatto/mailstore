use mailstore_parse::{MAX_BODY_TEXT_BYTES, MessageSummary, ParsedMail};

fn summarize(raw: &[u8]) -> MessageSummary {
    ParsedMail::parse(raw).summary()
}

fn with_body(headers: &str, body: &[u8]) -> Vec<u8> {
    let mut raw = headers.replace('\n', "\r\n").into_bytes();
    raw.extend_from_slice(b"\r\n\r\n");
    raw.extend_from_slice(body);
    raw
}

#[test]
fn rfc2047_subject_utf8_and_latin1() {
    let utf8 = with_body("Subject: =?UTF-8?B?Y2FmZsOo?=", b"x");
    let latin1 = with_body("Subject: =?ISO-8859-1?Q?caff=E8?=", b"x");
    assert_eq!(summarize(&utf8).subject, "caffè");
    assert_eq!(summarize(&latin1).subject, "caffè");
}

#[test]
fn quoted_printable_body_decodes() {
    let headers =
        "Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: quoted-printable";
    let raw = with_body(headers, b"caff=C3=A8");
    assert_eq!(summarize(&raw).body_text, "caffè");
}

#[test]
fn base64_body_decodes() {
    let headers = "Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: base64";
    let raw = with_body(headers, b"Y2FmZsOo");
    assert_eq!(summarize(&raw).body_text, "caffè");
}

#[test]
fn html_only_latin1_body_becomes_text() {
    let raw = with_body("Content-Type: text/html", b"<p>perch\xE9</p>");
    let body = summarize(&raw).body_text;
    assert!(body.contains("perché"), "{body}");
    assert!(!body.contains("<p>"));
}

#[test]
fn two_text_parts_are_joined_with_newline() {
    let headers = "Content-Type: multipart/mixed; boundary=\"b\"";
    let body = b"--b\r\nContent-Type: text/plain\r\n\r\nfirst\r\n--b\r\nContent-Type: text/plain\r\n\r\nsecond\r\n--b--\r\n";
    assert_eq!(
        summarize(&with_body(headers, body)).body_text,
        "first\nsecond"
    );
}

#[test]
fn group_and_addressless_recipients_are_skipped() {
    let raw = with_body(
        "To: undisclosed-recipients:;\nCc: a@x.it, Team: b@x.it, c@x.it;",
        b"x",
    );
    let summary = summarize(&raw);
    assert!(summary.to_addresses.is_empty());
    assert_eq!(summary.cc_addresses, ["a@x.it", "b@x.it", "c@x.it"]);
}

#[test]
fn invalid_date_gives_none() {
    let raw = with_body("Date: not a date", b"x");
    assert_eq!(summarize(&raw).sent_at, None);
}

#[test]
fn missing_headers_give_empty_values() {
    let summary = summarize(&with_body("X-Other: 1", b"x"));
    assert_eq!(summary.subject, "");
    assert_eq!(summary.from_address, "");
    assert_eq!(summary.message_id, None);
    assert!(summary.to_addresses.is_empty());
}

#[test]
fn body_over_cap_is_truncated_on_char_boundary() {
    let mut body = vec![b'a'; MAX_BODY_TEXT_BYTES - 1];
    body.extend_from_slice("è".as_bytes());
    let raw = with_body("Content-Type: text/plain; charset=utf-8", &body);
    let text = summarize(&raw).body_text;
    assert_eq!(text.len(), MAX_BODY_TEXT_BYTES - 1);
    assert!(text.bytes().all(|byte| byte == b'a'));
}

#[test]
fn empty_input_gives_default_summary() {
    assert_eq!(ParsedMail::parse(b"").summary(), MessageSummary::default());
}
