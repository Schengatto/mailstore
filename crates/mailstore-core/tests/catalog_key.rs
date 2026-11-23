use std::path::Path;

use mailstore_core::{IdleTimeout, SystemClock, TempAttachments, VaultSession};
use mailstore_store::{Catalog, CatalogKey, StoreError};
use mailstore_vault::{
    Argon2idParams, Credential, VaultHeader, create_encrypted_vault, create_plaintext_vault,
};
use secrecy::SecretString;

const TEST_PARAMS: Argon2idParams = Argon2idParams {
    memory_kib: 19_456,
    iterations: 1,
    parallelism: 1,
};

fn new_session(attachments_root: &Path) -> VaultSession<SystemClock> {
    let attachments = TempAttachments::new(attachments_root.join("attachments"));
    VaultSession::new(SystemClock, IdleTimeout::default(), attachments)
}

#[cfg(test)]
mod support {
    use super::*;

    pub fn unlock_encrypted(
        session: &mut VaultSession<SystemClock>,
        header: &VaultHeader,
        password: &SecretString,
    ) {
        session
            .unlock_encrypted(header, Credential::Password(password))
            .unwrap();
    }
}

#[test]
fn encrypted_vault_lends_its_db_key() {
    let directory = tempfile::tempdir().unwrap();
    let archive_root = tempfile::tempdir().unwrap();
    let password = SecretString::from("correct horse");
    let created = create_encrypted_vault(&password, TEST_PARAMS).unwrap();
    let mut session = new_session(directory.path());

    support::unlock_encrypted(&mut session, &created.header, &password);
    let vault = session.unlocked().unwrap();
    assert!(matches!(vault.catalog_key(), CatalogKey::Encrypted(_)));
    drop(Catalog::create(archive_root.path(), vault.catalog_key()).unwrap());
    session.lock().unwrap();

    support::unlock_encrypted(&mut session, &created.header, &password);
    let vault = session.unlocked().unwrap();
    assert!(Catalog::open(archive_root.path(), vault.catalog_key()).is_ok());
    let rejected = Catalog::open(archive_root.path(), CatalogKey::Plaintext)
        .err()
        .unwrap();
    assert!(matches!(rejected, StoreError::CatalogKeyRejected));
}

#[test]
fn plaintext_vault_lends_plaintext_key() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = new_session(directory.path());
    session
        .unlock_plaintext(&create_plaintext_vault().unwrap())
        .unwrap();
    let vault = session.unlocked().unwrap();

    assert!(matches!(vault.catalog_key(), CatalogKey::Plaintext));
}
