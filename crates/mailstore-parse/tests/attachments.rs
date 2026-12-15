use mailstore_parse::ParsedMail;

const INLINE_IMAGE_RELATED: &[u8] = include_bytes!("fixtures/inline_image_related.eml");
const MIXED_ATTACHMENTS: &[u8] = include_bytes!("fixtures/mixed_attachments.eml");

fn mixed_message(parts: &[&str]) -> Vec<u8> {
    let mut raw = String::from(
        "From: a@test.com\nTo: b@test.com\nSubject: s\nMIME-Version: 1.0\n\
         Content-Type: multipart/mixed; boundary=\"b\"\n\n--b\n\
         Content-Type: text/plain\n\nbody\n",
    );
    for part in parts {
        raw.push_str("--b\n");
        raw.push_str(part);
        raw.push('\n');
    }
    raw.push_str("--b--\n");
    raw.replace('\n', "\r\n").into_bytes()
}

#[test]
fn inline_cid_image_is_not_listed() {
    let mail = ParsedMail::parse(INLINE_IMAGE_RELATED);
    assert!(mail.attachments().is_empty());
    assert!(!mail.summary().has_attachments);
}

#[test]
fn same_name_parts_get_distinct_indexes() {
    let attachments = ParsedMail::parse(MIXED_ATTACHMENTS).attachments();
    let indexes: Vec<usize> = attachments.iter().map(|info| info.index).collect();
    assert_eq!(indexes, [0, 1]);
    for info in &attachments {
        assert_eq!(info.file_name, "report.txt");
        assert_eq!(info.content_type, "text/plain");
    }
}

#[test]
fn attachment_bytes_are_decoded() {
    let mail = ParsedMail::parse(MIXED_ATTACHMENTS);
    let attachments = mail.attachments();
    let expected: [&[u8]; 2] = [b"first report", b"second report, longer"];
    for (info, content) in attachments.iter().zip(expected) {
        assert_eq!(mail.attachment_bytes(info.index).as_deref(), Some(content));
        assert_eq!(info.size, content.len() as u64);
    }
    assert!(mail.summary().has_attachments);
}

#[test]
fn out_of_range_index_gives_none() {
    let mail = ParsedMail::parse(MIXED_ATTACHMENTS);
    assert!(mail.attachment_bytes(2).is_none());
    assert!(mail.attachment_bytes(usize::MAX).is_none());
    assert!(ParsedMail::parse(b"").attachment_bytes(0).is_none());
}

#[test]
fn nameless_part_is_unnamed() {
    let raw = mixed_message(&[
        "Content-Type: application/pdf\nContent-Disposition: attachment\n\npdf-bytes",
    ]);
    let attachments = ParsedMail::parse(&raw).attachments();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].file_name, "unnamed");
    assert_eq!(attachments[0].content_type, "application/pdf");
}

#[test]
fn missing_content_type_is_octet_stream() {
    let raw = mixed_message(&["Content-Disposition: attachment; filename=\"a.bin\"\n\nraw-bytes"]);
    let attachments = ParsedMail::parse(&raw).attachments();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].content_type, "application/octet-stream");
}

#[test]
fn content_type_is_lowercased() {
    let raw = mixed_message(&["Content-Type: Application/PDF; name=\"a.pdf\"\n\npdf"]);
    assert_eq!(
        ParsedMail::parse(&raw).attachments()[0].content_type,
        "application/pdf"
    );
}

#[test]
fn content_id_with_attachment_disposition_is_listed() {
    let raw = mixed_message(&[
        "Content-Type: image/png\nContent-ID: <x@y>\nContent-Disposition: attachment; filename=\"x.png\"\n\npng",
    ]);
    assert_eq!(ParsedMail::parse(&raw).attachments().len(), 1);
}

#[test]
fn nested_rfc822_is_listed_once() {
    let raw = mixed_message(&[
        "Content-Type: message/rfc822\nContent-Disposition: attachment; filename=\"fwd.eml\"\n\n\
         From: x@test.com\nSubject: inner\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"i\"\n\n\
         --i\nContent-Type: text/plain\n\ninner body\n--i\n\
         Content-Type: application/pdf; name=\"inner.pdf\"\nContent-Disposition: attachment\n\npdf\n--i--",
    ]);
    let attachments = ParsedMail::parse(&raw).attachments();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].file_name, "fwd.eml");
    assert_eq!(attachments[0].content_type, "message/rfc822");
}
