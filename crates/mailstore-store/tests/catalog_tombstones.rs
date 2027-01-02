use mailstore_store::{
    BlobSealing, BlobStore, Catalog, CatalogKey, MessageDigest, Stored, Tombstones,
};
use mailstore_vault::{ArchiveId, Dek, Subkeys, derive_subkeys};

const MESSAGE: &[u8] = b"From: a@example.com\r\n\r\nhello\r\n";

#[cfg(test)]
mod support {
    use super::*;

    pub fn subkeys_and_archive_id() -> (Subkeys, ArchiveId) {
        let dek = Dek::from_bytes(&[5; 32]);
        let archive_id = ArchiveId::from_bytes([5; 16]);
        let subkeys = derive_subkeys(&dek, &archive_id).unwrap();
        (subkeys, archive_id)
    }
}

fn digest(seed: u8) -> MessageDigest {
    MessageDigest::from_bytes([seed; 32])
}

#[test]
fn tombstones_survive_reopen() {
    let (subkeys, archive_id) = support::subkeys_and_archive_id();
    let modes = [
        (
            CatalogKey::Encrypted(subkeys.db_key()),
            BlobSealing::Encrypted {
                subkeys: &subkeys,
                archive_id: &archive_id,
            },
        ),
        (CatalogKey::Plaintext, BlobSealing::Plaintext),
    ];
    for (key, sealing) in modes {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::new(root.path(), sealing);
        let catalog = Catalog::create(root.path(), key).unwrap();
        let stored = store.put(MESSAGE, &catalog.tombstones()).unwrap();
        assert!(matches!(stored, Stored::New(_)));
        store
            .delete(stored.digest(), &mut catalog.tombstones())
            .unwrap();
        drop(catalog);

        let reopened = Catalog::open(root.path(), key).unwrap();
        let again = store.put(MESSAGE, &reopened.tombstones()).unwrap();
        assert!(matches!(again, Stored::Tombstoned(_)));
    }
}

#[test]
fn tombstone_insert_is_idempotent() {
    let root = tempfile::tempdir().unwrap();
    let catalog = Catalog::create(root.path(), CatalogKey::Plaintext).unwrap();
    let mut tombstones = catalog.tombstones();

    assert!(!tombstones.contains(&digest(1)).unwrap());
    tombstones.insert(digest(1)).unwrap();
    tombstones.insert(digest(1)).unwrap();

    assert!(tombstones.contains(&digest(1)).unwrap());
    assert!(!tombstones.contains(&digest(2)).unwrap());
}
