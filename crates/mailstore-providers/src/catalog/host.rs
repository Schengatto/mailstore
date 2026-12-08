const MAX_HOST_NAME_LENGTH: usize = 253;
const MAX_HOST_LABEL_LENGTH: usize = 63;

pub fn is_valid_host_name(text: &str) -> bool {
    (1..=MAX_HOST_NAME_LENGTH).contains(&text.len()) && text.split('.').all(is_valid_host_label)
}

fn is_valid_host_label(label: &str) -> bool {
    (1..=MAX_HOST_LABEL_LENGTH).contains(&label.len())
        && label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !label.starts_with('-')
        && !label.ends_with('-')
}
