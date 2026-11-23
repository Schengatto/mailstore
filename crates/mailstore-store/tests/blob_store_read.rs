use std::io::Read;
use std::path::{Path, PathBuf};

use mailstore_store::{
    BlobSealing, BlobStore, MemoryTombstones, MessageDigest, StoreError, Stored, Tombstones,
};
use mailstore_vault::{ArchiveId, Dek, VaultError, derive_subkeys};
use sha2::{Digest, Sha256};

#[cfg(test)]
mod support {
    use super::*;

    pub fn for_each_sealing(check: impl Fn(BlobSealing<'_>)) {
        let dek = Dek::from_bytes(core::array::from_fn(|index| index as u8));
        let archive_id = ArchiveId::from_bytes([7; 16]);
        let subkeys = derive_subkeys(&dek, &archive_id).unwrap();
        check(BlobSealing::Encrypted {
            subkeys: &subkeys,
            archive_id: &archive_id,
        });
        check(BlobSealing::Plaintext);
    }

    pub fn blob_files(archive_root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![archive_root.join("blobs")];
        while let Some(directory) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(&directory) else {
                continue;
            };
            for entry in entries {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().is_some_and(|extension| extension == "msb") {
                    found.push(path);
                }
            }
        }
        found
    }

    pub fn put_new(store: &BlobStore<'_>, root: &Path, message: &[u8]) -> (MessageDigest, PathBuf) {
        let before = blob_files(root);
        let stored = store.put(message, &MemoryTombstones::default()).unwrap();
        assert!(matches!(stored, Stored::New(_)));
        let created = blob_files(root)
            .into_iter()
            .find(|path| !before.contains(path))
            .unwrap();
        (*stored.digest(), created)
    }

    pub fn pseudo_random_bytes(len: usize) -> Vec<u8> {
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 32) as u8
            })
            .collect()
    }

    pub fn read_all(store: &BlobStore<'_>, digest: &MessageDigest) -> Vec<u8> {
        let mut bytes = Vec::new();
        let Ok(mut reader) = store.open(digest) else {
            panic!("blob must open");
        };
        reader.read_to_end(&mut bytes).unwrap();
        bytes
    }
}

#[test]
fn open_returns_the_stored_bytes() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let tombstones = MemoryTombstones::default();
        let message = support::pseudo_random_bytes(200 * 1024);

        let large = store.put(&message[..], &tombstones).unwrap();
        let empty = store.put(&b""[..], &tombstones).unwrap();

        assert_eq!(support::read_all(&store, large.digest()), message);
        assert!(support::read_all(&store, empty.digest()).is_empty());
    });
}

#[test]
fn swapped_blob_fails_digest_check() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let (digest_a, path_a) = support::put_new(&store, root.path(), b"From: a\r\n\r\nfirst");
        let (_, path_b) = support::put_new(&store, root.path(), b"From: b\r\n\r\nsecond");
        std::fs::copy(&path_b, &path_a).unwrap();

        let mut reader = store.open(&digest_a).ok().unwrap();
        let error = reader.read_to_end(&mut Vec::new()).unwrap_err();

        assert!(matches!(
            StoreError::from_read_error(error),
            StoreError::DigestMismatch
        ));
        assert!(reader.read(&mut [0u8; 16]).is_err());
    });
}

#[test]
fn truncated_encrypted_blob_reports_vault_error() {
    support::for_each_sealing(|sealing| {
        if matches!(sealing, BlobSealing::Plaintext) {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let message = support::pseudo_random_bytes(1024);
        let (digest, path) = support::put_new(&store, root.path(), &message);
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(file.metadata().unwrap().len() - 10).unwrap();

        let mut reader = store.open(&digest).ok().unwrap();
        let error = reader.read_to_end(&mut Vec::new()).unwrap_err();

        assert!(matches!(
            StoreError::from_read_error(error),
            StoreError::Vault(VaultError::BlobTruncated | VaultError::BlobCorrupted)
        ));
    });
}

#[test]
fn open_unknown_digest_is_not_found() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);

        let result = store.open(&MessageDigest::from_bytes([9; 32]));

        let Some(StoreError::Io(error)) = result.err() else {
            panic!("expected an I/O error");
        };
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    });
}

#[test]
fn delete_removes_blob_and_records_tombstone() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let mut tombstones = MemoryTombstones::default();
        let message = b"From: a\r\n\r\nhello";
        let stored = store.put(&message[..], &tombstones).unwrap();

        store.delete(stored.digest(), &mut tombstones).unwrap();

        assert!(!store.contains(stored.digest()).unwrap());
        assert!(tombstones.contains(stored.digest()).unwrap());
        assert_eq!(
            store.put(&message[..], &tombstones).unwrap(),
            Stored::Tombstoned(*stored.digest())
        );
    });
}

#[test]
fn delete_is_idempotent() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let mut tombstones = MemoryTombstones::default();
        let stored = store.put(&b"hello"[..], &tombstones).unwrap();
        let never_stored = MessageDigest::from_bytes(Sha256::digest(b"never").into());

        store.delete(stored.digest(), &mut tombstones).unwrap();
        store.delete(stored.digest(), &mut tombstones).unwrap();
        store.delete(&never_stored, &mut tombstones).unwrap();

        assert!(tombstones.contains(&never_stored).unwrap());
    });
}

#[test]
fn leftover_temp_file_is_invisible_and_swept() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        assert_eq!(store.sweep_temp_files().unwrap(), 0);
        let stored = store
            .put(&b"hello"[..], &MemoryTombstones::default())
            .unwrap();
        let leftover = root.path().join("blobs").join("tmp-crash.partial");
        std::fs::write(&leftover, b"junk").unwrap();
        let unrelated = MessageDigest::from_bytes(Sha256::digest(b"junk").into());

        assert!(!store.contains(&unrelated).unwrap());
        assert_eq!(store.sweep_temp_files().unwrap(), 1);

        assert!(!leftover.exists());
        assert_eq!(support::blob_files(root.path()).len(), 1);
        assert!(store.contains(stored.digest()).unwrap());
    });
}
