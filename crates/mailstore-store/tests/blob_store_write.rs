use std::io::{self, Read};
use std::path::{Path, PathBuf};

use mailstore_store::{
    BlobSealing, BlobStore, MemoryTombstones, MessageDigest, MessageRef, StoreError, Stored,
    Tombstones,
};
use mailstore_vault::{ArchiveId, Dek, derive_subkeys};
use sha2::{Digest, Sha256};

#[cfg(test)]
mod support {
    use super::*;

    pub fn for_each_sealing(check: impl Fn(BlobSealing<'_>)) {
        let dek = Dek::from_bytes(&core::array::from_fn(|index| index as u8));
        let archive_id = ArchiveId::from_bytes([7; 16]);
        let subkeys = derive_subkeys(&dek, &archive_id).unwrap();
        check(BlobSealing::Encrypted {
            subkeys: &subkeys,
            archive_id: &archive_id,
        });
        check(BlobSealing::Plaintext);
    }

    pub fn files_under(directory: &Path) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return Vec::new();
        };
        entries
            .flat_map(|entry| {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    files_under(&path)
                } else {
                    vec![path]
                }
            })
            .collect()
    }

    pub fn blob_files(archive_root: &Path) -> Vec<PathBuf> {
        files_under(&archive_root.join("blobs"))
            .into_iter()
            .filter(|path| path.extension().is_some_and(|extension| extension == "msb"))
            .collect()
    }

    pub struct FailingReader {
        pub remaining: usize,
    }

    impl Read for FailingReader {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Err(io::Error::other("drive removed"));
            }
            let read_len = buffer.len().min(self.remaining);
            buffer[..read_len].fill(b'x');
            self.remaining -= read_len;
            Ok(read_len)
        }
    }
}

const MESSAGE: &[u8] = b"From: a\r\n\r\nhello";

#[test]
fn same_message_twice_is_stored_once() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let tombstones = MemoryTombstones::default();

        let first = store.put(MESSAGE, &tombstones).unwrap();
        let second = store.put(MESSAGE, &tombstones).unwrap();

        let Stored::New(message_ref) = first else {
            panic!("first put must be new: {first:?}");
        };
        assert_eq!(second, Stored::Existing(message_ref));
        let all_files = support::files_under(&root.path().join("blobs"));
        assert_eq!(all_files.len(), 1);
        let blob_file = &all_files[0];
        let file_stem = blob_file.file_stem().unwrap().to_str().unwrap();
        let shard_name = blob_file.parent().unwrap().file_name().unwrap();
        assert_eq!(shard_name, &file_stem[..2]);
    });
}

#[test]
fn digest_is_plain_sha256() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);

        let stored = store.put(MESSAGE, &MemoryTombstones::default()).unwrap();

        let expected: [u8; 32] = Sha256::digest(MESSAGE).into();
        assert_eq!(stored.digest().as_bytes(), &expected);
    });
}

#[test]
fn encrypted_and_plaintext_names_differ() {
    let encrypted_root = tempfile::tempdir().unwrap();
    let plaintext_root = tempfile::tempdir().unwrap();
    let tombstones = MemoryTombstones::default();
    support::for_each_sealing(|sealing| {
        let root = match sealing {
            BlobSealing::Encrypted { .. } => &encrypted_root,
            BlobSealing::Plaintext => &plaintext_root,
        };
        BlobStore::new(root.path(), sealing)
            .put(MESSAGE, &tombstones)
            .unwrap();
    });

    let encrypted_files = support::blob_files(encrypted_root.path());
    let plaintext_files = support::blob_files(plaintext_root.path());

    assert_eq!(encrypted_files.len(), 1);
    assert_eq!(plaintext_files.len(), 1);
    assert_ne!(
        encrypted_files[0].file_name(),
        plaintext_files[0].file_name()
    );
}

#[test]
fn failing_source_leaves_no_blob_and_no_temp_file() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let source = support::FailingReader {
            remaining: 100 * 1024,
        };

        let result = store.put(source, &MemoryTombstones::default());

        assert!(matches!(result, Err(mailstore_store::StoreError::Io(_))));
        assert!(support::files_under(&root.path().join("blobs")).is_empty());
    });
}

#[test]
fn tombstoned_message_is_not_archived() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let digest = MessageDigest::from_bytes(Sha256::digest(MESSAGE).into());
        let mut tombstones = MemoryTombstones::default();
        tombstones.insert(digest).unwrap();

        let stored = store.put(MESSAGE, &tombstones).unwrap();

        let expected = MessageRef {
            digest,
            length: MESSAGE.len() as u64,
        };
        assert_eq!(stored, Stored::Tombstoned(expected));
        assert!(support::files_under(&root.path().join("blobs")).is_empty());
    });
}

#[test]
fn empty_message_round_trips_as_stored() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);

        let stored = store.put(&b""[..], &MemoryTombstones::default()).unwrap();

        assert!(matches!(stored, Stored::New(_)));
        assert!(store.contains(stored.digest()).unwrap());
    });
}

#[test]
fn contains_is_false_for_unknown_digest() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);

        let unknown = MessageDigest::from_bytes([9; 32]);

        assert!(!store.contains(&unknown).unwrap());
    });
}

#[test]
fn missing_archive_root_is_unavailable() {
    support::for_each_sealing(|sealing| {
        let parent = tempfile::tempdir().unwrap();
        let missing_root = parent.path().join("does-not-exist");
        let store = BlobStore::new(&missing_root, sealing);

        let result = store.put(MESSAGE, &MemoryTombstones::default());

        assert!(matches!(result, Err(StoreError::ArchiveUnavailable)));
        assert!(!missing_root.exists());
    });
}

#[test]
fn file_at_archive_root_is_rejected() {
    support::for_each_sealing(|sealing| {
        let parent = tempfile::tempdir().unwrap();
        let root_file = parent.path().join("archive");
        std::fs::write(&root_file, b"not a folder").unwrap();
        let store = BlobStore::new(&root_file, sealing);

        let result = store.put(MESSAGE, &MemoryTombstones::default());

        assert!(matches!(result, Err(StoreError::UnexpectedEntry)));
    });
}
