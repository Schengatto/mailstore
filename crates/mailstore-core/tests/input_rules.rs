use std::path::Path;

use mailstore_core::{
    CoreError, InputField, MAX_ROOT_PATH_BYTES, require_archive_root_path, require_secret,
    require_text, resolve_archive_root,
};
use mailstore_store::StoreError;
use secrecy::SecretString;

const MAX_BYTES: usize = 8;

fn assert_invalid<T: std::fmt::Debug>(result: Result<T, CoreError>, expected: InputField) {
    match result {
        Err(CoreError::InvalidInput(field)) => assert_eq!(field, expected),
        other => panic!("expected InvalidInput({expected:?}), got {other:?}"),
    }
}

#[test]
fn text_rejects_empty_and_whitespace_only() {
    assert_invalid(
        require_text(InputField::Email, "", MAX_BYTES),
        InputField::Email,
    );
    assert_invalid(
        require_text(InputField::Email, " \t ", MAX_BYTES),
        InputField::Email,
    );
}

#[test]
fn text_accepts_one_byte_and_exactly_max_bytes() {
    assert_eq!(require_text(InputField::Host, "a", MAX_BYTES).unwrap(), "a");
    let at_limit = "a".repeat(MAX_BYTES);
    assert_eq!(
        require_text(InputField::Host, &at_limit, MAX_BYTES).unwrap(),
        at_limit
    );
}

#[test]
fn text_rejects_one_byte_over_max() {
    let over_limit = "a".repeat(MAX_BYTES + 1);
    assert_invalid(
        require_text(InputField::Host, &over_limit, MAX_BYTES),
        InputField::Host,
    );
}

#[test]
fn text_counts_bytes_not_characters() {
    let two_bytes_each = "é".repeat(MAX_BYTES / 2);
    assert!(require_text(InputField::DisplayName, &two_bytes_each, MAX_BYTES).is_ok());
    let one_character_over = "é".repeat(MAX_BYTES / 2 + 1);
    assert_invalid(
        require_text(InputField::DisplayName, &one_character_over, MAX_BYTES),
        InputField::DisplayName,
    );
}

#[test]
fn text_trims_before_measuring() {
    let padded = format!("  {}  ", "a".repeat(MAX_BYTES));
    assert_eq!(
        require_text(InputField::Username, &padded, MAX_BYTES).unwrap(),
        "a".repeat(MAX_BYTES)
    );
}

#[test]
fn text_rejects_control_characters() {
    for text in ["a\nb", "a\tb", "a\0b", "a\u{7f}b", "a\r\nb"] {
        assert_invalid(
            require_text(InputField::Server, text, MAX_BYTES),
            InputField::Server,
        );
    }
}

#[test]
fn text_ignores_control_whitespace_at_the_edges() {
    assert_eq!(
        require_text(InputField::Server, "a\r\n", MAX_BYTES).unwrap(),
        "a"
    );
}

#[test]
fn secret_boundaries() {
    let secret = |text: &str| SecretString::from(text.to_owned());
    assert_invalid(
        require_secret(InputField::Password, &secret(""), MAX_BYTES),
        InputField::Password,
    );
    assert!(require_secret(InputField::Password, &secret("a"), MAX_BYTES).is_ok());
    assert!(
        require_secret(
            InputField::Password,
            &secret(&"a".repeat(MAX_BYTES)),
            MAX_BYTES
        )
        .is_ok()
    );
    assert_invalid(
        require_secret(
            InputField::Password,
            &secret(&"a".repeat(MAX_BYTES + 1)),
            MAX_BYTES,
        ),
        InputField::Password,
    );
}

#[test]
fn secret_keeps_surrounding_whitespace_significant() {
    let secret = SecretString::from(" ".repeat(MAX_BYTES));
    assert!(require_secret(InputField::Credential, &secret, MAX_BYTES).is_ok());
}

#[test]
fn root_path_must_be_absolute() {
    let relative = Path::new("archive").join("root");
    assert_invalid(require_archive_root_path(&relative), InputField::Root);
    assert_invalid(require_archive_root_path(Path::new("")), InputField::Root);
    assert!(require_archive_root_path(&std::env::temp_dir()).is_ok());
}

#[test]
fn root_path_rejects_network_and_device_prefixes() {
    for shape in [
        r"\\host\share",
        r"\\host@SSL\dav",
        r"\\?\UNC\host\share",
        r"\\?\C:\archive",
        r"\\.\C:\archive",
        r"\\.\pipe\archive",
    ] {
        assert_invalid(
            require_archive_root_path(Path::new(shape)),
            InputField::Root,
        );
    }
}

#[test]
fn root_path_rejects_control_characters() {
    for name in ["line\nbreak", "nul\0byte", "tab\tname"] {
        let path = std::env::temp_dir().join(name);
        assert_invalid(require_archive_root_path(&path), InputField::Root);
    }
}

#[test]
fn root_path_rejects_segments_ending_with_a_dot_or_space() {
    for name in ["archive.", "archive "] {
        let path = std::env::temp_dir().join(name).join("inner");
        assert_invalid(require_archive_root_path(&path), InputField::Root);
    }
}

#[test]
fn root_resolves_to_a_canonical_local_path() {
    let root = tempfile::TempDir::new().unwrap();

    let resolved = resolve_archive_root(root.path()).unwrap();

    assert!(resolved.is_absolute());
    assert!(require_archive_root_path(&resolved).is_ok());
    assert!(!resolved.to_string_lossy().starts_with(r"\\"));
    assert_eq!(
        std::fs::canonicalize(&resolved).unwrap(),
        std::fs::canonicalize(root.path()).unwrap()
    );
}

#[test]
fn missing_root_is_unavailable() {
    let root = tempfile::TempDir::new().unwrap();
    let missing = root.path().join("absent");

    assert!(matches!(
        resolve_archive_root(&missing),
        Err(CoreError::Store(StoreError::ArchiveUnavailable))
    ));
}

#[test]
fn root_path_length_boundary() {
    let base = std::env::temp_dir().join("x");
    let base_bytes = base.as_os_str().len();
    let at_limit = format!(
        "{}{}",
        base.display(),
        "a".repeat(MAX_ROOT_PATH_BYTES - base_bytes)
    );
    assert_eq!(Path::new(&at_limit).as_os_str().len(), MAX_ROOT_PATH_BYTES);
    assert!(require_archive_root_path(Path::new(&at_limit)).is_ok());
    let over_limit = format!("{at_limit}a");
    assert_invalid(
        require_archive_root_path(Path::new(&over_limit)),
        InputField::Root,
    );
}
