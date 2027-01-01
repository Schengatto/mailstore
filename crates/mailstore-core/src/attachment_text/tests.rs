use std::borrow::Cow;
use std::time::Duration;

use mailstore_parse::ParsedMail;

use super::{LIMITS, Limits, attachment_text, collect_text};

#[cfg(test)]
fn message_with(attachments: &[(&str, &str)]) -> Vec<u8> {
    let mut raw = String::from(
        "Subject: s\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
         --b\r\nContent-Type: text/plain\r\n\r\nbody\r\n",
    );
    for (file_name, content) in attachments {
        raw.push_str(&format!(
            "--b\r\nContent-Type: application/octet-stream\r\n\
             Content-Disposition: attachment; filename=\"{file_name}\"\r\n\r\n{content}\r\n"
        ));
    }
    raw.push_str("--b--\r\n");
    raw.into_bytes()
}

#[cfg(test)]
fn run(
    raw: &[u8],
    limits: Limits,
    mut extract: impl FnMut(Vec<u8>, Duration) -> String,
) -> (String, Vec<usize>) {
    let mail = ParsedMail::parse(raw);
    let mut decoded = Vec::new();
    let text = collect_text(
        mail.attachments(),
        limits,
        |index| {
            decoded.push(index);
            mail.attachment_bytes(index).map(Cow::into_owned)
        },
        |_, bytes, time_left| extract(bytes, time_left),
    );
    (text, decoded)
}

#[cfg(test)]
fn collected(raw: &[u8], limits: Limits) -> String {
    run(raw, limits, |bytes, _| {
        String::from_utf8_lossy(&bytes).into_owned()
    })
    .0
}

#[test]
fn texts_are_joined_with_newlines_and_empty_ones_skipped() {
    let raw = message_with(&[("a.txt", "one"), ("b.txt", ""), ("c.txt", "two")]);

    assert_eq!(collected(&raw, LIMITS), "one\ntwo");
}

#[test]
fn only_the_first_twenty_extractable_attachments_are_read() {
    let names: Vec<String> = (0..21).map(|index| format!("{index}.txt")).collect();
    let words: Vec<String> = (0..21).map(|index| format!("word{index}")).collect();
    let mut parts = vec![("photo.png", "pixels")];
    parts.extend(
        names
            .iter()
            .zip(&words)
            .map(|(name, word)| (name.as_str(), word.as_str())),
    );

    let text = attachment_text(&ParsedMail::parse(&message_with(&parts)));

    assert_eq!(text.lines().count(), 20);
    assert!(text.ends_with("word19"), "{text}");
    assert!(!text.contains("pixels"), "{text}");
}

#[test]
fn an_attachment_over_the_remaining_input_budget_is_skipped() {
    let raw = message_with(&[("a.txt", "1234"), ("b.txt", "56789"), ("c.txt", "ab")]);
    let limits = Limits {
        input_bytes: 6,
        ..LIMITS
    };

    assert_eq!(collected(&raw, limits), "1234\nab");
}

#[test]
fn the_total_text_is_cut_on_a_char_boundary() {
    let raw = message_with(&[("a.txt", "abc"), ("b.txt", "é")]);
    let limits = Limits {
        text_bytes: 5,
        ..LIMITS
    };

    assert_eq!(collected(&raw, limits), "abc\n");
}

#[test]
fn a_full_text_stops_further_extraction() {
    let raw = message_with(&[("a.txt", "abc"), ("b.txt", "never")]);
    let limits = Limits {
        text_bytes: 3,
        ..LIMITS
    };
    let mut calls = 0;

    run(&raw, limits, |_, _| {
        calls += 1;
        "abc".to_owned()
    });

    assert_eq!(calls, 1);
}

#[test]
fn nothing_new_is_started_once_the_time_budget_is_spent() {
    let raw = message_with(&[("a.txt", "one")]);
    let limits = Limits {
        time: Duration::ZERO,
        ..LIMITS
    };

    assert_eq!(collected(&raw, limits), "");
}

#[test]
fn an_attachment_over_the_remaining_input_budget_is_never_decoded() {
    let raw = message_with(&[("a.txt", "1234"), ("b.txt", "56789"), ("c.txt", "ab")]);
    let limits = Limits {
        input_bytes: 6,
        ..LIMITS
    };

    let (_, decoded) = run(&raw, limits, |_, _| String::new());

    assert_eq!(decoded, [0, 2]);
}

#[test]
fn each_extraction_receives_what_is_left_of_the_time_budget() {
    let raw = message_with(&[("a.txt", "one"), ("b.txt", "two")]);
    let mut granted = Vec::new();

    run(&raw, LIMITS, |_, time_left| {
        granted.push(time_left);
        std::thread::sleep(Duration::from_millis(20));
        String::new()
    });

    assert!(granted[0] <= LIMITS.time, "{granted:?}");
    assert!(
        granted[1] <= LIMITS.time - Duration::from_millis(20),
        "{granted:?}"
    );
}
