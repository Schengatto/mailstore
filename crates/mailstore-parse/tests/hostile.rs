mod common;

use common::exercise;

const HEADERS: &str = "From: a@test.com\r\nTo: b@test.com\r\nSubject: hostile\r\n";

fn multipart(boundary: &str, parts: &[String]) -> String {
    let mut raw = format!(
        "{HEADERS}MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n"
    );
    for part in parts {
        raw.push_str(&format!("--{boundary}\r\n{part}\r\n"));
    }
    raw
}

fn text_part(text: &str) -> String {
    format!("Content-Type: text/plain\r\n\r\n{text}")
}

fn file_part(index: usize, body: &str) -> String {
    format!(
        "Content-Type: application/octet-stream\r\n\
         Content-Disposition: attachment; filename=\"f{index}.bin\"\r\n\r\n{body}"
    )
}

#[test]
fn empty_input_gives_empty_values() {
    let observed = exercise(b"");
    assert_eq!(observed.summary, Default::default());
    assert_eq!(observed.content, Default::default());
    assert!(observed.attachments.is_empty());
    assert_eq!(observed.first_attachment_bytes, None);
}

#[test]
fn headers_only_message_has_empty_body() {
    let observed = exercise(format!("{HEADERS}\r\n").as_bytes());
    assert_eq!(observed.summary.subject, "hostile");
    assert_eq!(observed.summary.from_address, "a@test.com");
    assert!(observed.summary.body_text.is_empty());
    assert!(observed.attachments.is_empty());
}

#[test]
fn body_without_headers_keeps_empty_subject() {
    let observed = exercise(b"just a body line\r\nsecond line\r\n");
    assert!(observed.summary.subject.is_empty());
    assert!(observed.summary.from_address.is_empty());
    assert!(observed.attachments.is_empty());
}

#[test]
fn lf_only_lines_parse_headers_and_body() {
    let observed = exercise(b"From: a@test.com\nSubject: lf only\n\nline one\nline two\n");
    assert_eq!(observed.summary.subject, "lf only");
    assert!(observed.summary.body_text.contains("line two"));
}

#[test]
fn missing_closing_boundary_keeps_parts() {
    let raw = multipart("b", &[text_part("kept text"), file_part(0, "payload")]);
    let observed = exercise(raw.as_bytes());
    assert!(observed.summary.body_text.contains("kept text"));
    assert_eq!(observed.attachments.len(), 1);
}

#[test]
fn missing_boundary_parameter_keeps_headers() {
    let raw = format!(
        "{HEADERS}Content-Type: multipart/mixed\r\n\r\n--b\r\n{}\r\n--b--\r\n",
        text_part("orphan")
    );
    let observed = exercise(raw.as_bytes());
    assert_eq!(observed.summary.subject, "hostile");
    assert!(observed.summary.body_text.is_empty());
    assert_eq!(observed.attachments.len(), 1);
    assert_eq!(observed.attachments[0].content_type, "multipart/mixed");
}

#[test]
fn deeply_nested_multipart_messages_keep_headers() {
    let mut raw = String::from(HEADERS);
    for depth in 0..100 {
        raw.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=\"b{depth}\"\r\n\r\n--b{depth}\r\n"
        ));
    }
    raw.push_str("Content-Type: text/plain\r\n\r\ndeep\r\n");
    let observed = exercise(raw.as_bytes());
    assert_eq!(observed.summary.subject, "hostile");
}

#[test]
fn twenty_thousand_parts_are_capped_and_listed_in_order() {
    let parts: Vec<String> = (0..20_000).map(|index| file_part(index, "x")).collect();
    let raw = multipart("b", &parts);
    let observed = exercise(raw.as_bytes());
    let listed = observed.attachments.len();
    assert!(listed > 0 && listed < 20_000);
    assert_eq!(
        observed.attachments[listed - 1].file_name,
        format!("f{}.bin", listed - 1)
    );
    let last_bytes = observed.last_attachment_bytes.unwrap_or_default();
    assert!(last_bytes.starts_with(b"x"));
}

#[test]
fn invalid_base64_attachment_degrades_without_error() {
    let part = "Content-Type: application/octet-stream\r\n\
                Content-Disposition: attachment; filename=\"bad.bin\"\r\n\
                Content-Transfer-Encoding: base64\r\n\r\n!!!not*base64???";
    let raw = multipart("b", &[part.to_owned()]);
    let observed = exercise(raw.as_bytes());
    assert_eq!(observed.attachments.len(), 1);
    assert_eq!(observed.attachments[0].file_name, "bad.bin");
    assert!(observed.first_attachment_bytes.is_some());
}

#[test]
fn unknown_transfer_encoding_keeps_raw_text() {
    let raw = format!(
        "{HEADERS}Content-Type: text/plain\r\nContent-Transfer-Encoding: x-unknown\r\n\r\nraw body\r\n"
    );
    let observed = exercise(raw.as_bytes());
    assert!(observed.summary.body_text.contains("raw body"));
}

#[test]
fn one_megabyte_header_line_is_handled() {
    let raw = format!("{HEADERS}X-Long: {}\r\n\r\nafter\r\n", "a".repeat(1 << 20));
    let observed = exercise(raw.as_bytes());
    assert_eq!(observed.summary.subject, "hostile");
    assert!(observed.summary.body_text.contains("after"));
}

#[test]
fn nul_bytes_in_headers_and_body_are_handled() {
    let raw = b"From: a@test.com\r\nSubject: nul\0subject\r\n\r\nbody\0with\0nuls\r\n";
    let observed = exercise(raw);
    assert!(observed.summary.subject.starts_with("nul"));
    assert!(observed.summary.body_text.starts_with("body"));
}

#[test]
fn encoded_word_with_bogus_charset_degrades_to_text() {
    let raw = "From: a@test.com\r\nSubject: =?x-bogus-charset?B?Y2FmZQ==?=\r\n\r\nbody\r\n";
    let observed = exercise(raw.as_bytes());
    assert!(!observed.summary.subject.is_empty());
    assert!(observed.summary.subject.contains("cafe"));
}
