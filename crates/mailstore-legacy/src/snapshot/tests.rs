use std::fs::{self, File};

use super::*;

#[cfg(test)]
fn source_with(catalog: &[u8], wal: &[u8]) -> TempDir {
    let source = tempfile::tempdir().unwrap();
    fs::write(source.path().join(CATALOG_FILE), catalog).unwrap();
    fs::write(source.path().join(WAL_FILE), wal).unwrap();
    source
}

#[cfg(test)]
fn append_byte(path: &Path) {
    let mut content = fs::read(path).unwrap();
    content.push(0);
    fs::write(path, content).unwrap();
}

#[test]
fn source_that_keeps_changing_is_reported_after_the_retries() {
    let source = source_with(b"db", b"wal");
    let mut attempts = 0;
    let result = copy_until_stable(source.path(), || {
        attempts += 1;
        append_byte(&source.path().join(WAL_FILE));
        copy_catalog(source.path(), MAX_CATALOG_BYTES)
    });
    assert!(matches!(result, Err(LegacyError::SourceChangedDuringCopy)));
    assert_eq!(attempts, MAX_COPY_RETRIES + 1);
}

#[test]
fn copy_is_retried_when_the_source_changes_once() {
    let source = source_with(b"db", b"wal");
    let mut attempts = 0;
    let snapshot = copy_until_stable(source.path(), || {
        attempts += 1;
        if attempts == 1 {
            append_byte(&source.path().join(CATALOG_FILE));
        }
        copy_catalog(source.path(), MAX_CATALOG_BYTES)
    })
    .unwrap();
    assert_eq!(attempts, 2);
    assert_eq!(fs::read(snapshot.catalog_path()).unwrap(), b"db\0");
}

#[cfg(test)]
fn overwrite_keeping_time(path: &Path, content: &[u8]) {
    let modified = fs::metadata(path).unwrap().modified().unwrap();
    fs::write(path, content).unwrap();
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(modified).unwrap();
}

#[test]
fn rewritten_header_with_the_same_length_and_time_is_detected() {
    for (name, rewritten) in [(CATALOG_FILE, b"DB".as_slice()), (WAL_FILE, b"WAL")] {
        let source = source_with(b"db", b"wal");
        let mut attempts = 0;
        copy_until_stable(source.path(), || {
            attempts += 1;
            if attempts == 1 {
                overwrite_keeping_time(&source.path().join(name), rewritten);
            }
            copy_catalog(source.path(), MAX_CATALOG_BYTES)
        })
        .unwrap();
        assert_eq!(attempts, 2, "{name}");
    }
}

#[test]
fn catalog_and_wal_together_over_the_limit_are_refused() {
    let source = source_with(b"1234", b"5678");
    let result = copy_catalog(source.path(), 7);
    assert!(matches!(result, Err(LegacyError::CatalogTooLarge)));
}

#[test]
fn temporary_copy_is_removed_on_drop() {
    let source = source_with(b"db", b"wal");
    let snapshot = take_snapshot(source.path()).unwrap();
    let copy = snapshot.catalog_path();
    assert!(copy.is_file());
    drop(snapshot);
    assert!(!copy.parent().unwrap().exists());
}
