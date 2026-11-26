use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use secrecy::ExposeSecret;

use super::archive::write_encrypted_archive;
use super::guard::scan_archive;
use super::open::verify_archive;

const OUTPUT_VARIABLE: &str = "MAILSTORE_PORTABILITY_OUT";
const INPUT_VARIABLE: &str = "MAILSTORE_PORTABILITY_IN";
const SOURCES_VARIABLE: &str = "MAILSTORE_PORTABILITY_SOURCES";

#[test]
fn encrypted_archive_round_trips_in_place() {
    let root = tempfile::tempdir().unwrap();

    let _recovery_code = write_encrypted_archive(root.path());

    verify_archive(root.path());
}

#[test]
#[ignore = "CI portability job: set MAILSTORE_PORTABILITY_OUT"]
fn create_portable_archive() {
    let root = PathBuf::from(required_variable(OUTPUT_VARIABLE));
    fs::create_dir_all(&root).unwrap();
    assert!(
        fs::read_dir(&root).unwrap().next().is_none(),
        "{} must be empty",
        root.display()
    );

    let recovery_code = write_encrypted_archive(&root);

    let printable = recovery_code.to_printable();
    assert_no_findings(&root, &[printable.expose_secret()]);
    verify_archive(&root);
}

#[test]
#[ignore = "CI portability job: set MAILSTORE_PORTABILITY_IN and MAILSTORE_PORTABILITY_SOURCES"]
fn open_portable_archives() {
    let input = PathBuf::from(required_variable(INPUT_VARIABLE));
    let sources = required_variable(SOURCES_VARIABLE);
    let sources: Vec<&str> = sources.split_whitespace().collect();
    assert!(!sources.is_empty(), "{SOURCES_VARIABLE} lists no source");

    for source in sources {
        let root = input.join(format!("archive-{source}"));
        assert!(root.is_dir(), "{} is not a directory", root.display());
        assert_no_findings(&root, &[]);
        verify_archive(&root);
    }
}

fn required_variable(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("environment variable {name} is not set"))
}

fn assert_no_findings(root: &Path, extra_needles: &[&str]) {
    let findings = scan_archive(root, extra_needles)
        .unwrap_or_else(|error| panic!("{}: scan archive failed: {error}", root.display()));
    assert!(
        findings.is_empty(),
        "{}: plaintext guard findings: {findings:#?}",
        root.display()
    );
}
