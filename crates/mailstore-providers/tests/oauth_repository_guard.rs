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

struct SourceFile {
    path: PathBuf,
    text: String,
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn provider_sources(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

fn is_skipped(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| SKIPPED_DIRECTORIES.contains(&name))
}

fn has_text_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| TEXT_EXTENSIONS.contains(&extension))
}

fn read_text_file(path: PathBuf) -> Option<SourceFile> {
    if !path.is_file() || !has_text_extension(&path) {
        return None;
    }
    let text = fs::read_to_string(&path).ok()?;
    Some(SourceFile { path, text })
}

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

fn text_files_under(directory: &Path) -> Vec<SourceFile> {
    let mut files = Vec::new();
    collect_text_files(directory, &mut files);
    assert!(!files.is_empty(), "no text files found under {directory:?}");
    files
}

fn files_containing(files: &[SourceFile], pattern: &str) -> Vec<String> {
    files
        .iter()
        .filter(|file| file.text.contains(pattern))
        .map(|file| file.path.display().to_string())
        .collect()
}

fn digits_before(text: &str, end: usize) -> usize {
    text[..end]
        .chars()
        .rev()
        .take_while(|character| character.is_ascii_alphanumeric() || *character == '-')
        .filter(char::is_ascii_digit)
        .count()
}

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
        assert_eq!(files_containing(&files, pattern), Vec::<String>::new(), "{pattern}");
    }
}

#[test]
fn loopback_binds_only_ipv4_loopback() {
    let files = text_files_under(&provider_sources("src/oauth/loopback"));

    for pattern in LOOPBACK_FORBIDDEN_PATTERNS {
        assert_eq!(files_containing(&files, pattern), Vec::<String>::new(), "{pattern}");
    }
}

#[test]
fn client_id_detector_flags_real_looking_identifiers_only() {
    let suffix = GOOGLE_CLIENT_ID_SUFFIX;

    assert!(has_google_client_id(&format!("1234567890-abcdef{suffix}")));
    assert!(!has_google_client_id(&format!("your-client-id{suffix}")));
    assert!(!has_google_client_id(suffix));
}
