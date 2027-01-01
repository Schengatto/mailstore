use std::io::Read;
use std::path::{Path, PathBuf};

use mailstore_store::{
    BlobSealing, BlobStore, MemoryTombstones, MessageDigest, MessageRef, StoreError, Stored,
    Tombstones,
};
use mailstore_vault::{ArchiveId, Dek, VaultError, derive_subkeys};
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

    pub fn put_new(store: &BlobStore<'_>, root: &Path, message: &[u8]) -> (MessageRef, PathBuf) {
        let before = blob_files(root);
        let stored = store.put(message, &MemoryTombstones::default()).unwrap();
        assert!(matches!(stored, Stored::New(_)));
        let created = blob_files(root)
            .into_iter()
            .find(|path| !before.contains(path))
            .unwrap();
        (*stored.message_ref(), created)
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

    #[cfg(windows)]
    pub fn create_junction(link: &Path, target: &Path) {
        let status = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .status()
            .unwrap();
        assert!(status.success());
    }

    pub fn read_all(store: &BlobStore<'_>, message: &MessageRef) -> Vec<u8> {
        let mut bytes = Vec::new();
        let Ok(mut reader) = store.open(message) else {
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

        assert_eq!(support::read_all(&store, large.message_ref()), message);
        assert!(support::read_all(&store, empty.message_ref()).is_empty());
    });
}

#[test]
fn put_reports_the_raw_length() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let message = support::pseudo_random_bytes(70_000);

        let stored = store
            .put(&message[..], &MemoryTombstones::default())
            .unwrap();

        assert_eq!(stored.message_ref().length, 70_000);
    });
}

#[test]
fn reader_stops_at_a_shorter_catalog_length() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let message = support::pseudo_random_bytes(200_000);
        let stored = store
            .put(&message[..], &MemoryTombstones::default())
            .unwrap();
        let capped = MessageRef {
            length: 10,
            ..*stored.message_ref()
        };

        let mut reader = store.open(&capped).unwrap();
        let mut delivered = 0;
        let mut chunk = [0u8; 4096];
        let error = loop {
            match reader.read(&mut chunk) {
                Ok(0) => panic!("the cap must fail before end of stream"),
                Ok(read_len) => delivered += read_len,
                Err(error) => break error,
            }
        };

        assert!(delivered <= 10);
        assert!(matches!(
            StoreError::from_read_error(error),
            StoreError::DigestMismatch
        ));
    });
}

#[test]
fn reader_stops_one_byte_before_the_true_length() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let message = support::pseudo_random_bytes(70_000);
        let stored = store
            .put(&message[..], &MemoryTombstones::default())
            .unwrap();
        let capped = MessageRef {
            length: stored.message_ref().length - 1,
            ..*stored.message_ref()
        };

        let mut reader = store.open(&capped).unwrap();
        let mut delivered = 0;
        let mut chunk = [0u8; 4096];
        let error = loop {
            match reader.read(&mut chunk) {
                Ok(0) => panic!("the cap must fail before end of stream"),
                Ok(read_len) => delivered += read_len,
                Err(error) => break error,
            }
        };

        assert!(u64::try_from(delivered).unwrap() <= capped.length);
        assert!(matches!(
            StoreError::from_read_error(error),
            StoreError::DigestMismatch
        ));
    });
}

#[test]
fn reader_fails_when_blob_is_shorter_than_catalog_length() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let stored = store
            .put(&b"From: a\r\n\r\nhello"[..], &MemoryTombstones::default())
            .unwrap();
        let inflated = MessageRef {
            length: stored.message_ref().length + 1,
            ..*stored.message_ref()
        };

        let mut reader = store.open(&inflated).unwrap();
        let error = reader.read_to_end(&mut Vec::new()).unwrap_err();

        assert!(matches!(
            StoreError::from_read_error(error),
            StoreError::DigestMismatch
        ));
    });
}

#[test]
fn empty_message_round_trips() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);

        let stored = store.put(&b""[..], &MemoryTombstones::default()).unwrap();

        assert_eq!(stored.message_ref().length, 0);
        assert!(support::read_all(&store, stored.message_ref()).is_empty());
    });
}

#[test]
fn swapped_blob_fails_digest_check() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let (message_a, path_a) = support::put_new(&store, root.path(), b"From: a\r\n\r\nfirst");
        let (_, path_b) = support::put_new(&store, root.path(), b"From: b\r\n\r\nsecond");
        std::fs::copy(&path_b, &path_a).unwrap();

        let mut reader = store.open(&message_a).ok().unwrap();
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
        let (message_ref, path) = support::put_new(&store, root.path(), &message);
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(file.metadata().unwrap().len() - 10).unwrap();

        let mut reader = store.open(&message_ref).ok().unwrap();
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

        let result = store.open(&MessageRef {
            digest: MessageDigest::from_bytes([9; 32]),
            length: 0,
        });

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
            Stored::Tombstoned(*stored.message_ref())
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

#[test]
fn missing_archive_root_is_unavailable() {
    support::for_each_sealing(|sealing| {
        let parent = tempfile::tempdir().unwrap();
        let missing_root = parent.path().join("does-not-exist");
        let store = BlobStore::new(&missing_root, sealing);
        let message_ref = MessageRef {
            digest: MessageDigest::from_bytes(Sha256::digest(b"hello").into()),
            length: 5,
        };

        assert!(matches!(
            store.contains(&message_ref.digest),
            Err(StoreError::ArchiveUnavailable)
        ));
        assert!(matches!(
            store.open(&message_ref),
            Err(StoreError::ArchiveUnavailable)
        ));
        assert!(matches!(
            store.sweep_temp_files(),
            Err(StoreError::ArchiveUnavailable)
        ));
        assert!(!missing_root.exists());
    });
}

#[test]
fn delete_under_missing_archive_root_leaves_tombstones_untouched() {
    support::for_each_sealing(|sealing| {
        let parent = tempfile::tempdir().unwrap();
        let missing_root = parent.path().join("does-not-exist");
        let store = BlobStore::new(&missing_root, sealing);
        let digest = MessageDigest::from_bytes(Sha256::digest(b"hello").into());
        let mut tombstones = MemoryTombstones::default();

        assert!(matches!(
            store.delete(&digest, &mut tombstones),
            Err(StoreError::ArchiveUnavailable)
        ));
        assert!(!tombstones.contains(&digest).unwrap());
        assert!(!missing_root.exists());
    });
}

#[test]
fn directory_at_blob_path_is_rejected() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let (message_ref, path) = support::put_new(&store, root.path(), b"From: a\r\n\r\nfirst");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();

        assert!(matches!(
            store.contains(&message_ref.digest),
            Err(StoreError::UnexpectedEntry)
        ));
        assert!(matches!(
            store.open(&message_ref),
            Err(StoreError::UnexpectedEntry)
        ));
    });
}

#[cfg(unix)]
#[test]
fn symlinked_blob_is_rejected() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let (message_a, path_a) = support::put_new(&store, root.path(), b"From: a\r\n\r\nfirst");
        let (_, path_b) = support::put_new(&store, root.path(), b"From: b\r\n\r\nsecond");
        std::fs::remove_file(&path_a).unwrap();
        std::os::unix::fs::symlink(&path_b, &path_a).unwrap();

        assert!(matches!(
            store.contains(&message_a.digest),
            Err(StoreError::UnexpectedEntry)
        ));
        assert!(matches!(
            store.open(&message_a),
            Err(StoreError::UnexpectedEntry)
        ));
    });
}

#[cfg(unix)]
#[test]
fn symlinked_shard_dir_is_rejected() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let message = b"From: a\r\n\r\nfirst";
        let (message_ref, path) = support::put_new(&store, root.path(), message);
        let shard_dir = path.parent().unwrap().to_path_buf();
        let moved_shard = root.path().join("moved-shard");
        std::fs::rename(&shard_dir, &moved_shard).unwrap();
        std::os::unix::fs::symlink(&moved_shard, &shard_dir).unwrap();

        assert!(matches!(
            store.put(&message[..], &MemoryTombstones::default()),
            Err(StoreError::UnexpectedEntry)
        ));
        assert!(matches!(
            store.open(&message_ref),
            Err(StoreError::UnexpectedEntry)
        ));
    });
}

#[cfg(unix)]
#[test]
fn fifo_blob_is_rejected() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let (message_ref, path) = support::put_new(&store, root.path(), b"From: a\r\n\r\nfirst");
        std::fs::remove_file(&path).unwrap();
        let created = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap();
        assert!(created.success());

        assert!(matches!(
            store.contains(&message_ref.digest),
            Err(StoreError::UnexpectedEntry)
        ));
        assert!(matches!(
            store.open(&message_ref),
            Err(StoreError::UnexpectedEntry)
        ));
    });
}

#[cfg(windows)]
#[test]
fn junctioned_shard_dir_is_rejected() {
    support::for_each_sealing(|sealing| {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let message = b"From: a\r\n\r\nfirst";
        let (message_ref, path) = support::put_new(&store, root.path(), message);
        let shard_dir = path.parent().unwrap().to_path_buf();
        let moved_shard = root.path().join("moved-shard");
        std::fs::rename(&shard_dir, &moved_shard).unwrap();
        support::create_junction(&shard_dir, &moved_shard);

        assert!(matches!(
            store.put(&message[..], &MemoryTombstones::default()),
            Err(StoreError::UnexpectedEntry)
        ));
        assert!(matches!(
            store.contains(&message_ref.digest),
            Err(StoreError::UnexpectedEntry)
        ));
        assert!(matches!(
            store.open(&message_ref),
            Err(StoreError::UnexpectedEntry)
        ));
    });
}

#[cfg(windows)]
#[test]
fn junctioned_archive_root_is_accepted() {
    support::for_each_sealing(|sealing| {
        let parent = tempfile::tempdir().unwrap();
        let real_root = parent.path().join("real-root");
        std::fs::create_dir(&real_root).unwrap();
        let linked_root = parent.path().join("linked-root");
        support::create_junction(&linked_root, &real_root);
        let store = BlobStore::new(&linked_root, sealing);
        let message = b"From: a\r\n\r\nfirst";

        let stored = store
            .put(&message[..], &MemoryTombstones::default())
            .unwrap();

        assert!(matches!(stored, Stored::New(_)));
        assert_eq!(support::read_all(&store, stored.message_ref()), message);
    });
}
