use std::fs::{self, File};
use std::path::{Path, PathBuf};

use mailstore_legacy::{ContentHash, LegacyError};

use crate::support::{copy_of, default_archive_dir, edit_catalog, open_default};

#[cfg(test)]
fn first_blob(data_dir: &Path) -> (ContentHash, PathBuf) {
    let messages = open_default(data_dir).messages().unwrap();
    let hash = messages[0].content_hash.clone();
    let hex = hash.as_str();
    let file = default_archive_dir(data_dir)
        .join("blobs")
        .join(&hex[..2])
        .join(format!("{hex}.eml"));
    (hash, file)
}

#[test]
fn altered_blob_is_corrupt() {
    let data = copy_of("clean");
    let (hash, file) = first_blob(data.path());
    fs::write(file, b"altered").unwrap();
    let result = open_default(data.path()).read_message(&hash);
    assert!(matches!(result, Err(LegacyError::CorruptBlob)));
}

#[test]
fn removed_blob_or_shard_is_missing() {
    let data = copy_of("clean");
    let (hash, file) = first_blob(data.path());
    let archive = open_default(data.path());
    fs::remove_file(&file).unwrap();
    let result = archive.read_message(&hash);
    assert!(matches!(result, Err(LegacyError::BlobMissing)));
    fs::remove_dir(file.parent().unwrap()).unwrap();
    let result = archive.read_message(&hash);
    assert!(matches!(result, Err(LegacyError::BlobMissing)));
}

#[test]
fn blob_over_the_cap_is_refused() {
    let data = copy_of("clean");
    let (hash, file) = first_blob(data.path());
    let oversized = File::options().write(true).open(file).unwrap();
    oversized.set_len(256 * 1024 * 1024 + 1).unwrap();
    let result = open_default(data.path()).read_message(&hash);
    assert!(matches!(result, Err(LegacyError::BlobTooLarge)));
}

#[test]
fn stored_blob_path_is_never_used_to_read() {
    let data = copy_of("clean");
    let (hash, _) = first_blob(data.path());
    edit_catalog(
        data.path(),
        "UPDATE messages SET blob_path = '../../elsewhere'",
    );
    let archive = open_default(data.path());
    assert_eq!(archive.messages().unwrap()[0].blob_path, "../../elsewhere");
    assert!(archive.read_message(&hash).is_ok());
}
