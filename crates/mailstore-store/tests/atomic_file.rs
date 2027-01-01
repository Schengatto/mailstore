use std::io::ErrorKind;
use std::path::Path;

use mailstore_store::{read_file_bounded, write_file_atomically};
use tempfile::TempDir;

#[cfg(test)]
fn entry_names(directory: &Path) -> Vec<String> {
    std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn write_then_read_round_trips_and_leaves_no_staging_file() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("record.json");

    write_file_atomically(&path, b"first").unwrap();

    assert_eq!(
        read_file_bounded(&path, 16).unwrap(),
        Some(b"first".to_vec())
    );
    assert_eq!(entry_names(directory.path()), ["record.json"]);
}

#[test]
fn write_replaces_an_existing_file() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("record.json");
    write_file_atomically(&path, b"first").unwrap();

    write_file_atomically(&path, b"second").unwrap();

    assert_eq!(
        read_file_bounded(&path, 16).unwrap(),
        Some(b"second".to_vec())
    );
}

#[test]
fn write_into_a_missing_directory_fails_without_creating_it() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("missing").join("record.json");

    assert!(write_file_atomically(&path, b"x").is_err());
    assert!(!directory.path().join("missing").exists());
}

#[test]
fn read_of_a_missing_file_is_none() {
    let directory = TempDir::new().unwrap();

    let read = read_file_bounded(&directory.path().join("absent"), 16).unwrap();

    assert_eq!(read, None);
}

#[test]
fn read_accepts_a_file_of_exactly_the_cap() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("record.json");
    write_file_atomically(&path, &[7; 16]).unwrap();

    assert_eq!(read_file_bounded(&path, 16).unwrap(), Some(vec![7; 16]));
}

#[test]
fn read_rejects_a_file_over_the_cap() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("record.json");
    write_file_atomically(&path, &[7; 17]).unwrap();

    let error = read_file_bounded(&path, 16).unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidData);
}
