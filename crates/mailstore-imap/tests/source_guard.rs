use std::fs;
use std::path::{Path, PathBuf};

const PRODUCTION_SOURCE_COUNT: usize = 9;
const REQUIRED_SOURCES: [&str; 3] = ["session/mod.rs", "session/messages.rs", "transport.rs"];
const ALLOWED_RAW_COMMAND: &str = "run_command_and_check_ok(\"STARTTLS\", None)";
const MUTATING_PATTERNS: [&str; 25] = [
    ".select(",
    ".fetch(",
    ".store(",
    ".uid_store(",
    ".copy(",
    ".uid_copy(",
    ".mv(",
    ".uid_mv(",
    ".append(",
    ".expunge(",
    ".uid_expunge(",
    ".create(",
    ".delete(",
    ".rename(",
    ".subscribe(",
    ".unsubscribe(",
    ".idle(",
    ".close(",
    ".search(",
    "BODY[",
    "RFC822",
    "impl Deref",
    "impl DerefMut",
    "fn into_inner",
    "pub inner",
];
const RELAXED_VERIFICATION_PATTERNS: [&str; 4] =
    ["dangerous", "ServerCertVerifier", "NoVerifier", "danger"];

fn collect_rust_files(directory: &Path, files: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("{} is unreadable: {error}", directory.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|error| panic!("directory entry is unreadable: {error}"))
            .path();
        if path.is_dir() {
            collect_rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

fn relative_name(path: &Path) -> String {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
    let Ok(relative) = path.strip_prefix(root) else {
        panic!("{} is not under src", path.display());
    };
    relative.to_string_lossy().replace('\\', "/")
}

fn production_sources() -> Vec<(String, String)> {
    let mut paths = Vec::new();
    collect_rust_files(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
        &mut paths,
    );
    let sources: Vec<(String, String)> = paths
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path)
                .unwrap_or_else(|error| panic!("{} is unreadable: {error}", path.display()));
            (relative_name(path), text)
        })
        .collect();
    assert_eq!(
        sources.len(),
        PRODUCTION_SOURCE_COUNT,
        "unexpected production source set: {:?}",
        sources.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
    for required in REQUIRED_SOURCES {
        assert!(
            sources.iter().any(|(name, _)| name == required),
            "{required} is missing from the production sources"
        );
    }
    sources
}

fn forbidden_occurrences(patterns: &[&str]) -> Vec<String> {
    let mut occurrences = Vec::new();
    for (name, text) in production_sources() {
        for pattern in patterns {
            if text.contains(pattern) {
                occurrences.push(format!("{name} contains {pattern}"));
            }
        }
    }
    occurrences
}

#[test]
fn session_source_calls_no_mutating_method() {
    assert_eq!(
        forbidden_occurrences(&MUTATING_PATTERNS),
        Vec::<String>::new()
    );
    for (name, text) in production_sources() {
        let unexpected =
            text.matches("run_command").count() - text.matches(ALLOWED_RAW_COMMAND).count();
        assert_eq!(unexpected, 0, "{name} issues a raw run_command");
    }
}

#[test]
fn source_never_relaxes_certificate_verification() {
    assert_eq!(
        forbidden_occurrences(&RELAXED_VERIFICATION_PATTERNS),
        Vec::<String>::new()
    );
}
