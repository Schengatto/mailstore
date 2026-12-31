use crate::limits::UNNAMED_ATTACHMENT;

const MAX_FILE_NAME_BYTES: usize = 255;
const MAX_EXTENSION_BYTES: usize = 32;
const REPLACEMENT: char = '_';
const FORBIDDEN: [char; 7] = [':', '*', '?', '"', '<', '>', '|'];
const BIDIRECTIONAL_CONTROLS: [char; 12] = [
    '\u{061C}', '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}',
    '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
];
const RESERVED_DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];

pub fn safe_file_name(untrusted: &str) -> String {
    let last_component = untrusted.rsplit(['/', '\\']).next().unwrap_or_default();
    let replaced: String = last_component.chars().map(replace_unsafe).collect();
    let trimmed = trim_trailing_dots_and_spaces(&replaced);
    if trimmed.is_empty() {
        return UNNAMED_ATTACHMENT.to_owned();
    }
    let shortened = shorten(&avoid_reserved_device(trimmed));
    let result = trim_trailing_dots_and_spaces(&shortened);
    if result.is_empty() {
        return UNNAMED_ATTACHMENT.to_owned();
    }
    result.to_owned()
}

fn replace_unsafe(character: char) -> char {
    let unsafe_character = character.is_control()
        || FORBIDDEN.contains(&character)
        || BIDIRECTIONAL_CONTROLS.contains(&character);
    if unsafe_character {
        REPLACEMENT
    } else {
        character
    }
}

fn trim_trailing_dots_and_spaces(name: &str) -> &str {
    name.trim_end_matches(['.', ' '])
}

fn avoid_reserved_device(name: &str) -> String {
    if is_reserved_device(name) {
        format!("{REPLACEMENT}{name}")
    } else {
        name.to_owned()
    }
}

fn is_reserved_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let upper = stem.to_ascii_uppercase();
    RESERVED_DEVICES.contains(&upper.as_str()) || is_numbered_device(&upper)
}

fn is_numbered_device(upper_stem: &str) -> bool {
    NUMBERED_DEVICES.iter().any(|prefix| {
        upper_stem
            .strip_prefix(prefix)
            .is_some_and(|number| matches!(number.as_bytes(), [b'0'..=b'9']))
    })
}

fn shorten(name: &str) -> String {
    if name.len() <= MAX_FILE_NAME_BYTES {
        return name.to_owned();
    }
    let (stem, extension) = split_extension(name);
    let budget = MAX_FILE_NAME_BYTES - extension.len();
    format!("{}{extension}", truncate_on_boundary(stem, budget))
}

fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= MAX_EXTENSION_BYTES => name.split_at(dot),
        _ => (name, ""),
    }
}

fn truncate_on_boundary(text: &str, max_bytes: usize) -> &str {
    let end = text
        .char_indices()
        .map(|(start, character)| start + character.len_utf8())
        .take_while(|end| *end <= max_bytes)
        .last()
        .unwrap_or(0);
    &text[..end]
}
