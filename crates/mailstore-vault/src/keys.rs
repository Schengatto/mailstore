use hkdf::Hkdf;
use secrecy::{ExposeSecret, SecretBox};
use sha2::Sha256;

use crate::archive_id::ArchiveId;
use crate::error::VaultError;
use crate::random::random_bytes;

const DB_KEY_INFO: &[u8] = b"mailstore/v1/db-key";
const BLOB_KEY_INFO: &[u8] = b"mailstore/v1/blob-key";
const BLOB_NAME_KEY_INFO: &[u8] = b"mailstore/v1/blob-name-key";

#[derive(Debug)]
pub struct Dek(SecretBox<[u8; 32]>);

impl Dek {
    pub fn generate() -> Result<Self, VaultError> {
        random_bytes().map(Self::from_bytes)
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(SecretBox::new(Box::new(bytes)))
    }

    pub(crate) fn expose(&self) -> &[u8; 32] {
        self.0.expose_secret()
    }
}

#[derive(Debug)]
pub struct Subkeys {
    db_key: SecretBox<[u8; 32]>,
    blob_key: SecretBox<[u8; 32]>,
    blob_name_key: SecretBox<[u8; 32]>,
}

impl Subkeys {
    pub fn db_key(&self) -> &SecretBox<[u8; 32]> {
        &self.db_key
    }

    pub fn blob_key(&self) -> &SecretBox<[u8; 32]> {
        &self.blob_key
    }

    pub fn blob_name_key(&self) -> &SecretBox<[u8; 32]> {
        &self.blob_name_key
    }
}

pub fn derive_subkeys(dek: &Dek, archive_id: &ArchiveId) -> Result<Subkeys, VaultError> {
    let hkdf = Hkdf::<Sha256>::new(Some(archive_id.as_bytes()), dek.expose());
    Ok(Subkeys {
        db_key: expand_subkey(&hkdf, DB_KEY_INFO)?,
        blob_key: expand_subkey(&hkdf, BLOB_KEY_INFO)?,
        blob_name_key: expand_subkey(&hkdf, BLOB_NAME_KEY_INFO)?,
    })
}

pub(crate) fn expand_subkey(
    hkdf: &Hkdf<Sha256>,
    info: &[u8],
) -> Result<SecretBox<[u8; 32]>, VaultError> {
    let mut key = Box::new([0u8; 32]);
    hkdf.expand(info, key.as_mut_slice())
        .map_err(|_| VaultError::KeyDerivation)?;
    Ok(SecretBox::new(key))
}
