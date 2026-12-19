use mailstore_parse::ParsedMail;

const RAW: &[u8] = b"Subject: subject-marker\r\nFrom: sender-marker@example.test\r\n\
Content-Type: text/html\r\n\r\n<p>secret-body-marker</p>";

#[test]
fn content_debug_hides_message_text() {
    let printed = format!("{:?}", ParsedMail::parse(RAW).content());

    assert!(!printed.contains("secret-body-marker"));
    assert!(printed.contains("body_html_bytes"));
}

#[test]
fn summary_debug_hides_message_text() {
    let printed = format!("{:?}", ParsedMail::parse(RAW).summary());

    assert!(!printed.contains("secret-body-marker"));
    assert!(!printed.contains("subject-marker"));
    assert!(!printed.contains("sender-marker"));
}
