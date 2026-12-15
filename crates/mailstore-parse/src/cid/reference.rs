const SCHEME: &[u8] = b"cid:";
const DELIMITERS: &[u8] = b"\"'()<>";

pub(super) struct Found<'a> {
    pub(super) before: &'a str,
    pub(super) original: &'a str,
    pub(super) content_id: String,
    pub(super) rest: &'a str,
}

pub(super) fn next_reference(text: &str) -> Option<Found<'_>> {
    let bytes = text.as_bytes();
    let start = bytes
        .windows(SCHEME.len())
        .position(|window| window.eq_ignore_ascii_case(SCHEME))?;
    let id_start = start.saturating_add(SCHEME.len());
    let id_length = bytes
        .get(id_start..)?
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || DELIMITERS.contains(byte))
        .unwrap_or_else(|| bytes.len().saturating_sub(id_start));
    let end = id_start.saturating_add(id_length);
    Some(Found {
        before: text.get(..start)?,
        original: text.get(start..end)?,
        content_id: normalize(text.get(id_start..end)?),
        rest: text.get(end..)?,
    })
}

fn normalize(reference: &str) -> String {
    String::from_utf8_lossy(&percent_decode(reference.as_bytes())).to_ascii_lowercase()
}

fn percent_decode(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(input.len());
    let mut position = 0;
    while let Some(&byte) = input.get(position) {
        let escaped = (byte == b'%')
            .then(|| hex_pair(input, position.saturating_add(1)))
            .flatten();
        match escaped {
            Some(decoded) => {
                output.push(decoded);
                position = position.saturating_add(3);
            }
            None => {
                output.push(byte);
                position = position.saturating_add(1);
            }
        }
    }
    output
}

fn hex_pair(input: &[u8], at: usize) -> Option<u8> {
    let high = hex_value(*input.get(at)?)?;
    let low = hex_value(*input.get(at.saturating_add(1))?)?;
    high.checked_mul(16)?.checked_add(low)
}

fn hex_value(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}
