use std::fs;
use std::path::{Path, PathBuf};

const SKIPPED_DIRECTORIES: [&str; 7] = [
    "target",
    "node_modules",
    ".git",
    ".worktrees",
    ".tmp",
    ".superpowers",
    ".claude",
];
const TEXT_EXTENSIONS: [&str; 8] = ["rs", "toml", "json", "yml", "yaml", "ts", "tsx", "md"];
const RELAXED_VERIFICATION_PATTERNS: [&str; 4] =
    ["dangerous", "ServerCertVerifier", "NoVerifier", "danger"];
const LOOPBACK_FORBIDDEN_PATTERNS: [&str; 3] = ["0.0.0.0", "UNSPECIFIED", "localhost"];
const GOOGLE_CLIENT_ID_SUFFIX: &str = concat!(".apps.", "googleusercontent", ".com");
const GOOGLE_CLIENT_SECRET_PREFIX: &str = concat!("GOCSP", "X-");
const MINIMUM_CLIENT_ID_DIGITS: usize = 6;

#[cfg(test)]
struct SourceFile {
    path: PathBuf,
    text: String,
}

#[cfg(test)]
fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[cfg(test)]
fn provider_sources(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

#[cfg(test)]
fn is_skipped(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| SKIPPED_DIRECTORIES.contains(&name))
}

#[cfg(test)]
fn has_text_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| TEXT_EXTENSIONS.contains(&extension))
}

#[cfg(test)]
fn read_text_file(path: PathBuf) -> Option<SourceFile> {
    if !path.is_file() || !has_text_extension(&path) {
        return None;
    }
    let text = fs::read_to_string(&path).ok()?;
    Some(SourceFile { path, text })
}

#[cfg(test)]
fn collect_text_files(directory: &Path, files: &mut Vec<SourceFile>) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !is_skipped(&path) {
            collect_text_files(&path, files);
        } else {
            files.extend(read_text_file(path));
        }
    }
}

#[cfg(test)]
fn text_files_under(directory: &Path) -> Vec<SourceFile> {
    let mut files = Vec::new();
    collect_text_files(directory, &mut files);
    assert!(!files.is_empty(), "no text files found under {directory:?}");
    files
}

#[cfg(test)]
fn files_containing(files: &[SourceFile], pattern: &str) -> Vec<String> {
    files
        .iter()
        .filter(|file| file.text.contains(pattern))
        .map(|file| file.path.display().to_string())
        .collect()
}

#[cfg(test)]
fn digits_before(text: &str, end: usize) -> usize {
    text[..end]
        .chars()
        .rev()
        .take_while(|character| character.is_ascii_alphanumeric() || *character == '-')
        .filter(char::is_ascii_digit)
        .count()
}

#[cfg(test)]
fn has_google_client_id(text: &str) -> bool {
    text.match_indices(GOOGLE_CLIENT_ID_SUFFIX)
        .any(|(index, _)| digits_before(text, index) >= MINIMUM_CLIENT_ID_DIGITS)
}

#[test]
fn no_google_client_id_in_repository() {
    let files = text_files_under(&repository_root());

    let offenders: Vec<String> = files
        .iter()
        .filter(|file| has_google_client_id(&file.text))
        .map(|file| file.path.display().to_string())
        .collect();

    assert_eq!(offenders, Vec::<String>::new());
}

#[test]
fn no_google_client_secret_in_repository() {
    let files = text_files_under(&repository_root());

    let offenders = files_containing(&files, GOOGLE_CLIENT_SECRET_PREFIX);

    assert_eq!(offenders, Vec::<String>::new());
}

#[test]
fn oauth_sources_never_relax_certificate_checks() {
    let files = text_files_under(&provider_sources("src/oauth"));

    for pattern in RELAXED_VERIFICATION_PATTERNS {
        assert_eq!(
            files_containing(&files, pattern),
            Vec::<String>::new(),
            "{pattern}"
        );
    }
}

#[test]
fn loopback_binds_only_ipv4_loopback() {
    let files = text_files_under(&provider_sources("src/oauth/loopback"));

    for pattern in LOOPBACK_FORBIDDEN_PATTERNS {
        assert_eq!(
            files_containing(&files, pattern),
            Vec::<String>::new(),
            "{pattern}"
        );
    }
}

#[cfg(test)]
fn planted_file_matches(needle: &str) -> bool {
    let directory = tempfile::tempdir().unwrap();
    let planted = directory.path().join("planted.rs");
    fs::write(&planted, format!("let value = \"{needle}\";")).unwrap();
    fs::write(directory.path().join("clean.rs"), "let value = 1;").unwrap();

    let files = text_files_under(directory.path());

    files_containing(&files, needle) == vec![planted.display().to_string()]
}

#[test]
fn scanner_returns_the_file_planted_with_each_needle_kind() {
    assert!(planted_file_matches(GOOGLE_CLIENT_SECRET_PREFIX));
    for pattern in RELAXED_VERIFICATION_PATTERNS {
        assert!(planted_file_matches(pattern), "{pattern}");
    }
    for pattern in LOOPBACK_FORBIDDEN_PATTERNS {
        assert!(planted_file_matches(pattern), "{pattern}");
    }
}

#[test]
fn scanner_ignores_a_clean_directory() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("clean.rs"), "let value = 1;").unwrap();

    let files = text_files_under(directory.path());

    assert_eq!(
        files_containing(&files, GOOGLE_CLIENT_SECRET_PREFIX),
        Vec::<String>::new()
    );
}

#[test]
fn repository_walk_reaches_this_guard_file() {
    let guard_path = Path::new("crates")
        .join("mailstore-providers")
        .join("tests")
        .join("oauth_repository_guard.rs");

    let files = text_files_under(&repository_root());

    assert!(files.iter().any(|file| file.path.ends_with(&guard_path)));
}

#[test]
fn client_id_detector_flags_real_looking_identifiers_only() {
    let suffix = GOOGLE_CLIENT_ID_SUFFIX;

    assert!(has_google_client_id(&format!("1234567890-abcdef{suffix}")));
    assert!(!has_google_client_id(&format!("your-client-id{suffix}")));
    assert!(!has_google_client_id(suffix));
}
