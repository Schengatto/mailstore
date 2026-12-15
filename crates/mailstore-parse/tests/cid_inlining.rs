use base64::{Engine, engine::general_purpose::STANDARD};
use mailstore_parse::{MAX_INLINED_BYTES, ParsedMail};

const INLINE_IMAGE_RELATED: &[u8] = include_bytes!("fixtures/inline_image_related.eml");

const PNG_BODY: &[u8] = b"png bytes";

struct InlinePart<'a> {
    content_type: &'a str,
    content_id: &'a str,
    body: &'a [u8],
}

fn png(content_id: &str) -> InlinePart<'_> {
    InlinePart {
        content_type: "image/png",
        content_id,
        body: PNG_BODY,
    }
}

fn related(html: &str, parts: &[InlinePart<'_>]) -> Vec<u8> {
    let mut raw = String::from(
        "From: a@test.com\r\nTo: b@test.com\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/related; boundary=\"b\"\r\n\r\n\
         --b\r\nContent-Type: text/html; charset=utf-8\r\n\r\n",
    );
    raw.push_str(html);
    raw.push_str("\r\n");
    let mut bytes = raw.into_bytes();
    for part in parts {
        bytes.extend_from_slice(
            format!(
                "--b\r\nContent-Type: {}\r\nContent-ID: {}\r\nContent-Disposition: inline\r\n\
                 Content-Transfer-Encoding: binary\r\n\r\n",
                part.content_type, part.content_id
            )
            .as_bytes(),
        );
        bytes.extend_from_slice(part.body);
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(b"--b--\r\n");
    bytes
}

fn html_of(raw: &[u8]) -> String {
    ParsedMail::parse(raw)
        .content()
        .body_html
        .unwrap_or_default()
}

fn png_uri() -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(PNG_BODY))
}

#[test]
fn inline_image_becomes_data_uri() {
    let html = html_of(INLINE_IMAGE_RELATED);
    assert!(html.contains("src=\"data:image/png;base64,"));
    assert!(!html.contains("cid:"));
}

#[test]
fn content_id_with_metacharacters_matches_literally() {
    let raw = related(
        "<img src=\"cid:a+b\"><img src=\"cid:aab\">",
        &[png("<a+b>")],
    );
    let html = html_of(&raw);
    assert!(html.contains(&format!("src=\"{}\"", png_uri())));
    assert!(html.contains("src=\"cid:aab\""));
}

#[test]
fn match_is_case_insensitive() {
    let raw = related("<img src=\"CID:LOGO@x\">", &[png("<logo@X>")]);
    assert!(html_of(&raw).contains(&png_uri()));
}

#[test]
fn bracketed_mixed_case_content_id_matches() {
    let raw = related("<img src=\"CID:img1@host\">", &[png("<Img1@Host>")]);
    assert!(html_of(&raw).contains(&png_uri()));
}

#[test]
fn percent_encoded_reference_matches() {
    let raw = related("<img src=\"cid:a%40b\">", &[png("<a@b>")]);
    assert!(html_of(&raw).contains(&png_uri()));
}

#[test]
fn quoted_unquoted_and_css_url_forms() {
    let raw = related(
        "<img src=\"cid:x\"><img src=cid:x><div style=\"background:url(cid:x)\"></div>",
        &[png("<x>")],
    );
    let html = html_of(&raw);
    assert_eq!(html.matches(&png_uri()).count(), 3);
    assert!(!html.contains("cid:"));
}

#[test]
fn unknown_reference_is_left_as_is() {
    let raw = related("<img src=\"cid:missing\">", &[png("<x>")]);
    assert!(html_of(&raw).contains("src=\"cid:missing\""));
}

#[test]
fn prefix_is_not_rewritten() {
    let raw = related("<img src=\"cid:ab\">", &[png("<a>")]);
    assert!(html_of(&raw).contains("src=\"cid:ab\""));
}

#[test]
fn svg_and_html_parts_are_not_inlined() {
    let svg = InlinePart {
        content_type: "image/svg+xml",
        content_id: "<s>",
        body: b"<svg/>",
    };
    let html_part = InlinePart {
        content_type: "text/html",
        content_id: "<h>",
        body: b"<p>x</p>",
    };
    let raw = related("<img src=\"cid:s\"><img src=\"cid:h\">", &[svg, html_part]);
    let html = html_of(&raw);
    assert!(html.contains("cid:s"));
    assert!(html.contains("cid:h"));
    assert!(!html.contains("data:"));
}

#[test]
fn quote_in_content_type_cannot_reach_output() {
    let hostile = InlinePart {
        content_type: "image/png\" onerror=\"x",
        content_id: "<x>",
        body: PNG_BODY,
    };
    let raw = related("<img src=\"cid:x\">", &[hostile]);
    let html = html_of(&raw);
    assert!(!html.contains("onerror"));
    assert!(!html.contains("data:"));
    assert!(html.contains("<img src=\"cid:x\">"));
}

#[test]
fn budget_exhaustion_leaves_later_references() {
    let big = vec![b'A'; MAX_INLINED_BYTES / 2 + 1];
    let part = InlinePart {
        content_type: "image/png",
        content_id: "<big>",
        body: &big,
    };
    let raw = related("<img src=\"cid:big\"><img src=\"cid:big\">", &[part]);
    let html = html_of(&raw);
    assert_eq!(html.matches("data:image/png;base64,").count(), 1);
    assert_eq!(html.matches("cid:big").count(), 1);
}

#[test]
fn html_only_text_stand_in_is_not_body_html() {
    let raw = b"From: a@test.com\r\nContent-Type: text/plain\r\n\r\nplain only\r\n";
    let content = ParsedMail::parse(raw).content();
    assert_eq!(content.body_html, None);
    assert!(content.body_text.contains("plain only"));
}

#[test]
fn non_ascii_html_around_reference_is_preserved() {
    let raw = related("<p>\u{e9} cid:x \u{fc}</p>", &[png("<x>")]);
    let expected = format!("<p>\u{e9} {} \u{fc}</p>", png_uri());
    assert!(html_of(&raw).contains(&expected));
}

#[test]
fn non_ascii_reference_is_left_as_written() {
    let raw = related("<p>\u{e9}</p><img src=\"cid:\u{e9}\">", &[png("<x>")]);
    assert!(html_of(&raw).contains("<p>\u{e9}</p><img src=\"cid:\u{e9}\">"));
}

#[test]
fn malformed_percent_sequences_stay_literal() {
    let html = "<img src=\"cid:%zz\"><img src=\"cid:x%\"><img src=\"cid:x%4\">";
    let raw = related(html, &[png("<x>")]);
    let output = html_of(&raw);
    assert!(output.contains("src=\"cid:%zz\""));
    assert!(output.contains("src=\"cid:x%\""));
    assert!(output.contains("src=\"cid:x%4\""));
    assert!(!output.contains("data:"));
}

#[test]
fn malformed_percent_sequences_match_a_literal_content_id() {
    let raw = related("<img src=\"cid:x%4\">", &[png("<x%4>")]);
    assert!(html_of(&raw).contains(&png_uri()));
}

#[test]
fn uppercase_percent_escape_matches_case_insensitively() {
    let raw = related("<img src=\"cid:a%4Fb\">", &[png("<aOb>")]);
    assert!(html_of(&raw).contains(&png_uri()));
}
