use std::fs;
use std::io::Write;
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

#[cfg(test)]
fn replaced_with_file_link(file: &Path) -> bool {
    let moved = file.with_extension("moved");
    fs::rename(file, &moved).unwrap();
    let is_linked = link_file(&moved, file);
    if !is_linked {
        let name = file.file_name().unwrap().to_string_lossy();
        let notice = format!("SKIPPED: no privilege to create a file symlink for {name}");
        writeln!(std::io::stderr(), "{notice}").unwrap();
    }
    is_linked
}

#[test]
fn linked_catalog_file_is_refused_or_skipped_without_symlink_privilege() {
    let data = copy_of("clean");
    if !replaced_with_file_link(&default_archive_dir(data.path()).join("catalog.db")) {
        return;
    }
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    assert!(data_dir.archive_names().unwrap().is_empty());
    let result = data_dir.open_archive("default");
    assert!(matches!(result, Err(LegacyError::UnexpectedEntry)));
}

#[test]
fn linked_wal_file_is_refused_or_skipped_without_symlink_privilege() {
    let data = copy_of("wal");
    if !replaced_with_file_link(&default_archive_dir(data.path()).join("catalog.db-wal")) {
        return;
    }
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    let result = data_dir.open_archive("default");
    assert!(matches!(result, Err(LegacyError::UnexpectedEntry)));
}

#[test]
fn linked_blob_file_is_refused_or_skipped_without_symlink_privilege() {
    let data = copy_of("clean");
    let archive = open_default(data.path());
    let hash = archive.messages().unwrap().remove(0).content_hash;
    let hex = hash.as_str();
    let blobs = default_archive_dir(data.path()).join("blobs");
    if !replaced_with_file_link(&blobs.join(&hex[..2]).join(format!("{hex}.eml"))) {
        return;
    }
    let result = archive.read_message(&hash);
    assert!(matches!(result, Err(LegacyError::UnexpectedEntry)));
}

#[test]
fn linked_credentials_file_is_refused_or_skipped_without_symlink_privilege() {
    let data = copy_of("clean");
    if !replaced_with_file_link(&data.path().join("credentials.json")) {
        return;
    }
    let data_dir = LegacyDataDir::open(data.path()).unwrap();
    let result = data_dir.credentials(None);
    assert!(matches!(result, Err(LegacyError::UnexpectedEntry)));
}

#[cfg(unix)]
#[test]
fn unreadable_archive_folder_is_skipped_by_the_listing() {
    use std::os::unix::fs::PermissionsExt;
    let data = copy_of("clean");
    let archive = default_archive_dir(data.path());
    let locked = archive.with_file_name("locked");
    fs::create_dir(&locked).unwrap();
    fs::copy(archive.join("catalog.db"), locked.join("catalog.db")).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let is_enforced = fs::metadata(locked.join("catalog.db")).is_err();
    let names = LegacyDataDir::open(data.path()).unwrap().archive_names();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    if !is_enforced {
        writeln!(std::io::stderr(), "SKIPPED: permissions are not enforced").unwrap();
        return;
    }
    assert_eq!(names.unwrap(), ["default"]);
}
