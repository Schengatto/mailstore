use super::*;
use crate::catalog::{Catalog, CatalogKey};

fn write_blob(root: &Path, shard: &str, name: &str, length: usize) {
    let shard_dir = root.join(BLOBS_DIR).join(shard);
    fs::create_dir_all(&shard_dir).unwrap();
    fs::write(shard_dir.join(name), vec![0u8; length]).unwrap();
}

#[test]
fn empty_archive_uses_nothing() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(
        archive_usage(root.path()).unwrap(),
        ArchiveUsage {
            catalog_bytes: 0,
            blob_bytes: 0,
        }
    );
}

#[test]
fn usage_sums_blobs_and_measures_the_catalog() {
    let root = tempfile::tempdir().unwrap();
    drop(Catalog::create(root.path(), CatalogKey::Plaintext).unwrap());
    write_blob(root.path(), "ab", "first", 100);
    write_blob(root.path(), "cd", "second", 23);

    let usage = archive_usage(root.path()).unwrap();

    let catalog_length = fs::metadata(root.path().join(CATALOG_FILE)).unwrap().len();
    assert_eq!(usage.catalog_bytes, catalog_length);
    assert!(usage.catalog_bytes > 0);
    assert_eq!(usage.blob_bytes, 123);
}

#[test]
fn missing_root_is_an_unavailable_archive() {
    let root = tempfile::tempdir().unwrap();
    let outcome = archive_usage(&root.path().join("absent"));
    assert!(matches!(outcome, Err(StoreError::ArchiveUnavailable)));
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let root = tempfile::tempdir().unwrap();
    write_blob(root.path(), "ab", "real", 10);
    let outside = root.path().join("outside.bin");
    fs::write(&outside, vec![0u8; 1000]).unwrap();
    let shard_dir = root.path().join(BLOBS_DIR).join("ab");
    std::os::unix::fs::symlink(&outside, shard_dir.join("link")).unwrap();
    std::os::unix::fs::symlink(root.path(), shard_dir.join("loop")).unwrap();

    assert_eq!(archive_usage(root.path()).unwrap().blob_bytes, 10);
}
