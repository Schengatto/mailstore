use std::fs;
use std::path::{Path, PathBuf};

const REQUIRED_SOURCES: [&str; 3] = ["session/mod.rs", "session/messages.rs", "transport.rs"];
const ALLOWED_RAW_COMMANDS: [&str; 5] = [
    "run_command_and_check_ok(\"STARTTLS\", None)",
    r#"run_command("LIST \"\" *")"#,
    r#"run_command(format!("EXAMINE {}", quoted(folder)?))"#,
    r#"run_command(format!("UID SEARCH {}", range.search_query()))"#,
    r#"run_command(format!("UID FETCH {uid} {FETCH_ITEMS}"))"#,
];
const FETCH_ITEMS_DECLARATION: &str = r#"const FETCH_ITEMS: &str = "(UID FLAGS BODY.PEEK[])";"#;
const CLIENT_SESSION_OWNERS: [&str; 2] = ["credentials.rs", "session/mod.rs"];
const MUTATING_METHODS: [&str; 20] = [
    "select",
    "fetch",
    "uid_fetch",
    "store",
    "uid_store",
    "copy",
    "uid_copy",
    "mv",
    "uid_mv",
    "append",
    "expunge",
    "uid_expunge",
    "create",
    "delete",
    "rename",
    "subscribe",
    "unsubscribe",
    "idle",
    "close",
    "search",
];
const FORBIDDEN_LITERALS: [&str; 9] = [
    "BODY[",
    "BINARY[",
    "RFC822",
    "impl Deref",
    "fn into_inner",
    "pub inner",
    "pub(crate) inner",
    "pub(super) inner",
    "&mut Session",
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
    for required in REQUIRED_SOURCES {
        assert!(
            sources.iter().any(|(name, _)| name == required),
            "{required} is missing from the production sources"
        );
    }
    sources
}

fn forbidden_occurrences(patterns: &[String]) -> Vec<String> {
    let mut occurrences = Vec::new();
    for (name, text) in production_sources() {
        for pattern in patterns {
            if text.contains(pattern.as_str()) {
                occurrences.push(format!("{name} contains {pattern}"));
            }
        }
    }
    occurrences
}

fn mutating_patterns() -> Vec<String> {
    let methods = MUTATING_METHODS
        .iter()
        .flat_map(|method| [format!(".{method}("), format!("::{method}(")]);
    let literals = FORBIDDEN_LITERALS
        .iter()
        .map(|literal| (*literal).to_owned());
    methods.chain(literals).collect()
}

#[test]
fn session_source_calls_no_mutating_method() {
    assert_eq!(
        forbidden_occurrences(&mutating_patterns()),
        Vec::<String>::new()
    );
    for (name, text) in production_sources() {
        let allowed: usize = ALLOWED_RAW_COMMANDS
            .iter()
            .map(|command| text.matches(command).count())
            .sum();
        let unexpected = text.matches("run_command").count() - allowed;
        assert_eq!(unexpected, 0, "{name} issues a raw run_command");
    }
}

#[test]
fn message_fetch_requests_only_peeked_bodies() {
    let declarations = production_sources()
        .into_iter()
        .filter(|(_, text)| text.contains("const FETCH_ITEMS"))
        .map(|(name, text)| (name, text.contains(FETCH_ITEMS_DECLARATION)))
        .collect::<Vec<_>>();
    assert_eq!(declarations, [("session/messages.rs".to_owned(), true)]);
}

#[test]
fn source_never_relaxes_certificate_verification() {
    let patterns: Vec<String> = RELAXED_VERIFICATION_PATTERNS
        .iter()
        .map(|pattern| (*pattern).to_owned())
        .collect();
    assert_eq!(forbidden_occurrences(&patterns), Vec::<String>::new());
}

#[test]
fn client_session_stays_private() {
    let mut owners: Vec<String> = production_sources()
        .into_iter()
        .filter(|(_, text)| text.contains("Session<"))
        .map(|(name, _)| name)
        .collect();
    owners.sort();
    assert_eq!(owners, CLIENT_SESSION_OWNERS);
}
