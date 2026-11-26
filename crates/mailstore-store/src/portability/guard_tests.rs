use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use mailstore_vault::RecoveryCode;
use secrecy::ExposeSecret;
use tempfile::TempDir;

use super::archive::{write_encrypted_archive, write_plaintext_archive};
use super::corpus::{ARCHIVE_PASSWORD, MESSAGES, needles};
use super::guard::{Finding, TextEncoding, plaintext_findings, scan_archive};

fn encrypted_root() -> (TempDir, RecoveryCode) {
    let root = tempfile::tempdir().unwrap();
    let recovery_code = write_encrypted_archive(root.path());
    (root, recovery_code)
}

fn first_blob(root: &Path) -> PathBuf {
    let mut blobs: Vec<PathBuf> = fs::read_dir(root.join("blobs"))
        .unwrap()
        .flat_map(|shard| fs::read_dir(shard.unwrap().path()).unwrap())
        .map(|entry| entry.unwrap().path())
        .collect();
    blobs.sort();
    blobs.swap_remove(0)
}

fn relative(root: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(root).unwrap().to_path_buf()
}

fn append(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
}

fn utf16_le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn plaintext(path: PathBuf, needle: &str, encoding: TextEncoding) -> Finding {
    Finding::Plaintext {
        path,
        needle: needle.to_owned(),
        encoding,
    }
}

#[test]
fn encrypted_archive_has_no_findings() {
    let (root, recovery_code) = encrypted_root();
    let printable = recovery_code.to_printable();

    let findings = scan_archive(root.path(), &[printable.expose_secret()]).unwrap();

    assert_eq!(findings, []);
}

#[test]
fn plaintext_archive_is_flagged() {
    let root = tempfile::tempdir().unwrap();
    write_plaintext_archive(root.path());

    let findings = scan_archive(root.path(), &[]).unwrap();

    assert!(findings.contains(&Finding::PlaintextVault("vault.json".into())));
    assert!(findings.contains(&Finding::PlaintextCatalog("catalog.db".into())));
    assert!(findings.iter().any(|finding| matches!(
        finding,
        Finding::Plaintext { path, .. } if path == Path::new("catalog.db")
    )));
    let is_unsealed = |finding: &&Finding| matches!(finding, Finding::UnsealedBlob(_));
    assert_eq!(findings.iter().filter(is_unsealed).count(), MESSAGES.len());
}

#[test]
fn subject_planted_in_blob_is_flagged() {
    let (root, _recovery_code) = encrypted_root();
    let blob = first_blob(root.path());
    append(&blob, MESSAGES[0].subject.as_bytes());

    let findings = scan_archive(root.path(), &[]).unwrap();

    let expected = plaintext(
        relative(root.path(), &blob),
        MESSAGES[0].subject,
        TextEncoding::Utf8,
    );
    assert_eq!(findings, [expected]);
}

#[test]
fn utf16_body_planted_in_catalog_is_flagged() {
    let (root, _recovery_code) = encrypted_root();
    append(&root.path().join("catalog.db"), &utf16_le(MESSAGES[0].body));

    let findings = scan_archive(root.path(), &[]).unwrap();

    let expected = plaintext("catalog.db".into(), MESSAGES[0].body, TextEncoding::Utf16Le);
    assert_eq!(findings, [expected]);
}

#[test]
fn uppercase_address_is_flagged() {
    let (root, _recovery_code) = encrypted_root();
    let blob = first_blob(root.path());
    append(
        &blob,
        MESSAGES[0].from_address.to_ascii_uppercase().as_bytes(),
    );

    let findings = scan_archive(root.path(), &[]).unwrap();

    let expected = plaintext(
        relative(root.path(), &blob),
        MESSAGES[0].from_address,
        TextEncoding::Utf8,
    );
    assert_eq!(findings, [expected]);
}

#[test]
fn archive_password_in_vault_json_is_flagged() {
    let (root, _recovery_code) = encrypted_root();
    append(&root.path().join("vault.json"), ARCHIVE_PASSWORD.as_bytes());

    let findings = scan_archive(root.path(), &[]).unwrap();

    let expected = [
        Finding::PlaintextVault("vault.json".into()),
        plaintext("vault.json".into(), ARCHIVE_PASSWORD, TextEncoding::Utf8),
    ];
    assert_eq!(findings, expected);
}

#[test]
fn recovery_code_planted_in_blob_is_flagged() {
    let (root, recovery_code) = encrypted_root();
    let printable = recovery_code.to_printable();
    let blob = first_blob(root.path());
    append(&blob, printable.expose_secret().as_bytes());

    let findings = scan_archive(root.path(), &[printable.expose_secret()]).unwrap();

    let expected = plaintext(
        relative(root.path(), &blob),
        printable.expose_secret(),
        TextEncoding::Utf8,
    );
    assert_eq!(findings, [expected]);
}

#[test]
fn unexpected_file_is_flagged() {
    let (root, _recovery_code) = encrypted_root();
    fs::write(root.path().join("notes.txt"), "nothing to see here").unwrap();

    let findings = scan_archive(root.path(), &[]).unwrap();

    assert_eq!(findings, [Finding::UnexpectedFile("notes.txt".into())]);
}

#[test]
fn non_ascii_subject_is_found_in_both_encodings() {
    let subject = MESSAGES[1].subject;
    assert!(!subject.is_ascii());
    let encodings = [
        (subject.as_bytes().to_vec(), TextEncoding::Utf8),
        (utf16_le(subject), TextEncoding::Utf16Le),
    ];

    for (bytes, encoding) in encodings {
        let findings = plaintext_findings(Path::new("sample"), &bytes, &needles());

        assert_eq!(findings, [plaintext("sample".into(), subject, encoding)]);
    }
}
