use std::fs;
use std::path::{Path, PathBuf};

use mailstore_legacy::{LegacyArchive, LegacyDataDir, SecretString};
use rusqlite::Connection;
use tempfile::TempDir;

pub const MASTER_PASSWORD: &str = "fixture-master-password";

pub fn master_password() -> SecretString {
    SecretString::from(MASTER_PASSWORD)
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

#[cfg(test)]
pub fn copy_of(name: &str) -> TempDir {
    let copy = tempfile::tempdir().unwrap();
    copy_tree(&fixture(name), copy.path());
    copy
}

#[cfg(test)]
fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir_all(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let destination = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
}

pub fn default_archive_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("archives").join("default")
}

#[cfg(test)]
pub fn edit_catalog(data_dir: &Path, sql: &str) {
    let catalog = default_archive_dir(data_dir).join("catalog.db");
    let connection = Connection::open(catalog).unwrap();
    connection.execute_batch(sql).unwrap();
}

#[cfg(test)]
pub fn open_default(data_dir: &Path) -> LegacyArchive {
    let data_dir = LegacyDataDir::open(data_dir).unwrap();
    data_dir.open_archive("default").unwrap()
}
