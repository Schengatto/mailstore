use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use mailstore_vault::{VaultHeader, VaultMode};

use super::corpus::needles;
use crate::{BLOBS_DIR, CATALOG_FILE};

const SQLITE_MAGIC: &[u8] = b"SQLite format 3\0";
const BLOB_MAGIC: &[u8] = b"MSBE\x01";
const BLOB_EXTENSION: &str = ".msb";
const ENCODINGS: [TextEncoding; 2] = [TextEncoding::Utf8, TextEncoding::Utf16Le];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextEncoding {
    Utf8,
    Utf16Le,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Finding {
    Plaintext {
        path: PathBuf,
        needle: String,
        encoding: TextEncoding,
    },
    UnexpectedFile(PathBuf),
    PlaintextVault(PathBuf),
    PlaintextCatalog(PathBuf),
    UnsealedBlob(PathBuf),
}

pub(super) fn scan_archive(root: &Path, extra_needles: &[&str]) -> io::Result<Vec<Finding>> {
    let all_needles: Vec<&str> = needles()
        .into_iter()
        .chain(extra_needles.iter().copied())
        .collect();
    let mut findings = Vec::new();
    for relative in archive_files(root)? {
        let absolute = root.join(&relative);
        if fs::symlink_metadata(&absolute)?.is_symlink() {
            findings.push(Finding::UnexpectedFile(relative));
            continue;
        }
        let bytes = fs::read(&absolute)?;
        findings.extend(layout_finding(&relative, &bytes));
        findings.extend(plaintext_findings(&relative, &bytes, &all_needles));
    }
    Ok(findings)
}

fn archive_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)? {
            let path = entry?.path();
            if fs::symlink_metadata(&path)?.is_dir() {
                pending.push(path);
            } else {
                files.push(
                    path.strip_prefix(root)
                        .map_err(io::Error::other)?
                        .to_path_buf(),
                );
            }
        }
    }
    files.sort();
    Ok(files)
}

fn layout_finding(relative: &Path, bytes: &[u8]) -> Option<Finding> {
    let components: Vec<&str> = relative
        .components()
        .map(|component| component.as_os_str().to_str().unwrap_or_default())
        .collect();
    let path = relative.to_path_buf();
    match components.as_slice() {
        ["vault.json"] => (!is_encrypted_header(bytes)).then_some(Finding::PlaintextVault(path)),
        [CATALOG_FILE] => bytes
            .starts_with(SQLITE_MAGIC)
            .then_some(Finding::PlaintextCatalog(path)),
        [BLOBS_DIR, _, name] if name.ends_with(BLOB_EXTENSION) => {
            (!bytes.starts_with(BLOB_MAGIC)).then_some(Finding::UnsealedBlob(path))
        }
        _ => Some(Finding::UnexpectedFile(path)),
    }
}

fn is_encrypted_header(bytes: &[u8]) -> bool {
    VaultHeader::from_json(bytes).is_ok_and(|header| header.mode() == VaultMode::Encrypted)
}

pub(super) fn plaintext_findings(relative: &Path, bytes: &[u8], needles: &[&str]) -> Vec<Finding> {
    let lowered = bytes.to_ascii_lowercase();
    let mut findings = Vec::new();
    for needle in needles {
        for encoding in ENCODINGS {
            if contains(&lowered, &encoded(needle, encoding)) {
                findings.push(Finding::Plaintext {
                    path: relative.to_path_buf(),
                    needle: (*needle).to_owned(),
                    encoding,
                });
            }
        }
    }
    findings
}

fn encoded(needle: &str, encoding: TextEncoding) -> Vec<u8> {
    let lowered = needle.to_ascii_lowercase();
    match encoding {
        TextEncoding::Utf8 => lowered.into_bytes(),
        TextEncoding::Utf16Le => lowered.encode_utf16().flat_map(u16::to_le_bytes).collect(),
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
