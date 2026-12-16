#[cfg(test)]
mod support;

use mailstore_core::content::{
    MAX_VIEW_ATTACHMENTS, MAX_VIEW_HTML_BYTES, MAX_VIEW_TEXT_BYTES, message_content, read_message,
};
use mailstore_core::{CoreError, MessageRowId, contained};
use support::archive::{FakeClock, installed_session};
use support::catalog_seed::{fixture, seed_folder_messages};
use tempfile::TempDir;

#[cfg(test)]
fn plain_message(body: &str) -> Vec<u8> {
    format!("Subject: s\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{body}").into_bytes()
}

#[cfg(test)]
fn html_message(html: &str) -> Vec<u8> {
    format!("Subject: s\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}").into_bytes()
}

#[cfg(test)]
fn with_attachments(count: usize) -> Vec<u8> {
    let mut raw = String::from(
        "Subject: s\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
         --b\r\nContent-Type: text/plain\r\n\r\nhello\r\n",
    );
    for index in 0..count {
        raw.push_str(&format!(
            "--b\r\nContent-Type: application/octet-stream\r\n\
             Content-Disposition: attachment; filename=\"f{index}.bin\"\r\n\r\nx\r\n"
        ));
    }
    raw.push_str("--b--\r\n");
    raw.into_bytes()
}

#[tokio::test]
async fn content_returns_text_html_and_attachments() {
    let raw = b"Subject: s\r\nContent-Type: multipart/mixed; boundary=\"outer\"\r\n\r\n\
--outer\r\nContent-Type: multipart/related; boundary=\"inner\"\r\n\r\n\
--inner\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>hi <img src=\"cid:pic\"></p>\r\n\
--inner\r\nContent-Type: image/png\r\nContent-ID: <pic>\r\nContent-Transfer-Encoding: base64\r\n\
Content-Disposition: inline\r\n\r\niVBORw0KGgo=\r\n--inner--\r\n\
--outer\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"a.pdf\"\r\n\
\r\npdf-bytes\r\n--outer--\r\n"
        .to_vec();

    let view = message_content(raw).await.unwrap();

    assert!(view.body_text.contains("hi"));
    assert!(view.body_html.unwrap().contains("data:image/"));
    assert!(!view.text_truncated && !view.html_omitted);
    assert_eq!(view.attachments.len(), 1);
    assert_eq!(view.attachments[0].file_name, "a.pdf");
    assert_eq!(view.attachments_omitted, 0);
}

#[tokio::test]
async fn debug_output_does_not_contain_message_content() {
    let raw = b"Subject: s\r\nContent-Type: text/html\r\n\r\n<p>secret-body-marker</p>".to_vec();

    let view = message_content(raw).await.unwrap();
    let printed = format!("{view:?}");

    assert!(!printed.contains("secret-body-marker"));
    assert!(printed.contains("body_text_bytes"));
}

#[tokio::test]
async fn text_at_exact_cap_is_not_truncated() {
    let view = message_content(plain_message(&"a".repeat(MAX_VIEW_TEXT_BYTES)))
        .await
        .unwrap();

    assert_eq!(view.body_text.len(), MAX_VIEW_TEXT_BYTES);
    assert!(!view.text_truncated);
}

#[tokio::test]
async fn text_cap_cuts_on_char_boundary() {
    let body = format!("{}😀", "a".repeat(MAX_VIEW_TEXT_BYTES - 1));

    let view = message_content(plain_message(&body)).await.unwrap();

    assert_eq!(view.body_text.len(), MAX_VIEW_TEXT_BYTES - 1);
    assert!(view.text_truncated);
}

#[tokio::test]
async fn html_at_16_mib_kept() {
    let view = message_content(html_message(&"a".repeat(MAX_VIEW_HTML_BYTES)))
        .await
        .unwrap();

    assert_eq!(view.body_html.unwrap().len(), MAX_VIEW_HTML_BYTES);
    assert!(!view.html_omitted);
}

#[tokio::test]
async fn html_over_16_mib_omitted() {
    let view = message_content(html_message(&"a".repeat(MAX_VIEW_HTML_BYTES + 1)))
        .await
        .unwrap();

    assert!(view.body_html.is_none());
    assert!(view.html_omitted);
}

#[tokio::test]
async fn attachments_capped_at_1000() {
    let view = message_content(with_attachments(MAX_VIEW_ATTACHMENTS + 1))
        .await
        .unwrap();

    assert_eq!(view.attachments.len(), MAX_VIEW_ATTACHMENTS);
    assert_eq!(view.attachments_omitted, 1);
}

#[tokio::test]
async fn contained_turns_panic_into_message_unparsable() {
    let outcome = contained(|| -> u8 { panic!("boom") }).await;

    assert!(matches!(outcome, Err(CoreError::MessageUnparsable)));
}

#[test]
fn read_message_unknown_id_is_message_not_found() {
    let mut fixture = fixture();
    let access = fixture.session.archive().unwrap();
    seed_folder_messages(&access, 1, "report");

    let outcome = read_message(&access, MessageRowId::new(9_999));

    assert!(matches!(outcome, Err(CoreError::MessageNotFound)));
}

#[test]
fn read_message_while_locked_is_vault_locked() {
    let (root, scratch) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let mut session: mailstore_core::VaultSession<FakeClock> = installed_session(
        root.path(),
        scratch.path(),
        mailstore_core::Protection::Plaintext,
    );
    session.lock().unwrap();

    let outcome = session
        .archive()
        .and_then(|access| read_message(&access, MessageRowId::new(1)));

    assert!(matches!(outcome, Err(CoreError::VaultLocked)));
}
