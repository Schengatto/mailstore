use std::fs;
use std::path::Path;

use mailstore_legacy::{LegacyDataDir, LegacyError};

use crate::support::{copy_of, default_archive_dir, open_default};

#[cfg(test)]
#[cfg(windows)]
fn link_directory(target: &Path, link: &Path) {
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

#[cfg(test)]
#[cfg(unix)]
fn link_directory(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn link_file(target: &Path, link: &Path) -> bool {
    std::os::windows::fs::symlink_file(target, link).is_ok()
}

#[cfg(unix)]
fn link_file(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[cfg(test)]
fn replace_with_link(directory: &Path) {
    let moved = directory.with_extension("moved");
    fs::rename(directory, &moved).unwrap();
    link_directory(&moved, directory);
}

#[test]
fn linked_archive_folder_is_neither_listed_nor_opened() {
    let data = copy_of("clean");
    replace_with_link(&default_archive_dir(data.path()));
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    assert!(data_dir.archive_names().unwrap().is_empty());
    let result = data_dir.open_archive("default");
    assert!(matches!(result, Err(LegacyError::UnexpectedEntry)));
}

#[test]
fn linked_archives_folder_is_refused() {
    let data = copy_of("clean");
    replace_with_link(&data.path().join("archives"));
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    let result = data_dir.archive_names();
    assert!(matches!(result, Err(LegacyError::UnexpectedEntry)));
}

#[test]
fn linked_blobs_folder_is_refused() {
    let data = copy_of("clean");
    let archive = open_default(data.path());
    let first = archive.messages().unwrap().remove(0);
    replace_with_link(&default_archive_dir(data.path()).join("blobs"));
    let result = archive.read_message(&first.content_hash);
    assert!(matches!(result, Err(LegacyError::UnexpectedEntry)));
}

#[test]
fn special_entry_in_place_of_the_wal_or_credentials_is_refused() {
    let data = copy_of("clean");
    fs::create_dir(default_archive_dir(data.path()).join("catalog.db-wal")).unwrap();
    fs::create_dir(data.path().join("credentials.enc")).unwrap();
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    let archive = data_dir.open_archive("default");
    assert!(matches!(archive, Err(LegacyError::UnexpectedEntry)));
    let credentials = data_dir.credentials(None);
    assert!(matches!(credentials, Err(LegacyError::UnexpectedEntry)));
}

#[test]
fn linked_source_file_is_refused_where_links_can_be_made() {
    let data = copy_of("clean");
    let file = data.path().join("credentials.json");
    let moved = data.path().join("moved.json");
    fs::rename(&file, &moved).unwrap();
    if !link_file(&moved, &file) {
        return;
    }
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    let result = data_dir.credentials(None);
    assert!(matches!(result, Err(LegacyError::UnexpectedEntry)));
}
