use mailstore_parse::decode_text;

const REPLACEMENT: char = '\u{FFFD}';

#[test]
fn decodes_utf8_by_default() {
    assert_eq!(decode_text("caffè".as_bytes(), None), "caffè");
}

#[test]
fn uses_declared_windows_1252() {
    let bytes = [0x63, 0x61, 0x66, 0x66, 0xE8];
    assert_eq!(decode_text(&bytes, Some("windows-1252")), "caffè");
    assert_eq!(
        decode_text("caffè".as_bytes(), Some("windows-1252")),
        "caffÃ¨"
    );
}

#[test]
fn falls_back_to_windows_1252_on_invalid_utf8() {
    assert_eq!(decode_text(b"perch\xE9", None), "perché");
}

#[test]
fn undeclared_latin1_bytes_fall_back() {
    assert_eq!(decode_text(b"perch\xE9", Some("utf-8")), "perché");
}

#[test]
fn declared_iso_8859_1_maps_0x80_to_euro() {
    assert_eq!(decode_text(&[0x80], Some("iso-8859-1")), "€");
    assert_eq!(decode_text("è".as_bytes(), Some("iso-8859-1")), "Ã¨");
}

#[test]
fn unknown_label_uses_utf8_rule() {
    assert_eq!(decode_text("è".as_bytes(), Some("x-bogus")), "è");
    assert_eq!(decode_text(b"\xE8", Some("x-bogus")), "è");
}

#[test]
fn label_variants_resolve_to_their_encoding() {
    let labels = [
        "ISO-8859-1",
        " iso-8859-1 ",
        "\"ISO-8859-1\"",
        "'iso-8859-1'",
        "windows-1252",
    ];
    for label in labels {
        assert_eq!(decode_text("è".as_bytes(), Some(label)), "Ã¨", "{label}");
    }
}

#[test]
fn single_byte_declared_charset_never_returns_replacement() {
    let every_byte: Vec<u8> = (0..=255).collect();
    let decoded = decode_text(&every_byte, Some("windows-1252"));
    assert!(!decoded.contains(REPLACEMENT));
}

#[test]
fn declared_multibyte_charset_decodes() {
    let shift_jis = [0x93, 0xFA, 0x96, 0x7B];
    assert_eq!(decode_text(&shift_jis, Some("shift_jis")), "日本");
}

#[test]
fn valid_utf8_replacement_character_is_kept() {
    assert_eq!(decode_text("a\u{FFFD}b".as_bytes(), None), "a\u{FFFD}b");
}

#[test]
fn empty_input_gives_empty_string() {
    assert_eq!(decode_text(b"", None), "");
    assert_eq!(decode_text(b"", Some("iso-8859-1")), "");
}

#[test]
fn replacement_label_falls_back_to_utf8() {
    assert_eq!(decode_text(b"hello", Some("iso-2022-kr")), "hello");
}
