use std::io::Read;

use mailstore_core::{IdleTimeout, SystemClock, TempAttachments, VaultSession};
use mailstore_store::{BlobSealing, BlobStore, MemoryTombstones};
use mailstore_vault::{Argon2idParams, Credential, create_encrypted_vault, create_plaintext_vault};
use secrecy::SecretString;

#[cfg(test)]
mod support {
    use super::*;

    const TEST_PARAMS: Argon2idParams = Argon2idParams {
        memory_kib: 19_456,
        iterations: 1,
        parallelism: 1,
    };
    pub const MESSAGE: &[u8] = b"From: a@example.com\r\n\r\nhello\r\n";

    pub fn new_session(attachments_root: &std::path::Path) -> VaultSession<SystemClock> {
        let attachments = TempAttachments::new(attachments_root.join("attachments"));
        VaultSession::new(SystemClock, IdleTimeout::default(), attachments)
    }

    pub fn unlocked_encrypted_session(
        attachments_root: &std::path::Path,
    ) -> VaultSession<SystemClock> {
        let password = SecretString::from("correct horse");
        let created = create_encrypted_vault(&password, TEST_PARAMS).unwrap();
        let mut session = new_session(attachments_root);
        session
            .unlock_encrypted(&created.header, Credential::Password(&password))
            .unwrap();
        session
    }

    pub fn unlocked_plaintext_session(
        attachments_root: &std::path::Path,
    ) -> VaultSession<SystemClock> {
        let mut session = new_session(attachments_root);
        session
            .unlock_plaintext(&create_plaintext_vault().unwrap())
            .unwrap();
        session
    }

    pub fn round_trip(sealing: BlobSealing<'_>, archive_root: &std::path::Path) {
        let store = BlobStore::new(archive_root, sealing);
        let stored = store.put(MESSAGE, &MemoryTombstones::default()).unwrap();
        let mut read_back = Vec::new();
        let Ok(mut reader) = store.open(stored.message_ref()) else {
            panic!("stored blob must open");
        };
        reader.read_to_end(&mut read_back).unwrap();
        assert_eq!(read_back, MESSAGE);
    }
}

#[test]
fn encrypted_vault_lends_encrypted_sealing() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = support::unlocked_encrypted_session(directory.path());
    let vault = session.unlocked().unwrap();

    assert!(matches!(
        vault.blob_sealing(),
        BlobSealing::Encrypted { .. }
    ));
    support::round_trip(vault.blob_sealing(), directory.path());
}

#[test]
fn plaintext_vault_lends_plaintext_sealing() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = support::unlocked_plaintext_session(directory.path());
    let vault = session.unlocked().unwrap();

    assert!(matches!(vault.blob_sealing(), BlobSealing::Plaintext));
    support::round_trip(vault.blob_sealing(), directory.path());
}
