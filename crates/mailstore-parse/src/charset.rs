use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};
use mail_parser::MessagePart;

pub fn decode_text(bytes: &[u8], declared_charset: Option<&str>) -> String {
    let declared = declared_charset.and_then(resolve_label);
    let Some(encoding) = declared else {
        return decode_utf8_with_fallback(bytes);
    };
    if encoding == UTF_8 {
        return decode_utf8_with_fallback(bytes);
    }
    encoding.decode_without_bom_handling(bytes).0.into_owned()
}

fn resolve_label(label: &str) -> Option<&'static Encoding> {
    let unquoted = label.trim().trim_matches(|c| c == '"' || c == '\'');
    Encoding::for_label(unquoted.as_bytes())
}

fn decode_utf8_with_fallback(bytes: &[u8]) -> String {
    let (decoded, had_errors) = UTF_8.decode_without_bom_handling(bytes);
    if !had_errors {
        return decoded.into_owned();
    }
    WINDOWS_1252
        .decode_without_bom_handling(bytes)
        .0
        .into_owned()
}

#[allow(dead_code)]
pub(crate) fn part_charset<'a>(part: &'a MessagePart<'_>) -> Option<&'a str> {
    part.content_type()?.attribute("charset")
}
